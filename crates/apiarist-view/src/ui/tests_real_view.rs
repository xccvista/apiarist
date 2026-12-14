//! 真实 `ApiaristView` 的无头 UI 测试（`harness` 基座版）。
//!
//! 与 `shell/ui_tests.rs`、`ui/tests_composer_ime.rs` 的区别：那两个渲染的是**影子视图**
//! （`Harness` / `ComposerHarness` 把生产渲染分支复刻一遍），本文件渲染的是**生产实体本身**。
//!
//! 建窗、数据目录隔离、动作与观测全部走 [`crate::ui::tests_harness`]；
//! 场景化脚本（模型可读写的 JSON）见 `ui/tests_scenario.rs`。
//!
//! ⚠️ 不要在本文件写 `use gpui_kit::*;` 或 `use crate::ui::*;`：glob 会带进 gpui-kit
//! 自己的 `test` 宏，把内置 `#[test]` 顶掉（`shell/tests.rs` 已踩过）。

use gpui::{px, TestAppContext};
use serde_json::json;

use crate::shell;
use crate::ui::test_selectors as sel;
use crate::ui::tests_harness::{Scene, UiHarness};

/// 真实 `ApiaristView` 建得起来、渲染得出 rail，且初始是「内核未连接」态。
#[gpui::test]
fn real_view_renders_rail_before_kernel_connects(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::new());
    h.redraw();
    assert!(h.bounds_of(sel::TITLEBAR).is_some(), "标题栏未渲染");
    for rail in [
        sel::RAIL_CHAT,
        "rail-industry",
        "rail-assets",
        "rail-settings",
    ] {
        assert!(h.bounds_of(rail).is_some(), "rail 入口未渲染：{rail}");
    }

    // 构造期默认是「连接内核中…」且未连接。
    // 停机遮罩上的按钮没有登记 selector，从实体状态断言，不去赌渲染树。
    let view = h.view.clone();
    h.vcx.update(|_, cx| {
        let v = view.read(cx);
        assert!(!v.connected, "未收 Ready 前 connected 应为假");
        assert_eq!(v.status, "连接内核中…");
    });
}

/// 收到 `KernelEvent::Ready` 后，交互真的穿透到内核调用面。
///
/// 这是本文件的核心断言：事件 → 视图状态 → RPC 方法名，三段都验。
#[gpui::test]
fn ready_event_drives_real_rpc_calls(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::new());
    h.emit_ready();
    h.park();

    for expected in ["session/list", "project/list", "events/since"] {
        assert!(
            h.fake.saw_call(expected),
            "缺少 RPC {expected}，实际到达：{:?}",
            h.fake.rpc_methods()
        );
    }

    // `status` 会被后续的空库自动建会话流程覆写，只断言它离开了构造期初值。
    let view = h.view.clone();
    h.vcx.update(|_, cx| {
        let v = view.read(cx);
        assert!(v.connected, "Ready 后 connected 应为真");
        assert_ne!(v.status, "连接内核中…", "状态文案应已被内核事件改写");
    });
}

/// 无文档 tab 打开时，文档区空壳必须零高度，不得挤占消息区。
///
/// 回归背景：`render_sessions_doc_pane` 的外层包装带 `flex_1`，消息区同样带
/// `flex_1`。空态守卫补上之前，两者均分剩余纵向空间——默认态（没打开任何
/// 文档）消息区上方会出现一块无内容、无交互的空白（1010px 高的窗口主体上
/// 实测 361.5px）。阈值取 8px 只容忍亚像素舍入：缺陷值是它的 45 倍，甄别力有余。
#[gpui::test]
fn empty_docpane_must_not_squeeze_message_area(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    h.click("session-s1");
    h.park();

    let Some(tabs) = h.bounds_of("session-tab-messages") else {
        panic!("前置失败：会话页签栏未渲染");
    };
    let Some(msgs) = h.bounds_of("apiarist-message-scroll") else {
        panic!("前置失败：消息区未渲染");
    };
    // 页签栏与消息区应当相邻（空文档区零高度），中间不得夹空白带。
    let gap = msgs.origin.y - (tabs.origin.y + tabs.size.height);
    assert!(
        gap <= px(8.0),
        "空文档区在挤占消息区：页签栏底到消息区顶有 {gap:?} 空白（tabs={tabs:?}，msgs={msgs:?}）"
    );
}

