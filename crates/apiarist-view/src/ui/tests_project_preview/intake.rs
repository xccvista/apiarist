//! 原生预览确认动作：历史勾选、仅保留历史、保存并发布、失败提示与迟到隔离。

use super::*;
use crate::ui::tests_harness::{Scene, UiHarness};
use gpui::TestAppContext;
use serde_json::json;
use std::path::{Path, PathBuf};

fn git(root: &Path, args: &[&str]) -> String {
    let mut cmd = std::process::Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW：测试进程为 GUI 子系统，避免弹出终端
    }
    let out = cmd
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.join(".git-no-config"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

pub(super) fn git_fixture(tag: &str) -> (PathBuf, String) {
    let root = fixture(tag);
    git(&root, &["init", "-q"]);
    git(&root, &["add", "doc"]);
    git(&root, &["commit", "-q", "-m", "旧提交"]);
    let sha = git(&root, &["rev-parse", "HEAD"]);
    (root, sha)
}

fn open_scene<'a>(cx: &'a mut TestAppContext, sc: Scene) -> UiHarness<'a> {
    super::open_scene(cx, sc)
}

pub(super) fn analyze_with_history(h: &mut UiHarness<'_>, root: &Path, files: &str) {
    fill(h, root, files);
    h.click("ind-preview-history-toggle");
    h.park();
    h.click("ind-preview-analyze");
    wait_phase(h, |phase| matches!(phase, PreviewPhase::Ready { .. }));
}

#[gpui::test]
fn retain_sends_selected_history_claim_and_no_current_files(cx: &mut TestAppContext) {
    let (root, sha) = git_fixture("retain-rpc");
    let sc = Scene::new().reply("project/list", projects("a"));
    sc.fake.set_reply(
        "project/intake/retain",
        json!({"projectId":"a","entries":[{"id":"h1","commit":sha,"subject":"旧提交","digest":"d","retainedAt":1}]}),
    );
    let mut h = open_scene(cx, sc);
    analyze_with_history(&mut h, &root, "doc");
    assert!(h.try_selector("ind-preview-history-1").is_some());
    h.click("ind-preview-history-1");
    h.park();
    h.click("ind-preview-retain");
    wait_phase(&mut h, |phase| {
        matches!(phase, PreviewPhase::Retained { count: 1 })
    });

    let root_text = root.canonicalize().unwrap().to_string_lossy().to_string();
    assert!(h.fake.saw_call_with(
        "project/intake/retain",
        &json!({
            "projectId": "a",
            "root": root_text,
            "selectedHistory": [{"index": 1, "commit": sha, "subject": "旧提交"}],
        })
    ));
    assert!(!h.fake.saw_call("project/intake/confirm"));
    assert!(
        !h.fake.saw_call("project/intake/status"),
        "待复核面板未打开时保留成功不应触发列表刷新"
    );
    assert!(h.try_selector("ind-preview-status").is_some());
    std::fs::remove_dir_all(&root).unwrap();
}

#[gpui::test]
fn confirm_publishes_selected_file_and_history_claims(cx: &mut TestAppContext) {
    let (root, sha) = git_fixture("confirm-rpc");
    let preview =
        Preview::analyze_scope(&root, &["doc".to_string(), "code".to_string()], true).unwrap();
    let digest = preview.sources()[0].digest().to_owned();
    let sc = Scene::new().reply("project/list", projects("a"));
    sc.fake.set_reply(
        "project/intake/confirm",
        json!({"projectId":"a","published":{"release":"rel-1","spec":"s","changed":true,"previous":null}}),
    );
    let mut h = open_scene(cx, sc);
    analyze_with_history(&mut h, &root, "doc\ncode");
    h.click("ind-preview-item-2");
    h.park();
    h.click("ind-preview-history-1");
    h.park();
    h.click("ind-preview-confirm");
    wait_phase(
        &mut h,
        |phase| matches!(phase, PreviewPhase::Published { release, changed: true } if release == "rel-1"),
    );

    assert!(h.fake.saw_call_with(
        "project/intake/confirm",
        &json!({
            "projectId": "a",
            "selectedFiles": [{"index": 1, "path": "doc", "digest": digest}],
            "selectedHistory": [{"index": 1, "commit": sha, "subject": "旧提交"}],
        })
    ));
    assert!(!h.fake.saw_call("project/intake/retain"));
    assert!(h.try_selector("ind-preview-item-1").is_none());
    assert!(h.try_selector("ind-preview-status").is_some());
    std::fs::remove_dir_all(&root).unwrap();
}

#[gpui::test]
fn retain_without_selected_history_keeps_preview_ready(cx: &mut TestAppContext) {
    let (root, _) = git_fixture("retain-empty");
    let sc = Scene::new().reply("project/list", projects("a"));
    let mut h = open_scene(cx, sc);
    analyze_with_history(&mut h, &root, "doc");
    h.click("ind-preview-retain");
    h.park();

    assert!(h.vcx.update(|_, cx| matches!(
        h.view.read(cx).preview.flow.phase,
        PreviewPhase::Ready { .. }
    )));
    assert!(h
        .vcx
        .update(|_, cx| !h.view.read(cx).preview.flow.hint.is_empty()));
    assert!(!h.fake.saw_call("project/intake/retain"));
    std::fs::remove_dir_all(&root).unwrap();
}

