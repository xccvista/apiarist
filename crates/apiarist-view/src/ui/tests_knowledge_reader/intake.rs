use super::*;
const LIST: &str = "chain/source/list";
const MARK: &str = "chain/source/mark";
const DECIDE: &str = "chain/source/decide";
fn listed(id: &str, state: &str) -> Value {
    json!({"projectId":"default","items":[{"id":id,"state":state,"revision":4,"quote":"仅本项目","messageId":1,"start":0,"end":12}]})
}
fn chain(cx: &mut TestAppContext, scene: Scene) -> UiHarness<'_> {
    let mut h = UiHarness::open(cx, scene);
    h.emit_ready();
    h.park();
    for key in ["rail-industry", "ind-tab-chain"] {
        h.click(key);
        h.park();
    }
    h
}
#[gpui::test]
fn second_occurrence_uses_the_message_byte_range(cx: &mut TestAppContext) {
    let raw = "要求🦀要求";
    let sc=scene().reply("session/list",json!({"sessions":[{"id":"sid","project_id":"default"}]}))
        .reply("session/load",json!({"messages":[{"id":7,"kind":"text","role":"user","content":raw},{"id":8,"kind":"text","role":"assistant","content":raw},{"role":"user","content":raw}]}))
        .reply(MARK,json!({"id":"m","revision":1})).reply(LIST,listed("m","pending"));
    let mut h = UiHarness::open(cx, sc);
    h.emit_ready();
    h.park();
    assert!(h.bounds_of("source-open-8").is_none());
    assert!(h.bounds_of("source-open-pos-2").is_none());
    h.click("source-open-7");
    h.park();
    h.vcx
        .update(|_, cx| h.view.read(cx).selection.borrow_mut().text = format!("{raw}\n{raw}"));
    h.click("source-part-7");
    h.park();
    assert!(!h.fake.saw_call(MARK));
    h.vcx.update(|_, cx| {
        let field = h.view.read(cx).intake.fragment.as_ref().unwrap().1.clone();
        field.update(cx, |f, cx| f.set_selected_range(10..16, cx));
    });
    h.park();
    h.click("source-part-7");
    h.park();
    let hash = apiarist_core::audit::sha256_hex(raw.as_bytes());
    assert!(h.fake.saw_call_with(MARK,&json!({"projectId":"default","request":{"sessionId":"sid","messageId":7,"start":10,"end":16,"hash":hash}})));
    assert!(h.fake.saw_call_with(LIST, &json!({"projectId":"default"})));
}
#[gpui::test]
fn no_spec_allows_ignore_but_failure_and_disconnect_hide_rows(cx: &mut TestAppContext) {
    let sc = scene()
        .reply("knowledge/summary", json!({"summary":{"specs":[]}}))
        .reply_seq(
            LIST,
            vec![
                listed("a", "pending"),
                Value::Null,
                listed("b", "stale"),
                listed("c", "pending"),
            ],
        )
        .fail(DECIDE, "失权");
    let mut h = chain(cx, sc);
    h.click("source-choose-a");
    h.park();
    assert!(!h.fake.saw_call("chain/projection"));
    h.click("source-ignore-a");
    h.park();
    assert!(h.fake.saw_call_with(
        DECIDE,
        &json!({"request":{"id":"a","revision":4,"action":"ignore"}})
    ));
    assert!(h.bounds_of("source-ignore-a").is_none());
    h.click("source-refresh");
    h.park();
    assert!(h.bounds_of("source-remove-b").is_some());
    assert!(h.bounds_of("source-choose-b").is_none());
    h.click("source-remove-b");
    h.park();
    assert!(h.fake.saw_call_with(
        DECIDE,
        &json!({"request":{"id":"b","revision":4,"action":"remove"}})
    ));
    assert!(h.bounds_of("source-ignore-c").is_some());
    h.emit(KernelEvent::Disconnected {
        reason: "断开".into(),
    });
    h.park();
    assert!(h.bounds_of("source-ignore-c").is_none());
}
#[gpui::test]
fn late_list_cannot_replace_new_project_visit(cx: &mut TestAppContext) {
    let sc = scene().reply_seq(
        LIST,
        vec![listed("old", "pending"), listed("new", "ignored")],
    );
    sc.fake.begin_hold(LIST);
    let mut h = chain(cx, sc);
    assert!(h.fake.saw_call(LIST));
    h.vcx.update(|_, cx| {
        h.view.update(cx, |v, cx| {
            v.clear_knowledge();
            v.active_project = "other".into();
            cx.notify();
        })
    });
    h.park();
    h.click("source-refresh");
    h.park();
    assert!(h.bounds_of("source-restore-new").is_some());
    h.fake.release(LIST);
    h.park();
    assert!(h.bounds_of("source-ignore-old").is_none());
    assert!(h.bounds_of("source-restore-new").is_some());
}
#[gpui::test]
fn late_decision_only_triggers_a_fresh_read(cx: &mut TestAppContext) {
    let sc = scene()
        .reply_seq(
            LIST,
            vec![
                listed("a", "pending"),
                listed("b", "pending"),
                listed("c", "ignored"),
            ],
        )
        .reply(DECIDE, json!({"id":"a","revision":5}));
    sc.fake.begin_hold(DECIDE);
    let mut h = chain(cx, sc);
    h.click("source-ignore-a");
    h.park();
    assert!(h.bounds_of("source-ignore-a").is_none());
    for key in ["rail-chat", "rail-industry"] {
        h.click(key);
        h.park();
    }
    assert!(h.bounds_of("source-ignore-b").is_some());
    h.fake.release(DECIDE);
    h.park();
    assert!(h.bounds_of("source-restore-c").is_some());
    assert!(h.bounds_of("source-restore-a").is_none());
}

#[gpui::test]
fn refreshed_revision_wins_and_a_foreign_target_stays_hidden(cx: &mut TestAppContext) {
    let projection = |project: &str, id: &str| json!({"projection":{"spec":{"id":"s","project_id":project},"revision":{"id":id},"requirements":[{"id":id,"spec_rev_id":id,"title":"条目"}]}});
    let sc = scene().reply(LIST, listed("a", "pending")).reply_seq(
        "chain/projection",
        vec![
            projection("default", "old"),
            projection("default", "new"),
            projection("other", "foreign"),
        ],
    );
    sc.fake.begin_hold("chain/projection");
    let mut h = chain(cx, sc);
    h.click("source-refresh");
    h.park();
    h.fake.release("chain/projection");
    h.park();
    h.click("source-choose-a");
    h.park();
    assert!(h.bounds_of("source-target-new-a").is_some());
    assert!(h.bounds_of("source-target-old-a").is_none());
    h.click("source-refresh");
    h.park();
    h.click("source-choose-a");
    h.park();
    assert!(h.bounds_of("source-target-foreign-a").is_none());
    assert!(!h.fake.saw_call(DECIDE));
}
