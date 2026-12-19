//! V2-01 / V2-02。项目隔离用目标断言，按 V2.20 检查断点和恢复。
use super::tests_harness::{Scene, UiHarness};
use apiarist_core::client::KernelEvent;
use gpui::{px, size, TestAppContext};
use serde_json::{json, Value};
const LIST: &str = "session/list";
fn projects(id: &str) -> Value {
    json!({"activeProjectId":id,"projects":[{"id":"a","name":"甲","industry":"base"},{"id":"b","name":"乙"}]})
}
fn sessions(project: &str, id: &str) -> Value {
    json!({"sessions":[{"id":id,"name":id,"project_id":project,"status":"active"}]})
}
fn ready(cx: &mut TestAppContext) -> UiHarness<'_> {
    let sc = Scene::new()
        .reply("project/list", projects("a"))
        .reply(LIST, sessions("a", "old"));
    let mut h = UiHarness::open(cx, sc);
    h.emit_ready();
    h.park();
    assert_eq!(h.state_snapshot()["selected"], "old");
    h
}
fn switch(h: &mut UiHarness<'_>, id: &str, session: &str) {
    h.click("project-pill");
    h.park();
    h.fake.set_reply("project/list", projects(id));
    h.fake.set_reply(LIST, sessions(id, session));
    h.click(&format!("switch-proj-{id}"));
    h.park();
    assert!(h
        .fake
        .saw_call_with("project/select", &json!({"projectId":id})));
    assert_eq!(h.state_snapshot()["active_project"], id);
}
fn hold_a(h: &mut UiHarness<'_>) {
    h.fake.begin_hold(LIST);
    h.vcx
        .update(|_, cx| h.view.update(cx, |v, cx| v.refresh_sessions(false, cx)));
    h.park();
    assert!(h.fake.saw_call_with(LIST, &json!({"projectId":"a"})));
}
#[gpui::test]
fn late_sessions_do_not_overwrite_project_b(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    hold_a(&mut h);
    switch(&mut h, "b", "second");
    assert!(h.bounds_of("session-second").is_some());
    h.fake.release(LIST);
    h.park();
    assert!(
        h.bounds_of("session-second").is_some(),
        "乙项目会话被甲的旧列表覆盖"
    );
    assert!(h.bounds_of("session-old").is_none());
}
#[gpui::test]
fn returning_to_a_does_not_restore_an_older_list(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    hold_a(&mut h);
    switch(&mut h, "b", "second");
    switch(&mut h, "a", "latest");
    assert!(h.bounds_of("session-latest").is_some());
    h.fake.release(LIST);
    h.park();
    assert!(
        h.bounds_of("session-latest").is_some(),
        "同项目旧回包覆盖了新会话"
    );
}
#[gpui::test]
fn switching_clears_old_rows_before_new_list_arrives(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    h.fake.begin_hold(LIST);
    switch(&mut h, "b", "second");
    assert!(
        h.bounds_of("session-old").is_none(),
        "等待乙列表时仍可点甲会话"
    );
    h.fake.release(LIST);
    h.park();
    assert_eq!(h.state_snapshot()["selected"], "second");
}
#[gpui::test]
fn saved_tabs_wait_for_current_session_membership(cx: &mut TestAppContext) {
    let sc = Scene::session_two();
    sc.fake.begin_hold(LIST);
    let mut h = UiHarness::open(cx, sc);
    h.vcx.update(|_, cx| {
        h.view.update(cx, |v, _| {
            v.pending_view_state = Some(crate::view_state::ViewState {
                tabs: vec!["gone".into(), "s2".into()],
                active: Some("s2".into()),
                ..Default::default()
            })
        })
    });
    h.emit_ready();
    h.park();
    assert!(h.state_snapshot()["selected"].is_null());
    h.fake.release(LIST);
    h.park();
    assert_eq!(h.state_snapshot()["selected"], "s2");
    h.vcx
        .update(|_, cx| assert_eq!(h.view.read(cx).tabs, ["s2"]));
}
fn submit_project(h: &mut UiHarness<'_>, warn: Option<&str>) {
    h.fake
        .set_reply("project/create", json!({"project":{"id":"b"}, "warn":warn}));
    for key in ["rail-industry", "ind-tab-instance"] {
        h.click(key);
        h.park();
    }
    h.vcx.update(|window, cx| {
        let v = h.view.read(cx);
        let (name, dir) = (v.ind_project_name.clone(), v.ind_project_dir.clone());
        name.update(cx, |s, cx| s.set_value("乙", window, cx));
        dir.update(cx, |s, cx| s.set_value("/fixture/b", window, cx));
    });
    h.park();
    assert!(!h.fake.saw_call("project/create"));
    if warn.is_none() {
        h.fake.set_reply("project/list", projects("b"));
        h.fake.set_reply(LIST, sessions("b", "fresh"));
    }
    h.click("ind-project-create");
    h.park();
}

#[gpui::test]
fn registration_warning_keeps_the_current_project(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    submit_project(&mut h, Some("目录不可写"));

    assert_eq!(h.state_snapshot()["active_project"], "a");
    assert!(!h.fake.saw_call("project/select"));
    let state = h.state_snapshot();
    let notice = state["notice"].as_str().unwrap();
    assert!(
        notice.contains("已登记") && notice.contains("目录不可写"),
        "{notice}"
    );
}

