//! `apiarist_events` 的模型目录事件通道（ADR 0040 D3）。
//!
//! 模型目录变更记录在 `model_catalog_changes`（revision 单调递增），与项目编排
//! 事件的 seq 游标相互独立。调用方显式给出 `afterRevision` 时启用：按 revision
//! 增量拉取，过滤到可见端点，并投影为 `model.added` / `model.retired` /
//! `model.changed`。事件只带 `revision/type/endpointId/model/replacedBy?`，
//! 退役模型不携带画像、上下文窗口或任何其它字段。

use serde_json::{json, Map, Value};

use super::error::ServiceError;
use super::service::AgentService;

/// 与内核 `_apiarist/model/list` 的 notices 页上限一致。
pub(super) const MODEL_NOTICE_PAGE: usize = 100;

/// 一次增量拉取的结果与游标计算。
#[derive(Debug, Clone)]
pub(super) struct ModelBatch {
    pub catalog_revision: i64,
    /// 过滤可见端点并按 limit 截断后的事件（升序）。
    pub events: Vec<Value>,
    /// 本页中可见端点的事件总数（可能大于 `events.len()`）。
    pub visible_matched: usize,
    /// 交付整页后应返回给调用方的游标。
    pub page_cursor: i64,
    /// 本页之后内核还有未拉取的目录变更。
    pub has_more_global: bool,
}

impl ModelBatch {
    /// 实际交付 `delivered` 条事件后的游标与是否还有更多。
    pub(super) fn delivered_cursor_and_more(
        &self,
        after_revision: i64,
        delivered: usize,
    ) -> (i64, bool) {
        let has_more = self.visible_matched > delivered || self.has_more_global;
        let cursor = if delivered < self.events.len() {
            last_revision(&self.events[..delivered]).unwrap_or(after_revision)
        } else {
            self.page_cursor
        };
        (cursor, has_more)
    }
}

fn last_revision(events: &[Value]) -> Option<i64> {
    events.iter().filter_map(|e| e["revision"].as_i64()).max()
}

/// 把内核通知投影成对外模型事件；只保留白名单字段。
///
/// 退役事件尤其不得带画像/能力字段，避免外部 Agent 把旧模型的残留描述当成事实。
pub(super) fn model_event_view(notice: &Value) -> Option<Value> {
    let revision = notice["revision"].as_i64()?;
    let event_type = match notice["kind"].as_str()? {
        "model_added" => "model.added",
        "model_retired" => "model.retired",
        "model_changed" => "model.changed",
        _ => return None,
    };
    let endpoint_id = notice["endpoint_id"].as_str()?;
    let model = notice["model"].as_str()?;
    let mut out = Map::new();
    out.insert("revision".into(), json!(revision));
    out.insert("type".into(), json!(event_type));
    out.insert("endpointId".into(), json!(endpoint_id));
    out.insert("model".into(), json!(model));
    let replaced: Vec<&str> = notice["replaced_by"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !replaced.is_empty() {
        out.insert("replacedBy".into(), json!(replaced));
    }
    Some(Value::Object(out))
}

/// 从 `_apiarist/model/list` 的原始响应构造本页模型事件。
pub(super) fn build_model_batch(
    snapshot: &Value,
    after_revision: i64,
    limit: usize,
    visible_ids: &[String],
) -> ModelBatch {
    let catalog_revision = snapshot["catalogRevision"].as_i64().unwrap_or(0);
    let notices = snapshot["notices"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let last_fetched = last_revision(notices);
    let visible = |ep: &str| visible_ids.is_empty() || visible_ids.iter().any(|v| v == ep);
    let cap = limit.max(1);
    let mut events = Vec::new();
    let mut visible_matched = 0usize;
    for notice in notices {
        let Some(ep) = notice["endpoint_id"].as_str() else {
            continue;
        };
        if !visible(ep) {
            continue;
        }
        let Some(event) = model_event_view(notice) else {
            continue;
        };
        visible_matched += 1;
        if events.len() < cap {
            events.push(event);
        }
    }
    let page_cursor = if visible_matched > events.len() {
        last_revision(&events).unwrap_or(after_revision)
    } else {
        last_fetched.unwrap_or(after_revision)
    };
    let has_more_global = last_fetched.is_some_and(|r| r < catalog_revision);
    ModelBatch {
        catalog_revision,
        events,
        visible_matched,
        page_cursor,
        has_more_global,
    }
}

impl AgentService {
    /// 拉取一页模型目录变更。复用 `_apiarist/model/list` 的 `sinceRevision`，
    /// 不新增内核读接口。
    pub(super) async fn fetch_model_batch(
        &mut self,
        after_revision: i64,
        limit: usize,
        visible_ids: &[String],
    ) -> Result<ModelBatch, ServiceError> {
        let snapshot = self
            .rpc(
                "_apiarist/model/list",
                json!({ "sinceRevision": after_revision }),
            )
            .await?;
        Ok(build_model_batch(
            &snapshot,
            after_revision,
            limit.min(MODEL_NOTICE_PAGE),
            visible_ids,
        ))
    }
}
