//! V2-03 / V2-08 · O25 页面标签与文件页视图（无头真实视图用例 T4–T7）。
//!
//! 设计基准：`docs/design/v2-03-page-tabs-view-card.md` §8。
//! ⚠️ 不要写 `use crate::ui::*;`（glob 的 `test` 宏会顶掉 `#[test]`）。

use gpui::TestAppContext;
use serde_json::{json, Value};

use crate::ui::tests_harness::{Scene, UiHarness};
use crate::ui::types::{FILE_ID_PREFIX, WORKSPACE_ID};
use crate::view_state::PageKind;

fn projects(active: &str) -> Value {
    json!({
        "projects": [
            { "id": "p1", "name": "P1" },
            { "id": "p2", "name": "P2" }
        ],
        "activeProjectId": active
    })
}

fn assets() -> Value {
    json!({
        "assets": [
            { "id": "a1", "name": "notes.md", "kind": "artifact", "state": "artifact",
              "size": 12, "path": "/tmp/a1.md", "ref_count": 0, "session_id": "s1" },
            { "id": "a2", "name": "other.md", "kind": "artifact", "state": "artifact",
              "size": 14, "path": "/tmp/a2.md", "ref_count": 0, "session_id": "s1" }
        ],
        "stats": { "scratch": 0, "artifact": 2, "archived": 0 }
    })
}

fn read_reply(asset: &str, path: &str, content: &str) -> Value {
    json!({
        "assetId": asset,
        "path": path,
        "content": content,
        "contentHash": format!("hash-{asset}"),
        "updatedAt": 1790000000000i64
    })
}

fn asset_detail(asset: &str, name: &str) -> Value {
    json!({
        "detail": {
            "asset": { "id": asset, "name": name, "kind": "artifact", "state": "artifact", "purpose": "测试" },
            "refs": [],
            "events": [],
            "delete_condition": "无引用时可删除"
        }
    })
}

fn scene() -> Scene {
    Scene::new()
        .reply("project/list", projects("p1"))
        .reply("asset/list", assets())
        .reply_when(
            "asset/get",
            json!({ "assetId": "a1" }),
            asset_detail("a1", "notes.md"),
        )
        .reply_when(
            "asset/get",
            json!({ "assetId": "a2" }),
            asset_detail("a2", "other.md"),
        )
        .reply_when(
            "asset/read",
            json!({ "assetId": "a1" }),
            read_reply("a1", "/tmp/a1.md", "a1 正文"),
        )
        .reply_when(
            "asset/read",
            json!({ "assetId": "a2" }),
            read_reply("a2", "/tmp/a2.md", "a2 正文"),
        )
}

fn ready(cx: &mut TestAppContext) -> UiHarness<'_> {
    let mut h = UiHarness::open(cx, scene());
    h.emit_ready();
    h.park();
    h
}

fn open_asset(h: &mut UiHarness<'_>, asset: &str) {
    if h.bounds_of("asset-row-a1").is_none() {
        h.click("rail-assets");
        h.park();
    }
    let selected: Vec<String> = h
        .vcx
        .update(|_, cx| h.view.read(cx).asset_selected.iter().cloned().collect());
    for id in selected.iter().filter(|id| id.as_str() != asset) {
        h.click(&format!("asset-row-{id}"));
        h.park();
    }
    if !selected.iter().any(|id| id == asset) {
        h.click(&format!("asset-row-{asset}"));
        h.park();
    }
    h.click("asset-open-page");
    h.park();
}

fn active_file(h: &mut UiHarness<'_>) -> Option<String> {
    h.vcx.update(|_, cx| {
        let v = h.view.read(cx);
        v.pages.active_file_asset(&v.active_project)
    })
}

fn active_page(h: &mut UiHarness<'_>) -> String {
    h.vcx.update(|_, cx| {
        let v = h.view.read(cx);
        v.pages.active_page_id(&v.active_project)
    })
}

fn page_ids(h: &mut UiHarness<'_>, project: &str) -> Vec<String> {
    h.vcx.update(|_, cx| {
        let v = h.view.read(cx);
        v.pages
            .snapshot(project)
            .pages
            .iter()
            .map(|p| p.id.clone())
            .collect()
    })
}

