//! worktree：单测（解析纯函数 + 命名 + 编号推进）。
//!
//! 真 git 的端到端覆盖放在 `crates/apiarist-core/tests/`（现场 `git init`），这里只测
//! 不依赖仓库的纯逻辑。

use super::naming::{self, BRANCH_PREFIX};
use super::probe_parse::{count_status_lines, first_line, parse_worktree_list};
use super::types::{DegradedReason, ProbeOutcome};
use super::{asset, manifest};
use crate::state::Store;

#[test]
fn parse_list_keeps_only_apiarist_branches() {
    let stdout = "\
worktree /repo
HEAD aaaaaaa
branch refs/heads/main

worktree /data/wtrees/p1/wt-1
HEAD bbbbbbb
branch refs/heads/apiarist/wt-1

worktree /data/wtrees/p1/wt-2
HEAD ccccccc
branch refs/heads/apiarist/wt-2
";
    let got = parse_worktree_list(stdout);
    assert_eq!(got.len(), 2, "主工作区与其它分支都不该进来");
    assert_eq!(got[0].path, "/data/wtrees/p1/wt-1");
    assert_eq!(got[0].branch, "apiarist/wt-1");
    assert_eq!(got[0].head, "bbbbbbb");
    assert!(!got[0].dirty, "dirty 由 status 补跑，解析阶段恒 false");
    assert_eq!(got[1].branch, "apiarist/wt-2");
}

#[test]
fn parse_list_skips_incomplete_and_detached_blocks() {
    // 第二块：detached HEAD（没有 branch 行）；第三块：bare（没有 HEAD 行）。
    let stdout = "\
worktree /data/wtrees/p1/wt-1
HEAD bbbbbbb
branch refs/heads/apiarist/wt-1

worktree /data/wtrees/p1/wt-2
HEAD ccccccc
detached

worktree /bare.git
branch refs/heads/apiarist/wt-3
";
    let got = parse_worktree_list(stdout);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].branch, "apiarist/wt-1");
}

#[test]
fn parse_list_handles_empty_and_trailing_blank_lines() {
    assert!(parse_worktree_list("").is_empty());
    assert!(parse_worktree_list("\n\n\n").is_empty());
    let one = "\
worktree /w
HEAD a
branch refs/heads/apiarist/wt-7

";
    assert_eq!(parse_worktree_list(one).len(), 1);
}

#[test]
fn parse_list_handles_paths_with_spaces() {
    let stdout = "\
worktree /data/my wtree/p1/wt-4
HEAD aaaaaaa
branch refs/heads/apiarist/wt-4
";
    let got = parse_worktree_list(stdout);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].path, "/data/my wtree/p1/wt-4");
}

#[test]
fn status_line_count_ignores_blank_lines() {
    assert_eq!(count_status_lines(""), 0);
    assert_eq!(count_status_lines("\n\n"), 0);
    assert_eq!(count_status_lines(" M a.rs\n?? b.rs\n"), 2);
    // 重命名在 porcelain 里是**一行** `R  old -> new`，不拆两条。
    assert_eq!(count_status_lines("R  old -> new\n"), 1);
}

#[test]
fn first_line_picks_first_non_empty() {
    assert_eq!(first_line(""), None);
    assert_eq!(first_line("  \n\n"), None);
    assert_eq!(first_line("\nmain\n"), Some("main".to_string()));
    assert_eq!(first_line("abc123\n"), Some("abc123".to_string()));
}

#[test]
fn next_index_starts_at_one_and_is_integer_max_plus_one() {
    assert_eq!(naming::next_index(&[]), 1, "空集从 1 起");
    assert_eq!(
        naming::next_index(&["apiarist/wt-3".into(), "apiarist/wt-12".into()]),
        13,
        "必须按整数取 max：字符串比会给出 wt-4 并撞名"
    );
    assert_eq!(
        naming::next_index(&["main".into(), "apiarist/wt-1".into()]),
        2,
        "非 apiarist 分支不参与编号"
    );
    // 坏后缀（非数字）忽略，而不是让整条解析失败。
    assert_eq!(
        naming::next_index(&["apiarist/wt-x".into(), "apiarist/wt-5".into()]),
        6
    );
}

#[test]
fn dir_and_branch_names_are_consistent() {
    assert_eq!(naming::branch_name(7), "apiarist/wt-7");
    assert_eq!(naming::dir_name(7), "wt-7");
    assert!(naming::branch_name(1).starts_with(BRANCH_PREFIX));
}

