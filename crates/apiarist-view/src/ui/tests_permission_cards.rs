//! 无头 UI 用例：等待授权面板（窗口级浮层）的三档裁定与消失路径。
//!
//! 面板固定挂在窗口层（`render.rs` 的 `permission_layer`），所以任何视图下都应出现；
//! 裁定必须把 `requestId` + 对应 `decision` 原样送到内核面——只验「卡片消失了」
//! 验不出「点错档」这类缺陷（点「本会话始终允许」却发出 allow_once）。

use gpui::TestAppContext;
use serde_json::json;

use crate::ui::tests_harness::{Scene, UiHarness};

/// 一条 pending 授权请求（字段名与内核 `list_permission_requests` 的驼峰别名一致）。
fn req(id: &str) -> serde_json::Value {
    json!({
        "requestId": id,
        "sessionId": "s1",
        "kind": "exec",
        "summary": format!("执行危险命令 {id}"),
        "detail": "rm -rf /tmp/apiarist-demo",
        "scope": "bash:rm",
        "grant": "bash:rm",
        "state": "pending",
        "createdAt": 1_700_000_000_i64
    })
}

/// 面板出现 → 三档按钮 → 「本会话始终允许」发出 allow_session → 卡片消失。
#[gpui::test]
fn permission_card_offers_three_verdicts_and_replies_with_decision(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    assert!(
        h.try_selector("approval-card-r1").is_none(),
        "没有 pending 请求时不该出现授权面板"
    );

    h.notify("permission/request", req("r1"));
    h.park();
    assert!(
        h.try_selector("approval-card-r1").is_some(),
        "pending 请求必须渲染授权卡片"
    );
    for selector in [
        "approval-once-r1",
        "approval-session-r1",
        "approval-deny-r1",
    ] {
        assert!(
            h.try_selector(selector).is_some(),
            "{selector} 必须渲染（缺一个就是少一档裁定入口）"
        );
    }
    assert_eq!(
        h.state_snapshot()["permissions_pending"],
        json!(1),
        "待决计数应为 1，实得 {:?}",
        h.state_snapshot()["permissions_pending"]
    );

    // 第 2 档：本会话始终允许
    h.click("approval-session-r1");
    h.park();
    assert!(
        h.fake
            .saw_call_with("permission/reply", &json!({"requestId": "r1", "decision": "allow_session"})),
        "「本会话始终允许」应发出 permission/reply {{requestId:r1, decision:allow_session}}，实收 {:?}",
        h.fake.rpc_methods()
    );
    assert!(
        h.try_selector("approval-card-r1").is_none(),
        "裁定后卡片应立即收起（乐观移除 + 内核已确认）"
    );
    assert_eq!(h.state_snapshot()["permissions_pending"], json!(0));

    // 第 3 档：拒绝（另一条请求，验证按 id 精确处置）
    h.notify("permission/request", req("r2"));
    h.park();
    h.click("approval-deny-r2");
    h.park();
    assert!(
        h.fake.saw_call_with(
            "permission/reply",
            &json!({"requestId": "r2", "decision": "deny"})
        ),
        "「拒绝」应发出 decision=deny，实收 {:?}",
        h.fake.rpc_methods()
    );
    assert!(
        !h.fake.saw_call_with(
            "permission/reply",
            &json!({"requestId": "r2", "decision": "allow_once"})
        ),
        "点「拒绝」却发出 allow_once —— 档位串了"
    );
    assert!(h.try_selector("approval-card-r2").is_none());
    h.dump(
        "20-permission-cards",
        &["approval-card-r2", "composer-send"],
    );
}

/// 两条待决同时挂著：处置一条不能顺手清掉另一条。
#[gpui::test]
fn permission_cards_are_keyed_by_request_id(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    h.notify("permission/request", req("r3"));
    h.notify("permission/request", req("r4"));
    h.park();
    assert!(h.try_selector("approval-card-r3").is_some());
    assert!(h.try_selector("approval-card-r4").is_some());
    assert_eq!(h.state_snapshot()["permissions_pending"], json!(2));

    // 第 1 档：仅本次允许
    h.click("approval-once-r3");
    h.park();
    assert!(
        h.fake.saw_call_with(
            "permission/reply",
            &json!({"requestId": "r3", "decision": "allow_once"})
        ),
        "「仅本次允许」应发出 decision=allow_once"
    );
    assert!(
        h.try_selector("approval-card-r3").is_none(),
        "已裁定的 r3 必须收起"
    );
    assert!(
        h.try_selector("approval-card-r4").is_some(),
        "未裁定的 r4 不该被一起清掉（按 requestId 精确移除）"
    );
    assert_eq!(h.state_snapshot()["permissions_pending"], json!(1));
    h.dump("21-permission-two-cards", &["approval-card-r4"]);
}

/// 内核侧撤销（取消轮次 / 超时）：面板同步消失，且**不该**再补发一条裁定。
#[gpui::test]
fn permission_card_drops_when_kernel_resolves_it(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    h.notify("permission/request", req("r5"));
    h.park();
    assert!(h.try_selector("approval-card-r5").is_some());

    h.notify(
        "permission/resolved",
        json!({"requestId": "r5", "state": "expired"}),
    );
    h.park();
    assert!(
        h.try_selector("approval-card-r5").is_none(),
        "内核已撤销的请求，面板必须跟着消失（否则留下三个死按钮）"
    );
    assert!(
        !h.fake.saw_call("permission/reply"),
        "内核已处置完毕，视图不该再补发 permission/reply"
    );
    assert_eq!(h.state_snapshot()["permissions_pending"], json!(0));
    h.dump("22-permission-resolved-by-kernel", &["composer-send"]);
}
