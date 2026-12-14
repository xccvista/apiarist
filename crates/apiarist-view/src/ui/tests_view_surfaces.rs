//! 结构层守门用例：11 个一级视图「点 X 出现 Y」的最小闭环。
//!
//! 断言两件事：
//! 1. 点 `rail-{key}` 后，根容器 `view-{key}` 真的可寻址（说明渲染的是这个视图，
//!    且它挂了 selector——没挂的节点无头测试既看不到也点不到）；
//! 2. [`survey`] 清单里登记的每个固定 selector 都在该视图的默认态出现。
//!
//! 第 2 条的意义是把「可测性」本身锁住：以后谁把 `.debug_selector()` 删了、
//! 或改名忘了同步清单，这里立刻红，而不是等用例作者现场抓瞎。
//! 落盘的 `target/ui-observations/surface-{key}.json` 同时是设计比对的原始观测。

use crate::ui::tests_harness::reveals::REVEALS;
use crate::ui::tests_harness::survey;
use crate::ui::tests_harness::{Scene, UiHarness};
use gpui::TestAppContext;

/// 「点 X 出现 Y」表：逐条跑 [`survey::REVEALS`]，一次跑完收集所有失败，
/// 这样一轮就能看全哪些交互断了（而不是第一条 panic 就停）。
#[gpui::test]
fn revealed_nodes_open_and_close(cx: &mut TestAppContext) {
    let mut bad: Vec<String> = Vec::new();
    for rv in REVEALS {
        let tag = format!("{}:点 {}", rv.view, rv.trigger);
        let scene = if rv.scene == "session_two" {
            Scene::session_two()
        } else {
            Scene::new()
        };
        let mut h = UiHarness::open(cx, scene);
        h.emit_ready();
        h.park();
        h.click(&format!("rail-{}", rv.view));
        let mut broken = false;
        for step in rv.pre {
            if !h.bounds_of(step).is_some() {
                bad.push(format!("{tag}｜前置 {step} 未渲染"));
                broken = true;
                break;
            }
            h.click(step);
        }
        if broken {
            continue;
        }
        if !h.bounds_of(rv.trigger).is_some() {
            bad.push(format!("{tag}｜触发器未渲染"));
            continue;
        }
        h.click(rv.trigger);
        let obs = h.dump(&format!("reveal-{}", rv.trigger), rv.appears);
        let miss: Vec<&str> = rv
            .appears
            .iter()
            .copied()
            .filter(|sel| !rendered(&obs, sel))
            .collect();
        if !miss.is_empty() {
            bad.push(format!("{tag}｜未出现 {miss:?}"));
            continue;
        }
        if !h.bounds_of(rv.close).is_some() {
            bad.push(format!("{tag}｜收回键 {} 未渲染", rv.close));
            continue;
        }
        h.click(rv.close);
        let after = h.dump(&format!("reveal-{}-closed", rv.trigger), rv.gone);
        let still: Vec<&str> = rv
            .gone
            .iter()
            .copied()
            .filter(|sel| rendered(&after, sel))
            .collect();
        if !still.is_empty() {
            bad.push(format!("{tag}｜点 {} 后 {still:?} 仍在", rv.close));
        }
    }
    assert!(
        bad.is_empty(),
        "以下「点 X 出现 Y」不成立：\n{}",
        bad.join("\n")
    );
}

/// `dump` 返回的是观测 JSON：selector 渲染过就是盒子对象，没渲染过是 null。
fn rendered(obs: &serde_json::Value, name: &str) -> bool {
    obs["selectors"][name].is_object()
}

#[gpui::test]
fn each_rail_view_renders_its_registered_surface(cx: &mut TestAppContext) {
    let mut missing: Vec<String> = Vec::new();
    for key in survey::VIEW_KEYS {
        let mut h = UiHarness::open(cx, Scene::new());
        h.emit_ready();
        h.park();
        h.click(&format!("rail-{key}"));
        let root = format!("view-{key}");
        assert!(
            h.bounds_of(&root).is_some(),
            "点 rail-{key} 后应出现根容器 {root}"
        );
        assert_eq!(
            h.state_snapshot()["view"].as_str().unwrap_or_default(),
            *key,
            "点 rail-{key} 后状态机应切到视图 {key}"
        );
        let names = survey::view_selectors(key);
        let obs = h.dump(&format!("surface-{key}"), names);
        for name in names {
            if !rendered(&obs, name) {
                missing.push(format!("{key}/{name}"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "以下 selector 在视图默认态未渲染（漏挂 debug_selector、名字写错，或该节点本就按条件出现）：{missing:?}"
    );
}

#[gpui::test]
fn chrome_selectors_are_addressable_in_every_view(cx: &mut TestAppContext) {
    let mut missing: Vec<String> = Vec::new();
    for key in survey::VIEW_KEYS {
        let mut h = UiHarness::open(cx, Scene::new());
        h.emit_ready();
        h.park();
        h.click(&format!("rail-{key}"));
        let obs = h.dump(&format!("chrome-{key}"), survey::CHROME);
        for name in survey::CHROME {
            if !rendered(&obs, name) {
                missing.push(format!("{key}/{name}"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "壳层 selector 在这些视图下不可寻址：{missing:?}"
    );
}

#[gpui::test]
fn view_keys_are_unique_and_non_empty(cx: &mut TestAppContext) {
    let _ = cx;
    let mut keys: Vec<&str> = survey::VIEW_KEYS.to_vec();
    keys.sort_unstable();
    assert!(
        keys.windows(2).all(|w| w[0] != w[1]),
        "VIEW_KEYS 出现重复：{keys:?}"
    );
    for key in survey::VIEW_KEYS {
        assert!(
            !survey::view_selectors(key).is_empty(),
            "视图 {key} 没有登记任何 selector"
        );
        let names = survey::view_selectors(key);
        let root = format!("view-{key}");
        assert!(
            names.iter().any(|name| *name == root),
            "视图 {key} 的清单缺根容器 {root}"
        );
    }
}
