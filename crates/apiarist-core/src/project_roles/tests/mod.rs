//! project_roles 测试：迁移、seed、隔离与创建校验。

mod lifecycle;

use super::*;
use crate::state::{AuditFilter, Store};
use serde_json::json;

pub(super) fn setup() -> (crate::testkit::TempDir, Store) {
    let dir = crate::testkit::temp_dir("project-roles-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    (dir, store)
}

pub(super) fn project(store: &Store, name: &str) -> String {
    store.create_project(name, None).unwrap().id
}

pub(super) fn audit_actions(store: &Store, action: &str) -> Vec<serde_json::Value> {
    let filter = AuditFilter {
        action: Some(action),
        limit: 20,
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
fn migration_creates_project_roles_and_bumps_schema_version() {
    let (_dir, store) = setup();
    assert_eq!(
        store.schema_version().unwrap(),
        crate::state::SCHEMA_VERSION
    );
    assert!(store.schema_version().unwrap() >= 43);
    let conn = store.conn();
    let sql: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'project_roles'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(sql.contains("UNIQUE(project_id, builtin_key)"), "{sql}");
    let ledger: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM schema_migrations WHERE version = 43",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ledger, 1);
}

#[test]
fn upgrading_from_v42_recreates_table_and_keeps_data() {
    let (dir, store) = setup();
    let pid = project(&store, "旧项目");
    store.settings_set("keep", &json!("v1")).unwrap();
    {
        let conn = store.conn();
        conn.execute_batch(
            "DROP TABLE project_roles;
             DELETE FROM schema_migrations WHERE version = 43;
             UPDATE schema_version SET version = 42;",
        )
        .unwrap();
    }
    drop(store);
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        crate::state::SCHEMA_VERSION
    );
    assert_eq!(store.settings_get("keep").unwrap(), Some(json!("v1")));
    assert!(store.get_project(&pid).unwrap().is_some());
    assert_eq!(
        list(&store, &pid).unwrap().len(),
        4,
        "升级后首次读取应 seed"
    );
    let backups = std::fs::read_dir(&*dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains("backup"))
        .count();
    assert!(backups >= 1, "旧库升级前应留备份");
}

#[test]
fn list_seeds_four_builtin_roles_once() {
    let (_dir, store) = setup();
    let pid = project(&store, "A");
    let roles = list(&store, &pid).unwrap();
    assert_eq!(roles.len(), 4);
    let keys: Vec<&str> = roles
        .iter()
        .filter_map(|r| r.builtin_key.as_deref())
        .collect();
    assert_eq!(keys, vec!["research", "implement", "review", "refactor"]);
    for role in &roles {
        assert_eq!(role.source, "builtin");
        assert_eq!(role.revision, 1);
        assert!(role.enabled);
        assert_eq!(role.model, "");
        assert!(!role.prompt.is_empty());
    }
    let again = list(&store, &pid).unwrap();
    assert_eq!(again.len(), 4, "重复读取不应重复 seed");
    assert_eq!(again, roles);
}

#[test]
fn project_catalog_is_isolated() {
    let (_dir, store) = setup();
    let a = project(&store, "A");
    let b = project(&store, "B");
    let custom = create(&store, &a, "专属角色", Some("m1"), "只服务 A").unwrap();
    let b_roles = list(&store, &b).unwrap();
    assert_eq!(b_roles.len(), 4);
    assert!(b_roles.iter().all(|r| r.id != custom.id));
    let err = update(&store, &b, &custom.id, "改名", "", "x", 1).unwrap_err();
    assert!(err.to_string().contains("角色不存在"), "{err}");
    let err = disable(&store, &b, &custom.id).unwrap_err();
    assert!(err.to_string().contains("角色不存在"), "{err}");
}

#[test]
fn create_validates_and_rejects_bad_input() {
    let (_dir, store) = setup();
    let pid = project(&store, "A");
    let cases = [
        (create(&store, &pid, "   ", None, "p"), "名称不能为空"),
        (create(&store, &pid, &"长".repeat(81), None, "p"), "80"),
        (create(&store, &pid, "角色", None, "  "), "指令不能为空"),
        (
            create(&store, &pid, "角色", None, &"x".repeat(8193)),
            "8 KiB",
        ),
        (
            create(&store, "missing-project", "角色", None, "p"),
            "项目不存在",
        ),
    ];
    for (res, needle) in cases {
        let err = res.unwrap_err().to_string();
        assert!(err.contains(needle), "期望含「{needle}」，实际：{err}");
    }
    let first = create(&store, &pid, "  自定义  ", Some(" m "), "  指令  ").unwrap();
    assert_eq!(first.name, "自定义");
    assert_eq!(first.model, "m");
    assert_eq!(first.prompt, "指令");
    assert_eq!(first.source, "custom");
    assert_eq!(first.revision, 1);
    assert!(first.enabled);
    let err = create(&store, &pid, "自定义", None, "p").unwrap_err();
    assert!(err.to_string().contains("已存在"), "{err}");
    assert_eq!(list(&store, &pid).unwrap().len(), 5);
}
