//! 权限测试。

use super::*;
use crate::state::{PermissionRequestInput, Store};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn seed(b: &Broker, session: &str) {
    let mut grants = b.grants.lock().unwrap();
    let e = grants.entry(session.to_string()).or_default();
    e.exec = true;
    e.env = true;
    e.paths.push(PathBuf::from("/tmp/outside"));
    e.mcp.insert(("srv".into(), "tool".into()));
}

#[test]
fn revoke_session_clears_all_grant_kinds() {
    let b = Broker::new();
    seed(&b, "s1");
    assert!(b.covers("s1", &Need::Exec));

    b.revoke_session("s1");

    assert!(!b.covers("s1", &Need::Exec));
    assert!(!b.covers("s1", &Need::Env));
    assert!(!b.covers(
        "s1",
        &Need::Fs {
            target: PathBuf::from("/tmp/outside/a.txt"),
            scope: PathBuf::from("/tmp/outside"),
        }
    ));
    assert!(!b.covers(
        "s1",
        &Need::Mcp {
            server: "srv".into(),
            tool: "tool".into()
        }
    ));
}

#[test]
fn revoke_session_keeps_other_sessions() {
    let b = Broker::new();
    seed(&b, "s1");
    seed(&b, "s2");

    b.revoke_session("s1");

    assert!(b.covers("s2", &Need::Exec));
    assert!(b.covers("s2", &Need::Env));
}

#[test]
fn approval_maps_decision_and_memory() {
    assert_eq!(
        Approval::from_decision(Decision::AllowOnce).as_str(),
        "allow_once"
    );
    assert_eq!(
        Approval::from_decision(Decision::AllowSession).as_str(),
        "allow_session"
    );
    assert_eq!(Approval::from_decision(Decision::Deny).as_str(), "denied");

    let b = Broker::new();
    assert_eq!(b.remembered("s1", &Need::Exec), None);
    seed(&b, "s1");
    assert_eq!(b.remembered("s1", &Need::Exec), Some(Approval::Auto));
}

#[test]
fn revoke_unknown_session_is_noop() {
    let b = Broker::new();
    seed(&b, "s1");
    b.revoke_session("nope");
    assert!(b.covers("s1", &Need::Exec));
}

#[test]
fn covers_path_respects_directory_boundary() {
    assert!(covers_path(
        &PathBuf::from("/tmp/out/a.txt"),
        &PathBuf::from("/tmp/out")
    ));
    assert!(covers_path(
        &PathBuf::from("/tmp/out"),
        &PathBuf::from("/tmp/out")
    ));
    // 前缀不能只按字符串匹配：/out 不得命中 /outside。
    assert!(!covers_path(
        &PathBuf::from("/tmp/outside/x"),
        &PathBuf::from("/tmp/out")
    ));
}

#[test]
fn covers_path_case_rules_follow_platform() {
    #[cfg(windows)]
    {
        assert!(covers_path(
            &PathBuf::from("D:\\Out\\a.txt"),
            &PathBuf::from("d:\\out")
        ));
    }
    #[cfg(not(windows))]
    {
        // Unix 大小写敏感：大小写不同即是不同路径，不能因此免确认。
        assert!(!covers_path(
            &PathBuf::from("/tmp/OUT/a.txt"),
            &PathBuf::from("/tmp/out")
        ));
        assert!(!covers_path(
            &PathBuf::from("/tmp/out/a.txt"),
            &PathBuf::from("/tmp/OUT")
        ));
    }
}

#[test]
fn root_like_only_for_filesystem_roots() {
    #[cfg(windows)]
    {
        assert!(is_root_like(Path::new("D:\\")));
        assert!(is_root_like(Path::new("\\\\srv\\share")));
        assert!(!is_root_like(Path::new("D:\\work")));
    }
    #[cfg(not(windows))]
    {
        assert!(is_root_like(Path::new("/")));
        assert!(!is_root_like(Path::new("/tmp")));
        assert!(!is_root_like(Path::new("/tmp/out")));
    }
}

pub(crate) fn temp_store() -> (crate::testkit::TempDir, Arc<Store>) {
    let dir = crate::testkit::temp_dir("perm-test");
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    (dir, store)
}

