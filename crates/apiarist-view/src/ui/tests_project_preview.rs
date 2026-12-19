//! V2-01 原生只读预览：显式文件清单、勾选采纳、跳过、项目切换与迟到回包隔离。
use super::tests_harness::{Scene, UiHarness};
use crate::ui::app::project_preview::{PendingPhase, PreviewPhase};
use apiarist_core::project_preview::Preview;
use gpui::TestAppContext;
use serde_json::{json, Value};

mod intake;
mod pending;
mod submit_refresh;

fn projects(id: &str) -> Value {
    json!({"activeProjectId":id,"projects":[{"id":"a","name":"甲","industry":"base"},{"id":"b","name":"乙"}]})
}

fn fixture(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "apiarist-preview-{}-{}-{}",
        std::process::id(),
        tag,
        nanos
    ));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("doc"), b"hello\nworld\n").unwrap();
    std::fs::write(root.join("code"), b"fn main() {}\n").unwrap();
    root
}

fn open_instance(cx: &mut TestAppContext) -> UiHarness<'_> {
    let sc = Scene::new().reply("project/list", projects("a"));
    let mut h = UiHarness::open(cx, sc);
    h.emit_ready();
    h.park();
    for key in ["rail-industry", "ind-tab-instance"] {
        h.click(key);
        h.park();
    }
    h
}

/// 打开行业页项目实例页签（带场景应答），供接入相关用例共用。
fn open_scene<'a>(cx: &'a mut TestAppContext, sc: Scene) -> UiHarness<'a> {
    let mut h = UiHarness::open(cx, sc);
    h.emit_ready();
    h.park();
    for key in ["rail-industry", "ind-tab-instance"] {
        h.click(key);
        h.park();
    }
    h
}

fn fill(h: &mut UiHarness<'_>, root: &std::path::Path, files: &str) {
    let root_text = root.to_string_lossy().to_string();
    let files = files.to_string();
    h.vcx.update(|window, cx| {
        let v = h.view.read(cx);
        let root_input = v.preview.root.clone();
        let files_input = v.preview.files.clone();
        root_input.update(cx, |state, cx| state.set_value(root_text, window, cx));
        files_input.update(cx, |state, cx| state.set_value(files, window, cx));
    });
    h.park();
}

