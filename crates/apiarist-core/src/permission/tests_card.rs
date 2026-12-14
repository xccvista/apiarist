//! 权限测试：会话流 approval 卡的落库与终态（`permission/approval_card.rs`）。

use super::tests::temp_store;
use super::*;
use crate::state::{PermissionRequestInput, Store};
use std::sync::Arc;

/// 卡片截止时刻（epoch 毫秒）：测试用固定值，`expiresAt` 的口径由 `card_payload` 用例覆盖。
const EXPIRES_MS: i64 = 1_800_000_000_000;

/// `messages.session_id` 有外键约束，卡片要落库就得先有真会话。
fn store_with_session() -> (crate::testkit::TempDir, Arc<Store>, String) {
    let (dir, store) = temp_store();
    let project = store.ensure_default_project().unwrap();
    let session = store
        .create_session("approval 卡", None, None, None, Some(&project.id), "main")
        .unwrap();
    (dir, store, session.id)
}

fn req(id: &str, session_id: &str) -> PermissionRequest {
    PermissionRequest {
        id: id.to_string(),
        session_id: session_id.into(),
        kind: "fs",
        summary: "读取工作目录外的文件".into(),
        detail: "/etc/hosts".into(),
        scope: "/".into(),
    }
}

/// 读回会话里唯一那张 approval 卡的 `status`。
fn card_status(store: &Store, session_id: &str) -> String {
    let rows = store.list_messages(session_id, None).unwrap();
    let cards: Vec<_> = rows.iter().filter(|m| m.kind == "approval").collect();
    assert_eq!(cards.len(), 1, "会话流里应只剩一张卡");
    assert_eq!(cards[0].role, "assistant");
    let v: serde_json::Value = serde_json::from_str(&cards[0].content).unwrap();
    assert_eq!(v["kind"], "fs", "卡的类型字段该保留");
    assert_eq!(v["detail"], "/etc/hosts", "详情该进卡，界面才有的可显示");
    v["status"].as_str().unwrap().to_string()
}

#[test]
fn record_card_lands_pending_then_reply_settles_same_row() {
    let (_dir, store, sid) = store_with_session();
    let r = req("req-card-1", &sid);
    r.record_card(&store, EXPIRES_MS);
    assert_eq!(card_status(&store, &sid), "pending");

    // 裁定后改写同一行（不追加新行），档位与视图渲染口径一致。
    PermissionRequest::resolve_card_by_request_id(
        "req-card-1",
        &store,
        card_status_of(Decision::AllowSession),
    );
    assert_eq!(card_status(&store, &sid), "session");
}

#[test]
fn record_card_is_idempotent_per_request_id() {
    let (_dir, store, sid) = store_with_session();
    let r = req("req-card-2", &sid);
    r.record_card(&store, EXPIRES_MS);
    r.record_card(&store, EXPIRES_MS);
    // 重复落库（重放、重试）只能留下一张卡，否则会话里会出现两张同名卡。
    assert_eq!(card_status(&store, &sid), "pending");
}

/// 内核重启把遗留 pending 审批单标记为 timeout 时，会话流里的卡也必须跟着落终态——
/// 禁止静默过期留下一张「等待确认」的死按钮卡（§26.1）。
#[test]
fn kernel_restart_settles_orphan_card_to_timeout() {
    let (_dir, store, sid) = store_with_session();
    store
        .insert_permission_request(PermissionRequestInput {
            id: "req-card-3",
            session_id: &sid,
            kind: "exec",
            summary: "执行",
            detail: "cmd",
            scope: "exec",
            grant_json: None,
        })
        .unwrap();
    req("req-card-3", &sid).record_card(&store, EXPIRES_MS);
    assert_eq!(card_status(&store, &sid), "pending");

    let _broker = Broker::with_store(store.clone());
    assert_eq!(card_status(&store, &sid), "timeout");
}

/// 读回会话里唯一那张 approval 卡的完整 payload。
fn card_json(store: &Store, session_id: &str) -> serde_json::Value {
    let rows = store.list_messages(session_id, None).unwrap();
    let cards: Vec<_> = rows.iter().filter(|m| m.kind == "approval").collect();
    assert_eq!(cards.len(), 1, "会话流里应只剩一张卡");
    serde_json::from_str(&cards[0].content).unwrap()
}

#[test]
fn card_payload_carries_expiry_and_exact_keys() {
    let r = req("req-expiry", "s-any");
    let p = r.card_payload("pending", EXPIRES_MS);
    assert_eq!(
        p["expiresAt"].as_i64(),
        Some(EXPIRES_MS),
        "截止时刻必须由内核写进卡片"
    );
    assert_eq!(p["status"], "pending", "pending 卡必须带 pending 档位");

    let mut keys: Vec<&str> = p
        .as_object()
        .expect("卡片 payload 必须是对象")
        .keys()
        .map(String::as_str)
        .collect();
    // `serde_json::Map` 的迭代顺序不是契约：`preserve_order` 由依赖图的 feature 统一打开，
    // `keys()` 会在插入序与字典序之间翻转，于是同一条断言 `-p apiarist-core` 绿、`--workspace` 红。
    // 键集才是视图渲染的契约，因此这里先排序再比较。
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "detail",
            "expiresAt",
            "kind",
            "requestId",
            "scope",
            "sessionId",
            "status",
            "summary"
        ],
        "卡片字段名是视图渲染的契约，多一个少一个都算违约"
    );
}

#[test]
fn record_card_keeps_expiry_across_terminal_rewrite() {
    let (_dir, store, sid) = store_with_session();
    let r = req("req-card-4", &sid);
    r.record_card(&store, EXPIRES_MS);
    assert_eq!(
        card_json(&store, &sid)["expiresAt"].as_i64(),
        Some(EXPIRES_MS),
        "pending 卡要带截止时刻"
    );

    PermissionRequest::resolve_card_by_request_id("req-card-4", &store, CARD_TIMEOUT);
    assert_eq!(
        card_status(&store, &sid),
        "timeout",
        "终态改写必须落 timeout 档位"
    );
    assert_eq!(
        card_json(&store, &sid)["expiresAt"].as_i64(),
        Some(EXPIRES_MS),
        "终态改写只换档位，不许把截止时刻抹掉"
    );
}