/// 从资产详情「在新 tab 打开」文档后，会话视图必须渲染出该文档 tab。
///
/// 与上一条互为镜像：空态守卫只允许在「没有任何文档 tab」时收起文档区，
/// 打开 tab 的正常路径必须原样工作。驱动走真实 UI 链路
/// （rail-assets → 选中资产行 → asset-open-doc-tab → rail-chat），
/// 不直接改实体状态。
#[gpui::test]
fn open_doc_tab_from_asset_renders_doc_tab_bar(cx: &mut TestAppContext) {
    let asset = json!({ "id": "a1", "name": "scratch.md", "kind": "scratch",
                        "state": "scratch", "size": 120,
                        "path": "/tmp/apiarist-harness-w1/a1.md", "ref_count": 1,
                        "session_id": "s1" });
    let scene = Scene::new()
        .reply(
            "project/list",
            json!({ "projects": [{ "id": "p1", "name": "P1",
                                   "path": "/tmp/apiarist-harness-w1", "current": true }],
                    "activeProjectId": "p1" }),
        )
        .reply(
            "asset/list",
            json!({ "assets": [asset],
                                     "stats": { "scratch": 1, "artifact": 0, "archived": 0 } }),
        )
        // 资产详情面板只认 `asset/get` 回包的 `detail` 字段（load_assets），
        // 「在新 tab 打开」按钮挂在详情里——不登记这条响应按钮根本不会渲染。
        .reply(
            "asset/get",
            json!({ "detail": { "asset": asset, "refs": [],
                                                "events": [], "delete_condition": "手动删除" } }),
        );
    let mut h = UiHarness::open(cx, scene);
    h.emit_ready();
    h.park();
    h.click("rail-assets");
    h.park();
    h.click("asset-row-a1");
    h.park();
    h.click("asset-open-doc-tab");
    h.park();
    h.click("rail-chat");
    h.park();
    assert!(
        h.bounds_of("doc-tab-a1").is_some(),
        "从资产打开文档 tab 后回会话视图，应渲染 doc-tab-a1 页签；实际 RPC：{:?}",
        h.fake.rpc_methods()
    );
}

/// 点 rail 切换一级视图：走的是生产 `set_view`，不是测试自己拼的分支。
#[gpui::test]
fn rail_click_switches_real_view(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::new());
    let view = h.view.clone();
    h.vcx
        .update(|_, cx| assert_eq!(view.read(cx).view, shell::View::Sessions));

    h.click("rail-industry");
    h.park();

    h.vcx
        .update(|_, cx| assert_eq!(view.read(cx).view, shell::View::Industry));
}

/// 预载一条 markdown 重内容的 assistant 消息（标题/列表/嵌套/引用/围栏/
/// 表格/分隔线/删除线/图片全谱），渲染必须完整走通不 panic。
///
/// 保真度边界：无头层没有元素快照通道，断言只能到「气泡存在」这一层；
/// 块级语义的正确性由 `ui/markdown/tests/` 的纯函数用例承担。
#[gpui::test]
fn markdown_heavy_assistant_message_renders_bubble(cx: &mut TestAppContext) {
    let content = r#"## 标题

正文含**粗体**、`代码`与[链接](http://u)。

- 项目一
- 项目二
  - 嵌套项

> 引用内容

```rust
fn main() {
    println!("hello");
}
```

| 列A | 列B |
|-----|-----|
| 1   | 2   |

---

*斜体* ~~删除~~

![图片](http://img)
"#;
    let mut h = UiHarness::open(cx, markdown_session_scene(content));
    h.emit_ready();
    h.park();
    h.click("session-s1");
    h.park();

    assert!(
        h.bounds_of("msg-db-2").is_some(),
        "markdown 重内容的 assistant 气泡未渲染；实际 RPC：{:?}",
        h.fake.rpc_methods()
    );
}

/// 用户气泡走纯文本路径：渲染走通即可（逐字显示属渲染树事实，
/// 无头层无快照通道，不做臆断言；代码分支由 `kind == User` 守卫）。
#[gpui::test]
fn user_message_with_markdown_symbols_renders_bubble(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, markdown_session_scene("**用户原样** `文本`"));
    h.emit_ready();
    h.park();
    h.click("session-s1");
    h.park();

    assert!(
        h.bounds_of("msg-db-1").is_some(),
        "用户气泡未渲染；实际 RPC：{:?}",
        h.fake.rpc_methods()
    );
}

/// 流式中间态可能带未闭合围栏 / 半截粗体：markdown 解析必须收敛不 panic，
/// 流式气泡照常渲染。
#[gpui::test]
fn streaming_markdown_fragment_renders_without_panic(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, markdown_session_scene("占位"));
    h.emit_ready();
    h.park();
    h.click("session-s1");
    h.park();

    h.notify(
        "session/update",
        json!({ "sessionId": "s1", "delta": { "text": "```rust\nfn x() {\n**半截" } }),
    );
    h.park();

    assert!(
        h.bounds_of(sel::STREAMING_TEXT).is_some(),
        "流式 markdown 片段未渲染出 streaming-text 气泡"
    );
}

/// markdown 用例专用场景：会话列表 + 指定正文的 `session/load` 回包。
fn markdown_session_scene(assistant_content: &str) -> Scene {
    Scene::new()
        .reply(
            "_apiarist/model/list",
            json!({"endpoints": [
                {"id": "ep1", "name": "本地", "is_default": true, "models": ["m1"]}
            ]}),
        )
        .reply(
            "_apiarist/model/check",
            json!({"online": true, "latencyMs": 3}),
        )
        .reply(
            "session/list",
            json!({"sessions": [
                {"id": "s1", "name": "会话一", "status": "active",
                 "working_dir": "/tmp/apiarist-harness-w1", "unread_count": 0},
                {"id": "s2", "name": "会话二", "status": "active", "unread_count": 0}
            ]}),
        )
        .reply(
            "session/load",
            json!({
                "session": {"working_dir": "/tmp/apiarist-harness-w1"},
                "messages": [
                    {"id": 1, "role": "user", "content": "**用户原样** `文本`"},
                    {"id": 2, "role": "assistant", "content": assistant_content}
                ]
            }),
        )
}
