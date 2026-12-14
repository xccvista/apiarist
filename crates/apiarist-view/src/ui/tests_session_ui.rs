//! 会话 tab 设计符合性用例（无头真实视图）。
//!
//! 设计基准：`docs/design/apiarist-ui-prototype.html`（会话列 2054–2062、头部 2870–2880、
//! composer 2076–2091、空态 2077/2959）。核对口径沿用 r3 细粒度报告与
//! `session-tab-gap-checklist.md` 的已修复裁定；每条用例对应清单里的一个可观测点。
//!
//! ⚠️ 不要写 `use gpui_kit::*;` 或 `use crate::ui::*;`（glob 的 `test` 宏会顶掉 `#[test]`）。

use gpui::TestAppContext;
use serde_json::json;

use crate::shell;
use crate::ui::tests_harness::{Scene, UiHarness};

/// 会话列默认结构（清单 #3 / #4 / #8 / #11 / #13 对应的骨架）。
#[gpui::test]
fn session_sidebar_renders_core_elements(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();

    // 新建按钮 / 四枚筛选 chip / 三档排序 chip / 两行会话 + 行内结束按钮。
    // `Button` 组件现在也透传 `.debug_selector()`（Wave A 已打通），行内 `×`
    // 与筛选/排序 chips 同样可寻址——旧注释说的「不可寻址」已不成立。
    for selector in [
        "new-session",
        "session-filter-all",
        "session-filter-input",
        "session-filter-working",
        "session-filter-idle",
        "session-sort-active",
        "session-sort-name",
        "session-sort-assets",
        "session-s1",
        "session-s2",
        "session-end-s1",
    ] {
        assert!(
            h.bounds_of(selector).is_some(),
            "会话列缺少元素：{selector}"
        );
    }
    h.dump(
        "ui-session-sidebar",
        &["new-session", "session-s1", "session-end-s1"],
    );
}

/// #13 会话列空态：搜索一个不存在的会话名，列表行应全部消失（空态文案是纯展示，
/// 未登记 selector，以观测文件留证）。
#[gpui::test]
fn session_search_no_match_hides_rows(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    h.click("session-s1");
    h.park();
    assert!(h.bounds_of("session-s1").is_some(), "前置：会话行应可见");

    // 真键入（`session-search` 已登记 selector）：从输入框敲进去才验得到
    // 「键入 → 过滤」这条链路，直接写 search_state 会绕过 on_input 订阅。
    h.type_text("session-search", "不存在的会话名");
    h.park();
    assert!(
        h.bounds_of("session-s1").is_none(),
        "搜索未生效，会话行仍在"
    );
    h.dump("ui-session-empty-hint", &["session-filter-all"]);
}

/// #36 / 原型 2085：授权三档在 composer 配置栏内，点档即走 `session/auth_mode`，
/// 内核回包后才改本地档位（回包不忠实就不能算验过）。三档按钮已登记
/// `auth-mode-{mode}`，这里真点击并断言 RPC 入参，不再从实体入口绕过去。
#[gpui::test]
fn composer_auth_mode_switch_calls_rpc(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    h.click("session-s1");
    h.park();
    for mode in ["confirm", "memory", "auto"] {
        assert!(
            h.bounds_of(&format!("auth-mode-{mode}")).is_some(),
            "composer 配置栏缺少授权档位：{mode}"
        );
    }
    assert!(
        h.bounds_of("auth-mode-boundary").is_some(),
        "授权档位旁应有安全边界说明入口"
    );

    h.click("auth-mode-confirm");
    h.park();
    assert!(
        h.fake.saw_call_with(
            "session/auth_mode",
            &json!({"sessionId": "s1", "mode": "confirm"})
        ),
        "点「确认」应带当前会话 id 发 RPC，实收 {:?}",
        h.fake.rpc_methods()
    );
    assert_eq!(
        h.state_snapshot()["status"],
        json!("authMode: confirm"),
        "内核确认后要给出可见反馈"
    );
    let mode = {
        let view = h.view.clone();
        h.vcx.update(|_, cx| view.read(cx).auth_mode.clone())
    };
    assert_eq!(mode, "confirm");

    // 再点一档：必须按**新档位**再发一次，而不是把本地值改了就不发（否则内核侧档位与界面不一致）。
    h.click("auth-mode-auto");
    h.park();
    assert!(
        h.fake.saw_call_with(
            "session/auth_mode",
            &json!({"sessionId": "s1", "mode": "auto"})
        ),
        "点「自动」应再发一次 RPC，实收 {:?}",
        h.fake.rpc_methods()
    );
    h.dump("ui-auth-mode", &["composer-send"]);
}

