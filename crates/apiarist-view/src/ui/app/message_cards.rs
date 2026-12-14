//! 会话消息的结构化卡片渲染（原型 `msgHtml` 的 11 类消息）。
//!
//! 内核消息只有 `role` / `kind` / `content`，原型里的 items、args、stats 等
//! 字段由正文 JSON 提供；解析失败时退化成「标题 + 原文」，绝不吞消息。
//! 工具卡的展开态挂在消息项上（与思考卡一致），不另开全局状态。

use serde_json::Value;

use crate::ui::*;

/// 卡片类型；未知 role 按纯文本卡处理。
///
/// 变体集合与内核 `kind` 词表（`types_inputs.rs::MessageInput::kind`）一一对齐。
/// 原型里的 skill / spec / dispatch / verify / summary 五张专用卡已按 §26.1 的裁定**降级**：
/// 内核从来没有这五类的生产者，渲染分支是死代码，留着只会把落库正文（多为 JSON）
/// 伪装成结构化卡片。降级后这五种 `kind` 走 [`CardKind::Text`]，`/compact` 的
/// `[前文摘要]` 因此按正文气泡逐行显示。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardKind {
    User,
    Assistant,
    Plan,
    Tool,
    Approval,
    System,
    Text,
}

impl CardKind {
    pub(crate) fn from_message(m: &MessageItem) -> Self {
        let key = m.kind.as_deref().unwrap_or(m.role.as_str());
        match key {
            "user" => Self::User,
            "assistant" => Self::Assistant,
            "plan" => Self::Plan,
            "tool" => Self::Tool,
            "approval" | "permission" => Self::Approval,
            "system" => Self::System,
            // 意图判定投影：复用系统卡的版式（内核用 kind='intent' 与模型上下文隔离）。
            "intent" => Self::System,
            _ if m.role == "tool" => Self::Tool,
            _ if m.role == "system" => Self::System,
            _ => Self::Text,
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::User => "我",
            Self::Assistant => "apiarist",
            Self::Plan => "任务清单 · 实时",
            Self::Tool => "工具",
            Self::Approval => "需要你的授权",
            Self::System => "系统",
            Self::Text => "消息",
        }
    }

    pub(crate) fn color(self) -> u32 {
        match self {
            Self::Approval => WARN,
            Self::Plan | Self::Tool => ACCENT,
            _ => MUTED,
        }
    }
}

/// 从 JSON 取第一个存在的字符串字段。
pub(crate) fn text_field(v: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|k| v.get(*k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()))
        .unwrap_or("")
        .to_string()
}

/// 计划项：优先 JSON `items`，否则从文本行 `- x` / `1. x` / `[x] x` 解析。
pub(crate) fn plan_items(text: &str, payload: Option<&Value>) -> Vec<(String, bool)> {
    if let Some(items) = payload
        .and_then(|p| p.get("items"))
        .and_then(|v| v.as_array())
    {
        let parsed: Vec<(String, bool)> = items
            .iter()
            .map(|it| {
                let label = text_field(it, &["text", "t", "task", "title", "name"]);
                let done = it.get("done").and_then(|v| v.as_bool()).unwrap_or(false);
                (label, done)
            })
            .filter(|(label, _)| !label.is_empty())
            .collect();
        if !parsed.is_empty() {
            return parsed;
        }
    }
    text.lines()
        .map(str::trim)
        .filter_map(|line| {
            let rest = line
                .strip_prefix("- ")
                .or_else(|| line.strip_prefix("* "))
                .unwrap_or(line);
            let done = rest.starts_with("[x] ") || rest.starts_with("[X] ");
            let rest = if done { &rest[4..] } else { rest };
            let rest = rest
                .split_once(". ")
                .filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit()))
                .map(|(_, t)| t)
                .unwrap_or(rest);
            (!rest.is_empty()).then(|| (rest.to_string(), done))
        })
        .collect()
}

/// 内核时间串取 `HH:MM:SS`（无时间字段时返回空串）。
pub(crate) fn clock_text(created_at: &str) -> String {
    let token = created_at.rsplit([' ', 'T']).next().unwrap_or("");
    token
        .split(['+', 'Z'])
        .next()
        .unwrap_or(token)
        .chars()
        .take(8)
        .collect()
}

