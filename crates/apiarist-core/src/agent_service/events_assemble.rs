//! 事件响应组装：项目事件 + 可选模型目录事件的体积裁剪与游标推进。

use serde_json::{json, Value};

use super::events_model::ModelBatch;
use super::inspect;
use super::inspect_output::size_of;
use super::service::AgentService;

/// 本次响应里的模型事件通道状态。
struct ModelView {
    catalog_revision: i64,
    events: Vec<Value>,
    cursor: i64,
    has_more: bool,
}

/// 项目事件 + 可选模型事件的响应组装器。
struct EventResponseSpec<'a> {
    project_id: &'a str,
    after: i64,
    gap: bool,
    total_project: usize,
    model: Option<&'a ModelView>,
}

impl EventResponseSpec<'_> {
    fn build(&self, events: Vec<Value>, omitted: bool) -> Value {
        let cursor = events
            .last()
            .and_then(|e| e["seq"].as_i64())
            .unwrap_or(self.after);
        let mut out = json!({
            "projectId": self.project_id,
            "events": events,
            "cursor": cursor,
            "hasMore": self.total_project > events.len(),
            "payloadsOmitted": omitted,
            "resyncRequired": self.gap,
        });
        if let Some(model) = self.model {
            out["catalogRevision"] = json!(model.catalog_revision);
            out["modelEvents"] = json!(model.events);
            out["modelCursor"] = json!(model.cursor);
            out["modelHasMore"] = json!(model.has_more);
        }
        out
    }
}

/// 组装一次事件响应的输入（参数多，收敛成具名结构体）。
pub(super) struct AssembleInput<'a> {
    pub(super) project_id: &'a str,
    pub(super) after: i64,
    pub(super) gap: bool,
    pub(super) matched: &'a [&'a Value],
    pub(super) limit: usize,
    pub(super) max_bytes: usize,
    pub(super) after_revision: Option<i64>,
    pub(super) batch: Option<&'a ModelBatch>,
}

impl AgentService {
    pub(super) fn assemble_events(&self, input: AssembleInput<'_>) -> Value {
        let views: Vec<Value> = input
            .matched
            .iter()
            .take(input.limit)
            .map(|e| inspect::event_view_owned((*e).clone()))
            .collect();
        let model_view = match (input.after_revision, input.batch) {
            (Some(after_rev), Some(batch)) => {
                let mut selected = batch.events.clone();
                loop {
                    let (cursor, has_more) =
                        batch.delivered_cursor_and_more(after_rev, selected.len());
                    let view = ModelView {
                        catalog_revision: batch.catalog_revision,
                        events: selected.clone(),
                        cursor,
                        has_more,
                    };
                    let probe = EventResponseSpec {
                        project_id: input.project_id,
                        after: input.after,
                        gap: input.gap,
                        total_project: 0,
                        model: Some(&view),
                    }
                    .build(Vec::new(), true);
                    if selected.is_empty() || size_of(&probe) <= input.max_bytes {
                        break;
                    }
                    selected.pop();
                }
                let (cursor, has_more) = batch.delivered_cursor_and_more(after_rev, selected.len());
                Some(ModelView {
                    catalog_revision: batch.catalog_revision,
                    events: selected,
                    cursor,
                    has_more,
                })
            }
            _ => None,
        };
        let spec = EventResponseSpec {
            project_id: input.project_id,
            after: input.after,
            gap: input.gap,
            total_project: input.matched.len(),
            model: model_view.as_ref(),
        };
        let (events, omitted) =
            inspect::fit_events_to_response(&views, input.max_bytes, &|ev, om| spec.build(ev, om));
        spec.build(events, omitted)
    }
}
