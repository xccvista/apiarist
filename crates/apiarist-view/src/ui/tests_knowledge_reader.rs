use super::tests_harness::{Scene, UiHarness};
use apiarist_core::client::KernelEvent;
use gpui::TestAppContext;
use serde_json::{json, Value};
mod intake;
mod live;
mod reshape;
mod workflow;
const GET: &str = "knowledge/reader/get";
fn scene() -> Scene {
    Scene::new().reply("project/list",json!({"activeProjectId":"default","projects":[{"id":"default","name":"A"},{"id":"other","name":"B"}]})).reply("knowledge/summary",json!({"summary":{"specs":[{"id":"s","name":"需求"}]}}))
}
fn open(cx: &mut TestAppContext, scene: Scene) -> UiHarness<'_> {
    let mut h = UiHarness::open(cx, scene);
    h.emit_ready();
    h.park();
    h.click("rail-knowledge");
    h.park();
    h
}
fn reply(page: Value) -> Value {
    json!({"projectId":"default","specId":"s","page":page})
}
fn click(h: &mut UiHarness, key: &str) {
    h.click(&format!("kn-reader-{key}"));
    h.park();
}
fn shown(h: &mut UiHarness, key: &str) -> bool {
    h.bounds_of(&format!("kn-reader-{key}")).is_some()
}
#[gpui::test]
fn adoption_does_not_publish_until_confirmed(cx: &mut TestAppContext) {
    let review = reply(
        json!({"state":"review","key":"op","revision":3,"nodes":{"n":{"title":"范围"}},"items":[{"id":"a","action":"Adopt","input":{"node":"n","text":"目标","draft":false,"kind":"Goal"}}]}),
    );
    let plan = json!({"revision":4,"previous":null,"fingerprint":"abc","catalog":{"nodes":{}}});
    let empty = reply(json!({"state":"empty"}));
    let sc = scene()
        .reply_seq(
            GET,
            vec![
                empty.clone(),
                review.clone(),
                review,
                reply(json!({"state":"prepare","plan":plan,"key":"accept"})),
                empty,
            ],
        )
        .reply("knowledge/reader/change", reply(json!({"state":"changed"})))
        .reply(
            "knowledge/reader/publish",
            reply(json!({"state":"published"})),
        );
    let mut h = open(cx, sc);
    assert!(shown(&mut h, "empty"));
    click(&mut h, "review-open");
    click(&mut h, "adopt-a");
    assert!(h.fake.saw_call_with(
        "knowledge/reader/change",
        &json!({"request":{"action":"change","change":{"Adopt":"a"},"baseline":3,"key":"op"}})
    ));
    click(&mut h, "prepare-open");
    assert!(shown(&mut h, "prepare"));
    assert!(!h.fake.saw_call("knowledge/reader/publish"));
    click(&mut h, "publish");
    assert!(h.fake.saw_call_with(
        "knowledge/reader/publish",
        &json!({"request":{"action":"publish","key":"accept","plan":plan}})
    ));
    assert!(shown(&mut h, "empty"));
}
#[gpui::test]
fn denied_read_keeps_maintenance_and_retry(cx: &mut TestAppContext) {
    let mut h = open(cx, scene().fail(GET, "知识不可用"));
    assert!(shown(&mut h, "error"));
    assert!(h.bounds_of("kn-tab-spec").is_some());
    click(&mut h, "current-read");
    assert_eq!(
        h.fake
            .rpc_methods()
            .iter()
            .filter(|m| m.as_str() == GET)
            .count(),
        2
    );
    assert!(!shown(&mut h, "empty"));
}
#[gpui::test]
fn reconnection_discards_held_response(cx: &mut TestAppContext) {
    let sc = scene().reply_seq(
        GET,
        vec![
            reply(json!({"state":"current"})),
            reply(json!({"state":"empty"})),
        ],
    );
    sc.fake.begin_hold(GET);
    let mut h = open(cx, sc);
    assert!(h.fake.saw_call(GET));
    h.emit(KernelEvent::Disconnected {
        reason: "中断".into(),
    });
    h.park();
    assert!(shown(&mut h, "offline"));
    h.emit(KernelEvent::Reconnected);
    h.park();
    h.fake.release(GET);
    h.park();
    assert!(shown(&mut h, "empty"));
    assert!(!shown(&mut h, "current"));
}
#[gpui::test]
fn switching_project_ignores_late_catalog(cx: &mut TestAppContext) {
    let mut h = open(cx, scene().reply(GET, reply(json!({"state":"current"}))));
    h.fake.begin_hold(GET);
    click(&mut h, "current-read");
    let view = h.view.clone();
    h.vcx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.clear_knowledge();
            v.active_project = "other".into();
            v.read_current(cx);
        })
    });
    h.park();
    h.fake.release(GET);
    h.park();
    assert!(shown(&mut h, "error"));
    assert!(!shown(&mut h, "current"));
    assert!(h.fake.saw_call_with(GET, &json!({"projectId":"other"})));
}
#[gpui::test]
fn opens_exact_origin_from_expanded_sentence(cx: &mut TestAppContext) {
    let stamp = json!({"version":"v1","effective_hash":"h"});
    let catalog = json!({"nodes":{"n":{"title":"范围"}},"sentences":{"a":{"node":"n","text":"跨页","limits":"授权订单","origins":[{"reference":"文档","row":7,"snapshot":"s1","start":2,"len":3}]}}});
    let mut h = open(
        cx,
        scene().reply_seq(
            GET,
            vec![
                reply(json!({"state":"current","stamp":stamp,"catalog":catalog})),
                reply(json!({"state":"excerpt","quote":"导出订单"})),
            ],
        ),
    );
    assert!(!shown(&mut h, "origin-a-7"));
    click(&mut h, "node-n");
    click(&mut h, "origin-a-7");
    assert!(shown(&mut h, "excerpt"));
    assert!(h.fake.saw_call_with(
        GET,
        &json!({"specId":"s","request":{"action":"excerpt","stamp":stamp,"sentence":"a","row":7}})
    ));
}
fn snapshot(step: usize) -> Value {
    if std::env::var_os("APIARIST_K05_PLAYBACK").is_some() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../target/k05-replay/{step}.json"));
        return serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    }
    let mut sentences = json!({"goal":{"node":"n","kind":"Goal","text":"all"},"format":{"node":"n","text":"UTF-8 CSV"}});
    if step >= 21 {
        sentences["capacity"] = json!({"node":"n","kind":"Goal","text":"100000"});
    }
    if matches!(step, 13 | 17 | 19 | 22) {
        sentences["scope"] = json!({"node":"n","text":"all","limits":"仅有权的匹配订单"});
    }
    reply(
        json!({"state":if step==19{"history"}else{"current"},"previous":"first","catalog":{"nodes":{"n":{"title":"范围"}},"sentences":sentences,"gaps":["n"]}}),
    )
}
#[gpui::test]
fn reads_scope_format_and_goal_then_returns_from_history(cx: &mut TestAppContext) {
    let frames = [13, 15, 17, 18, 19, 18, 20, 21, 22].map(snapshot);
    let sc = Scene::new()
        .reply(
            "project/list",
            json!({"activeProjectId":"default","projects":[{"id":"default","name":"A"}]}),
        )
        .reply(
            "knowledge/summary",
            json!({"summary":{"specs":[{"id":frames[0]["specId"],"name":"需求"}]}}),
        );
    let mut h = open(cx, sc.reply_seq(GET, frames.to_vec()));
    let mut last = String::new();
    for (i, v) in frames.iter().enumerate() {
        if i > 0 {
            click(&mut h, if i == 4 { "older" } else { "current-read" });
        }
        assert!(shown(&mut h, if i == 4 { "history" } else { "current" }));
        let mut actual = (false, false, false);
        let mut capacity = false;
        for (id, s) in v["page"]["catalog"]["sentences"].as_object().unwrap() {
            if s["kind"] == "Goal" {
                if s["text"] == "100000" {
                    capacity = shown(&mut h, &format!("goal-{id}"));
                    assert!(!shown(&mut h, &format!("fact-{id}")));
                } else {
                    actual.0 = s["text"] == "all" && shown(&mut h, &format!("goal-{id}"));
                }
            } else if s["text"] == "UTF-8 CSV" {
                actual.1 = shown(&mut h, &format!("fact-{id}"));
            } else {
                assert_eq!(s["limits"], "仅有权的匹配订单");
                last = format!("fact-{id}");
                actual.2 = s["text"] == "all" && shown(&mut h, &last);
            }
        }
        let observed = matches!(i, 0 | 2 | 4 | 8);
        assert_eq!(capacity, i >= 7);
        assert_eq!(actual, (true, true, observed));
        if !observed {
            assert!(!shown(&mut h, &last));
        }
    }
    assert!(h.fake.saw_call_with(
        GET,
        &json!({"request":{"action":"history","version":frames[3]["page"]["previous"]}})
    ));
}