#[test]
fn persisted_grants_are_listed_revoked_and_audited() {
    let (_dir, store) = temp_store();
    let broker = Broker::with_store(store.clone());
    broker.persist_grant("s1", &Grant::Exec, Some("req-1"));

    assert!(broker.covers("s1", &Need::Exec));
    assert_eq!(broker.list_grants(Some("s1"), false).len(), 1);
    assert_eq!(
        broker.revoke_grants(None, Some("s1"), Some("exec"), None, None, None),
        1
    );
    assert!(!broker.covers("s1", &Need::Exec), "撤销后内存镜像同步刷新");
    assert!(broker.list_grants(Some("s1"), false).is_empty());
    assert_eq!(broker.list_grants(Some("s1"), true).len(), 1);

    let actions: Vec<String> = store
        .list_audit_events(&crate::state::AuditFilter {
            session_id: Some("s1"),
            action: None,
            query: None,
            limit: 50,
            offset: 0,
        })
        .unwrap()
        .into_iter()
        .map(|e| e.action)
        .collect();
    assert!(actions.iter().any(|a| a == "permission.grant"));
    assert!(actions.iter().any(|a| a == "permission.revoke"));
}

#[test]
fn restart_restore_requires_explicit_optin() {
    let (_dir, store) = temp_store();
    {
        let broker = Broker::with_store(store.clone());
        broker.persist_grant("s1", &Grant::Exec, None);
    }

    let broker = Broker::with_store(store.clone());
    assert!(!broker.cross_restart());
    assert!(!broker.covers("s1", &Need::Exec), "默认不得静默继承旧授权");

    store
        .settings_set("auth.persistGrants", &json!(true))
        .unwrap();
    let opted = Broker::with_store(store.clone());
    assert!(opted.cross_restart());
    assert!(opted.covers("s1", &Need::Exec), "显式 opt-in 才恢复");
}

#[test]
fn restart_expires_stale_pending_requests() {
    let (_dir, store) = temp_store();
    store
        .insert_permission_request(PermissionRequestInput {
            id: "req-stale",
            session_id: "s1",
            kind: "exec",
            summary: "执行",
            detail: "cmd",
            scope: "exec",
            grant_json: None,
        })
        .unwrap();
    assert_eq!(
        store
            .list_permission_requests(Some("pending"))
            .unwrap()
            .len(),
        1
    );
    // 构造 Broker（模拟内核重启）后，遗留 pending 不再是可操作状态
    let _broker = Broker::with_store(store.clone());
    assert!(store
        .list_permission_requests(Some("pending"))
        .unwrap()
        .is_empty());
    let reqs = _broker.list_requests(None);
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0]["state"], "timeout");
}

/// 跨会话遗留 pending 一并过期，且 `list_requests` 不按会话过滤（r3 §16.6 F3 / F5）。
///
/// 「不推 `permission/resolved`」无法在此断言：`Broker::with_store` 没有 `out_tx` 参数，
/// 过期只落审计事件，视图卡片清理只能靠重连时重新对齐（§16.6 R1）。
#[test]
fn restart_expires_pending_of_all_sessions() {
    let (_dir, store) = temp_store();
    for (id, sid) in [("req-a", "s1"), ("req-b", "s2")] {
        store
            .insert_permission_request(PermissionRequestInput {
                id,
                session_id: sid,
                kind: "exec",
                summary: "执行",
                detail: "cmd",
                scope: "exec",
                grant_json: None,
            })
            .unwrap();
    }
    let broker = Broker::with_store(store.clone());
    assert!(store
        .list_permission_requests(Some("pending"))
        .unwrap()
        .is_empty());
    let reqs = broker.list_requests(None);
    assert_eq!(reqs.len(), 2, "两个会话的请求都要能看到");
    assert!(reqs.iter().all(|r| r["state"] == "timeout"));
    let mut sids: Vec<String> = reqs
        .iter()
        .map(|r| r["sessionId"].as_str().unwrap_or("").to_string())
        .collect();
    sids.sort();
    assert_eq!(sids, vec!["s1".to_string(), "s2".to_string()]);
}
