//! worker：命令执行后端（kind=command 子任务：跑 shell 命令 / 工具，如 curl 下载文件）。
//!
//! 策略是「免确认 + 审计回显」（用户裁定 2026-12-05）：命令子任务不走 run_script 那种
//! 交互授权门，但每次执行都写审计事件（命令、退出码、归属任务、父会话）。
//! 返回抽象：全量 stdout/stderr 不进库——只做有界捕获（头 / 尾段 + 总字节数 + 截断标记），
//! 摘要与产物里只出现摘录，超大输出（如 curl 的全量下载流）不会撑爆事件与状态库。

use super::truncate;
use super::types::TaskResult;
use crate::audit::{self, AuditEvent};
use crate::state::{Store, TaskRow};
use crate::tools::shell_invocation;
use anyhow::{Context, Result};
use serde_json::json;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt};

/// 命令子任务默认超时：大文件下载可能慢，比 run_script 的默认值宽（上限对齐 600s）。
const COMMAND_TIMEOUT: Duration = Duration::from_secs(600);
/// 有界捕获上限：头 64KB / 尾 16KB；超出部分只计字节数，不再占内存与库。
const CAP_HEAD: usize = 64 * 1024;
const CAP_TAIL: usize = 16 * 1024;
/// 摘要与产物里头 / 尾摘录的最大字符数。
const EXCERPT_CHARS: usize = 2_000;
/// 摘要里失败原因（stderr / stdout 尾部）的最大字符数。
const REASON_CHARS: usize = 300;

pub(crate) struct CommandRunner {
    store: Arc<Store>,
    timeout: Duration,
}

impl CommandRunner {
    pub(crate) fn new(store: Arc<Store>) -> Self {
        Self {
            store,
            timeout: COMMAND_TIMEOUT,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_timeout(store: Arc<Store>, timeout: Duration) -> Self {
        Self { store, timeout }
    }

    /// 执行一次命令子任务，产出统一 TaskResult。
    ///
    /// 退出码非零不算执行失败（不抛错）：status="failed" 记进结果，
    /// 由语义核对 / 确定性 harness 决定任务终态。只有「命令根本跑不起来」才抛错。
    pub(crate) async fn run(&self, task: &TaskRow, work_dir: Option<&Path>) -> Result<TaskResult> {
        let command = task
            .command
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .context("command 子任务缺少命令文本")?;
        let cwd = self.workdir(&task.project_id, work_dir)?;
        let (program, args) = shell_invocation(command);
        let started = Instant::now();

        let mut cmd = tokio::process::Command::new(&program);
        cmd.args(&args)
            .current_dir(&cwd)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动 {program} 失败"))?;
        // 上面已显式 piped()，理论不为 None；仍报错而非 panic（对齐 tools/exec 的口径）。
        let out_pipe = child.stdout.take().context("无法捕获 stdout")?;
        let err_pipe = child.stderr.take().context("无法捕获 stderr")?;
        let out_task = tokio::spawn(read_capped(out_pipe));
        let err_task = tokio::spawn(read_capped(err_pipe));

        let waited = tokio::time::timeout(self.timeout, child.wait()).await;
        let timed_out = waited.is_err();
        let status = match waited {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => return Err(anyhow::anyhow!("等待进程失败：{e}")),
            Err(_) => {
                // 超时：杀掉进程并回收，读管道随进程退出自然关闭，reader 任务随即结束。
                let _ = child.start_kill();
                child.wait().await.context("超时后回收进程失败")?
            }
        };
        // kill 之后管道已关闭，reader 必然结束；此处 await 拿有界捕获结果。
        let stdout = out_task.await.unwrap_or_default();
        let stderr = err_task.await.unwrap_or_default();

        let duration_ms = started.elapsed().as_millis() as i64;
        let exit_code = status.code();
        let succeeded = !timed_out && exit_code == Some(0);
        self.audit(task, command, exit_code);

        let summary = if succeeded {
            format!(
                "命令成功（退出码 0 · {duration_ms}ms · stdout {}B · stderr {}B）",
                stdout.bytes, stderr.bytes
            )
        } else {
            let reason = if !stderr.head.is_empty() || !stderr.tail.is_empty() {
                excerpt_bytes(&stderr, REASON_CHARS)
            } else {
                excerpt_bytes(&stdout, REASON_CHARS)
            };
            let code = exit_code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "信号终止".to_string());
            format!(
                "命令{}（退出码 {code} · {duration_ms}ms）：{reason}",
                if timed_out {
                    "超时，已终止"
                } else {
                    "失败"
                }
            )
        };

        Ok(TaskResult {
            kind: "command".into(),
            status: if succeeded { "succeeded" } else { "failed" }.into(),
            summary,
            data: json!({
                "command": command,
                "cwd": cwd.display().to_string(),
                "exit_code": exit_code,
                "duration_ms": duration_ms,
                "timed_out": timed_out,
                "stdout": { "bytes": stdout.bytes, "truncated": stdout.truncated() },
                "stderr": { "bytes": stderr.bytes, "truncated": stderr.truncated() },
            }),
            artifacts: vec![json!({
                "kind": "command_output",
                "command": command,
                "exit_code": exit_code,
                "duration_ms": duration_ms,
                "timed_out": timed_out,
                "stdout_head": excerpt_bytes(&stdout, EXCERPT_CHARS),
                "stdout_tail": excerpt_tail(&stdout, EXCERPT_CHARS),
                "stderr_head": excerpt_bytes(&stderr, EXCERPT_CHARS),
                "stderr_tail": excerpt_tail(&stderr, EXCERPT_CHARS),
            })],
        })
    }

    /// 命令的工作目录：任务绑了隔离工作区（v27 worktree 隔离）就用它，
    /// 否则回落项目根目录；项目未配根目录时退回内核进程目录。
    fn workdir(&self, project_id: &str, work_dir: Option<&Path>) -> Result<PathBuf> {
        if let Some(dir) = work_dir {
            return Ok(dir.to_path_buf());
        }
        let root = self
            .store
            .get_project(project_id)?
            .and_then(|p| p.root_dir)
            .filter(|d| !d.trim().is_empty());
        Ok(root
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))))
    }

    /// 每次执行都写审计（免确认策略的对价：动作必须可追溯）。失败只影响审计，不打断执行。
    fn audit(&self, task: &TaskRow, command: &str, exit_code: Option<i32>) {
        let mut detail = audit::exec_detail(command, exit_code);
        detail["task_id"] = json!(task.id);
        detail["orchestrated"] = json!(true);
        let mut ev = AuditEvent::new(task.parent_session_id.clone(), "orch.command");
        ev.detail = Some(detail);
        audit::record(&self.store, ev);
    }
}

