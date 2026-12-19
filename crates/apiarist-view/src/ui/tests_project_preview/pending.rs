//! 原生待复核历史：查询、撤回、失败提示与迟到隔离。

use super::*;
use crate::ui::tests_harness::Scene;
use gpui::TestAppContext;
use serde_json::json;

fn pending_entry(id: &str, commit: &str, subject: &str, retained_at: i64) -> serde_json::Value {
    json!({"id": id, "commit": commit, "subject": subject, "retainedAt": retained_at})
}

#[gpui::test]
fn pending_history_loads_and_retract_sends_one_rpc(cx: &mut TestAppContext) {
    let sc = Scene::new()
        .reply("project/list", projects("a"))
        .reply(
            "project/intake/status",
            json!({"projectId":"a","pendingHistory":[
                pending_entry("h1", "1111111111aaaa", "旧提交一", 1),
                pending_entry("h2", "2222222222bbbb", "旧提交二", 2)
            ]}),
        )
        .reply(
            "project/intake/retract",
            json!({"projectId":"a","retracted":["h1"],"pendingHistory":[
                pending_entry("h2", "2222222222bbbb", "旧提交二", 2)
            ]}),
        );
    let mut h = open_scene(cx, sc);
    h.click("ind-preview-pending-load");
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.len() == 2),
    );
    assert!(h.try_selector("ind-preview-pending-1").is_some());
    assert!(h.try_selector("ind-preview-pending-retract-2").is_some());

    h.click("ind-preview-pending-retract-1");
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.len() == 1),
    );

    assert!(h
        .fake
        .saw_call_with("project/intake/status", &json!({"projectId": "a"})));
    assert!(h.fake.saw_call_with(
        "project/intake/retract",
        &json!({"projectId": "a", "ids": ["h1"]})
    ));
    assert!(!h.fake.saw_call("project/intake/confirm"));
    assert!(h.try_selector("ind-preview-pending-1").is_some());
    assert!(h.try_selector("ind-preview-pending-2").is_none());
}

#[gpui::test]
fn pending_retract_failure_shows_error_and_clears_list(cx: &mut TestAppContext) {
    let sc = Scene::new()
        .reply("project/list", projects("a"))
        .reply(
            "project/intake/status",
            json!({"projectId":"a","pendingHistory":[
                pending_entry("h1", "1111111111aaaa", "旧提交一", 1)
            ]}),
        )
        .fail("project/intake/retract", "网络中断");
    let mut h = open_scene(cx, sc);
    h.click("ind-preview-pending-load");
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.len() == 1),
    );
    h.click("ind-preview-pending-retract-1");
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Failed { message } if message.contains("撤回失败：网络中断")),
    );
    assert!(h.try_selector("ind-preview-pending-status").is_some());
    assert!(h.try_selector("ind-preview-pending-1").is_none());
}

#[gpui::test]
fn double_retract_while_in_flight_sends_one_rpc(cx: &mut TestAppContext) {
    let sc = Scene::new()
        .reply("project/list", projects("a"))
        .reply(
            "project/intake/status",
            json!({"projectId":"a","pendingHistory":[
                pending_entry("h1", "1111111111aaaa", "旧提交一", 1)
            ]}),
        )
        .reply(
            "project/intake/retract",
            json!({"projectId":"a","retracted":["h1"],"pendingHistory":[]}),
        );
    let mut h = open_scene(cx, sc);
    h.click("ind-preview-pending-load");
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.len() == 1),
    );
    h.fake.begin_hold("project/intake/retract");
    h.click("ind-preview-pending-retract-1");
    h.park();
    h.vcx.update(|_, cx| {
        h.view
            .update(cx, |v, cx| v.retract_pending_entry("h1".into(), cx));
    });
    h.park();

    let count = h
        .fake
        .rpc_methods()
        .iter()
        .filter(|m| m.as_str() == "project/intake/retract")
        .count();
    assert_eq!(count, 1);
    assert_eq!(
        h.vcx
            .update(|_, cx| h.view.read(cx).preview.pending.hint.clone()),
        "正在撤回，请稍候"
    );
    h.fake.release("project/intake/retract");
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.is_empty()),
    );
}

#[gpui::test]
fn retract_without_active_project_keeps_the_loaded_list(cx: &mut TestAppContext) {
    let sc = Scene::new().reply("project/list", projects("a")).reply(
        "project/intake/status",
        json!({"projectId":"a","pendingHistory":[
            pending_entry("h1", "1111111111aaaa", "旧提交一", 1)
        ]}),
    );
    let mut h = open_scene(cx, sc);
    h.click("ind-preview-pending-load");
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.len() == 1),
    );
    h.vcx.update(|_, cx| {
        h.view.update(cx, |v, _| v.active_project = String::new());
    });
    h.click("ind-preview-pending-retract-1");
    h.park();

    assert!(
        h.vcx
            .update(|_, cx| matches!(&h.view.read(cx).preview.pending.phase,
                PendingPhase::Ready(entries) if entries.len() == 1)),
        "missing project must not move the list out of Ready"
    );
    assert_eq!(
        h.vcx
            .update(|_, cx| h.view.read(cx).preview.pending.hint.clone()),
        "请先选择项目"
    );
    assert!(!h.fake.saw_call("project/intake/retract"));
    assert!(h.try_selector("ind-preview-pending-1").is_some());
}

#[gpui::test]
fn retract_while_loading_only_hints(cx: &mut TestAppContext) {
    let sc = Scene::new().reply("project/list", projects("a")).reply(
        "project/intake/status",
        json!({"projectId":"a","pendingHistory":[
            pending_entry("h1", "1111111111aaaa", "旧提交一", 1)
        ]}),
    );
    let mut h = open_scene(cx, sc);
    h.fake.begin_hold("project/intake/status");
    h.click("ind-preview-pending-load");
    h.park();
    h.vcx.update(|_, cx| {
        h.view
            .update(cx, |v, cx| v.retract_pending_entry("h1".into(), cx));
    });
    h.park();

    assert!(h
        .vcx
        .update(|_, cx| matches!(h.view.read(cx).preview.pending.phase, PendingPhase::Loading)));
    assert_eq!(
        h.vcx
            .update(|_, cx| h.view.read(cx).preview.pending.hint.clone()),
        "正在加载待复核历史，请稍候"
    );
    assert!(!h.fake.saw_call("project/intake/retract"));
    h.fake.release("project/intake/status");
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.len() == 1),
    );
}

#[gpui::test]
fn switching_project_discards_inflight_pending_list(cx: &mut TestAppContext) {
    let sc = Scene::new().reply("project/list", projects("a")).reply(
        "project/intake/status",
        json!({"projectId":"a","pendingHistory":[
            pending_entry("h1", "1111111111aaaa", "旧提交一", 1)
        ]}),
    );
    let mut h = open_scene(cx, sc);
    h.fake.begin_hold("project/intake/status");
    h.click("ind-preview-pending-load");
    h.park();
    h.click("project-pill");
    h.park();
    h.fake.set_reply("project/list", projects("b"));
    h.click("switch-proj-b");
    h.park();
    h.fake.release("project/intake/status");
    wait_completed(&mut h, "project/intake/status");

    assert!(h
        .vcx
        .update(|_, cx| matches!(h.view.read(cx).preview.pending.phase, PendingPhase::Idle)));
    assert!(h.try_selector("ind-preview-pending-1").is_none());
}
