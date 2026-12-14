//! CommandRunner 单测（Bash / PowerShell）：成功结构化回执、失败退出码与 stderr 尾部、
//! 有界输出截断、超时击杀。审计留痕是免确认策略的对价。

use super::{cmd_task, temp_store};
use crate::state::AuditFilter;
use crate::worker::CommandRunner;

#[tokio::test]
async fn command_success_yields_structured_result_and_audit() {
    let (_dir, store) = temp_store();
    let runner = CommandRunner::new(store.clone());
    let result = runner
        .run(&cmd_task("echo 你好-from-cmd"), None)
        .await
        .expect("执行应成功");
    assert_eq!(result.kind, "command");
    assert_eq!(result.status, "succeeded");
    assert_eq!(result.data["exit_code"], 0);
    assert!(result.data["duration_ms"].as_i64().is_some());
    assert!(result.summary.contains("命令成功"));
    assert_eq!(result.artifacts[0]["kind"], "command_output");
    assert_eq!(result.artifacts[0]["stdout_head"], "你好-from-cmd");
    // 免确认策略的对价：每次执行都必须留审计。
    let filter = AuditFilter {
        limit: 50,
        ..Default::default()
    };
    let audits = store.list_audit_events(&filter).unwrap();
    assert!(audits.iter().any(|a| a.action == "orch.command"));
}

#[tokio::test]
async fn command_failure_reports_exit_code_and_stderr_tail() {
    let (_dir, store) = temp_store();
    let runner = CommandRunner::new(store.clone());
    let command = if cfg!(windows) {
        "[Console]::Error.WriteLine('oops'); exit 3"
    } else {
        "echo oops >&2; exit 3"
    };
    let result = runner
        .run(&cmd_task(command), None)
        .await
        .expect("非零退出码不抛错，只记 failed");
    assert_eq!(result.status, "failed");
    assert_eq!(result.data["exit_code"], 3);
    assert!(result.summary.contains("命令失败"));
    assert!(
        result.summary.contains("oops"),
        "摘要应带 stderr 尾部：{}",
        result.summary
    );
}

#[tokio::test]
async fn command_large_output_is_bounded_and_marked_truncated() {
    let (_dir, store) = temp_store();
    let runner = CommandRunner::new(store.clone());
    // 200KB 输出超过有界捕获上限（头 64KB + 尾 16KB）：只计字节数、留头尾摘录。
    let command = if cfg!(windows) {
        "[Console]::Write(('x' * 200000))"
    } else {
        "yes apiarist-large-output-line-0123456789 | head -c 200000"
    };
    let result = runner
        .run(&cmd_task(command), None)
        .await
        .expect("执行应成功");
    assert_eq!(result.status, "succeeded");
    assert_eq!(result.data["stdout"]["bytes"], 200_000);
    assert_eq!(result.data["stdout"]["truncated"], true);
    let artifact = result.artifacts[0].to_string();
    assert!(
        artifact.len() < 16_000,
        "产物只留摘录不留全量：{}B",
        artifact.len()
    );
}

#[tokio::test]
async fn command_timeout_kills_and_marks_failed() {
    let (_dir, store) = temp_store();
    let runner = CommandRunner::with_timeout(store.clone(), std::time::Duration::from_millis(200));
    let command = if cfg!(windows) {
        "Start-Sleep -Seconds 5"
    } else {
        "sleep 5"
    };
    let result = runner
        .run(&cmd_task(command), None)
        .await
        .expect("超时不抛错，记 failed");
    assert_eq!(result.status, "failed");
    assert_eq!(result.data["timed_out"], true);
    assert!(
        result.summary.contains("超时"),
        "摘要应点明超时：{}",
        result.summary
    );
}
