//! session/list 应答 → SessionItem 投影（自 helpers_parse.rs 纯搬移）。

use serde_json::Value;

use crate::ui::*;

pub(crate) fn parse_sessions(v: &Value) -> Vec<SessionItem> {
    v.get("sessions")
        .and_then(|s| s.as_array())
        .map(|arr| {
            arr.iter()
                .map(|s| SessionItem {
                    id: s
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    name: s
                        .get("name")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("(未命名)")
                        .to_string(),
                    provider_ref: s
                        .get("provider_ref")
                        .and_then(|v| v.as_str())
                        .map(|v| v.to_string()),
                    model: s
                        .get("model")
                        .and_then(|v| v.as_str())
                        .unwrap_or("-")
                        .to_string(),
                    status: s
                        .get("status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    message_count: s.get("message_count").and_then(|v| v.as_i64()).unwrap_or(0),
                    asset_count: s.get("asset_count").and_then(|v| v.as_i64()).unwrap_or(0),
                    unread_count: s.get("unread_count").and_then(|v| v.as_i64()).unwrap_or(0),
                    industry_rev: s.get("industry_rev").and_then(|v| v.as_i64()),
                    project_id: s
                        .get("project_id")
                        .and_then(|v| v.as_str())
                        .map(|v| v.to_string()),
                    working_dir: s
                        .get("working_dir")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    updated_at: s
                        .get("updated_at")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}