#[gpui::test]
fn confirm_failure_shows_error_and_consumes_preview(cx: &mut TestAppContext) {
    let root = fixture("confirm-fail");
    let sc = Scene::new()
        .reply("project/list", projects("a"))
        .fail("project/intake/confirm", "来源已变化，请重新分析");
    let mut h = open_scene(cx, sc);
    analyze(&mut h, &root, "doc");
    h.click("ind-preview-confirm");
    wait_phase(
        &mut h,
        |phase| matches!(phase, PreviewPhase::Failed { message } if message.contains("发布失败：来源已变化")),
    );

    assert!(h.try_selector("ind-preview-item-1").is_none());
    assert!(h.try_selector("ind-preview-status").is_some());
    std::fs::remove_dir_all(&root).unwrap();
}

#[gpui::test]
fn project_switch_discards_inflight_publish_response(cx: &mut TestAppContext) {
    let root = fixture("publish-stale");
    let sc = Scene::new().reply("project/list", projects("a"));
    let mut h = open_scene(cx, sc);
    h.fake.set_reply(
        "project/intake/confirm",
        json!({"published":{"release":"late","changed":true}}),
    );
    h.fake.begin_hold("project/intake/confirm");
    analyze(&mut h, &root, "doc");
    h.click("ind-preview-confirm");
    h.park();
    h.click("project-pill");
    h.park();
    h.fake.set_reply("project/list", projects("b"));
    h.click("switch-proj-b");
    h.park();
    h.fake.release("project/intake/confirm");
    wait_completed(&mut h, "project/intake/confirm");

    assert!(h
        .vcx
        .update(|_, cx| matches!(h.view.read(cx).preview.flow.phase, PreviewPhase::Idle)));
    std::fs::remove_dir_all(&root).unwrap();
}

#[gpui::test]
fn confirm_without_history_sends_empty_history_claim(cx: &mut TestAppContext) {
    let (root, _) = git_fixture("confirm-no-history");
    let preview = Preview::analyze_scope(&root, &["doc".to_string()], true).unwrap();
    let digest = preview.sources()[0].digest().to_owned();
    let sc = Scene::new().reply("project/list", projects("a"));
    sc.fake.set_reply(
        "project/intake/confirm",
        json!({"published":{"release":"rel-2","changed":true}}),
    );
    let mut h = open_scene(cx, sc);
    analyze_with_history(&mut h, &root, "doc");
    h.click("ind-preview-confirm");
    wait_phase(&mut h, |phase| {
        matches!(phase, PreviewPhase::Published { .. })
    });

    assert!(h.fake.saw_call_with(
        "project/intake/confirm",
        &json!({
            "projectId": "a",
            "selectedFiles": [{"index": 1, "path": "doc", "digest": digest}],
            "selectedHistory": [],
        })
    ));
    std::fs::remove_dir_all(&root).unwrap();
}

#[gpui::test]
fn double_confirm_while_in_flight_sends_one_rpc(cx: &mut TestAppContext) {
    let root = fixture("double-confirm");
    let sc = Scene::new().reply("project/list", projects("a"));
    let mut h = open_scene(cx, sc);
    h.fake.set_reply(
        "project/intake/confirm",
        json!({"published":{"release":"rel-1","changed":true}}),
    );
    h.fake.begin_hold("project/intake/confirm");
    analyze(&mut h, &root, "doc");
    h.click("ind-preview-confirm");
    h.park();
    h.vcx.update(|_, cx| {
        h.view.update(cx, |v, cx| v.confirm_preview_publish(cx));
    });
    h.park();

    let count = h
        .fake
        .rpc_methods()
        .iter()
        .filter(|m| m.as_str() == "project/intake/confirm")
        .count();
    assert_eq!(count, 1);
    assert_eq!(
        h.vcx
            .update(|_, cx| h.view.read(cx).preview.flow.hint.clone()),
        "正在提交，请稍候"
    );
    h.fake.release("project/intake/confirm");
    wait_phase(&mut h, |phase| {
        matches!(phase, PreviewPhase::Published { .. })
    });
    std::fs::remove_dir_all(&root).unwrap();
}

#[gpui::test]
fn leaving_page_discards_inflight_retain_response(cx: &mut TestAppContext) {
    let (root, sha) = git_fixture("retain-stale");
    let sc = Scene::new().reply("project/list", projects("a"));
    let mut h = open_scene(cx, sc);
    h.fake.set_reply(
        "project/intake/retain",
        json!({"projectId":"a","entries":[{"id":"h1","commit":sha,"subject":"旧提交","digest":"d","retainedAt":1}]}),
    );
    h.fake.begin_hold("project/intake/retain");
    analyze_with_history(&mut h, &root, "doc");
    h.click("ind-preview-history-1");
    h.park();
    h.click("ind-preview-retain");
    h.park();
    h.click("rail-chat");
    h.park();
    h.fake.release("project/intake/retain");
    wait_completed(&mut h, "project/intake/retain");

    assert!(h
        .vcx
        .update(|_, cx| matches!(h.view.read(cx).preview.flow.phase, PreviewPhase::Idle)));
    h.click("rail-industry");
    h.park();
    assert!(h.try_selector("ind-preview-history-1").is_none());
    std::fs::remove_dir_all(&root).unwrap();
}
