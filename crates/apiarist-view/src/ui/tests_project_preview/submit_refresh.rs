//! 保留/发布成功后刷新已打开的待复核面板（第三方复核 G1）。

use super::intake::{analyze_with_history, git_fixture};
use super::*;
use crate::ui::tests_harness::Scene;
use gpui::TestAppContext;
use serde_json::json;

fn listed(id: &str, commit: &str) -> Value {
    json!({"id": id, "commit": commit, "subject": "旧提交", "retainedAt": 1})
}

fn status_calls(h: &UiHarness<'_>) -> usize {
    h.fake
        .rpc_methods()
        .iter()
        .filter(|m| m.as_str() == "project/intake/status")
        .count()
}

#[gpui::test]
fn retaining_history_refreshes_the_loaded_pending_list(cx: &mut TestAppContext) {
    let (root, sha) = git_fixture("retain-refresh");
    let sc = Scene::new().reply("project/list", projects("a")).reply(
        "project/intake/status",
        json!({"projectId":"a","pendingHistory":[]}),
    );
    let mut h = open_scene(cx, sc);
    h.click("ind-preview-pending-load");
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.is_empty()),
    );
    analyze_with_history(&mut h, &root, "doc");
    h.fake.set_reply(
        "project/intake/retain",
        json!({"projectId":"a","entries":[{"id":"h9","commit":sha,"subject":"旧提交","digest":"d","retainedAt":1}]}),
    );
    h.fake.set_reply(
        "project/intake/status",
        json!({"projectId":"a","pendingHistory":[listed("h9", &sha)]}),
    );
    h.click("ind-preview-history-1");
    h.park();
    h.click("ind-preview-retain");
    wait_phase(&mut h, |phase| {
        matches!(phase, PreviewPhase::Retained { count: 1 })
    });
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.len() == 1),
    );

    assert_eq!(status_calls(&h), 2, "保留成功后应重新拉取待复核列表");
    assert!(h.try_selector("ind-preview-pending-1").is_some());
    std::fs::remove_dir_all(&root).unwrap();
}

#[gpui::test]
fn publishing_refreshes_the_loaded_pending_list(cx: &mut TestAppContext) {
    let (root, sha) = git_fixture("publish-refresh");
    let sc = Scene::new().reply("project/list", projects("a")).reply(
        "project/intake/status",
        json!({"projectId":"a","pendingHistory":[]}),
    );
    let mut h = open_scene(cx, sc);
    h.click("ind-preview-pending-load");
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.is_empty()),
    );
    analyze_with_history(&mut h, &root, "doc");
    h.fake.set_reply(
        "project/intake/confirm",
        json!({"projectId":"a","published":{"release":"rel-9","spec":"s","changed":true,"previous":null}}),
    );
    h.fake.set_reply(
        "project/intake/status",
        json!({"projectId":"a","pendingHistory":[listed("h9", &sha)]}),
    );
    h.click("ind-preview-history-1");
    h.park();
    h.click("ind-preview-confirm");
    wait_phase(
        &mut h,
        |phase| matches!(phase, PreviewPhase::Published { release, changed: true } if release == "rel-9"),
    );
    wait_pending(
        &mut h,
        |phase| matches!(phase, PendingPhase::Ready(entries) if entries.len() == 1),
    );

    assert_eq!(status_calls(&h), 2, "发布成功后应重新拉取待复核列表");
    assert!(h.try_selector("ind-preview-pending-1").is_some());
    std::fs::remove_dir_all(&root).unwrap();
}
