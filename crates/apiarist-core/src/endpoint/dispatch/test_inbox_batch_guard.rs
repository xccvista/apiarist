//! dispatch 测试：inbox 批量裁定加固（缺口 #6 截断告警 / #7 Err 审计）。

use std::sync::Arc;

use serde_json::{json, Value};
use tokio::sync::watch;

use super::inbox::dispatch_inbox_1;
use super::settings::dispatch_settings_1;
use crate::endpoint::{App, AppConfig};
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::orchestrator::Orchestrator;
use crate::permission::Broker;
use crate::state::{InboxItemInput, Store};

struct Fixture {
    dir: std::path::PathBuf,
    app: Arc<App>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn fixture() -> Fixture {
    let dir =
        std::env::temp_dir().join(format!("apiarist-inbox-dispatch-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    let models = Arc::new(ModelManager::new(store.clone()));
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(McpRegistry::with_store(
        vec![],
        broker.clone(),
        Some(store.clone()),
    ));
    let (shutdown_tx, _shutdown_rx) = watch::channel(false);
    let runtime = crate::agent::AgentRuntime::new(
        store.clone(),
        models.clone(),
        broker.clone(),
        mcp.clone(),
        crate::agent::ProviderOverrides::default(),
    );
    let orch = Orchestrator::with_workers(store.clone(), runtime.clone());
    let app = Arc::new(App {
        store,
        orch,
        models,
        config: AppConfig::default(),
        token: "test".into(),
        runs: std::sync::Mutex::new(std::collections::HashMap::new()),
        broker,
        mcp,
        shutdown: shutdown_tx,
        runtime,
    });
    Fixture { dir, app }
}

fn audit_rows(f: &Fixture, action: &str) -> Vec<Value> {
    f.app
        .store
        .list_audit_events(&crate::state::AuditFilter {
            session_id: None,
            action: Some(action),
            query: None,
            limit: 10,
            offset: 0,
        })
        .unwrap()
        .into_iter()
        .map(|r| r.detail)
        .collect()
}

#[tokio::test]
async fn all_pending_at_limit_rejects_instead_of_silent_truncation() {
    let f = fixture();
    // 灌满上限：经 Store 创建保证字段口径与生产一致，只借 SQL 提速。
    let conn = rusqlite::Connection::open(f.app.store.data_dir().join("apiarist.db")).unwrap();
    conn.execute_batch("BEGIN;").unwrap();
    for i in 0..super::inbox::ALL_PENDING_LIMIT {
        conn.execute(
            "INSERT INTO inbox_items(id, project_id, session_id, kind, title, reason, risk,
                                     state, payload_json, source, decided_by, created_at, updated_at)
             VALUES (?1, 'default', NULL, 'notice', '批量占位', NULL, 'low',
                     'pending', '{}', NULL, NULL, 1, 1)",
            rusqlite::params![format!("bulk-{i}")],
        )
        .unwrap();
    }
    conn.execute_batch("COMMIT;").unwrap();
    drop(conn);

    let frame = dispatch_inbox_1(
        &f.app,
        "inbox/decide_batch",
        &json!({ "allPending": true, "state": "resolved" }),
        json!(1),
    )
    .await;
    let v: Value = serde_json::from_str(&frame).unwrap();
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("批量上限"), "取满上限应显式拒绝：{frame}");
    assert!(msg.contains(&super::inbox::ALL_PENDING_LIMIT.to_string()));
    // 拒绝时不得裁决任何条目。
    assert_eq!(
        f.app.store.inbox_pending_count(Some("default")).unwrap(),
        super::inbox::ALL_PENDING_LIMIT
    );
}

#[tokio::test]
async fn decide_batch_precheck_failure_writes_audit() {
    let f = fixture();
    // state 非法 → ensure_decidable 直接 Err，与单条 decide 对称留审计。
    let frame = dispatch_inbox_1(
        &f.app,
        "inbox/decide_batch",
        &json!({ "ids": ["x"], "state": "nonsense", "by": "tester" }),
        json!(1),
    )
    .await;
    let v: Value = serde_json::from_str(&frame).unwrap();
    assert!(v.get("error").is_some(), "{frame}");
    let rows = audit_rows(&f, "inbox.decide_batch");
    assert_eq!(rows.len(), 1, "Err 分支必须写审计");
    assert_eq!(rows[0]["by"], "tester");
    assert_eq!(rows[0]["by_source"], "client");
    assert_eq!(rows[0]["decided"], 0);
    assert!(rows[0]["error"].is_string());
}

#[tokio::test]
async fn decide_marks_client_reported_identity_source() {
    let f = fixture();
    let item = f
        .app
        .store
        .create_inbox_item(InboxItemInput {
            project_id: "default",
            session_id: None,
            kind: "notice",
            title: "待决",
            reason: None,
            risk: "low",
            payload: None,
            source: None,
        })
        .unwrap();
    dispatch_inbox_1(
        &f.app,
        "inbox/decide",
        &json!({ "itemId": item.id, "state": "resolved", "by": "impostor" }),
        json!(1),
    )
    .await;
    let rows = audit_rows(&f, "inbox.decide");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["by"], "impostor");
    assert_eq!(
        rows[0]["by_source"], "client",
        "客户端自报身份必须在审计中标注来源"
    );
}

#[tokio::test]
async fn settings_update_marks_author_source_in_audit() {
    let f = fixture();
    dispatch_settings_1(
        &f.app,
        "settings/update",
        &json!({ "values": { "assets.trashWindowDays": 9 }, "author": "impostor" }),
        json!(1),
    )
    .await;
    let rows = audit_rows(&f, "settings.update");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["author"], "impostor");
    assert_eq!(rows[0]["author_source"], "client");
}
