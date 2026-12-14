//! 模型工具：worktree 状态（只读）与合并申请（只登记）。
//!
//! 两个工具都**免 `Need::Exec`**，理由三点（ADR 0019 D8）：
//!
//! 1. 全部走固定 argv 的内核原语，模型无法注入命令文本；
//! 2. 唯一副作用是写一条收件箱条目，**不执行**合并——执行权在人工批准；
//! 3. 与只读工具同构：不新增文件写入或命令执行旁路。
//!
//! 不提供 `worktree_exec` / 裸 git 工具：模型要跑 git 仍只能走 `run_script`，
//! 那条路照旧受 `Need::Exec` 门控。

use anyhow::{anyhow, Result};
use serde_json::{json, Value};

use super::{arg_str, defs::def, ToolEnv, ToolOutcome};
use crate::worktree::{merge_request, primitives, probe};

/// 两个 tool 定义，由 `tools::definitions()` 合并。
pub fn definitions() -> Vec<Value> {
    vec![
        def(
            "worktree_status",
            "查看当前项目的 git 可用性与活跃 worktree 列表（只读，免确认）。\
             工作区路径与分支名由内核生成；不要手工执行 git 命令。",
            json!({"type": "object", "properties": {}, "required": []}),
        ),
        def(
            "worktree_request_merge",
            "为指定 worktree 登记一条合并申请，交给用户人工批准后才会执行（免确认：\
             固定 argv 无注入面，且本工具唯一副作用是登记审批、不执行合并）。\
             合并冲突不会由本工具化解。",
            json!({
                "type": "object",
                "properties": {
                    "worktreePath": {"type": "string", "description": "worktree 绝对路径（来自 worktree_status）"}
                },
                "required": ["worktreePath"]
            }),
        ),
    ]
}

/// `worktree_status`：探测 + 列表；git 不可用时如实把降级文案带回。
pub async fn status(env: &ToolEnv<'_>) -> Result<ToolOutcome> {
    let project_id = project_of(env)?;
    let probed = probe::probe(env.store, &project_id).await?;
    let worktrees = if probed.available {
        primitives::list_worktrees(env.store, &project_id).await?
    } else {
        Vec::new()
    };
    Ok(ToolOutcome::ok(
        json!({ "probe": probed, "worktrees": worktrees }).to_string(),
    ))
}

/// `worktree_request_merge`：只登记审批，不执行合并。
pub async fn request_merge(env: &ToolEnv<'_>, args: &Value) -> Result<ToolOutcome> {
    let worktree_path = arg_str(args, "worktreePath")
        .ok_or_else(|| anyhow!("缺少 worktreePath（来自 worktree_status）"))?;
    let project_id = project_of(env)?;
    let item = merge_request::request_merge(env.store, &project_id, worktree_path).await?;
    Ok(ToolOutcome::ok(json!(item).to_string()))
}

/// 当前会话绑定的项目；未绑定则明确报错，不猜测默认项目。
fn project_of(env: &ToolEnv<'_>) -> Result<String> {
    let session = env
        .store
        .get_session(env.session_id)?
        .ok_or_else(|| anyhow!("会话不存在：{}", env.session_id))?;
    session
        .project_id
        .filter(|p| !p.trim().is_empty())
        .ok_or_else(|| anyhow!("当前会话未绑定项目，无法使用 worktree 隔离"))
}
