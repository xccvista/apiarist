//! 只读视图：工具定义快照、名称查找、状态 JSON 与工具预算提示。
//!
//! 这里的方法都只读 `RegistryState`，不加锁以外的副作用；`definitions()` 的返回顺序
//! 由 `slots` 顺序决定（稳定），以利于 prompt cache。

use super::{McpRegistry, McpToolRef};
use crate::sync_ext::RwLockExt;
use serde_json::{json, Value};

impl McpRegistry {
    pub fn definitions(&self) -> Vec<Value> {
        self.state.read_recover().definitions.clone()
    }

    pub fn lookup(&self, full_name: &str) -> Option<McpToolRef> {
        self.state.read_recover().lookup.get(full_name).cloned()
    }

    pub fn status_json(&self) -> Value {
        let s = self.state.read_recover();
        let total = s.definitions.len() + crate::tools::definitions().len();
        json!({
            "servers": s.statuses.iter().map(|x| x.to_value()).collect::<Vec<_>>(),
            "mcpToolCount": s.definitions.len(),
            "builtinToolCount": crate::tools::definitions().len(),
            "totalToolCount": total,
            // 一手建议：一轮起始工具数控制在 20 个以内。只提示，不自动偷偷截断。
            "toolCountWarning": total > 20,
        })
    }

    pub(super) fn status_of(&self, name: &str) -> String {
        self.state
            .read_recover()
            .statuses
            .iter()
            .find(|x| x.name == name)
            .map(|x| x.status.clone())
            .unwrap_or_else(|| "unknown".into())
    }

    /// 延迟披露（B1，ADR 0010 §4A）：MCP 工具是否应整池延迟。
    /// 双阈值任一超限即延迟；都不超维持全量内联。
    pub fn should_defer(&self) -> bool {
        let s = self.state.read_recover();
        let chars: usize = s.definitions.iter().map(|d| d.to_string().len()).sum();
        super::deferred::should_defer(s.definitions.len(), chars)
    }

    /// 延迟池候选：全部 MCP 工具的 (full_name, definition) 对（顺序与 `definitions()` 一致）。
    pub fn deferred_entries(&self) -> Vec<super::deferred::DeferredEntry> {
        let s = self.state.read_recover();
        s.definitions
            .iter()
            .filter_map(|d| {
                let name = d.pointer("/function/name").and_then(|v| v.as_str())?;
                Some(super::deferred::entry_for(name, d))
            })
            .collect()
    }

    pub(super) fn log_tool_budget(&self) {
        let s = self.state.read_recover();
        let total = s.definitions.len() + crate::tools::definitions().len();
        if total > 20 {
            log::info!(
                "提示: 本轮起始工具数 {total} 个（超过一手建议的 20 个）；建议在各 [[mcp]] 里收紧 available_tools，不会自动截断"
            );
        }
    }
}
