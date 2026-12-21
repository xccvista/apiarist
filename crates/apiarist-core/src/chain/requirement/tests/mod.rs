//! 需求聚合测试：迁移、创建与编号、上游、隔离与审计。

mod lifecycle;
mod rpc_bridge;
mod transitions;

use super::*;
use crate::state::{AuditFilter, Store};
use serde_json::json;

pub(super) fn setup() -> (crate::testkit::TempDir, Store) {
    let dir = crate::testkit::temp_dir("req-lifecycle-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    (dir, store)
}

pub(super) fn new_req(store: &Store, title: &str) -> Requirement {
    create(
        store,
        "default",
        title,
        Some("初始目标"),
        Some("初始验收"),
        None,
    )
    .unwrap()
}

pub(super) fn decide_ok(
    store: &Store,
    req: &Requirement,
    decision: &str,
    note: Option<&str>,
) -> Requirement {
    decide(
        store,
        &DecideInput {
            requirement_id: &req.id,
            decision,
            expected_revision: req.current_revision,
            expected_round: req.current_round,
            channel: "inbox",
            note,
        },
    )
    .unwrap()
    .0
}

pub(super) fn decide_ok_result(
    store: &Store,
    req: &Requirement,
    decision: &str,
    note: Option<&str>,
) -> anyhow::Result<Requirement> {
    decide(
        store,
        &DecideInput {
            requirement_id: &req.id,
            decision,
            expected_revision: req.current_revision,
            expected_round: req.current_round,
            channel: "inbox",
            note,
        },
    )
    .map(|(r, _)| r)
}

pub(super) fn revise_call(
    store: &Store,
    req: &Requirement,
    mode: &str,
    acceptance: Option<&str>,
) -> anyhow::Result<(Requirement, i64, i64)> {
    revise(
        store,
        &ReviseInput {
            requirement_id: &req.id,
            mode,
            expected_revision: req.current_revision,
            expected_round: req.current_round,
            channel: "chat_card",
            goal: None,
            acceptance,
            note: None,
        },
    )
}

pub(super) fn audit_details(store: &Store, action: &str) -> Vec<serde_json::Value> {
    let filter = AuditFilter {
        action: Some(action),
        limit: 50,
        ..Default::default()
    };
    store
        .list_audit_events(&filter)
        .unwrap()
        .into_iter()
        .map(|e| e.detail)
        .collect()
}

#[test]
fn migration_creates_requirement_tables_and_ledger() {
    let (_dir, store) = setup();
    assert_eq!(store.schema_version().unwrap(), 45);
    let conn = store.conn();
    for table in [
        "requirements",
        "requirement_revisions",
        "requirement_rounds",
        "requirement_decisions",
        "requirement_spec_links",
    ] {
        let sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
                rusqlite::params![table],
                |r| r.get(0),
            )
            .unwrap_or_else(|e| panic!("缺少表 {table}：{e}"));
        assert!(sql.contains("CREATE TABLE"), "{table}: {sql}");
    }
    let ledger: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM schema_migrations WHERE version = 44",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ledger, 1);
}

#[test]
fn upgrading_from_v43_recreates_requirement_tables_and_keeps_data() {
    let (dir, store) = setup();
    let spec = store.create_spec("default", "旧规格").unwrap();
    store.settings_set("keep", &json!("v1")).unwrap();
    {
        let conn = store.conn();
        conn.execute_batch(
            "DROP TABLE requirement_spec_links;
             DROP TABLE requirement_decisions;
             DROP TABLE requirement_rounds;
             DROP TABLE requirement_revisions;
             DROP TABLE requirements;
             DELETE FROM schema_migrations WHERE version = 44;
             UPDATE schema_version SET version = 43;",
        )
        .unwrap();
    }
    drop(store);
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    assert_eq!(store.schema_version().unwrap(), 45);
    assert_eq!(store.settings_get("keep").unwrap(), Some(json!("v1")));
    assert!(
        store.get_spec(&spec.id).unwrap().is_some(),
        "旧 Spec 应保留"
    );
    assert_eq!(list(&store, "default", None).unwrap().len(), 0);
}

