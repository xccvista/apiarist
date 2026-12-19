use super::*;
const WRITE: &str = "knowledge/reader/change";
fn current() -> Value {
    reply(json!({"state":"current","stamp":{"version":"v1"}}))
}
fn multi() -> Scene {
    scene().reply(
        "knowledge/summary",
        json!({"summary":{"specs":[{"id":"s","name":"甲"},{"id":"b","name":"乙"}]}}),
    )
}
fn other() -> Value {
    json!({"projectId":"default","specId":"b","page":{"state":"current","catalog":{"nodes":{"other":{"title":"问题"}}}}})
}
fn review() -> Value {
    reply(
        json!({"state":"review","revision":4,"key":"edit","nodes":{"n":{"title":"范围"}},"watches":{},"references":{}}),
    )
}

#[gpui::test]
fn selected_spec_wins_over_late_default_page(cx: &mut TestAppContext) {
    let sc = multi().reply_seq(GET, vec![reply(json!({"state":"empty"})), other()]);
    sc.fake.begin_hold(GET);
    let mut h = open(cx, sc);
    h.click("kn-spec-b");
    h.park();
    assert!(h
        .fake
        .saw_call_with(GET, &json!({"specId":"b","request":{"action":"current"}})));
    h.fake.release(GET);
    h.park();
    assert!(shown(&mut h, "node-other"));
    assert!(!shown(&mut h, "empty"));
}
#[gpui::test]
fn watch_only_changes_on_explicit_session_choice(cx: &mut TestAppContext) {
    let mut enabled = review();
    enabled["page"]["watches"] = json!({"chat":{"node":"n"}});
    let mut h = open(
        cx,
        scene()
            .reply_seq(GET, vec![current(), review(), enabled, review()])
            .reply(WRITE, reply(json!({"state":"watch"}))),
    );
    h.vcx.update(|_, cx| {
        h.view.update(cx, |v, cx| {
            v.selected = Some("chat".into());
            cx.notify();
        })
    });
    h.park();
    click(&mut h, "review-open");
    click(&mut h, "watch-open");
    assert!(!h.fake.saw_call(WRITE));
    click(&mut h, "watch-n");
    assert!(h.fake.saw_call_with(WRITE,&json!({"specId":"s","request":{"action":"watch","session":"chat","baseline":4,"target":{"node":"n","aspect":"范围","limits":""}}})));
    click(&mut h, "watch-open");
    click(&mut h, "watch-off");
    assert!(h.fake.saw_call_with(
        WRITE,
        &json!({"request":{"action":"watch","session":"chat","baseline":4,"target":null}})
    ));
}
#[gpui::test]
fn draft_keeps_quote_and_can_be_ignored_then_restored(cx: &mut TestAppContext) {
    let mut first = review();
    let mut hidden = review();
    let items = json!([{"id":"d","action":"Adopt","origin":{"quote":"原句","reason":"截断"},"input":{"node":"n","draft":true,"kind":"Goal","text":"原句"}}]);
    first["page"]["items"] = items.clone();
    hidden["page"]["ignored"] = items;
    hidden["page"]["revision"] = json!(5);
    hidden["page"]["key"] = json!("next");
    let mut h = open(
        cx,
        scene()
            .reply_seq(GET, vec![current(), first.clone(), hidden, first])
            .reply(WRITE, reply(json!({"state":"changed"}))),
    );
    click(&mut h, "review-open");
    assert!(shown(&mut h, "quote-d"));
    assert!(!shown(&mut h, "adopt-d"));
    click(&mut h, "ignore-d");
    assert!(h.fake.saw_call_with(
        WRITE,
        &json!({"request":{"action":"change","key":"edit","baseline":4,"change":{"Ignore":"d"}}})
    ));
    click(&mut h, "restore-d");
    assert!(h.fake.saw_call_with(
        WRITE,
        &json!({"request":{"action":"change","key":"next","baseline":5,"change":{"Restore":"d"}}})
    ));
    assert!(shown(&mut h, "draft-d"));
}
#[gpui::test]
fn reference_picker_writes_only_to_receiver_and_follow_is_read_only(cx: &mut TestAppContext) {
    let mut linked = review();
    linked["page"]["references"] = json!({"other":"b"});
    let mut page = other()["page"].clone();
    page["state"] = json!("reference");
    page["owner"] = json!("b");
    let mut h = open(
        cx,
        multi()
            .reply_seq(GET, vec![current(), review(), other(), linked, reply(page)])
            .reply(WRITE, reply(json!({"state":"changed"}))),
    );
    click(&mut h, "review-open");
    click(&mut h, "links-open");
    click(&mut h, "browse-b");
    assert!(!h.fake.saw_call(WRITE));
    click(&mut h, "link-other");
    assert!(h.fake.saw_call_with(WRITE,&json!({"specId":"s","request":{"action":"change","key":"edit","baseline":4,"change":{"Reference":{"owner":"b","node":"other","enabled":true}}}})));
    click(&mut h, "links-open");
    click(&mut h, "follow-other");
    assert!(shown(&mut h, "reference") && shown(&mut h, "node-other"));
    for name in ["export-open", "adopt-other", "publish", "bind-open"] {
        assert!(!shown(&mut h, name), "只读页出现 {name}");
    }
}
#[gpui::test]
fn split_shows_both_routes_and_does_not_follow_automatically(cx: &mut TestAppContext) {
    let mut linked = review();
    linked["page"]["references"] = json!({"old":"b"});
    let routes = reply(
        json!({"state":"redirect","owner":"b","routes":{"old":["a","b"],"a":["z"],"b":["z"]}}),
    );
    let mut h = open(cx, multi().reply_seq(GET, vec![current(), linked, routes]));
    for key in ["review-open", "links-open", "follow-old"] {
        click(&mut h, key);
    }
    for key in ["route-old", "route-a", "route-b"] {
        assert!(shown(&mut h, key), "缺少去向 {key}");
    }
    assert_eq!(
        h.fake
            .rpc_methods()
            .iter()
            .filter(|m| m.as_str() == GET)
            .count(),
        3
    );
    assert!(!h.fake.saw_call(WRITE));
}
fn export(state: &str) -> Value {
    reply(
        json!({"state":"exportPreview","plan":{"state":state,"content":"仅本需求","digest":"d","destination":"demo.md","recovery":"copy"}}),
    )
}
#[gpui::test]
fn confirmation_sends_exact_plan_and_conflict_blocks_write(cx: &mut TestAppContext) {
    let preview = export("create");
    let mut h = open(
        cx,
        scene()
            .reply_seq(
                GET,
                vec![current(), export("conflict"), current(), preview.clone()],
            )
            .reply(WRITE, reply(json!({"state":"exported"}))),
    );
    click(&mut h, "export-open");
    assert!(shown(&mut h, "export-conflict"));
    assert!(!shown(&mut h, "export-confirm"));
    click(&mut h, "current-read");
    click(&mut h, "export-open");
    assert!(!h.fake.saw_call(WRITE));
    click(&mut h, "export-confirm");
    assert!(h.fake.saw_call_with(
        WRITE,
        &json!({"specId":"s","request":{"action":"export","plan":preview["page"]["plan"]}})
    ));
    assert!(shown(&mut h, "export-result"));
}
#[gpui::test]
fn project_change_drops_pending_export(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        scene().reply_seq(GET, vec![current(), export("create")]),
    );
    click(&mut h, "export-open");
    assert!(shown(&mut h, "export-confirm"));
    h.vcx.update(|_, cx| {
        h.view.update(cx, |v, cx| {
            v.clear_knowledge();
            v.active_project = "other".into();
            cx.notify();
        })
    });
    h.park();
    assert!(!shown(&mut h, "export-confirm"));
    assert!(!h.fake.saw_call(WRITE));
}