#[test]
fn safe_dir_name_rejects_traversal_and_separators() {
    assert!(naming::is_safe_dir_name("wt-1"));
    assert!(!naming::is_safe_dir_name(""));
    assert!(!naming::is_safe_dir_name("../etc"));
    assert!(!naming::is_safe_dir_name("a/b"));
    assert!(!naming::is_safe_dir_name("a\\b"));
    assert!(!naming::is_safe_dir_name("C:wt"));
    assert!(!naming::is_safe_dir_name("a\u{0}b"));
}

#[test]
fn safe_branch_name_rejects_illegal_shapes() {
    assert!(naming::is_safe_branch_name("apiarist/wt-1"));
    assert!(!naming::is_safe_branch_name(""));
    assert!(!naming::is_safe_branch_name("/lead"));
    assert!(!naming::is_safe_branch_name("trail/"));
    assert!(!naming::is_safe_branch_name("a//b"));
    assert!(!naming::is_safe_branch_name("a..b"));
    assert!(!naming::is_safe_branch_name("a\nb"));
}

#[test]
fn kernel_worktree_path_check_rejects_outside_and_bad_names() {
    // 用当前数据目录推导期望根，避免依赖具体 HOME。
    let root = naming::worktrees_root("p1");
    let inside = root.join("wt-2");
    assert!(naming::is_kernel_worktree("p1", &inside));
    // 别的项目、别的前缀、非数字尾段都要拒绝。
    assert!(!naming::is_kernel_worktree("p2", &inside));
    assert!(!naming::is_kernel_worktree("p1", &root.join("wt-x")));
    assert!(!naming::is_kernel_worktree("p1", &root.join("other")));
    assert!(!naming::is_kernel_worktree(
        "p1",
        std::path::Path::new("/tmp")
    ));
}

#[test]
fn manifest_passes_registration_validation() {
    let value = manifest::worktree_manifest();
    crate::capability::validate_manifest("plugin", &value).expect("manifest 必须过登记校验");
    assert_eq!(value["slug"], manifest::SLUG);
    // 卡片渲染时不发 RPC：items 必须是纯文案，不能出现会变的数据占位。
    for item in value["views"][0]["items"]
        .as_array()
        .expect("views[0].items 必须是数组")
    {
        assert!(item.is_string(), "items 只能是字符串");
    }
}

#[test]
fn capability_register_is_idempotent_and_keeps_user_toggle() {
    let root = crate::testkit::temp_dir("wt-cap");
    let store = Store::open(&root.join("state.db")).unwrap();

    asset::ensure_worktree_capability(&store).unwrap();
    let cap = store.get_capability("plugin", "worktree").unwrap().unwrap();
    assert!(cap.enabled, "首次注册应启用");
    assert_eq!(cap.scope, "builtin");
    assert_eq!(cap.source, "builtin");

    // 用户停用后再启动内核：不得被注册逻辑重新打开。
    store
        .set_capability_enabled("plugin", "worktree", false)
        .unwrap();
    asset::ensure_worktree_capability(&store).unwrap();
    let cap = store.get_capability("plugin", "worktree").unwrap().unwrap();
    assert!(!cap.enabled, "已存在时应尊重用户的启停选择");
}

#[test]
fn tool_definitions_include_worktree_tools() {
    let names: Vec<String> = crate::tools::definitions()
        .iter()
        .filter_map(|d| d["function"]["name"].as_str().map(str::to_string))
        .collect();
    assert!(names.iter().any(|n| n == "worktree_status"));
    assert!(names.iter().any(|n| n == "worktree_request_merge"));
}

#[test]
fn probe_outcome_ready_and_degraded_shapes() {
    let ready = ProbeOutcome::ready("/r", Some("main".into()), Some("abc".into()), 3);
    assert!(ready.available);
    assert!(ready.dirty);
    assert_eq!(ready.dirty_count, 3);
    assert!(ready.reason.is_none() && ready.message.is_none());

    let clean = ProbeOutcome::ready("/r", None, None, 0);
    assert!(!clean.dirty && clean.dirty_count == 0);
    assert!(
        clean.branch.is_none() && clean.head.is_none(),
        "unborn 分支是合法状态"
    );

    for reason in [
        DegradedReason::GitNotInstalled,
        DegradedReason::RootMissing,
        DegradedReason::NotARepository,
    ] {
        let d = ProbeOutcome::degraded("/r", reason);
        assert!(!d.available);
        assert_eq!(d.reason.as_deref(), Some(reason.as_str()));
        assert_eq!(d.message.as_deref(), Some(reason.message()));
        assert!(!d.dirty);
    }
}
