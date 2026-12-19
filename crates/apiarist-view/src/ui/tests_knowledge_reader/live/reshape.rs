//! 复用同一内核，RPC 布置旧裁决并模拟另一窗口修改，拆并走真实按钮。
use super::*;
const WRITE: &str = "knowledge/reader/change";
fn preview(h: &mut UiHarness<'_>, from: &[&str], to: &[&str]) {
    press(h, "shape-open");
    for (side, ids) in [("from", from), ("to", to)] {
        for id in ids {
            press(h, &format!("shape-{side}-{id}"));
        }
    }
    press(h, "shape-preview");
    assert!(shown(h, "shape-confirm"));
}

pub(super) fn exercise(
    h: &mut UiHarness<'_>,
    live: &Live,
    project: &str,
    spec: &str,
    root: &str,
    foreign: &str,
) {
    let params = |req: Value| json!({"projectId":project,"specId":spec,"request":req});
    let read = |action: &str| live.rpc(GET, params(json!({"action":action})))["page"].clone();
    let request = |change: Value| {
        let p = read("review");
        params(json!({"action":"change","key":p["key"],"baseline":p["revision"],"change":change}))
    };
    let write = |change: Value| {
        live.rpc(WRITE, request(change))["page"]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let child = |parent: &str, title: &str| {
        write(json!({"Create":{"parent":parent,"title":title,"environment":"demo"}}))
    };
    let parent = child(root, "父");
    let old = child(&parent, "旧");
    let left = child(&parent, "甲");
    let right = child(&parent, "乙");
    let fact = write(
        json!({"Propose":{"node":old,"aspect":"旧","text":"原裁决","value":"原裁决","limits":"","kind":"Goal","draft":false,"replaces":null,"required":[],"alternatives":[],"trace":[]}}),
    );
    write(json!({"Adopt":fact}));
    select(h, spec);
    press(h, "review-open");
    publish(h);
    let published = page(h);
    let version = &published["stamp"]["version"];
    assert_eq!(published["catalog"]["sentences"][&fact]["text"], "原裁决");
    let before = read("review");
    for (bad, reason) in [
        (root, "非根叶节点"),
        (parent.as_str(), "非根叶节点"),
        (foreign, "不在当前需求"),
        (old.as_str(), "不能重复"),
    ] {
        let req = request(json!({"Reshape":{"from":[old],"to":[left,bad]}}));
        let err = live.1.block_on(live.0.call(WRITE, req)).unwrap_err();
        assert!(err.to_string().contains(reason), "{err}");
    }
    assert_eq!(read("review")["revision"], before["revision"]);
    press(h, "review-open");
    preview(h, &[&old], &[&left, &right]);
    let end = child(&parent, "合");
    let changed = read("review");
    press(h, "shape-confirm");
    assert!(page(h)["error"].as_str().unwrap().contains("基线已变化"));
    assert_eq!(read("review")["revision"], changed["revision"]);
    assert!(read("review")["redirects"][&old].is_null());
    press(h, "current-read");
    select(h, spec);
    press(h, "review-open");
    preview(h, &[&old], &[&left, &right]);
    press(h, "shape-confirm");
    let mut branches = [&left, &right];
    branches.sort();
    assert_eq!(page(h)["redirects"][&old], json!(branches));
    assert!(page(h)["nodes"][&old].is_null());
    assert_eq!(read("current")["stamp"]["version"], *version);
    let split = read("prepare");
    let catalog = &split["plan"]["catalog"];
    for id in branches {
        assert!(catalog["nodes"][id].is_object());
    }
    assert!(!catalog["sentences"].to_string().contains("原裁决"));
    preview(h, &[&left, &right], &[&end]);
    press(h, "shape-confirm");
    let after = page(h);
    press(h, "links-open");
    for id in [&old, &left, &right] {
        assert!(shown(h, &format!("route-{id}")));
    }
    for id in branches {
        assert_eq!(after["redirects"][id], json!([end]));
    }
    assert_eq!(after["redirects"][&old], json!(branches));
    press(h, "review-back");
    publish(h);
    let current = page(h);
    assert_ne!(current["stamp"]["version"], *version);
    assert_eq!(current["catalog"]["nodes"][&end]["title"], "合");
    assert!(!current["catalog"]["sentences"]
        .to_string()
        .contains("原裁决"));
    press(h, "older");
    let history = page(h);
    assert_eq!(history["version"], *version);
    assert_eq!(history["catalog"], published["catalog"]);
    assert!(!history["valid"].as_array().unwrap().contains(&json!(fact)));
}