#[gpui::test]
fn viewing_session_does_not_authorize_until_confirmed_and_can_revoke(cx: &mut TestAppContext) {
    const BIND: &str = "knowledge/binding/set";
    let stamp = json!({"version":"v1","effective_hash":"hash"});
    let page = reply(
        json!({"state":"current","stamp":stamp,"catalog":{"nodes":{"n":{"title":"范围"}},"sentences":{"a":{"node":"n","text":"跨页","proof":{"evidence":"e"},"origins":[{"reference":"doc"}]}}}}),
    );
    let grant = json!({"specId":"s","primary":"n","references":[],"stamp":stamp,"sentences":["a"],"sources":["doc","e"],"budgetBytes":8192});
    let sc = scene().reply(GET, page).reply_seq(
        "knowledge/binding/get",
        vec![
            json!({"revision":0,"receiver":"r"}),
            json!({"revision":1,"receiver":"r","bound":true,"grant":grant}),
            json!({"revision":2,"receiver":"r","bound":false}),
        ],
    );
    let mut h = open(cx, sc);
    h.vcx.update(|_, cx| {
        h.view.update(cx, |view, cx| {
            view.selected = Some("chat".into());
            cx.notify();
        })
    });
    h.park();
    click(&mut h, "node-n");
    click(&mut h, "bind-open");
    assert!(!h.fake.saw_call(BIND));
    click(&mut h, "bind-confirm");
    assert!(h.fake.saw_call_with(
        BIND,
        &json!({"sessionId":"chat","projectId":"default","baseline":0,"receiver":"r","grant":grant})
    ));
    click(&mut h, "bind-clear");
    assert!(h
        .fake
        .saw_call_with(BIND, &json!({"sessionId":"chat","baseline":1,"grant":null})));
    assert!(!shown(&mut h, "bind-clear"));
}
