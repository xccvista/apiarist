//! 脚本执行（Linux: bash -lc；Windows: PowerShell）。

use super::auth::{audit_denied, authorize, denied, Authz};
use super::{arg_str, ToolEnv, ToolOutcome, DEFAULT_EXEC_TIMEOUT, MAX_EXEC_TIMEOUT};
use crate::audit::{self, AuditEvent};
use crate::permission::Need;
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use tokio::io::AsyncReadExt;
use tokio::sync::watch;

/// 实际执行的 shell 与参数。
///
/// Linux 默认 `bash -lc`（登录 shell，行为接近用户终端），可用 `APIARIST_SHELL`
/// 覆盖可执行文件（仍以 `-lc` 调用）；Windows 维持 PowerShell 并包一层
/// UTF-8 输出编码（5.1 默认控制台代码页会让中文乱码）。
#[cfg(windows)]
pub(crate) fn shell_invocation(command: &str) -> (String, Vec<String>) {
    // 多行包装（复核修复）：显式捕获并 exit 透传退出码。旧写法 `...; {command}`
    // 的退出码会被 PowerShell 末尾语义吞成 0（如 `... 2>&1 | Select-Object -Last 5`、
    // cmd 原生命令失败），审计与模型都会误以为成功。
    let wrapped = format!(
        "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8\n\
         $OutputEncoding=[System.Text.Encoding]::UTF8\n\
         $global:LASTEXITCODE = $null\n\
         {command}\n\
         $__apiarist_ok = $?\n\
         $__apiarist_code = $LASTEXITCODE\n\
         if ($null -ne $__apiarist_code -and $__apiarist_code -ne 0) {{ exit $__apiarist_code }}\n\
         if (-not $__apiarist_ok) {{ exit 1 }}\n\
         exit 0"
    );
    (
        "powershell".to_string(),
        vec![
            "-NoProfile".to_string(),
            "-NonInteractive".to_string(),
            "-Command".to_string(),
            wrapped,
        ],
    )
}

