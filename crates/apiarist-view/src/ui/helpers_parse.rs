//! JSON → 视图数据模型的解析与文本工具。

use apiarist_core::capability::ViewContribution;
use serde_json::{json, Value};

use crate::ui::*;

pub(crate) fn fmt_evidence(v: &Value) -> String {
    match v {
        Value::Null => "—".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub(crate) fn parse_import_packs(text: &str) -> Result<Value, serde_json::Error> {
    let v: Value = serde_json::from_str(text)?;
    if v.is_array() {
        Ok(v)
    } else if let Some(p) = v.get("packs") {
        Ok(p.clone())
    } else {
        Ok(json!([v]))
    }
}

pub(crate) fn views_for_slot<'a>(
    views: &'a [ViewContribution],
    slot: &str,
) -> Vec<&'a ViewContribution> {
    views.iter().filter(|v| v.slot == slot).collect()
}

pub(crate) fn parse_projects(v: &Value) -> Vec<ProjectItem> {
    v.get("projects")
        .and_then(|p| p.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|p| {
                    Some(ProjectItem {
                        id: p.get("id")?.as_str()?.to_string(),
                        name: p.get("name")?.as_str()?.to_string(),
                        session_count: p.get("session_count").and_then(|v| v.as_i64()).unwrap_or(0),
                        open_scopes: p.get("open_scopes").and_then(|v| v.as_i64()).unwrap_or(0),
                        root_dir: p
                            .get("root_dir")
                            .and_then(|v| v.as_str())
                            .map(str::to_string),
                        industry: p
                            .get("industry")
                            .and_then(|v| v.as_str())
                            .map(str::to_string),
                        industry_rev: p.get("industry_rev").and_then(|v| v.as_i64()),
                        asset_count: p.get("asset_count").and_then(|v| v.as_i64()).unwrap_or(0),
                        spec_count: p.get("spec_count").and_then(|v| v.as_i64()).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn parse_endpoints(v: &Value) -> Vec<EndpointLite> {
    v.get("endpoints")
        .and_then(|s| s.as_array())
        .map(|arr| {
            arr.iter()
                .map(|e| EndpointLite {
                    id: e
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    name: e
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    models: e
                        .get("models")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|m| m.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default(),
                    is_default: e
                        .get("is_default")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 搜索匹配：名称 / 模型 / 工作目录 / id，大小写不敏感（query 已转小写）。
pub(crate) fn parse_messages(v: &Value) -> Vec<MessageItem> {
    v.get("messages")
        .and_then(|m| m.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(idx, m)| {
                    let reasoning = m
                        .get("reasoning")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string());
                    let role = m
                        .get("role")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let kind = m.get("kind").and_then(|v| v.as_str());
                    let raw = m.get("content").and_then(|v| v.as_str()).unwrap_or("");
                    // tool 结果可能很长（单次输出上限 24000 字），历史重载只展示预览
                    let content = if role == "tool" {
                        clip(raw, 800)
                    } else {
                        raw.to_string()
                    };
                    // 稳定 key：内核消息 id 是 SQLite 自增主键，跨会话切换不变。
                    // 拿不到 id 时退回到下标（老库没有 id 字段时的兜底）。
                    let key = match m.get("id").and_then(|v| v.as_i64()) {
                        Some(id) => format!("db-{id}"),
                        None => format!("pos-{idx}"),
                    };
                    // 结构化消息：正文是 JSON 对象时保留解析结果，供专用卡渲染；
                    // 解析失败仍按纯文本显示，绝不让脏数据把消息吞掉。
                    // 门控同时看 role 与 kind：内核落库形态是 role="assistant" + kind="plan|approval|…"
                    // （r3 §16.2 根因 A），只看 role 会让这些卡的 payload 恒为 None。
                    // 词表与 `CardKind` 对齐：§26.1 把 skill / spec / dispatch / verify / summary
                    // 降级后，解析出 payload 也已无消费方，留着只会让正文 JSON 伪装成结构化卡。
                    let structured =
                        matches!(role.as_str(), "plan" | "tool" | "approval" | "system")
                            || matches!(
                                kind.unwrap_or(""),
                                "plan" | "tool" | "approval" | "system"
                            );
                    let payload = if structured {
                        serde_json::from_str::<Value>(raw)
                            .ok()
                            .filter(|v| v.is_object())
                    } else {
                        None
                    };
                    // tool_json 优先，正文 JSON 兜底。
                    let tool_meta =
                        crate::ui::parse_tool::tool_row_payload(m.get("tool_json"), raw);
                    let payload = tool_meta.or(payload);
                    MessageItem {
                        key,
                        role,
                        kind: kind.map(|k| k.to_string()),
                        content,
                        raw_content: raw.to_string(),
                        reasoning,
                        reasoning_open: false,
                        tool_open: false,
                        created_at: m
                            .get("created_at")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        payload,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 展示前净化模型/工具产出的文本：剥离终端转义、双向控制符与零宽字符
/// （安全基线 §6：Agent 生成内容一律不可信，原生文本控件仍须强制纯文本化）。
pub(crate) fn safe_text(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            if it.peek() == Some(&'[') {
                it.next();
                while let Some(&n) = it.peek() {
                    it.next();
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\r' || matches!(c, '\u{200b}'..='\u{200f}') || matches!(c, '\u{202a}'..='\u{202e}')
        {
            continue;
        }
        out.push(c);
    }
    out
}

/// 截断展示文本（净化 + 长度上限）。
pub(crate) fn clip(s: &str, n: usize) -> String {
    let clean = safe_text(s);
    let mut t: String = clean.chars().take(n).collect();
    if clean.chars().count() > n {
        t.push_str("\n…（预览已截断）");
    }
    t
}

/// 路径太长时只留尾部（目录名比盘符前缀更有辨识度）。
pub(crate) fn tail(s: &str, n: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= n {
        return s.to_string();
    }
    format!("…{}", chars[chars.len() - n..].iter().collect::<String>())
}
