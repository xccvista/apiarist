//! 真实内核接入已有目录后，从行业链路往返两个项目。
use super::*;
use std::path::Path;

pub(super) fn exercise(h: &mut UiHarness<'_>, live: &Live, base: &Path, a: &str, sid: &str) {
    let dir = base.join("existing");
    fs::create_dir(&dir).unwrap();
    let sentinel = dir.join("notes.md");
    fs::write(&sentinel, "保留原文").unwrap();
    let b_project = live.rpc("project/create", json!({"name":"existing","rootDir":dir}));
    let b = b_project["project"]["id"].as_str().unwrap();
    let second = live.rpc("session/new", json!({"projectId":b,"workingDir":dir}));
    let other = second["sessionId"].as_str().unwrap();
    let sources = live.rpc("chain/source/list", json!({"projectId":a}));
    let id = sources["items"][0]["id"].as_str().unwrap();
    let key = format!("source-ignore-{id}");
    h.vcx
        .update(|_, cx| h.view.update(cx, |v, cx| v.refresh_projects(cx)));
    h.park();
    h.click("rail-industry");
    h.park();
    if h.bounds_of(&key).is_none() {
        h.click("ind-tab-chain");
        h.park();
    }
    assert!(h.bounds_of(&key).is_some());

    for (pid, expected, visible) in [(b, other, false), (a, sid, true)] {
        h.click("project-pill");
        h.park();
        h.click(&format!("switch-proj-{pid}"));
        h.park();

        assert_eq!(live.rpc("project/list", json!({}))["activeProjectId"], pid);
        assert_eq!(h.state_snapshot()["active_project"], pid);
        assert_eq!(h.state_snapshot()["selected"], expected);
        assert_eq!(h.bounds_of(&key).is_some(), visible);
        h.vcx.update(|_, cx| {
            let v = h.view.read(cx);
            assert_eq!(v.sessions.len(), 1);
            assert_eq!(v.sessions[0].id, expected);
            if !visible {
                assert!(v.kn_specs.is_empty());
                assert!(v.ind_chain.is_none());
            }
        });
    }
    assert_eq!(fs::read_to_string(sentinel).unwrap(), "保留原文");
}