fn assert_no_write_rpc(h: &UiHarness<'_>) {
    let methods = h.fake.rpc_methods();
    for m in ["asset/save", "asset/update", "session/prompt"] {
        assert!(
            !methods.iter().any(|x| x == m),
            "页面操作不应发出写 RPC {m}，实际：{methods:?}"
        );
    }
}

fn switch_project(h: &mut UiHarness<'_>, id: &str) {
    h.click("project-pill");
    h.park();
    h.fake.set_reply("project/list", projects(id));
    h.click(&format!("switch-proj-{id}"));
    h.park();
}

#[gpui::test]
fn workspace_and_file_page_render_with_kernel_read_content(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    assert!(h.bounds_of("page-bar").is_some(), "进入项目应显示 page-bar");
    assert!(h.bounds_of("page-tab-workspace").is_some());
    assert!(
        h.bounds_of("page-tab-close-workspace").is_none(),
        "工作台固定不可关闭"
    );

    open_asset(&mut h, "a1");
    assert!(h
        .fake
        .saw_call_with("asset/read", &json!({ "assetId": "a1" })));
    assert_eq!(active_file(&mut h).as_deref(), Some("a1"));
    let body = h.vcx.update(|_, cx| {
        let v = h.view.read(cx);
        v.pages
            .body("p1", "a1")
            .map(|b| (b.path.clone(), b.content.clone(), b.content_hash.clone()))
    });
    assert_eq!(
        body,
        Some((
            "/tmp/a1.md".to_string(),
            "a1 正文".to_string(),
            "hash-a1".to_string()
        )),
        "正文必须来自假内核 asset/read 回包（/tmp/a1.md 并不存在）"
    );
    assert!(h.bounds_of("page-tab-file-a1").is_some());
    assert!(h.bounds_of("page-tab-close-a1").is_some());
    assert!(h.bounds_of("page-file-body").is_some());
}

#[gpui::test]
fn reopening_same_asset_activates_existing_page_and_other_assets_get_new_pages(
    cx: &mut TestAppContext,
) {
    let mut h = ready(cx);
    open_asset(&mut h, "a1");
    let a1_id = format!("{FILE_ID_PREFIX}a1");
    assert_eq!(
        page_ids(&mut h, "p1"),
        vec![WORKSPACE_ID.to_string(), a1_id]
    );

    h.click("page-tab-workspace");
    h.park();
    open_asset(&mut h, "a1");
    assert_eq!(
        page_ids(&mut h, "p1"),
        vec![WORKSPACE_ID.to_string(), format!("{FILE_ID_PREFIX}a1")],
        "再次打开同一资产只定位已有页，不新增页"
    );
    assert_eq!(active_page(&mut h), format!("{FILE_ID_PREFIX}a1"));

    h.click("page-tab-workspace");
    h.park();
    open_asset(&mut h, "a2");
    assert_eq!(
        page_ids(&mut h, "p1"),
        vec![
            WORKSPACE_ID.to_string(),
            format!("{FILE_ID_PREFIX}a1"),
            format!("{FILE_ID_PREFIX}a2")
        ],
        "不同资产 id 各自成页"
    );
    assert_eq!(active_file(&mut h).as_deref(), Some("a2"));
}

#[gpui::test]
fn closing_active_file_page_falls_back_and_emits_no_write_rpc(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    open_asset(&mut h, "a1");
    h.click("page-tab-workspace");
    h.park();
    open_asset(&mut h, "a2");
    assert_eq!(active_file(&mut h).as_deref(), Some("a2"));

    h.click("page-tab-close-a2");
    h.park();
    assert_eq!(
        active_file(&mut h).as_deref(),
        Some("a1"),
        "关闭当前页回到上一存活页"
    );

    h.click("page-tab-close-a1");
    h.park();
    assert_eq!(active_page(&mut h), WORKSPACE_ID);
    assert!(h.bounds_of("page-tab-file-a1").is_none());
    assert!(h.bounds_of("page-file-body").is_none());
    assert_no_write_rpc(&h);
}

mod guards;
