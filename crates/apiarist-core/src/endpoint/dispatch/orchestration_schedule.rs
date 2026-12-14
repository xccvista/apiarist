//! dispatch 分支：编排调度（schedule 的 create/update/delete/list/run/tick/toggle + reset）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_orchestration_schedule(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "orchestration/reset" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            if params.get("confirm").and_then(|v| v.as_bool()) != Some(true) {
                return error_frame(id, "重置需要显式确认：confirm=true");
            }
            match app.store.reset_project_orchestration(&pid) {
                Ok(_) => result_frame(id, json!({ "ok": true, "projectId": pid })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/schedule/list" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match app.store.list_schedules(Some(&pid)) {
                Ok(rows) => result_frame(
                    id,
                    json!({
                        "projectId": pid,
                        "schedules": rows,
                        "cronHint": crate::schedule::CRON_HINT,
                    }),
                ),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/schedule/create" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
            let flow = params.get("flow").and_then(|v| v.as_str()).unwrap_or("");
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let cron = params.get("cron").and_then(|v| v.as_str()).unwrap_or("");
            let output = params.get("output").and_then(|v| v.as_str());
            // 唤醒收件人（v25，台账 D9b）：建规则的会话；不传 = 无收件人，收敛走收件箱兜底。
            let notify_session = params.get("sessionId").and_then(|v| v.as_str());
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            match crate::schedule::create(
                &app.store,
                &pid,
                pack_id,
                flow,
                name,
                cron,
                output,
                notify_session,
                author,
            ) {
                Ok(row) => result_frame(id, json!({ "schedule": row })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/schedule/update" => {
            let schedule_id = params
                .get("scheduleId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            let current = match app.store.get_schedule(schedule_id) {
                Ok(Some(row)) => row,
                Ok(None) => return error_frame(id, &format!("定时不存在: {schedule_id}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or(current.name);
            let flow = params
                .get("flow")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or(current.flow);
            let cron = params
                .get("cron")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or(current.cron);
            // output：未传保持原值；显式 null / 空串表示清空。
            let output = match params.get("output") {
                None => current.output,
                Some(v) if v.is_null() => None,
                Some(v) => v
                    .as_str()
                    .map(str::to_string)
                    .filter(|s| !s.trim().is_empty()),
            };
            match crate::schedule::update(
                &app.store,
                schedule_id,
                &name,
                &flow,
                &cron,
                output.as_deref(),
                author,
            ) {
                Ok(row) => result_frame(id, json!({ "schedule": row })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/schedule/toggle" => {
            let schedule_id = params
                .get("scheduleId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            if enabled {
                match crate::schedule::toggle(&app.store, schedule_id, true, author) {
                    Ok(row) => result_frame(id, json!({ "schedule": row })),
                    Err(e) => error_frame(id, &e.to_string()),
                }
            } else {
                // 停用属于破坏性动作：登记待批准，不直接改 enabled。
                match crate::approval::request_schedule_disable(&app.store, schedule_id) {
                    Ok(item) => {
                        result_frame(id, json!({ "ok": true, "pending": true, "item": item }))
                    }
                    Err(e) => error_frame(id, &e.to_string()),
                }
            }
        }

        "orchestration/schedule/delete" => {
            // 删除属于破坏性动作：登记待批准，不直接删除。
            let schedule_id = params
                .get("scheduleId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match crate::approval::request_schedule_delete(&app.store, schedule_id) {
                Ok(item) => result_frame(id, json!({ "ok": true, "pending": true, "item": item })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/schedule/run" => {
            let schedule_id = params
                .get("scheduleId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            match crate::schedule::run_now(&app.store, schedule_id, author) {
                Ok(scope_id) => result_frame(id, json!({ "scopeId": scope_id })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/schedule/tick" => {
            let now = params
                .get("now")
                .and_then(|v| v.as_i64())
                .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
            match crate::schedule::tick(&app.store, now) {
                Ok(report) => result_frame(id, json!({ "report": report })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