#[test]
fn create_allocates_project_scoped_sequential_codes() {
    let (_dir, store) = setup();
    let a = new_req(&store, "第一条");
    let b = new_req(&store, "第二条");
    assert_eq!(a.code, "REQ-001");
    assert_eq!(b.code, "REQ-002");
    assert_eq!(a.status, "initiated");
    assert_eq!((a.current_revision, a.current_round), (1, 1));
    assert_eq!(a.upstream_id, None);

    let other = store.create_project("B", None).unwrap();
    let c = create(&store, &other.id, "别的项目", None, None, None).unwrap();
    assert_eq!(c.code, "REQ-001", "编号按项目独立分配");
    assert_eq!(c.project_id, other.id);

    let detail = get(&store, &a.id).unwrap();
    assert_eq!(detail.revisions.len(), 1);
    assert_eq!(detail.revisions[0].goal, "初始目标");
    assert_eq!(detail.revisions[0].acceptance, "初始验收");
    assert_eq!(detail.rounds.len(), 1);
    assert_eq!(detail.rounds[0].status, "open");
}

#[test]
fn create_validates_title_and_project() {
    let (_dir, store) = setup();
    let err = create(&store, "default", "   ", None, None, None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("标题不能为空"), "{err}");
    let long = "长".repeat(201);
    let err = create(&store, "default", &long, None, None, None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("200"), "{err}");
    let err = create(&store, "missing", "标题", None, None, None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("项目不存在"), "{err}");
    assert_eq!(list(&store, "default", None).unwrap().len(), 0);
}

#[test]
fn upstream_must_exist_in_same_project() {
    let (_dir, store) = setup();
    let base = new_req(&store, "原需求");
    let follow = create(&store, "default", "后续需求", None, None, Some(&base.id)).unwrap();
    assert_eq!(follow.upstream_id.as_deref(), Some(base.id.as_str()));
    let detail = get(&store, &follow.id).unwrap();
    assert_eq!(
        detail.requirement.upstream_id.as_deref(),
        Some(base.id.as_str())
    );

    let other = store.create_project("B", None).unwrap();
    let err = create(&store, &other.id, "跨项目", None, None, Some(&base.id))
        .unwrap_err()
        .to_string();
    assert!(err.contains("上游需求不存在"), "{err}");
    let err = create(&store, "default", "悬空", None, None, Some("no-such"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("上游需求不存在"), "{err}");
}

#[test]
fn list_filters_by_project_and_status() {
    let (_dir, store) = setup();
    let a = new_req(&store, "甲");
    let _b = new_req(&store, "乙");
    decide_ok(&store, &a, "confirm", None);
    let other = store.create_project("B", None).unwrap();
    create(&store, &other.id, "别处", None, None, None).unwrap();

    assert_eq!(list(&store, "default", None).unwrap().len(), 2);
    let in_progress = list(&store, "default", Some("in_progress")).unwrap();
    assert_eq!(in_progress.len(), 1);
    assert_eq!(in_progress[0].id, a.id);
    assert_eq!(list(&store, &other.id, None).unwrap().len(), 1);
    let err = list(&store, "default", Some("bogus"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("未知需求状态"), "{err}");
}

#[test]
fn create_and_decide_write_audit_with_default_actor() {
    let (_dir, store) = setup();
    let r = new_req(&store, "审计");
    decide_ok(&store, &r, "confirm", None);
    let created = audit_details(&store, "chain.requirement.create");
    assert_eq!(created.len(), 1);
    assert_eq!(created[0]["actor"], "user");
    assert_eq!(created[0]["actor_source"], "default");
    assert_eq!(created[0]["requirementId"], r.id);
    assert_eq!(created[0]["code"], "REQ-001");
    let decided = audit_details(&store, "chain.requirement.decide");
    assert_eq!(decided.len(), 1);
    assert_eq!(decided[0]["decision"], "confirm");
    assert_eq!(decided[0]["status"], "in_progress");
}
