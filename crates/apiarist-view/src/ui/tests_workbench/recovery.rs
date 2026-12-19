use super::*;
#[gpui::test]
fn late_automatic_session_creation_cannot_change_the_project(cx: &mut TestAppContext) {
    let sc = Scene::new()
        .reply("project/list", projects("a"))
        .reply(LIST, json!({"sessions":[]}))
        .reply("session/new", json!({"sessionId":"late"}));
    sc.fake.begin_hold("session/new");
    let mut h = UiHarness::open(cx, sc);
    h.emit_ready();
    h.park();
    assert!(h
        .fake
        .saw_call_with("session/new", &json!({"projectId":"a"})));
    switch(&mut h, "b", "second");
    h.fake.release("session/new");
    h.park();
    assert_eq!(h.state_snapshot()["active_project"], "b");
    assert_eq!(h.state_snapshot()["selected"], "second");
}
#[gpui::test]
fn late_badge_count_cannot_follow_project_b(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    h.fake.set_reply("inbox/count", json!({"pending":42}));
    h.fake.begin_hold("inbox/count");
    h.vcx
        .update(|_, cx| h.view.update(cx, |v, cx| v.refresh_inbox_pending(cx)));
    h.park();
    h.fake.set_reply("inbox/count", json!({"pending":3}));
    h.fake
        .set_reply("inbox/list", json!({"items":[],"pending":3}));
    switch(&mut h, "b", "second");
    h.fake.release("inbox/count");
    h.park();
    assert_eq!(h.vcx.update(|_, cx| h.view.read(cx).inbox_pending), 3);
}
#[gpui::test]
fn denied_switch_keeps_current_selection(cx: &mut TestAppContext) {
    let sc = Scene::new()
        .reply("project/list", projects("a"))
        .reply(LIST, sessions("a", "old"))
        .fail("project/select", "拒绝");
    let mut h = UiHarness::open(cx, sc);
    h.emit_ready();
    h.park();
    for key in ["project-pill", "switch-proj-b"] {
        h.click(key);
        h.park();
    }
    assert_eq!(h.state_snapshot()["selected"], "old");
    assert_eq!(h.state_snapshot()["active_project"], "a");
    assert!(h.state_snapshot()["status"]
        .as_str()
        .unwrap()
        .contains("拒绝"));
}
#[gpui::test]
fn unavailable_session_list_does_not_create_a_session(cx: &mut TestAppContext) {
    let sc = Scene::new()
        .reply("project/list", projects("a"))
        .fail(LIST, "拒绝");
    let mut h = UiHarness::open(cx, sc);
    h.emit_ready();
    h.park();
    assert!(h.fake.saw_call_with(LIST, &json!({"projectId":"a"})));
    assert!(!h.fake.saw_call("session/new"));
    assert_eq!(h.state_snapshot()["sessions"], 0);
}

