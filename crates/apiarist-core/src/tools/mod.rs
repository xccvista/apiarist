//! 模型工具：OpenAI `tools` 定义与执行。
//!
//! 沙箱档位（用户裁定 2026-11-10 + ADR 0004）：
//! - 工作目录内 read/write/list 免确认；
//! - 目录外访问经 [`crate::permission::Broker`] 授权（按路径前缀记忆）；
//! - 写其他会话目录硬拒绝（D2）；
//! - `run_script`（系统 shell：Linux `bash -lc` / Windows PowerShell）与 `get_env`
//!   经授权（按类别记忆）；`list_env` 只给名称、免授权。
//!
//! 脚本执行能触达沙箱外，故执行本身必须过授权——这是平台侧强制，不依赖模型自觉。
//!
//! 子模块分工：
//! - `auth`：授权门控与授权相关审计；
//! - `fs`：read_file / write_file / edit_file / list_dir、路径规范化与沙箱门控；
//! - `search`：grep / glob 检索（ignore 规则 + 敏感文件恒排除 + 分页）；
//! - `exec`：run_script（含 Linux / Windows shell 分支）；
//! - `env`：get_env / list_env；
//! - `plan`：update_plan（会话任务清单，v21 单例，不落 messages）；
//! - `orch`：orch_create / orch_status / orch_cancel（模型按对话创建编排，免确认 + 审计回显）；
//! - `mcp`：外部 MCP 工具调用；
//! - `web`：web_search / web_fetch（联网检索与单页正文抓取，检索源链：Brave / SearXNG / 免 key DuckDuckGo）；
//! - `defs`：内建 + 编排工具的 OpenAI 兼容定义表（T0a 自本文件纯搬移）。

mod auth;
mod defs;
#[cfg(test)]
mod defs_description_tests;
mod env;
mod exec;
// MC5c 已接线（edit_file/grep/glob 进分发与定义表），按此前豁免注释的承诺收窄回 pub(crate)。
pub(crate) mod fs;
mod mcp;
/// MCP 延迟披露代理工具（B1，ADR 0010 §4A）：tool_search / mcp_invoke。
pub mod mcp_proxy;
#[cfg(test)]
mod mcp_proxy_tests;
// `pub(crate)`：编排端到端测试（orchestrator/tests/notify_tool_e2e）要走真实工具路径。
pub(crate) mod orch;
mod plan;
pub(crate) mod search;
mod web;
mod worker_audit;
mod worktree;

use crate::mcp::McpRegistry;
use crate::permission::Broker;
use crate::state::Store;
use serde_json::Value;
use std::path::PathBuf;
use tokio::sync::{mpsc, watch};

/// read_file 默认最多行数。
const DEFAULT_READ_LINES: usize = 2000;
/// run_script 默认 / 最大超时（秒）。
const DEFAULT_EXEC_TIMEOUT: u64 = 120;
const MAX_EXEC_TIMEOUT: u64 = 600;

pub use defs::definitions;
/// 只读工具元数据（A5 卡2 已接线：首个消费方是 `agent::tools` 的只读段切分；
/// 裁定清单见 defs::READ_ONLY_TOOLS）。
pub use defs::is_read_only;
/// shell 调用方式（worker 命令子任务与 run_script 共用同一套 shell 选择逻辑）。
pub(crate) use exec::shell_invocation;
/// 路径规范化工具（供 endpoint 侧复用）。
pub(crate) use fs::canonical;

/// 工具执行环境（不可变借用）；取消句柄单独传入，避免与流式 select 争夺借用。
pub struct ToolEnv<'a> {
    pub session_id: &'a str,
    pub working_dir: PathBuf,
    pub sandbox: Sandbox,
    pub broker: &'a Broker,
    pub out_tx: &'a mpsc::Sender<String>,
    /// 外部 MCP server 注册表（ADR 0010）。None = 未接入，未知工具仍按原样报错。
    pub mcp: Option<&'a McpRegistry>,
    /// 状态库：审计事件只追加写入（ADR 0016 D5）。
    pub store: &'a Store,
    /// 编排 worker 执行态（D1，决策 1）：fs 工具免审批，但每次工具调用在
    /// [`execute`] 统一落 `orch.worker.tool` 审计。主会话恒为 false（零变化）。
    pub audit_only: bool,
    /// worker 审计上下文：当前子任务 id（仅 `audit_only` 路径填 Some）。
    pub orch_task_id: Option<&'a str>,
    /// worker 审计上下文：当前编排 scope id（仅 `audit_only` 路径填 Some）。
    pub orch_scope_id: Option<&'a str>,
}