/// 头部结构（#17 / #23 / #25 / #26 / #28 / #30）：选中会话后，
/// 模型 pill / 目录 pill / Spec pill / 改动 pill / 临时资产 pill / 结束会话同屏渲染，
/// 且文案口径正确（#26：无待审目录时说「改动已确认」而不是「未确认改动 0」）。
#[gpui::test]
fn session_header_renders_pills_after_select(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    h.click("session-s1");
    h.park();

    for selector in [
        "chat-rename",
        "chat-model-pill",
        "chat-dir-pill",
        "chat-spec-pill",
        "chat-changes-pill",
        "chat-scratch-pill",
        "apiarist-end-session",
    ] {
        assert!(
            h.bounds_of(selector).is_some(),
            "选中会话后头部缺少 pill：{selector}"
        );
    }

    let view = h.view.clone();
    h.vcx.update(|_, cx| {
        let v = view.read(cx);
        assert_eq!(v.selected.as_deref(), Some("s1"));
        // #26：无待审目录时改动 pill 改口「改动已确认」（原型 2877 的 ok 分支）。
        assert_eq!(
            v.pending_changes_text(),
            "改动已确认",
            "改动 pill 口径不符（#26/#27）"
        );
        // 头部待授权计数只数当前会话（changes.rs 的注释口径）。
        assert_eq!(v.pending_auth_text(), "待授权 0");
    });
    h.dump(
        "ui-session-header",
        &["session-s1", "composer-input", "composer-send"],
    );
}

/// 页内三 tab（结构偏移 #131）：点 `session-tab-{key}` 切 `session_tab` 并拉对应数据。
#[gpui::test]
fn session_tab_switch_updates_state(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    h.click("session-s1");
    h.park();
    assert_eq!(h.state_snapshot()["session_tab"], json!("messages"));

    for (tab, expected) in [
        ("changes", "changes"),
        ("logs", "logs"),
        ("messages", "messages"),
    ] {
        let selector = format!("session-tab-{tab}");
        assert!(
            h.bounds_of(&selector).is_some(),
            "页内 tab 未渲染：{selector}"
        );
        h.click(&selector);
        h.park();
        assert_eq!(
            h.state_snapshot()["session_tab"],
            json!(expected),
            "点 {selector} 后 session_tab 应为 {expected}"
        );
        h.dump(&format!("ui-session-tab-{tab}"), &["composer-input"]);
    }
}

/// 流式期间 #41/#39：运行提示条出现、按钮变「插话」、停止按钮可点。
/// selector 已登记（`composer-stop`），断言渲染 + RPC 穿透。
#[gpui::test]
fn streaming_shows_stop_and_busy_state(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    h.click("session-s1");
    h.park();

    // 首次发送触发探活（已知产品行为），第二次才真正发出。
    h.type_text("composer-input", "干活");
    h.click("composer-send");
    h.park();
    h.fake.begin_hold("session/prompt");
    h.click("composer-send");
    h.park();
    assert!(h.fake.saw_call("session/prompt"));

    let view = h.view.clone();
    h.vcx.update(|_, cx| {
        let v = view.read(cx);
        assert!(v.busy, "busy 应为真（当前会话运行中）");
        assert!(v.selected_running(), "selected_running 应为真");
    });
    assert!(
        h.bounds_of("composer-stop").is_some(),
        "运行中应渲染停止按钮"
    );
    h.dump(
        "ui-busy-running",
        &["composer-stop", "composer-send", "streaming-text"],
    );

    h.fake.release("session/prompt");
    h.park();
    assert!(
        h.bounds_of("composer-stop").is_none(),
        "结束后停止按钮应消失"
    );
}

/// #12 / #29：会话列与检查器的折叠入口——折叠后恢复入口独立存在，
/// 不会「藏了就找不回来」（原型 2870 的 hamburger 语义）。
#[gpui::test]
fn sidebar_and_inspector_collapse_roundtrip(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    h.click("session-s1");
    h.park();

    // 折叠会话列：入口已登记 `apiarist-sess-col-collapse`，真点击后用会话行的
    // 消失/恢复验证折叠语义——恢复入口 `apiarist-sess-col-expand` 是独立窄条，
    // 折叠态下必须能点到（否则「藏了就找不回来」）。
    h.click("apiarist-sess-col-collapse");
    h.park();
    let collapsed = {
        let view = h.view.clone();
        h.vcx
            .update(|_, cx| view.read(cx).overlay.sess_col_collapsed)
    };
    assert!(collapsed, "会话列应进入折叠态");
    assert!(h.bounds_of("session-s1").is_none(), "折叠后会话行不应渲染");
    h.dump("ui-sess-col-collapsed", &["apiarist-sess-col-expand"]);

    h.click("apiarist-sess-col-expand");
    h.park();
    assert!(h.bounds_of("session-s1").is_some(), "展开后会话行应回来");

    // 检查器折叠开关 #29：折叠只影响检查器本身，不得改变一级视图。
    let view = h.view.clone();
    h.click("apiarist-insp-collapse");
    h.park();
    h.vcx.update(|_, cx| {
        let v = view.read(cx);
        assert!(v.overlay.insp_collapsed, "检查器应进入折叠态");
        assert!(
            v.view == shell::View::Sessions,
            "折叠检查器不应改变一级视图"
        );
    });
    assert!(
        h.bounds_of("apiarist-insp-expand").is_some(),
        "折叠后应给出独立的展开入口"
    );
    h.click("apiarist-insp-expand");
    h.park();
    h.vcx.update(|_, cx| {
        assert!(!view.read(cx).overlay.insp_collapsed, "展开后应回到展开态");
    });
}
