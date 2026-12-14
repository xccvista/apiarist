//! 前缀窗口冻结（B2）：会话窗口内工具声明字节级不变。
//!
//! 机制精华（mcode `window.ts`）：会话中途 MCP 增删改不重排工具列表——窗口内
//! 沿用冻结快照，变更以尾部系统注记呈现，下一次压缩（历史反正要重写）后生效、
//! 重新规划工具集。收益：前缀缓存不因 MCP 抖动失效（mcode 实测字节级相同前缀
//! 0%→100%、未缓存输入 −95.9%；对内网 vLLM automatic prefix caching 同理）。
//!
//! 布局不变量的另一半——「会话可变字段永不在不可变前缀块之前」——由
//! `context::build_messages` 的既有布局（system 最前、历史按时间追加）天然满足；
//! system 内可变段的整段重排不在本卡范围（登记为后续项）。
//!
//! 状态在内存、不落库：进程重启后前缀缓存必然全冷，新窗口重新取快照是预期
//! 行为；会话条目随会话数有界增长，压缩成功即清除。

use std::collections::HashMap;
use std::sync::Mutex;

use crate::sync_ext::MutexExt;
use crate::tools::ToolOutcome;

/// 一个会话窗口的冻结快照。
#[derive(Default)]
struct WindowSnapshot {
    /// 窗口起点冻结的工具定义全集（顺序与当时装配一致）。
    defs: Vec<serde_json::Value>,
    /// 上次变更通知时的工具名集合——通知基线，防止同一变更每轮重复通知。
    announced: Vec<String>,
    /// 窗口内被移除的工具名集（B2 后续项①）：由 [`ToolWindow::changes_since_announce`]
    /// 维护，工具重新出现在 live 时剔除（服务重连后调用已恢复）；
    /// [`ToolWindow::unavailable_outcome`] 消费。
    removed: Vec<String>,
}

/// 按会话的工具窗口状态表（[`crate::agent::AgentRuntime`] 持有，主会话与 worker 共用）。
/// 声明为 `pub` 是因为 `AgentRuntime` 是公开面（对齐 `EndpointCache` 的形态）；
/// 模块本身 `pub(crate)`，外部无法命名此类型。
#[derive(Default)]
pub struct ToolWindow {
    inner: Mutex<HashMap<String, WindowSnapshot>>,
}

