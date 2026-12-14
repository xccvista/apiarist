//! 执行链的段视图与状态映射（8 段链路的每段：标题、文本行、状态色）。

use serde_json::Value;

use crate::shell;
use crate::ui::*;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChainItemLine {
    pub(crate) requirement_key: String,
    pub(crate) kind: String,
    pub(crate) label: String,
    pub(crate) status: String,
    pub(crate) missing: bool,
}

/// 链路投影中的一段（固定 8 段）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChainSegmentLine {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) status: String,
    pub(crate) summary: String,
    pub(crate) items: Vec<ChainItemLine>,
}

/// 按链路段 id 映射到目标视图（无引用时只切视图）。
pub(crate) fn chain_segment_view(id: &str) -> shell::View {
    match id {
        "intent" | "plan" => shell::View::Industry,
        "execute" | "evidence" => shell::View::Orchestration,
        "govern" => shell::View::Inbox,
        "change" => shell::View::Sessions,
        "asset" => shell::View::Assets,
        "trace" => shell::View::Audit,
        _ => shell::View::Industry,
    }
}

/// 把 `chain/projection` 的 `segments` 规范化为固定 8 段展示行。
///
/// - 投影缺段显式标 `absent`，不静默补成完成；
/// - 引用对象已不存在时 `missing = true`，界面必须醒目标注；
/// - 段内条目按内核返回顺序保留，视图不做语义推断。
pub(crate) fn chain_segment_lines(projection: &Value) -> Vec<ChainSegmentLine> {
    let raw = projection.get("segments").and_then(Value::as_array);
    apiarist_core::chain::SEGMENTS
        .iter()
        .map(|(id, name)| {
            let seg = raw.and_then(|arr| {
                arr.iter()
                    .find(|s| s.get("id").and_then(Value::as_str) == Some(*id))
            });
            match seg {
                Some(s) => {
                    let items = s
                        .get("items")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .map(|i| {
                                    let status = i
                                        .get("status")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string();
                                    ChainItemLine {
                                        requirement_key: i
                                            .get("requirement_key")
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_string(),
                                        kind: i
                                            .get("kind")
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_string(),
                                        label: i
                                            .get("label")
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_string(),
                                        status: status.clone(),
                                        missing: status == "missing",
                                    }
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    ChainSegmentLine {
                        id: (*id).to_string(),
                        name: (*name).to_string(),
                        status: s
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("empty")
                            .to_string(),
                        summary: s
                            .get("summary")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        items,
                    }
                }
                None => ChainSegmentLine {
                    id: (*id).to_string(),
                    name: (*name).to_string(),
                    status: "absent".into(),
                    summary: format!("投影缺少「{name}」段"),
                    items: Vec::new(),
                },
            }
        })
        .collect()
}

/// 段 / 条目状态对应的强调色：完成用主色，告警与缺段用警告色，其余弱化。
pub(crate) fn chain_status_color(status: &str) -> u32 {
    match status {
        "done" => ACCENT,
        "warn" | "absent" | "missing" => WARN,
        _ => MUTED,
    }
}
