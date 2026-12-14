//! 项目级混沌注入与故障回放（FR-ORCH-23/24）。
//!
//! 注入只改**当前项目**的任务状态；每次注入由调用方写 `scheduler.chaos` 事件与审计。
//! 回放从该项目已记录的 `scheduler.chaos` 事件中提取注入类型并按序重放，
//! 不读取其他项目的记录，也不改变 `active` 之类的全局开关。

use crate::state::Store;
use anyhow::Result;

/// 支持的注入类型（与 `orchestration/chaos` 保持一致）。
pub const KINDS: &[&str] = &["expire_leases", "fail_open_tasks"];

/// 执行一次注入，返回受影响任务数；未知类型直接拒绝。
pub fn apply(store: &Store, project_id: &str, kind: &str) -> Result<usize> {
    match kind {
        "expire_leases" => store.expire_project_leases(project_id),
        "fail_open_tasks" => store.fail_open_tasks(project_id),
        other => anyhow::bail!("未知混沌类型: {other}"),
    }
}

/// 项目内已记录过的注入类型（按事件序号去重）。
pub fn recorded_kinds(store: &Store, project_id: &str) -> Result<Vec<String>> {
    let mut rows = store
        .list_task_events(project_id, 5_000)?
        .into_iter()
        .filter(|e| e.kind == "scheduler.chaos")
        .collect::<Vec<_>>();
    rows.sort_by_key(|e| e.seq);
    let mut out: Vec<String> = Vec::new();
    for e in rows {
        let Some(kind) = e
            .payload
            .as_ref()
            .and_then(|p| p.get("kind"))
            .and_then(|v| v.as_str())
        else {
            continue;
        };
        if KINDS.contains(&kind) && !out.iter().any(|k| k == kind) {
            out.push(kind.to_string());
        }
    }
    Ok(out)
}

/// 按记录顺序重放该项目的全部注入类型。
pub fn replay(store: &Store, project_id: &str) -> Result<Vec<(String, usize)>> {
    let mut out = Vec::new();
    for kind in recorded_kinds(store, project_id)? {
        let affected = apply(store, project_id, &kind)?;
        out.push((kind, affected));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ScopeInput, TaskEventInput, TaskInput};
    use serde_json::json;

    fn setup() -> (Store, crate::testkit::TempDir) {
        let dir = crate::testkit::temp_dir("chaos");
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        (store, dir)
    }

    #[test]
    fn replay_only_touches_recorded_project() {
        let (store, _dir) = setup();
        let other = store.create_project("另一个项目", None).unwrap();
        let a = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: "default",
                name: "A",
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 2,
                concurrency: 2,
                budget: &json!({}),
                source: "manual",
                notify_session: None,
            })
            .unwrap();
        let ta = store
            .create_task(TaskInput {
                scope_id: &a.id,
                title: "A",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();
        let b = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: &other.id,
                name: "B",
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 2,
                concurrency: 2,
                budget: &json!({}),
                source: "manual",
                notify_session: None,
            })
            .unwrap();
        let tb = store
            .create_task(TaskInput {
                scope_id: &b.id,
                title: "B",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        store.start_task(&ta.id, now + 60_000, 60_000).unwrap();
        store.start_task(&tb.id, now + 60_000, 60_000).unwrap();

        store
            .append_task_event(TaskEventInput {
                project_id: "default",
                scope_id: None,
                task_id: None,
                kind: "scheduler.chaos",
                category: "scheduler",
                message: "混沌注入 expire_leases",
                payload: Some(&json!({ "kind": "expire_leases", "affected": 1 })),
                dedupe_key: Some("chaos-1"),
            })
            .unwrap();

        assert_eq!(
            recorded_kinds(&store, "default").unwrap(),
            vec!["expire_leases"]
        );
        assert!(recorded_kinds(&store, &other.id).unwrap().is_empty());

        let replayed = replay(&store, "default").unwrap();
        assert_eq!(replayed, vec![("expire_leases".to_string(), 1)]);
        assert_eq!(
            store.get_task(&ta.id).unwrap().unwrap().lease_until,
            Some(0)
        );
        assert_eq!(
            store.get_task(&tb.id).unwrap().unwrap().lease_until,
            Some(now + 60_000)
        );
    }

    #[test]
    fn unknown_kind_is_rejected() {
        let (store, _dir) = setup();
        assert!(apply(&store, "default", "drop_database").is_err());
    }
}