#[gpui::test]
fn revoking_a_reference_uses_the_receiver_revision(cx: &mut TestAppContext) {
    let mut linked = review();
    linked["page"]["references"] = json!({"old":"b"});
    let mut h = open(
        cx,
        multi()
            .reply_seq(GET, vec![current(), linked, review()])
            .reply(WRITE, reply(json!({"state":"changed"}))),
    );
    for key in ["review-open", "links-open", "unlink-old"] {
        click(&mut h, key);
    }
    assert!(h.fake.saw_call_with(WRITE,&json!({"specId":"s","request":{"action":"change","key":"edit","baseline":4,"change":{"Reference":{"owner":"b","node":"old","enabled":false}}}})));
    click(&mut h, "links-open");
    assert!(!shown(&mut h, "follow-old"));
}
#[gpui::test]
fn retired_node_cannot_be_adopted_from_review(cx: &mut TestAppContext) {
    let mut page = review();
    page["page"]["redirects"] = json!({"old":["x","y"]});
    page["page"]["items"] = json!([{"id":"r","action":"Adopt","input":{"node":"old","draft":false,"kind":"Goal","text":"原目标"}}]);
    let mut h = open(cx, scene().reply_seq(GET, vec![current(), page]));
    click(&mut h, "review-open");
    assert!(shown(&mut h, "candidate-r"));
    assert!(!shown(&mut h, "adopt-r"));
    click(&mut h, "links-open");
    assert!(shown(&mut h, "route-old"));
    assert!(!h.fake.saw_call(WRITE));
}

#[gpui::test]
fn export_uses_resolved_spec_when_summary_has_no_selection(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        scene()
            .reply("knowledge/summary", json!({"summary":{"specs":[]}}))
            .reply_seq(GET, vec![current(), export("create")])
            .reply(WRITE, reply(json!({"state":"exported"}))),
    );
    click(&mut h, "export-open");
    assert!(h.fake.saw_call_with(
        GET,
        &json!({"specId":"s","request":{"action":"exportPreview"}})
    ));
    click(&mut h, "export-confirm");
    assert!(h.fake.saw_call_with(
        WRITE,
        &json!({"specId":"s","request":{"action":"export","plan":export("create")["page"]["plan"]}})
    ));
}
