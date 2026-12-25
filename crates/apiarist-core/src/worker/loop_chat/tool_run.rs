//! worker 的会话目录分配与交付证据。
//!
//! 工具面名单与执行已经上收到 [`crate::agent`]（主会话共用同一份），这里只剩
//! worker 特有的两件事：交付目录的证据口径、会话工作目录的分配。

use anyhow::{anyhow, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};

use crate::agent::policy::DeniedTool;
use crate::logging::LogErr;
use crate::state::{ScopeRow, SessionRow, Store};
use crate::worktree::{self, ISOLATION_WORKTREE};

/// worker 工具面的禁用集与拒绝文案。
///
/// **工具定义过滤与调用拦截共用这一份**：只在过滤处删定义，模型仍可能硬调一个没给它的
/// 工具名；只在拦截处拒，模型会反复试。两处名单一旦漂移就是漏洞——漂移的方向通常是
/// 「拦晚一步」，于是本该零审计的调用先执行了再被拒。
///
/// 拦截点已收进 [`crate::agent::run_one`]（主会话共用同一份），这里只提供名单。
///
/// - `orch_create`：决策 2，DAG 由编排者创建与调度，worker 不递归建编排；
/// - `orch_cancel`：子任务不能取消兄弟任务或停编排（复核修复），取消只能由编排者在所属项目内发起；
/// - `worktree_request_merge`：ADR 0019 D6，合并是裁定行为，执行者不能自己批自己的改动。
pub(super) const WORKER_TOOL_DENY: [DeniedTool; 3] = [
    DeniedTool {
        name: "orch_create",
        message: "orch_create 在 worker 会话不可用：编排任务由编排者统一创建与调度。\n\
请把你的拆分建议写进交付正文，由编排者决定是否建子任务。",
    },
    DeniedTool {
        name: "orch_cancel",
        message:
            "orch_cancel 在 worker 会话不可用：取消编排/子任务只能由编排者在所属项目内发起。\n\
请把你的取消建议写进交付正文，由编排者决定是否取消。",
    },
    DeniedTool {
        name: "worktree_request_merge",
        message: "worktree_request_merge 在 worker 会话不可用：合并回主线是人工批准事件。\n\
请把你的合并建议写进交付正文，由用户在审批收件箱裁定。",
    },
];

/// 完成时的「文件已落盘」客观证据。
///
/// worktree 隔离下工作目录是一整份仓库检出，扫目录会把几千个无关文件当成交付物塞进
/// 核对器；证据改用 git 看到的差异（有界）。其余情况扫交付目录。
pub(super) async fn completion_evidence(scope: &ScopeRow, dir: &Path) -> Vec<Value> {
    if scope.isolation == ISOLATION_WORKTREE {
        worktree::changed_files(dir).await
    } else {
        delivered_files(dir)
    }
}

/// 交付目录实际产物清单（文件名、字节数、正文前 [`DELIVERED_HEAD_CHARS`] 字符）。
///
/// 核对器需要「文件真的写了吗、写得对不对」的客观证据：只凭 worker 正文自述
/// 会被谎报骗过；摘录太短则看不出实现与自检用例。实测交付完整源码文件时改动常在
/// 文件中后段，1500 字符只能看到文件头（qwen3.8-27b 两卡交付正确文件仍被核对器
/// 以「仅见开头」误判 failed）；提高到 10000 字符以覆盖常见单文件交付。
const DELIVERED_HEAD_CHARS: usize = 10_000;

pub(super) fn delivered_files(dir: &std::path::Path) -> Vec<serde_json::Value> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<serde_json::Value> = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        let head: String = std::fs::read_to_string(&p)
            .map(|s| s.chars().take(DELIVERED_HEAD_CHARS).collect())
            .unwrap_or_default();
        out.push(serde_json::json!({
            "name": e.file_name().to_string_lossy(),
            "bytes": meta.len(),
            "head": head,
        }));
    }
    out.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or("")
            .cmp(b["name"].as_str().unwrap_or(""))
    });
    out
}

/// 会话工作目录：已绑定则直接用；否则在 data_dir/workspaces 下自动分配并落库。
pub(super) fn ensure_session_dir(store: &Store, session: &SessionRow) -> Result<PathBuf> {
    if let Some(d) = session
        .working_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(PathBuf::from(d));
    }
    let dir = crate::paths::data_dir()
        .join("workspaces")
        .join(&session.id);
    std::fs::create_dir_all(&dir)
        .map_err(|e| anyhow!("创建 worker 会话工作目录失败 {}: {e}", dir.display()))?;
    store
        .set_session_working_dir(&session.id, &dir.to_string_lossy())
        .ignore_with_log("worker 会话工作目录落库失败");
    Ok(dir)
}