fn wait_phase(h: &mut UiHarness<'_>, done: impl Fn(&PreviewPhase) -> bool) {
    for _ in 0..600 {
        h.park();
        if h.vcx
            .update(|_, cx| done(&h.view.read(cx).preview.flow.phase))
        {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("预览状态未在预期时间内到达");
}

fn wait_completed(h: &mut UiHarness<'_>, method: &str) {
    for _ in 0..600 {
        h.park();
        if h.fake.completed(method) {
            h.park();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("RPC 未在预期时间内完成：{method}");
}

fn wait_pending(h: &mut UiHarness<'_>, done: impl Fn(&PendingPhase) -> bool) {
    for _ in 0..600 {
        h.park();
        if h.vcx
            .update(|_, cx| done(&h.view.read(cx).preview.pending.phase))
        {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("待复核状态未在预期时间内到达");
}

fn analyze(h: &mut UiHarness<'_>, root: &std::path::Path, files: &str) {
    fill(h, root, files);
    h.click("ind-preview-analyze");
    wait_phase(h, |phase| matches!(phase, PreviewPhase::Ready { .. }));
}

#[gpui::test]
fn preview_analysis_adopts_only_checked_files(cx: &mut TestAppContext) {
    let root = fixture("adopt");
    let mut h = open_instance(cx);
    assert!(h.try_selector("ind-preview").is_some());
    analyze(&mut h, &root, "doc\ncode");
    assert!(h.try_selector("ind-preview-item-1").is_some());
    assert!(h.try_selector("ind-preview-item-2").is_some());
    h.click("ind-preview-item-1");
    h.park();
    h.click("ind-preview-recheck");
    wait_phase(&mut h, |phase| {
        matches!(phase, PreviewPhase::Rechecked { .. })
    });
    let paths = h
        .vcx
        .update(|_, cx| match &h.view.read(cx).preview.flow.phase {
            PreviewPhase::Rechecked { paths } => paths.clone(),
            _ => Vec::new(),
        });
    assert_eq!(paths, vec!["code".to_string()]);
    assert!(h.try_selector("ind-preview-item-1").is_none());
    assert!(h.try_selector("ind-preview-recheck").is_none());
    h.click("ind-preview-skip");
    h.park();
    assert!(h
        .vcx
        .update(|_, cx| matches!(h.view.read(cx).preview.flow.phase, PreviewPhase::Skipped)));
    assert!(h.try_selector("ind-preview-status").is_some());
    assert!(!h.fake.saw_call("project/create"));
    assert!(!h.fake.saw_call("project/select"));
}

#[gpui::test]
fn empty_selection_keeps_analysis_ready(cx: &mut TestAppContext) {
    let root = fixture("empty");
    let mut h = open_instance(cx);
    analyze(&mut h, &root, "doc");
    h.click("ind-preview-item-1");
    h.park();
    h.click("ind-preview-recheck");
    h.park();
    assert!(h.try_selector("ind-preview-item-1").is_some());
    let hinted = h
        .vcx
        .update(|_, cx| !h.view.read(cx).preview.flow.hint.is_empty());
    assert!(hinted);
    assert!(h.try_selector("ind-preview-status").is_some());
}

#[gpui::test]
fn skip_discards_analysis_and_stale_response_is_ignored(cx: &mut TestAppContext) {
    let root = fixture("stale");
    let mut h = open_instance(cx);
    analyze(&mut h, &root, "doc");
    h.click("ind-preview-skip");
    h.park();
    assert!(h.try_selector("ind-preview-item-1").is_none());
    h.vcx.update(|_, cx| {
        h.view.update(cx, |v, cx| {
            let stale = v.preview.flow.ticket().saturating_sub(1);
            let preview = Preview::analyze(&root, &["doc".to_string()]).unwrap();
            v.apply_preview_analyzed(stale, Ok(preview), cx);
        });
    });
    h.park();
    assert!(h
        .vcx
        .update(|_, cx| matches!(h.view.read(cx).preview.flow.phase, PreviewPhase::Skipped)));
    assert!(h.try_selector("ind-preview-item-1").is_none());
}

#[gpui::test]
fn switching_project_discards_preview(cx: &mut TestAppContext) {
    let root = fixture("switch");
    let mut h = open_instance(cx);
    analyze(&mut h, &root, "doc");
    h.click("project-pill");
    h.park();
    h.fake.set_reply("project/list", projects("b"));
    h.click("switch-proj-b");
    h.park();
    assert!(h.try_selector("ind-preview-item-1").is_none());
    assert!(h
        .vcx
        .update(|_, cx| matches!(h.view.read(cx).preview.flow.phase, PreviewPhase::Idle)));
}

#[gpui::test]
fn leaving_industry_page_discards_preview(cx: &mut TestAppContext) {
    let root = fixture("leave");
    let mut h = open_instance(cx);
    analyze(&mut h, &root, "doc");
    h.click("rail-chat");
    h.park();
    assert!(h
        .vcx
        .update(|_, cx| matches!(h.view.read(cx).preview.flow.phase, PreviewPhase::Idle)));
    h.click("rail-industry");
    h.park();
    assert!(h.try_selector("ind-preview-item-1").is_none());
}

#[gpui::test]
fn invalid_file_path_surfaces_analysis_error(cx: &mut TestAppContext) {
    let root = fixture("invalid");
    let mut h = open_instance(cx);
    fill(&mut h, &root, "../outside");
    h.click("ind-preview-analyze");
    wait_phase(&mut h, |phase| matches!(phase, PreviewPhase::Failed { .. }));
    assert!(h.try_selector("ind-preview-item-1").is_none());
    assert!(h.try_selector("ind-preview-status").is_some());
}

#[gpui::test]
fn toggling_history_resets_existing_preview(cx: &mut TestAppContext) {
    let root = fixture("toggle-history");
    let mut h = open_instance(cx);
    analyze(&mut h, &root, "doc");
    h.click("ind-preview-history-toggle");
    h.park();
    assert!(h
        .vcx
        .update(|_, cx| matches!(h.view.read(cx).preview.flow.phase, PreviewPhase::Idle)));
    assert!(h
        .vcx
        .update(|_, cx| h.view.read(cx).preview.include_history));
    assert!(h.try_selector("ind-preview-item-1").is_none());
}