/// 跨会话硬边界所需的全局视图。
#[derive(Clone)]
pub struct Sandbox {
    /// 自动分配工作目录的根（data_dir/workspaces）。
    pub workspaces_root: PathBuf,
    /// 所有会话已绑定的工作目录（含改绑的自定义目录）。
    pub session_dirs: Vec<PathBuf>,
    /// 覆盖写的回收区根（data_dir/trash）；按会话分子目录（ADR 0013 D3）。
    pub trash_root: PathBuf,
}

impl Sandbox {
    /// 直接从状态库构造全局视图（D2）。主会话与编排 worker 都走这里——两条路径
    /// 需要的信息完全一样，谁也不比谁多一个 `App`。
    pub fn from_store(store: &Store) -> Self {
        let root = crate::paths::data_dir().join("workspaces");
        let mut session_dirs = Vec::new();
        for s in store.list_sessions().unwrap_or_default() {
            if let Some(d) = s.working_dir.map(PathBuf::from) {
                session_dirs.push(d);
            }
            // 改绑前的历史自动分配目录一并纳入保护，避免改绑后旧私有区变成可写飞地。
            let legacy = root.join(&s.id);
            if legacy.is_dir() {
                session_dirs.push(legacy);
            }
        }
        Sandbox {
            workspaces_root: root,
            session_dirs,
            trash_root: crate::paths::data_dir().join("trash"),
        }
    }
}

mod archive;
pub(crate) use archive::{archive_root, archive_text, cap_outcome};
mod outcome;
pub(crate) use outcome::*;

/// 执行一个工具调用。`args` 是模型给出的参数对象（已解析）。
pub async fn execute(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    name: &str,
    args: &Value,
) -> ToolOutcome {
    let result = match name {
        "read_file" => fs::read_file(env, cancel_rx, args).await,
        "write_file" => fs::write_file(env, cancel_rx, args).await,
        "edit_file" => fs::edit::tool::edit_file(env, cancel_rx, args).await,
        "list_dir" => fs::list_dir(env, cancel_rx, args).await,
        // 检索工具：只读、免授权（目录内）；敏感文件与依赖目录由 search 核心恒排除。
        "grep" => search::grep_tool(env, cancel_rx, args).await,
        "glob" => search::glob_tool(env, cancel_rx, args).await,
        "run_script" => exec::run_script(env, cancel_rx, args).await,
        "get_env" => env::get_env(env, cancel_rx, args).await,
        "list_env" => Ok(env::list_env()),
        "update_plan" => plan::update_plan(env, args),
        "worktree_status" => worktree::status(env).await,
        "worktree_request_merge" => worktree::request_merge(env, args).await,
        // 联网工具：免授权、只读；web_search 出口仅固定 provider 域名，web_fetch 仅 http/https。
        // 逐调用落审计（query 只记 sha256、URL 去 query/fragment 后记录）。
        "web_search" => web::search(env, cancel_rx, args).await,
        "web_fetch" => web::fetch_page(env, cancel_rx, args).await,
        // MCP 延迟披露代理（B1）：检索免授权；invoke 复用内联 MCP 的同一套授权门。
        "tool_search" => mcp_proxy::tool_search(env, cancel_rx, args).await,
        "mcp_invoke" => mcp_proxy::mcp_invoke(env, cancel_rx, args).await,
        // 编排工具（orch_create / orch_status / orch_cancel）：免确认，写库 + 审计 + 会话回显。
        // 命中则就地执行，未命中才落到 MCP 注册表。
        other => match orch::execute(env, other, args) {
            Some(r) => r,
            None => mcp::mcp_call(env, cancel_rx, other, args).await,
        },
    };
    let outcome = match result {
        Ok(o) => o,
        Err(e) => ToolOutcome::err(format!("工具执行失败：{e}")),
    };
    // A3：超限收口唯一漏斗——全文落盘归档，上下文只留首尾预览 + 字节数 + 归档路径。
    let outcome = cap_outcome(env.store, outcome);
    // worker 免审批的对价：这里对**全部**工具（含 MCP 兜底）逐调用落审计（D1，决策 1）。
    if env.audit_only {
        worker_audit::record_tool_call(env, name, args, outcome.ok);
    }
    outcome
}

/// 取字符串参数；空串视为缺失。
fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
}