/// 有界输出捕获：总字节数 + 头段 + 尾段；中间超出部分丢弃（只计字节）。
#[derive(Default)]
struct Captured {
    bytes: u64,
    head: Vec<u8>,
    tail: VecDeque<u8>,
}

impl Captured {
    fn truncated(&self) -> bool {
        (self.bytes as usize) > self.head.len() + self.tail.len()
    }

    fn tail_bytes(&self) -> Vec<u8> {
        self.tail.iter().copied().collect()
    }
}

/// 流式有界读取：读多少计多少字节，内存占用封顶在 CAP_HEAD + CAP_TAIL。
async fn read_capped<R>(mut reader: R) -> Captured
where
    R: AsyncRead + Unpin,
{
    let mut cap = Captured::default();
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf).await {
            // 读到 EOF 正常结束；读错误按已捕获部分处理（部分证据好过整任务失败）。
            Ok(0) | Err(_) => break,
            Ok(n) => {
                cap.bytes += n as u64;
                let chunk = &buf[..n];
                if cap.head.len() < CAP_HEAD {
                    let take = std::cmp::min(chunk.len(), CAP_HEAD - cap.head.len());
                    cap.head.extend_from_slice(&chunk[..take]);
                    feed_tail(&mut cap.tail, &chunk[take..]);
                } else {
                    feed_tail(&mut cap.tail, chunk);
                }
            }
        }
    }
    cap
}

fn feed_tail(tail: &mut VecDeque<u8>, chunk: &[u8]) {
    tail.extend(chunk.iter().copied());
    while tail.len() > CAP_TAIL {
        tail.pop_front();
    }
}

/// 头段摘录（UTF-8 安全，按字符截断）。
fn excerpt_bytes(cap: &Captured, max: usize) -> String {
    truncate(String::from_utf8_lossy(&cap.head).trim(), max)
}

/// 尾段摘录：从尾部往前取 `max` 字符（保留最接近结束的输出）。
fn excerpt_tail(cap: &Captured, max: usize) -> String {
    let bytes = cap.tail_bytes();
    let text = String::from_utf8_lossy(&bytes).trim().to_string();
    let count = text.chars().count();
    if count <= max {
        return text;
    }
    let start = count - max;
    let mut out: String = text.chars().skip(start).collect();
    out.insert(0, '…');
    out
}