/// 工具 ARGS / RESULT 的展示重排（#47）：内核把工具参数序列化成 **JSON 字符串**，
/// 原样吐给前端会是一整行带转义的文本。这里把它解析后按缩进 2 空格重新序列化，
/// 对齐原型 2905 的 `JSON.stringify(args, null, 2)`。
/// 只对**对象与数组**动手：标量（`42`、`"ok"`）重排后反而看不出原样，
/// 解析失败更原样返回——展示层不猜内容，也不丢内容。
pub(crate) fn pretty_json_text(s: &str) -> String {
    let parsed: Value = match serde_json::from_str(s) {
        Ok(v) => v,
        Err(_) => return s.to_string(),
    };
    match parsed {
        Value::Object(_) | Value::Array(_) => {
            serde_json::to_string_pretty(&parsed).unwrap_or_else(|_| s.to_string())
        }
        _ => s.to_string(),
    }
}

pub(crate) fn pretty(v: Option<&Value>, fallback: &str) -> String {
    match v {
        Some(Value::String(s)) => pretty_json_text(s),
        Some(other) => serde_json::to_string_pretty(other).unwrap_or_else(|_| other.to_string()),
        None => fallback.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{clock_text, plan_items, CardKind};
    use crate::ui::types::MessageItem;

    fn message(role: &str, kind: Option<&str>, content: &str) -> MessageItem {
        MessageItem {
            key: "k".into(),
            role: role.into(),
            kind: kind.map(str::to_string),
            content: content.into(),
            raw_content: content.into(),
            reasoning: None,
            reasoning_open: false,
            tool_open: false,
            created_at: String::new(),
            payload: None,
        }
    }

    #[test]
    fn card_kind_prefers_kind_then_role() {
        assert_eq!(
            CardKind::from_message(&message("assistant", Some("plan"), "")),
            CardKind::Plan
        );
        assert_eq!(
            CardKind::from_message(&message("assistant", None, "")),
            CardKind::Assistant
        );
        assert_eq!(
            CardKind::from_message(&message("assistant", Some("__unknown"), "")),
            CardKind::Text
        );
    }

    #[test]
    fn card_kind_degrades_retired_kinds_to_text() {
        for kind in ["skill", "spec", "dispatch", "verify", "summary"] {
            assert_eq!(
                CardKind::from_message(&message("assistant", Some(kind), "{}")),
                CardKind::Text,
                "{kind} 已按 §26.1 降级，不该再有专用卡"
            );
        }
        // `/compact` 的摘要行（role=user + kind=summary）也走正文气泡。
        assert_eq!(
            CardKind::from_message(&message("user", Some("summary"), "[前文摘要] 更早的对话")),
            CardKind::Text
        );
    }

    #[test]
    fn plan_items_read_text_and_json() {
        let from_text = plan_items("- [x] 第一项\n2. 第二项", None);
        assert_eq!(
            from_text,
            vec![("第一项".into(), true), ("第二项".into(), false)]
        );
        let from_json = plan_items(
            "",
            Some(&json!({"items":[{"t":"A","done":true},{"t":"B"}]})),
        );
        assert_eq!(from_json, vec![("A".into(), true), ("B".into(), false)]);
    }

    #[test]
    fn clock_text_handles_common_formats() {
        assert_eq!(clock_text("2026-12-04 11:51:51"), "11:51:51");
        assert_eq!(clock_text("2026-12-04T11:51:51.123Z"), "11:51:51");
        assert_eq!(clock_text(""), "");
    }

    #[test]
    fn pretty_json_text_reindents_json_objects() {
        let out = super::pretty_json_text("{\"path\":\"/tmp/a\",\"mode\":\"w\"}");
        assert!(out.contains('\n'), "JSON 对象必须换行缩进：{out}");
        assert!(out.contains("  \"path\": \"/tmp/a\""), "缩进 2 空格：{out}");
    }

    #[test]
    fn pretty_json_text_keeps_non_json_and_scalars() {
        assert_eq!(
            super::pretty_json_text("已检索 4 个来源"),
            "已检索 4 个来源"
        );
        assert_eq!(super::pretty_json_text("42"), "42");
        assert_eq!(super::pretty_json_text(""), "");
    }

    #[test]
    fn pretty_reindents_string_payload() {
        let v = json!("{\"a\":1}");
        assert_eq!(super::pretty(Some(&v), ""), "{\n  \"a\": 1\n}");
    }
}