#[cfg(not(windows))]
pub(crate) fn shell_invocation(command: &str) -> (String, Vec<String>) {
    let shell = std::env::var("APIARIST_SHELL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "bash".to_string());
    (shell, vec!["-lc".to_string(), command.to_string()])
}

pub(super) async fn run_script(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let command = arg_str(args, "command").ok_or_else(|| anyhow!("缺少 command"))?;
    let timeout = args
        .get("timeout_secs")
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_EXEC_TIMEOUT)
        .clamp(1, MAX_EXEC_TIMEOUT);
    let (program, shell_args) = shell_invocation(command);
    let approval = match authorize(
        env,
        cancel_rx,
        Need::Exec,
        "exec",
        &format!("执行脚本（{program}）"),
        &format!("工作目录：{}\n命令：\n{command}", env.working_dir.display()),
        "本会话允许将记住：脚本执行（本会话后续命令免问）",
    )
    .await
    {
        Authz::Allowed(a) => a,
        Authz::Denied(reason) => {
            audit_denied(env, "exec", None, json!({ "shell": program }));
            return Ok(denied(reason, "执行脚本"));
        }
        Authz::Cancelled => return Ok(ToolOutcome::cancelled()),
    };

    let mut cmd = tokio::process::Command::new(&program);
    cmd.args(&shell_args)
        .current_dir(&env.working_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    let mut child = cmd
        .spawn()
        .map_err(|e| anyhow!("启动 {program} 失败：{e}"))?;
    // 上面已显式 `.stdout(piped())` / `.stderr(piped())`，理论不会为 None；
    // 仍然返回错误而非 panic —— 一旦标准库行为或上游改动让这里为 None，
    // 报错比让整个内核 abort 更可诊断。
    let mut out_pipe = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("无法捕获 {program} 的 stdout"))?;
    let mut err_pipe = child
        .stderr
        .take()
        .ok_or_else(|| anyhow!("无法捕获 {program} 的 stderr"))?;
    let out_task = tokio::spawn(async move {
        let mut b = Vec::new();
        let _ = out_pipe.read_to_end(&mut b).await;
        b
    });
    let err_task = tokio::spawn(async move {
        let mut b = Vec::new();
        let _ = err_pipe.read_to_end(&mut b).await;
        b
    });

    let status = tokio::select! {
        s = child.wait() => s.map_err(|e| anyhow!("等待进程失败：{e}"))?,
        _ = cancel_rx.changed() => {
            let _ = child.kill().await;
            out_task.abort();
            err_task.abort();
            return Ok(ToolOutcome::cancelled());
        }
        _ = tokio::time::sleep(std::time::Duration::from_secs(timeout)) => {
            let _ = child.kill().await;
            let stdout = out_task.await.unwrap_or_default();
            let stderr = err_task.await.unwrap_or_default();
            let mut ev = AuditEvent::new(Some(env.session_id.to_string()), "exec");
            ev.approval = Some(approval);
            ev.detail = Some({
                let mut d = audit::exec_detail(command, None);
                d["timeout"] = json!(true);
                d
            });
            audit::record(env.store, ev);
            return Ok(ToolOutcome::err(format!(
                "执行超时（{timeout}s），已终止。\n--- stdout ---\n{}\n--- stderr ---\n{}",
                String::from_utf8_lossy(&stdout),
                String::from_utf8_lossy(&stderr),
            )));
        }
    };

    let stdout = out_task.await.unwrap_or_default();
    let stderr = err_task.await.unwrap_or_default();
    let code = status.code().unwrap_or(-1);
    let out = format!(
        "退出码：{code}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr),
    );
    let mut ev = AuditEvent::new(Some(env.session_id.to_string()), "exec");
    ev.approval = Some(approval);
    ev.detail = Some(audit::exec_detail(command, Some(code)));
    audit::record(env.store, ev);
    Ok(if status.success() {
        ToolOutcome::ok(out)
    } else {
        ToolOutcome::err(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_shell_passes_the_script_as_one_noninteractive_argument() {
        let script = r#"Write-Output "中文 路径""#;
        let (program, args) = shell_invocation(script);

        assert_eq!(program, "powershell");
        assert_eq!(&args[..3], ["-NoProfile", "-NonInteractive", "-Command"]);
        assert_eq!(args.len(), 4, "脚本必须整段作为单个 -Command 参数");
        assert!(args[3].contains(script), "用户脚本应嵌在包装脚本中");
        assert!(
            args[3].contains("exit $__apiarist_code"),
            "应透传非零退出码"
        );
        assert!(args[3].ends_with("exit 0"), "包装脚本应以 exit 0 结尾");
    }

    #[cfg(windows)]
    #[test]
    fn windows_shell_propagates_exit_codes() {
        use std::process::Command;

        let run = |script: &str| -> (i32, String) {
            let (program, args) = shell_invocation(script);
            let output = Command::new(&program)
                .args(&args)
                .output()
                .expect("应能启动 powershell");
            let code = output.status.code().unwrap_or(-1);
            let text = String::from_utf8_lossy(&output.stdout).to_string()
                + &String::from_utf8_lossy(&output.stderr);
            (code, text)
        };

        let (code, _) = run(r#"cmd /c "exit 7""#);
        assert_eq!(code, 7, "原生命令非零退出码应原样透传");

        // 复核实测的原始 bug 形态：stderr 经管道过滤后旧包装返回 0（假成功）。
        let (code, text) =
            run(r#"cmd /c "echo boom 1>&2 & exit 101" 2>&1 | Select-Object -Last 5"#);
        assert_eq!(code, 101, "管道后仍应透传真实退出码，stderr={text}");

        let (code, _) = run(r#"Write-Output "ok""#);
        assert_eq!(code, 0, "成功命令应返回 0");

        let (code, _) = run(r#"Get-Item C:\__apiarist_missing_exit_code_path__"#);
        assert_ne!(code, 0, "失败的 PowerShell cmdlet 必须返回非零");
    }

    #[cfg(not(windows))]
    #[test]
    fn linux_shell_uses_login_command() {
        let (program, args) = shell_invocation("echo hi");
        assert!(!program.is_empty());
        assert_eq!(args, vec!["-lc".to_string(), "echo hi".to_string()]);
        if std::env::var_os("APIARIST_SHELL").is_none() {
            assert_eq!(program, "bash");
        }
    }
}
