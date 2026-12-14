//! schedule 测试公共设施。

use crate::state::Store;

/// 取该定时最近一次 `scheduler.fire` 事件的 payload。
pub(super) fn last_fire_payload(
    store: &Store,
    project_id: &str,
    schedule_id: &str,
) -> serde_json::Value {
    store
        .list_task_events(project_id, 50)
        .unwrap()
        .into_iter()
        .find(|e| {
            e.kind == "scheduler.fire"
                && e.payload
                    .as_ref()
                    .and_then(|p| p.get("scheduleId"))
                    .and_then(|v| v.as_str())
                    == Some(schedule_id)
        })
        .and_then(|e| e.payload)
        .expect("已写入 scheduler.fire 事件")
}
