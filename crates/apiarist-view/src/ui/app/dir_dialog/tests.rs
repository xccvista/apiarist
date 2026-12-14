//! `dir_dialog` 的单测：起点目录推导、五个目标的文案唯一性，以及崩溃回归。

use super::{dir_pick_prep, start_from_current, DirPick};
use crate::ui::tests_harness::{Scene, UiHarness};
use gpui::{AppContext, TestAppContext};
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    PathBuf::from("/home/dev")
}

#[test]
fn start_falls_back_to_home_when_blank() {
    assert_eq!(start_from_current("", false, &home()), home());
    assert_eq!(start_from_current("   ", true, &home()), home());
}

#[test]
fn start_uses_parent_for_files_and_self_for_dirs() {
    // 现值指向不存在的目录时，`is_dir` 为假，只能退回家目录。
    let missing = Path::new("/nonexistent/apiarist/app.rs");
    assert_eq!(
        start_from_current(&missing.to_string_lossy(), true, &home()),
        home()
    );

    let root = std::env::temp_dir().join(format!("apiarist-dir-pick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("sub")).unwrap();

    let dir = root.join("sub");
    assert_eq!(
        start_from_current(&dir.to_string_lossy(), false, &home()),
        dir
    );

    let file = dir.join("a.rs");
    std::fs::write(&file, "").unwrap();
    assert_eq!(
        start_from_current(&file.to_string_lossy(), true, &home()),
        dir
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn every_target_has_a_distinct_slug_and_label() {
    let all = [
        DirPick::NewSession,
        DirPick::RebindSession,
        DirPick::RebindProject,
        DirPick::ProjectRoot,
        DirPick::AssetFile,
    ];
    let mut slugs: Vec<&str> = all.iter().map(|t| t.slug()).collect();
    slugs.sort_unstable();
    assert!(
        slugs.windows(2).all(|w| w[0] != w[1]),
        "DirPick::slug 出现重复：{slugs:?}"
    );
    for t in all {
        assert!(!t.title().is_empty());
        assert!(!t.format_label().is_empty());
        assert!(!t.picked_label().is_empty());
    }
    assert!(DirPick::AssetFile.is_file());
    assert!(!DirPick::NewSession.is_file());
}

/// 回归：`on_click` → `update_entity` 已对 `ApiaristView` 加写租约，此时再读同一实体即双重租约
/// panic（主线程 panic＝整进程退出）。故在租约之内跑一遍准备段。
#[gpui::test]
fn prep_runs_inside_the_view_lease(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::session_two());
    h.emit_ready();
    h.park();
    let view = h.view.clone();
    h.vcx.update(|_, cx| {
        AppContext::update_entity(cx, &view, |this, cx| {
            let (_, start) = dir_pick_prep(this, DirPick::NewSession, cx);
            assert!(start.is_dir(), "对话框起点目录应可用：{start:?}");
        });
    });
}
