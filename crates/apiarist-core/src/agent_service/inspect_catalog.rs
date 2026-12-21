//! 对外模型视图：把内核 `_apiarist/model/list` 快照投影成外部 Agent 可用的
//! 「模型目录 + 能力画像 + 并发约束 + 变更通知」（模型目录 ADR 0040）。
//!
//! 约定：
//! - `models[]` 只含当前 active 的模型；已下线模型**整条丢弃**，只允许出现在
//!   `notices[]` 里，且只带 `model` 与 `replacedBy` 两个字段，屏蔽其它一切字段，
//!   防止外部 Agent 对着过时画像产生幻觉；
//! - 引擎内部信息（地址、密钥、部署名、部署软件状态）一律不出现；
//! - 旧字段 `endpoints` / `defaultEndpointId` / `localOnlyReady` / `filtered` 保留兼容。

use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub(super) struct GateInfo {
    pub concurrency_group: String,
    pub exclusive_model: bool,
    pub default_max_concurrency: usize,
}

#[derive(Debug, Clone, Default)]
pub(super) struct CatalogItem {
    pub endpoint_id: String,
    pub model: String,
    pub active: bool,
    pub context_window: Option<u32>,
    pub meta_context_window: Option<u32>,
    pub vision: Option<bool>,
    pub meta_vision: Option<bool>,
    pub tool_calling: Option<bool>,
    pub reasoning: Option<bool>,
    pub reasoning_efforts: Vec<String>,
    pub state: Option<String>,
    pub max_concurrency: Option<usize>,
    pub tags: Vec<String>,
    pub use_cases: Vec<String>,
    pub strengths: Vec<String>,
    pub limits: Vec<String>,
    pub recommended_roles: Vec<String>,
    pub replaced_by: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct NoticeItem {
    pub revision: i64,
    pub kind: String,
    pub endpoint_id: String,
    pub model: String,
    pub replaced_by: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct CatalogInfo {
    pub revision: i64,
    pub entries: Vec<CatalogItem>,
    pub notices: Vec<NoticeItem>,
    pub default_route: Option<(String, String)>,
    pub gates: BTreeMap<String, GateInfo>,
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn parse_catalog(list_result: &Value) -> CatalogInfo {
    let revision = list_result["catalogRevision"].as_i64().unwrap_or(0);
    let entries = list_result["catalog"]
        .as_array()
        .map(|rows| rows.iter().filter_map(parse_entry).collect())
        .unwrap_or_default();
    let notices = list_result["notices"]
        .as_array()
        .map(|rows| rows.iter().filter_map(parse_notice).collect())
        .unwrap_or_default();
    let default_route = list_result["defaultRoute"].as_object().and_then(|o| {
        Some((
            o.get("endpointId")?.as_str()?.to_string(),
            o.get("model")?.as_str()?.to_string(),
        ))
    });
    let mut gates = BTreeMap::new();
    if let Some(rows) = list_result["gates"].as_array() {
        for row in rows {
            let Some(id) = row["endpointId"].as_str() else {
                continue;
            };
            gates.insert(
                id.to_string(),
                GateInfo {
                    concurrency_group: row["concurrencyGroup"].as_str().unwrap_or(id).to_string(),
                    exclusive_model: row["exclusiveModel"].as_bool().unwrap_or(false),
                    default_max_concurrency: row["defaultMaxConcurrency"]
                        .as_u64()
                        .map(|n| n.max(1) as usize)
                        .unwrap_or(1),
                },
            );
        }
    }
    CatalogInfo {
        revision,
        entries,
        notices,
        default_route,
        gates,
    }
}

fn parse_entry(row: &Value) -> Option<CatalogItem> {
    let endpoint_id = row["endpoint_id"].as_str()?.to_string();
    let model = row["model"].as_str()?.to_string();
    let meta = &row["meta"];
    let profile = &row["profile"];
    Some(CatalogItem {
        endpoint_id,
        model,
        active: row["status"].as_str() == Some("active"),
        context_window: profile["context_window"].as_u64().map(|n| n as u32),
        meta_context_window: meta["context_window"].as_u64().map(|n| n as u32),
        vision: profile["vision"].as_bool(),
        meta_vision: meta["vision"].as_bool(),
        tool_calling: meta["tool_calling"].as_bool(),
        reasoning: meta["reasoning"].as_bool(),
        reasoning_efforts: str_list(meta.get("reasoning_efforts")),
        state: meta["state"].as_str().map(str::to_string),
        max_concurrency: profile["max_concurrency"]
            .as_u64()
            .map(|n| n.max(1) as usize),
        tags: str_list(profile.get("tags")),
        use_cases: str_list(profile.get("use_cases")),
        strengths: str_list(profile.get("strengths")),
        limits: str_list(profile.get("limits")),
        recommended_roles: str_list(profile.get("recommended_roles")),
        replaced_by: str_list(profile.get("replaced_by")),
    })
}

fn parse_notice(row: &Value) -> Option<NoticeItem> {
    Some(NoticeItem {
        revision: row["revision"].as_i64().unwrap_or(0),
        kind: row["kind"].as_str()?.to_string(),
        endpoint_id: row["endpoint_id"].as_str().unwrap_or("").to_string(),
        model: row["model"].as_str()?.to_string(),
        replaced_by: str_list(row.get("replaced_by")),
    })
}
