//! 交付链测试。

use super::*;
use crate::state::{InboxItemInput, ScopeInput, Store, TaskInput};

use serde_json::json;

pub(super) fn setup() -> (Store, crate::testkit::TempDir) {
    let dir = crate::testkit::temp_dir("chain");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    (store, dir)
}

#[test]
fn empty_chain_never_presets_facts() {
    let (store, _dir) = setup();
    let spec = store.create_spec("default", "验收需求").unwrap();
    let p = project(&store, &spec.id).unwrap();
    assert!(p.revision.is_none());
    assert!(p.requirements.is_empty());
    let intent = p.segments.iter().find(|s| s.id == "intent").unwrap();
    assert_eq!(intent.status, "empty");
    for s in p.segments.iter().filter(|s| s.id != "intent") {
        assert_eq!(s.status, "empty", "段 {} 不得预置", s.id);
        assert!(s.summary.contains("尚无"));
    }
}

#[test]
fn intent_done_after_requirement_added() {
    let (store, _dir) = setup();
    let spec = store.create_spec("default", "验收需求").unwrap();
    let req = add_requirement(&store, &spec.id, "REQ-01", "支持导入", Some("退出码为 0")).unwrap();
    let p = project(&store, &spec.id).unwrap();
    assert_eq!(p.revision.as_ref().unwrap().rev, 1);
    assert_eq!(p.requirements.len(), 1);
    let intent = p.segments.iter().find(|s| s.id == "intent").unwrap();
    assert_eq!(intent.status, "done");
    assert_eq!(intent.items[0].ref_id, req.id);
    assert!(intent.items[0].label.contains("退出码为 0"));
}

#[test]
fn links_project_authoritative_status_and_duplicates_are_ignored() {
    let (store, _dir) = setup();
    let spec = store.create_spec("default", "验收需求").unwrap();
    let req = add_requirement(&store, &spec.id, "REQ-02", "跑通编排", None).unwrap();
    let scope = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "链路",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 2,
            concurrency: 2,
            budget: &json!({}),
            source: "manual",
            notify_session: None,
        })
        .unwrap();
    let task = store
        .create_task(TaskInput {
            scope_id: &scope.id,
            title: "执行导入",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    let now = chrono::Utc::now().timestamp_millis();
    store.start_task(&task.id, now + 60_000, 60_000).unwrap();

    assert!(link(&store, &spec.id, &req.id, "task", &task.id, "plan").unwrap());
    assert!(!link(&store, &spec.id, &req.id, "task", &task.id, "plan").unwrap());

    let p = project(&store, &spec.id).unwrap();
    let plan = p.segments.iter().find(|s| s.id == "plan").unwrap();
    assert_eq!(plan.status, "warn", "运行中的任务应让 PLAN 段告警");
    assert_eq!(plan.items[0].label, "执行导入");
    assert_eq!(plan.items[0].status, "running");

    store
        .finish_task(&task.id, "verified", Some("verified"))
        .unwrap();
    let p = project(&store, &spec.id).unwrap();
    assert_eq!(
        p.segments.iter().find(|s| s.id == "plan").unwrap().status,
        "done"
    );
}

#[test]
fn govern_warns_on_pending_inbox_item() {
    let (store, _dir) = setup();
    let spec = store.create_spec("default", "验收需求").unwrap();
    let req = add_requirement(&store, &spec.id, "REQ-03", "批准删除", None).unwrap();
    let item = store
        .create_inbox_item(InboxItemInput {
            project_id: "default",
            session_id: None,
            kind: "risk",
            title: "删除旧产物",
            reason: Some("空间不足"),
            risk: "medium",
            payload: Some(&json!({})),
            source: Some("test"),
        })
        .unwrap();
    link(&store, &spec.id, &req.id, "inbox", &item.id, "govern").unwrap();
    let p = project(&store, &spec.id).unwrap();
    let govern = p.segments.iter().find(|s| s.id == "govern").unwrap();
    assert_eq!(govern.status, "warn");
    assert_eq!(p.pending, 1);
}

#[test]
fn knowledge_pending_matches_knowledge_page_count() {
    let (store, _dir) = setup();
    let spec = store.create_spec("default", "知识未决").unwrap();
    crate::knowledge::create_source(&store, "default", &spec.id, "a.md", None, "x").unwrap();
    let snap = crate::knowledge::lock(&store, "default", &spec.id, "tester", None, false).unwrap();
    crate::knowledge::add_card(&store, &snap.id, "待确认", "草稿", "draft", None).unwrap();
    crate::knowledge::add_card(&store, &snap.id, "结论", "定稿", "finalized", None).unwrap();

    let p = project(&store, &spec.id).unwrap();
    assert_eq!(p.knowledge_pending, 1, "链路与知识页共用同一计数");
    let sum = crate::knowledge::summary(&store, "default").unwrap();
    assert_eq!(sum.pending_count, p.knowledge_pending);
}

#[test]
fn missing_ref_is_explicit_not_fabricated() {
    let (store, _dir) = setup();
    let spec = store.create_spec("default", "验收需求").unwrap();
    let req = add_requirement(&store, &spec.id, "REQ-04", "追溯", None).unwrap();
    link(&store, &spec.id, &req.id, "asset", "no-such-asset", "asset").unwrap();
    let p = project(&store, &spec.id).unwrap();
    let asset = p.segments.iter().find(|s| s.id == "asset").unwrap();
    assert_eq!(asset.status, "warn");
    assert_eq!(asset.items[0].status, "missing");
    assert!(asset.items[0].label.contains("已清除或不存在"));
}

#[test]
fn link_rejects_requirement_from_another_spec() {
    let (store, _dir) = setup();
    let a = store.create_spec("default", "A").unwrap();
    let b = store.create_spec("default", "B").unwrap();
    let req = add_requirement(&store, &a.id, "REQ-01", "x", None).unwrap();
    assert!(link(&store, &b.id, &req.id, "task", "t1", "plan").is_err());
}
