//! 页面标签守卫用例（T8–T12）：切项目隔离、读取失败与迟到回包、Ctrl+S、dirty 关闭确认、写入持久化。

use super::*;

#[gpui::test]
fn page_switch_and_project_switch_do_not_save_and_isolate_pages(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    open_asset(&mut h, "a1");
    h.click("page-tab-workspace");
    h.park();
    h.click("page-tab-file-a1");
    h.park();
    assert_no_write_rpc(&h);

    switch_project(&mut h, "p2");
    assert_eq!(h.state_snapshot()["active_project"], "p2");
    assert_eq!(active_file(&mut h), None, "切项目后不显示上一项目的文件页");
    assert_eq!(page_ids(&mut h, "p2"), vec![WORKSPACE_ID.to_string()]);
    assert!(h.bounds_of("page-tab-file-a1").is_none());
    assert!(h.bounds_of("page-file-body").is_none());
    assert_no_write_rpc(&h);
}

#[gpui::test]
fn read_failure_shows_kernel_error_without_fallback_to_disk(cx: &mut TestAppContext) {
    let sc = Scene::new()
        .reply("project/list", projects("p1"))
        .reply("asset/list", assets())
        .reply_when(
            "asset/get",
            json!({ "assetId": "a1" }),
            asset_detail("a1", "notes.md"),
        )
        .fail("asset/read", "非文本资产不支持读取");
    let mut h = UiHarness::open(cx, sc);
    h.emit_ready();
    h.park();
    open_asset(&mut h, "a1");

    assert!(
        h.bounds_of("page-file-error-a1").is_some(),
        "读取失败应显示内核中文错误"
    );
    let err = h.vcx.update(|_, cx| {
        let v = h.view.read(cx);
        v.pages.error("p1", "a1").map(str::to_string)
    });
    assert_eq!(err.as_deref(), Some("非文本资产不支持读取"));
    let has_body = h.vcx.update(|_, cx| {
        let v = h.view.read(cx);
        v.pages.body("p1", "a1").is_some()
    });
    assert!(!has_body, "失败时不得回落直接读盘");
}

#[gpui::test]
fn late_read_reply_for_closed_or_other_project_page_is_dropped(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    h.fake.begin_hold("asset/read");
    open_asset(&mut h, "a1");
    assert_eq!(active_file(&mut h).as_deref(), Some("a1"));

    h.click("page-tab-workspace");
    h.park();
    h.click("page-tab-close-a1");
    h.park();
    assert!(h.bounds_of("page-tab-file-a1").is_none());

    open_asset(&mut h, "a2");
    assert_eq!(active_file(&mut h).as_deref(), Some("a2"));
    h.fake.release("asset/read");
    h.park();
    let late_dropped = h.vcx.update(|_, cx| {
        let v = h.view.read(cx);
        v.pages.body("p1", "a1").is_none()
    });
    assert!(late_dropped, "已关闭页的迟到回包必须丢弃");
    let active_content = h.vcx.update(|_, cx| {
        let v = h.view.read(cx);
        v.pages.body("p1", "a2").map(|b| b.content.clone())
    });
    assert_eq!(
        active_content.as_deref(),
        Some("a2 正文"),
        "迟到回包不得覆盖当前页正文"
    );
}

#[gpui::test]
fn ctrl_s_on_read_only_file_page_does_not_save_and_inactive_page_ignores_it(
    cx: &mut TestAppContext,
) {
    let mut h = ready(cx);
    open_asset(&mut h, "a1");
    h.press("ctrl-s");
    h.park();
    assert!(
        !h.fake.saw_call("asset/save"),
        "只读文件页不得发 asset/save"
    );
    assert_eq!(
        h.state_snapshot()["notice"].as_str(),
        Some("只读文件页：未发送保存")
    );

    h.vcx
        .update(|_, cx| h.view.update(cx, |v, _| v.notice = None));
    h.click("page-tab-workspace");
    h.park();
    h.press("ctrl-s");
    h.park();
    assert!(!h.fake.saw_call("asset/save"));
    assert!(
        h.state_snapshot()["notice"].is_null(),
        "非激活文件页不响应 Ctrl+S"
    );
}

#[gpui::test]
fn dirty_page_close_requires_confirm_keep_and_discard(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    open_asset(&mut h, "a1");
    h.click("page-tab-workspace");
    h.park();
    open_asset(&mut h, "a2");
    h.vcx.update(|_, cx| {
        h.view.update(cx, |v, _| {
            if let Some(p) = v
                .pages
                .project_mut("p1")
                .pages
                .iter_mut()
                .find(|p| p.id == format!("{FILE_ID_PREFIX}a2"))
            {
                p.dirty = true;
            }
        });
    });
    h.park();

    h.click("page-tab-close-a2");
    h.park();
    assert!(h.bounds_of("page-close-confirm").is_some());
    assert!(h.bounds_of("page-tab-file-a2").is_some());
    assert_eq!(active_file(&mut h).as_deref(), Some("a2"));

    h.click("page-close-confirm-keep");
    h.park();
    assert!(h.bounds_of("page-close-confirm").is_none());
    assert!(h.bounds_of("page-tab-file-a2").is_some());
    assert_eq!(active_file(&mut h).as_deref(), Some("a2"));

    h.click("page-tab-close-a2");
    h.park();
    h.click("page-close-confirm-discard");
    h.park();
    assert!(h.bounds_of("page-close-confirm").is_none());
    assert!(h.bounds_of("page-tab-file-a2").is_none());
    assert_eq!(active_file(&mut h).as_deref(), Some("a1"));
    assert_no_write_rpc(&h);
}

#[gpui::test]
fn persist_composes_v2_pages_and_writable_false_skips_disk(cx: &mut TestAppContext) {
    let mut h = ready(cx);
    open_asset(&mut h, "a1");
    let writable = h.vcx.update(|_, cx| h.view.read(cx).view_state_writable);
    assert!(!writable, "无头夹具必须关闭写盘");

    let exported = h.vcx.update(|_, cx| {
        let v = h.view.read(cx);
        v.pages.export_pages(&v.active_project)
    });
    let p1 = exported.get("p1").expect("当前项目页面集必须被组装");
    assert_eq!(p1.active_page, format!("{FILE_ID_PREFIX}a1"));
    let file_page = p1
        .pages
        .iter()
        .find(|p| p.id == format!("{FILE_ID_PREFIX}a1"))
        .expect("文件页必须在页面集中");
    assert_eq!(file_page.kind, PageKind::File);
    assert_eq!(file_page.asset_id.as_deref(), Some("a1"));
    assert_eq!(file_page.path, "/tmp/a1.md");
    assert_eq!(file_page.content_hash, "hash-a1");

    let state = crate::view_state::ViewState {
        pages: exported,
        ..Default::default()
    };
    let encoded: Value =
        serde_json::from_str(&crate::view_state::encode(&state)).expect("视图态应可编码");
    assert_eq!(encoded["version"], 2);
    assert_eq!(encoded["pages"]["p1"]["activePage"], "file:a1");

    let path = crate::view_state::state_path(&apiarist_core::paths::data_dir());
    let before = std::fs::read(&path).ok();
    h.vcx
        .update(|_, cx| h.view.update(cx, |v, _| v.persist_view_state()));
    let after = std::fs::read(&path).ok();
    assert_eq!(before, after, "view_state_writable=false 时不得写盘");
}
