use super::*;
const WRITE: &str = "knowledge/reader/change";
fn editor(cx: &mut TestAppContext) -> UiHarness<'_> {
    let nodes = json!({"r":{"title":"根"},"p":{"parent":"r","title":"父"},
        "a":{"parent":"p","title":"同名"},"b":{"parent":"r","title":"同名"},
        "c":{"parent":"r","title":"丙"},"d":{"parent":"r","title":"丁"}});
    let review = reply(json!({"state":"review","revision":7,"key":"op","nodes":nodes}));
    let other = json!({"projectId":"default","specId":"t","page":{"state":"empty"}});
    let mut h = open(
        cx,
        scene()
            .reply(
                "knowledge/summary",
                json!({"summary":{"specs":[{"id":"s"},{"id":"t"}]}}),
            )
            .reply_seq(GET, vec![reply(json!({"state":"empty"})), review, other])
            .reply(WRITE, reply(json!({"state":"changed"}))),
    );
    click(&mut h, "review-open");
    click(&mut h, "shape-open");
    h
}
#[gpui::test]
fn only_distinct_leaves_form_a_split_or_merge(cx: &mut TestAppContext) {
    let mut h = editor(cx);
    for key in [
        "shape-from-r",
        "shape-to-p",
        "shape-preview",
        "shape-confirm",
    ] {
        assert!(!shown(&mut h, key), "不应出现 {key}");
    }
    click(&mut h, "shape-from-a");
    assert!(!shown(&mut h, "shape-to-a"));
    click(&mut h, "shape-to-b");
    assert!(!shown(&mut h, "shape-preview"));
    click(&mut h, "shape-from-c");
    click(&mut h, "shape-to-d");
    assert!(!shown(&mut h, "shape-preview"));
    click(&mut h, "shape-to-d");
    click(&mut h, "shape-preview");
    for key in [
        "shape-from-summary-a",
        "shape-from-summary-c",
        "shape-to-summary-b",
        "shape-confirm",
    ] {
        assert!(shown(&mut h, key), "缺少 {key}");
    }
    assert!(!h.fake.saw_call(WRITE));
    click(&mut h, "shape-confirm");
    assert!(h.fake.saw_call_with(WRITE,&json!({"specId":"s","request":{"action":"change","key":"op","baseline":7,"change":{"Reshape":{"from":["a","c"],"to":["b"]}}}})));
}
#[gpui::test]
fn cancel_or_switch_discards_the_preview_without_writing(cx: &mut TestAppContext) {
    let mut h = editor(cx);
    for attempt in 0..2 {
        for key in ["shape-from-a", "shape-to-c", "shape-to-b", "shape-preview"] {
            click(&mut h, key);
        }
        assert!(shown(&mut h, "shape-confirm"));
        if attempt == 0 {
            click(&mut h, "shape-edit");
            assert!(shown(&mut h, "shape-preview"));
            click(&mut h, "review-back");
            click(&mut h, "shape-open");
            assert!(!shown(&mut h, "shape-preview") && shown(&mut h, "shape-to-a"));
        }
    }
    h.click("kn-spec-t");
    h.park();
    assert!(shown(&mut h, "empty") && !shown(&mut h, "shape-confirm"));
    assert!(!h.fake.saw_call(WRITE));
}
