//! 审计测试。

use super::*;
use crate::permission::Approval;
use crate::state::Store;
use serde_json::{json, Value};

use crate::state::AuditFilter;
use rusqlite::{params, Connection};

fn temp_store() -> (crate::testkit::TempDir, Store) {
    let dir = crate::testkit::temp_dir("audit-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    (dir, store)
}

#[test]
fn record_inserts_and_triggers_still_reject_rewrite() {
    let (dir, store) = temp_store();
    let mut ev = AuditEvent::new(Some("s1".into()), "write");
    ev.path = Some("/tmp/x".into());
    ev.approval = Some(Approval::Auto);
    ev.hash_before = Some("aa".into());
    ev.hash_after = Some("bb".into());
    ev.detail = Some(json!({"bytes": 3}));
    record(&store, ev.clone());

    let conn = Connection::open(dir.join("apiarist.db")).unwrap();
    let (action, path, approval): (String, String, String) = conn
        .query_row(
            "SELECT action, path, approval FROM audit_events WHERE id = ?1",
            params![ev.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(action, "write");
    assert_eq!(path, "/tmp/x");
    assert_eq!(approval, "auto");

    assert!(conn
        .execute(
            "UPDATE audit_events SET action = 'x' WHERE id = ?1",
            params![ev.id]
        )
        .is_err());
    assert!(conn
        .execute("DELETE FROM audit_events WHERE id = ?1", params![ev.id])
        .is_err());

    drop(conn);
    drop(store);
}

#[test]
fn exec_detail_has_no_command_plaintext() {
    let command = "curl -H 'Authorization: Bearer secret-token' example.com";
    let d = exec_detail(command, Some(0));
    let s = d.to_string();
    assert!(!s.contains("secret-token"), "{s}");
    assert!(!s.contains("example.com"), "{s}");
    assert!(!s.contains("curl"), "{s}");
    assert_eq!(d["command_len"], command.chars().count());
    assert_eq!(d["command_sha256"], sha256_hex(command.as_bytes()));
    assert_eq!(d["exit_code"], 0);

    let mcp = json!({"token": "abc", "q": "x"});
    assert!(!args_hash(&mcp).contains("abc"));
    assert_eq!(args_hash(&mcp).len(), 64);
}

#[test]
fn export_chain_roundtrips_and_detects_tampering() {
    let (_dir, store) = temp_store();
    for (i, action) in ["write", "asset.delete", "inbox.decide"].iter().enumerate() {
        let mut ev = AuditEvent::new(Some("s1".into()), *action);
        ev.path = Some(format!("/tmp/{i}"));
        ev.detail = Some(json!({"i": i, "nested": {"b": 2, "a": 1}}));
        insert(&store, &ev).unwrap();
    }
    let filter = AuditFilter {
        limit: 100,
        ..Default::default()
    };
    let rows = store.list_audit_events(&filter).unwrap();
    let chained = chain_events(&rows);
    assert_eq!(chained.len(), 3);
    assert_eq!(chained[0]["chain_seq"], 0);
    assert_eq!(chained[0]["prev_hash"], CHAIN_GENESIS);

    // 序列化回读后仍通过（导出可回读）。
    let text = serde_json::to_string(&chained).unwrap();
    let parsed: Vec<Value> = serde_json::from_str(&text).unwrap();
    let report = verify_chain(&parsed);
    assert!(report.ok, "{report:?}");
    assert_eq!(report.checked, 3);
    assert_eq!(report.head, chained[2]["chain_hash"].as_str().unwrap());

    // 篡改 detail → 在对应下标失败。
    let mut tampered = parsed.clone();
    tampered[1]["detail"]["i"] = json!(99);
    let report = verify_chain(&tampered);
    assert!(!report.ok);
    assert_eq!(report.broken_at, Some(1));
    assert!(report.reason.unwrap().contains("篡改"));

    // 篡改 chain_hash → 同样失败。
    let mut tampered = parsed.clone();
    tampered[2]["chain_hash"] = json!("deadbeef");
    assert_eq!(verify_chain(&tampered).broken_at, Some(2));

    // 删除中间事件 → prev_hash 与顺序失配。
    let mut removed = parsed.clone();
    removed.remove(1);
    assert_eq!(verify_chain(&removed).broken_at, Some(1));
}

#[test]
fn broken_chain_alert_creates_inbox_notice_and_audit() {
    let (_dir, store) = temp_store();
    store.ensure_default_project().unwrap();
    let events = vec![json!({
        "id": "x",
        "at": 1,
        "action": "a",
        "chain_seq": 0,
        "prev_hash": CHAIN_GENESIS,
        "chain_hash": "bad",
    })];
    let report = verify_chain(&events);
    assert!(!report.ok);

    let id = alert_broken_chain(&store, "default", &report).unwrap();
    let item = store.get_inbox_item(&id).unwrap().unwrap();
    assert_eq!(item.kind, "notice");
    assert_eq!(item.risk, "high");
    assert_eq!(item.state, "pending");
    assert_eq!(item.source.as_deref(), Some("audit/verify"));

    let filter = AuditFilter {
        action: Some("audit.chain.broken"),
        limit: 10,
        ..Default::default()
    };
    assert_eq!(store.list_audit_events(&filter).unwrap().len(), 1);
}