#[gpui::test]
fn project_creation_uses_explicit_directory_and_bound_pack(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    submit_project(&mut h, None);
    assert!(h.fake.saw_call_with(
        "project/create",
        &json!({"name":"乙","rootDir":"/fixture/b","packId":"base"})
    ));
    assert_eq!(h.state_snapshot()["selected"], "fresh");
}
fn resize(h: &mut UiHarness<'_>, width: f32) {
    h.vcx.simulate_resize(size(px(width), px(900.)));
    h.park();
    h.redraw();
    assert_eq!(h.state_snapshot()["window"]["w"], width);
}
#[gpui::test]
fn native_breakpoints_and_navigation_are_measured_on_resize(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    for w in [
        1180, 1179, 1100, 1099, 881, 880, 631, 630, 390, 631, 881, 1180,
    ] {
        resize(&mut h, w as f32);
        let right = h.bounds_of("apiarist-insp-collapse").is_some();
        let left = h.bounds_of("session-old").is_some();
        let chat = h.bounds_of("rail-chat").unwrap();
        assert_eq!(right, w >= 1180, "检查器 {w}");
        assert_eq!(left, w > 880, "会话列表 {w}");
        assert_eq!(h.bounds_of("rail-scroll").is_some(), w > 630);
        assert_eq!(h.bounds_of("rail-more").is_some(), w <= 630);
        if w <= 630 {
            let body = h.bounds_of("view-chat").unwrap();
            assert!(chat.origin.y >= body.bottom(), "底栏不能覆盖正文 {w}");
        } else {
            assert_eq!(
                chat.origin.x,
                h.bounds_of("rail-settings").unwrap().origin.x
            );
        }
    }
}
#[gpui::test]
fn manual_fold_survives_a_narrow_roundtrip(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    h.click("apiarist-sess-col-collapse");
    h.park();
    h.click("apiarist-insp-collapse");
    h.park();
    resize(&mut h, 630.);
    h.click("apiarist-sess-col-expand");
    h.park();
    assert!(h.bounds_of("session-old").is_some());
    resize(&mut h, 1180.);
    assert!(h.bounds_of("apiarist-sess-col-expand").is_some());
    assert!(h.bounds_of("apiarist-insp-expand").is_some());
    h.click("apiarist-insp-expand");
    h.park();
    assert!(h.bounds_of("apiarist-insp-collapse").is_some());
}
#[gpui::test]
fn reconnect_resumes_at_the_saved_cursor(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    h.vcx
        .update(|_, cx| h.view.update(cx, |v, _| v.event_cursor = 37));
    resize(&mut h, 390.);
    h.emit(KernelEvent::Disconnected {
        reason: "断线".into(),
    });
    h.park();
    assert!(h.bounds_of("restart-kernel").is_some());
    h.emit(KernelEvent::Reconnected);
    h.park();
    assert!(h.fake.saw_call_with("events/since", &json!({"after":37})));
    assert!(h.bounds_of("restart-kernel").is_none());
    h.click("rail-more");
    h.park();
    assert!(h.bounds_of("rail-settings").is_some());
}

#[gpui::test]
fn first_list_waits_for_the_active_project(cx: &mut TestAppContext) {
    let sc = Scene::new()
        .reply("project/list", projects("a"))
        .reply(LIST, sessions("b", "foreign"))
        .reply_when(LIST, json!({"projectId":"a"}), sessions("a", "own"));
    sc.fake.begin_hold("project/list");
    let mut h = UiHarness::open(cx, sc);
    h.emit_ready();
    h.park();
    assert!(!h.fake.saw_call(LIST));
    h.fake.release("project/list");
    h.park();
    assert_eq!(h.state_snapshot()["selected"], "own");
}
#[gpui::test]
fn unsent_draft_belongs_to_the_original_session(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    h.type_text("composer-input", "甲的草稿");
    switch(&mut h, "b", "second");
    assert_eq!(h.state_snapshot()["composer_value"], "");
    switch(&mut h, "a", "old");
    assert_eq!(h.state_snapshot()["composer_value"], "甲的草稿");
    assert!(!h.fake.saw_call("session/prompt"));
}
#[gpui::test]
fn old_source_and_target_cannot_follow_the_project_switch(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    let set = |h: &UiHarness<'_>, id: &str| {
        h.fake.set_reply(
            "knowledge/summary",
            json!({"summary":{"specs":[{"id":id,"name":id}]}}),
        );
        h.fake.set_reply(
            "chain/source/list",
            json!({"projectId":id,"items":[{"id":id,"quote":id,"state":"pending","revision":1}]}),
        );
        h.fake.set_reply("chain/projection",json!({"projection":{"spec":{"id":id,"project_id":id},"revision":{"id":id},"requirements":[{"id":id,"spec_rev_id":id,"title":id}]}}));
    };
    set(&h, "a");
    for key in ["rail-industry", "ind-tab-chain"] {
        h.click(key);
        h.park();
    }
    assert!(h.bounds_of("source-ignore-a").is_some());
    h.fake.begin_hold("chain/source/list");
    h.fake.begin_hold("chain/projection");
    h.click("source-refresh");
    h.park();
    set(&h, "b");
    switch(&mut h, "b", "second");
    h.fake.release("chain/source/list");
    h.fake.release("chain/projection");
    h.park();
    assert!(h.bounds_of("source-ignore-a").is_none());
    h.click("source-choose-b");
    h.park();
    assert!(h.bounds_of("source-target-b-b").is_some());
    assert!(h.bounds_of("source-target-a-b").is_none());
}
mod recovery;