#[gpui::test]
fn old_asset_list_does_not_replace_new_project_assets(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    h.fake
        .set_reply("asset/list", json!({"assets":[{"id":"from-a"}]}));
    h.fake.begin_hold("asset/list");
    h.click("rail-assets");
    h.park();
    assert!(h
        .fake
        .saw_call_with("asset/list", &json!({"projectId":"a"})));
    h.fake
        .set_reply("asset/list", json!({"assets":[{"id":"from-b"}]}));
    switch(&mut h, "b", "second");
    h.fake.release("asset/list");
    h.park();
    h.vcx
        .update(|_, cx| assert_eq!(h.view.read(cx).assets[0]["id"], "from-b"));
}
#[gpui::test]
fn delayed_orchestration_keeps_b_scopes_and_schedule(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    for id in ["a", "b"] {
        h.fake
            .set_reply("orchestration/status", json!({"scopes":[{"id":id}]}));
        h.fake.set_reply(
            "orchestration/schedule/list",
            json!({"schedules":[{"id":id}]}),
        );
        if id == "a" {
            h.fake.begin_hold("orchestration/schedule/list");
            h.vcx
                .update(|_, cx| h.view.update(cx, |v, cx| v.refresh_orchestration(cx)));
            h.park();
        }
    }
    switch(&mut h, "b", "second");
    h.fake.release("orchestration/schedule/list");
    h.park();
    h.vcx.update(|_, cx| {
        let v = h.view.read(cx);
        assert_eq!(v.orch_scopes[0]["id"], "b");
        assert_eq!(v.orch_schedules[0]["id"], "b");
    });
}
#[gpui::test]
fn delayed_project_list_cannot_reverse_selection(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    h.fake.begin_hold("project/list");
    h.vcx
        .update(|_, cx| h.view.update(cx, |v, cx| v.refresh_projects(cx)));
    h.park();
    switch(&mut h, "b", "second");
    h.fake.release("project/list");
    h.park();
    assert_eq!(h.state_snapshot()["active_project"], "b");
    assert_eq!(h.state_snapshot()["selected"], "second");
}
#[gpui::test]
fn bottom_navigation_reaches_each_existing_view(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    for width in [630., 390.] {
        resize(&mut h, width);
        for view in crate::shell::ALL {
            let key = view.key();
            let direct = ["chat", "orchestration", "inbox", "knowledge"].contains(&key);
            let selector = format!("rail-{key}");
            assert_eq!(h.bounds_of(&selector).is_some(), direct, "{key} {width}");
            if !direct {
                h.click("rail-more");
                h.park();
            }
            h.click(&selector);
            h.park();
            assert_eq!(h.state_snapshot()["view"], key, "{width}");
            assert!(h.bounds_of("rail-settings").is_none(), "选中后关闭菜单");
            assert!(h.bounds_of("project-pill").is_some(), "缺项目入口 {key}");
        }
    }
}

#[gpui::test]
fn narrow_titlebar_keeps_project_switch_accessible(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    resize(&mut h, 390.);
    assert!(h.bounds_of("win-close").unwrap().right() <= px(390.));
    h.click("project-pill");
    h.park();
    assert!(h.bounds_of("switch-proj-b").is_some());
}

#[gpui::test]
fn widening_dismisses_more_without_losing_badges(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    h.vcx
        .update(|_, cx| h.view.update(cx, |v, _| v.inbox_pending = 2));
    resize(&mut h, 390.);
    assert!(h.bounds_of("rail-badge-inbox").is_some());
    h.click("rail-more");
    h.park();
    assert!(h.bounds_of("rail-settings").is_some());
    resize(&mut h, 631.);
    resize(&mut h, 630.);
    assert!(h.bounds_of("rail-settings").is_none());
}

#[gpui::test]
fn erased_draft_stays_empty_after_switching_back(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    h.type_text("composer-input", "删除此草稿");
    switch(&mut h, "b", "second");
    switch(&mut h, "a", "old");
    assert_eq!(h.state_snapshot()["composer_value"], "删除此草稿");
    h.vcx.update(|window, cx| {
        let input = h.view.read(cx).input_state.clone();
        input.update(cx, |state, cx| state.replace_all("", window, cx));
    });
    h.park();
    switch(&mut h, "b", "second");
    switch(&mut h, "a", "old");
    assert_eq!(h.state_snapshot()["composer_value"], "");
    assert!(h
        .fake
        .saw_call_with("draft/set", &json!({"sessionId":"old","text":""})));
}

#[gpui::test]
fn reconnect_retries_missing_initial_project(cx: &mut TestAppContext) {
    let sc = Scene::new()
        .reply("project/list", Value::Null)
        .reply(LIST, sessions("a", "own"));
    let mut h = UiHarness::open(cx, sc);
    h.emit_ready();
    h.park();
    assert!(!h.fake.saw_call(LIST));
    h.fake.set_reply("project/list", projects("a"));
    h.emit(KernelEvent::Reconnected);
    h.park();
    assert!(h.fake.saw_call_with(LIST, &json!({"projectId":"a"})));
    assert_eq!(h.state_snapshot()["selected"], "own");
}