/// 从工具定义取名字（`function.name`）。缺失以空串占位，保证名集比较不漏项。
fn names_of(defs: &[serde_json::Value]) -> Vec<String> {
    defs.iter()
        .map(|d| {
            d.get("function")
                .and_then(|f| f.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        })
        .collect()
}

impl ToolWindow {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 取该会话的工具集：首次访问取快照冻结，之后窗口内恒返回冻结集合的副本
    /// （`snapshot` 只在未命中时调用一次）。窗口终点是 [`ToolWindow::clear`]。
    pub(crate) fn defs_for(
        &self,
        session_id: &str,
        snapshot: impl FnOnce() -> Vec<serde_json::Value>,
    ) -> Vec<serde_json::Value> {
        let mut inner = self.inner.lock_recover();
        let entry = inner.entry(session_id.to_string()).or_default();
        if entry.defs.is_empty() {
            entry.defs = snapshot();
            entry.announced = names_of(&entry.defs);
        }
        entry.defs.clone()
    }

    /// 对比 live 工具集与通知基线：有变化则返回变更描述，并把基线更新为本次
    /// live 集（同一变更只通知一次）。会话无快照时恒 None——调用方须先走
    /// [`ToolWindow::defs_for`]。
    pub(crate) fn changes_since_announce(
        &self,
        session_id: &str,
        live: &[serde_json::Value],
    ) -> Option<Vec<String>> {
        let mut inner = self.inner.lock_recover();
        let entry = inner.get_mut(session_id)?;
        let live_names = names_of(live);
        if entry.announced == live_names {
            return None;
        }
        let mut changes = Vec::new();
        for n in &live_names {
            if !entry.announced.contains(n) {
                changes.push(format!("新增 {n}"));
            }
        }
        for n in &entry.announced {
            if !live_names.contains(n) {
                changes.push(format!("移除 {n}"));
                if !entry.removed.contains(n) {
                    entry.removed.push(n.clone());
                }
            }
        }
        // B2 后续项①：工具重新出现在 live 即从移除集剔除（调用已恢复）。
        entry.removed.retain(|n| !live_names.contains(n));
        entry.announced = live_names;
        Some(changes)
    }

    /// B2 后续项①：窗口内被移除工具的专属 unavailable 文案。
    ///
    /// MCP 移除工具后冻结快照仍列着它（前缀缓存不变量），但注册表里已经没有——
    /// 模型调用必落泛化「未知工具」报错；本方法把该失败结果换成显式 unavailable
    /// 文案：告知模型工具已移除、勿重试、压缩后会重新规划工具集。替换条件三重：
    /// 会话有快照、工具名在移除集、结果是非取消的失败——后两者同时排除
    /// 「从未见过」「已恢复」、取消语义与重加竞态（轮中恢复且已执行成功者不替换）。
    pub(crate) fn unavailable_outcome(
        &self,
        session_id: &str,
        name: &str,
        outcome: ToolOutcome,
    ) -> ToolOutcome {
        if outcome.ok || outcome.cancelled {
            return outcome;
        }
        let removed = {
            let inner = self.inner.lock_recover();
            inner
                .get(session_id)
                .is_some_and(|entry| entry.removed.iter().any(|n| n == name))
        };
        if !removed {
            return outcome;
        }
        ToolOutcome::err(format!(
            "工具 {name} 已不可用：会话期间工具集发生变更，该工具已被移除。\
             本窗口沿用冻结的工具集，工具集将在压缩后重新规划。\
             请勿重试该工具，用窗口内剩余工具完成任务。"
        ))
    }

    /// 窗口终点：压缩成功后清除快照，下一轮重新规划工具集。
    pub(crate) fn clear(&self, session_id: &str) {
        self.inner.lock_recover().remove(session_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defs(names: &[&str]) -> Vec<serde_json::Value> {
        names
            .iter()
            .map(|n| serde_json::json!({ "function": { "name": n } }))
            .collect()
    }

    #[test]
    fn first_access_snapshots_and_later_accesses_stay_frozen() {
        let w = ToolWindow::new();
        let first = w.defs_for("s1", || defs(&["read_file", "grep"]));
        assert_eq!(names_of(&first), vec!["read_file", "grep"]);
        // 窗口内 live 集变了：冻结集合不变，snapshot 闭包不再被调用。
        let again = w.defs_for("s1", || panic!("命中冻结快照后不得再取快照"));
        assert_eq!(names_of(&again), vec!["read_file", "grep"]);
    }

    #[test]
    fn clear_replans_tool_set_after_window_end() {
        let w = ToolWindow::new();
        w.defs_for("s1", || defs(&["old"]));
        w.clear("s1");
        let replanned = w.defs_for("s1", || defs(&["new"]));
        assert_eq!(names_of(&replanned), vec!["new"], "清除后须重新取快照");
    }

    #[test]
    fn unchanged_live_set_yields_no_notice() {
        let w = ToolWindow::new();
        w.defs_for("s1", || defs(&["a", "b"]));
        assert_eq!(w.changes_since_announce("s1", &defs(&["a", "b"])), None);
    }

    #[test]
    fn change_is_noticed_once_then_silent() {
        let w = ToolWindow::new();
        w.defs_for("s1", || defs(&["a"]));
        let first = w.changes_since_announce("s1", &defs(&["a", "mcp_x"]));
        assert_eq!(first, Some(vec!["新增 mcp_x".to_string()]));
        assert_eq!(
            w.changes_since_announce("s1", &defs(&["a", "mcp_x"])),
            None,
            "同一变更只通知一次"
        );
        let removal = w.changes_since_announce("s1", &defs(&["a"]));
        assert_eq!(removal, Some(vec!["移除 mcp_x".to_string()]));
    }

    #[test]
    fn sessions_do_not_share_window_state() {
        let w = ToolWindow::new();
        w.defs_for("s1", || defs(&["a"]));
        w.defs_for("s2", || defs(&["b"]));
        assert_eq!(names_of(&w.defs_for("s1", || defs(&[]))), vec!["a"]);
        assert_eq!(names_of(&w.defs_for("s2", || defs(&[]))), vec!["b"]);
        assert_eq!(w.changes_since_announce("nope", &defs(&["x"])), None);
    }

    /// B2 后续项①：窗口内被移除的工具，其失败结果被换成专属 unavailable 文案；
    /// 未被移除的工具保持原结果。
    #[test]
    fn removed_tool_failure_is_replaced_with_unavailable_notice() {
        let w = ToolWindow::new();
        w.defs_for("s1", || defs(&["read_file", "mcp_x"]));
        let changes = w.changes_since_announce("s1", &defs(&["read_file"]));
        assert_eq!(
            changes,
            Some(vec!["移除 mcp_x".to_string()]),
            "移除通知语义不受本卡改动影响"
        );
        let out = w.unavailable_outcome(
            "s1",
            "mcp_x",
            ToolOutcome::err("工具执行失败：未知工具: mcp_x"),
        );
        assert!(!out.ok, "替换后的结果仍应是失败");
        assert!(
            out.output.contains("已不可用") && out.output.contains("mcp_x"),
            "被移除工具应得到专属 unavailable 文案，实际：{}",
            out.output
        );
        let other = w.unavailable_outcome(
            "s1",
            "read_file",
            ToolOutcome::err("工具执行失败：别的错误"),
        );
        assert_eq!(
            other.output, "工具执行失败：别的错误",
            "未被移除工具的失败结果应原样保留"
        );
    }

    /// B2 后续项①：成功与取消的结果永不替换（排除重加竞态与取消语义）。
    #[test]
    fn ok_and_cancelled_outcomes_are_never_replaced() {
        let w = ToolWindow::new();
        w.defs_for("s1", || defs(&["mcp_x"]));
        let changes = w.changes_since_announce("s1", &defs(&[]));
        assert_eq!(changes, Some(vec!["移除 mcp_x".to_string()]));
        let ok = w.unavailable_outcome("s1", "mcp_x", ToolOutcome::ok("已执行成功"));
        assert_eq!(
            ok.output, "已执行成功",
            "成功结果不替换（工具可能已被重加并执行）"
        );
        let cancelled = w.unavailable_outcome("s1", "mcp_x", ToolOutcome::cancelled());
        assert!(cancelled.cancelled, "取消结果应保留 cancelled 标记");
    }

    /// B2 后续项①：工具重新出现在 live 后从移除集剔除——调用已恢复，
    /// 失败结果保持泛化文案。
    #[test]
    fn readded_tool_leaves_the_removed_set() {
        let w = ToolWindow::new();
        w.defs_for("s1", || defs(&["mcp_x"]));
        let removed = w.changes_since_announce("s1", &defs(&[]));
        assert_eq!(removed, Some(vec!["移除 mcp_x".to_string()]));
        let back = w.changes_since_announce("s1", &defs(&["mcp_x"]));
        assert_eq!(back, Some(vec!["新增 mcp_x".to_string()]));
        let failed = ToolOutcome::err("工具执行失败：未知工具: mcp_x");
        assert_eq!(
            w.unavailable_outcome("s1", "mcp_x", failed).output,
            "工具执行失败：未知工具: mcp_x",
            "重加后的工具不再替换"
        );
    }

    /// B2 后续项①：无快照的会话与从未进窗口的工具不替换——泛化「未知工具」
    /// 文案保留（幻觉工具名走这条路）。
    #[test]
    fn unknown_session_and_unseen_tool_keep_generic_error() {
        let w = ToolWindow::new();
        w.defs_for("s1", || defs(&["a"]));
        let no_snapshot = ToolOutcome::err("工具执行失败：未知工具: mcp_x");
        assert_eq!(
            w.unavailable_outcome("nope", "mcp_x", no_snapshot).output,
            "工具执行失败：未知工具: mcp_x",
            "无快照的会话不替换"
        );
        let unseen = ToolOutcome::err("工具执行失败：未知工具: ghost");
        assert_eq!(
            w.unavailable_outcome("s1", "ghost", unseen).output,
            "工具执行失败：未知工具: ghost",
            "从未进窗口的工具不替换"
        );
    }
}
