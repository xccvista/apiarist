use super::{PreviewFlow, PreviewPhase};
use apiarist_core::project_preview::Preview;

fn fixture(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "apiarist-preview-flow-{}-{}-{}",
        std::process::id(),
        tag,
        nanos
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("doc"), b"hello\n").unwrap();
    dir
}

#[test]
fn reset_invalidates_inflight_ticket() {
    let mut flow = PreviewFlow::new();
    flow.begin();
    let stale = flow.ticket();
    flow.reset();
    assert!(!flow.accepts(stale));
}

#[test]
fn skip_invalidates_inflight_ticket() {
    let mut flow = PreviewFlow::new();
    flow.begin();
    let stale = flow.ticket();
    flow.skip();
    assert!(!flow.accepts(stale));
}

#[test]
fn second_analysis_invalidates_first_ticket() {
    let mut flow = PreviewFlow::new();
    flow.begin();
    let first = flow.ticket();
    flow.begin();
    assert!(!flow.accepts(first));
    assert!(flow.accepts(flow.ticket()));
}

#[test]
fn recheck_requires_a_ready_selection() {
    let mut flow = PreviewFlow::new();
    assert!(flow.take_for_recheck().is_none());
    flow.begin();
    assert!(flow.take_for_recheck().is_none());
}

#[test]
fn stale_recheck_result_is_ignored_after_skip() {
    let dir = fixture("stale-recheck");
    let preview = Preview::analyze(&dir, &["doc".to_string()]).unwrap();
    let mut flow = PreviewFlow::new();
    flow.begin();
    let analyze_ticket = flow.ticket();
    assert!(flow.apply_analyzed(analyze_ticket, Ok(preview)));
    let (recheck_ticket, _, ids) = flow.take_for_recheck().unwrap();
    assert_eq!(ids, vec![1]);
    flow.skip();
    assert!(!flow.apply_rechecked(recheck_ticket, Ok(Vec::new())));
    assert!(matches!(flow.phase, PreviewPhase::Skipped));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn empty_selection_is_not_taken_for_recheck() {
    let dir = fixture("empty-selection");
    let preview = Preview::analyze(&dir, &["doc".to_string()]).unwrap();
    let mut flow = PreviewFlow::new();
    flow.begin();
    let analyze_ticket = flow.ticket();
    assert!(flow.apply_analyzed(analyze_ticket, Ok(preview)));
    flow.toggle(0);
    assert!(flow.selection_empty());
    assert!(flow.take_for_recheck().is_none());
    assert!(matches!(flow.phase, PreviewPhase::Ready { .. }));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn stale_analysis_result_is_ignored_after_reset() {
    let dir = fixture("stale-analysis");
    let preview = Preview::analyze(&dir, &["doc".to_string()]).unwrap();
    let mut flow = PreviewFlow::new();
    flow.begin();
    let analyze_ticket = flow.ticket();
    flow.reset();
    assert!(!flow.apply_analyzed(analyze_ticket, Ok(preview)));
    assert!(matches!(flow.phase, PreviewPhase::Idle));
    std::fs::remove_dir_all(&dir).unwrap();
}

fn git_fixture(tag: &str) -> std::path::PathBuf {
    let dir = fixture(tag);
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "doc"]);
    git(&dir, &["commit", "-q", "-m", "历史提交"]);
    dir
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let mut cmd = std::process::Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW：测试进程为 GUI 子系统，避免弹出终端
    }
    let out = cmd
        .arg("-C")
        .arg(dir)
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
        .env("GIT_CONFIG_GLOBAL", dir.join(".git-no-config"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn ready_flow(dir: &std::path::Path, history: bool) -> PreviewFlow {
    let names = vec!["doc".to_string()];
    let preview = Preview::analyze_scope(dir, &names, history).unwrap();
    let mut flow = PreviewFlow::new();
    flow.begin();
    let ticket = flow.ticket();
    assert!(flow.apply_analyzed(ticket, Ok(preview)));
    flow
}

#[test]
fn history_is_unselected_by_default_and_retain_requires_selection() {
    let dir = git_fixture("history-retain");
    let mut flow = ready_flow(&dir, true);
    assert!(flow.history_selection_empty());
    assert!(flow.take_for_retain().is_none());
    flow.toggle_history(0);
    assert!(!flow.history_selection_empty());
    let (ticket, request) = flow.take_for_retain().unwrap();
    assert!(request.files.is_empty());
    assert_eq!(request.history.len(), 1);
    assert_eq!(request.history[0].index, 1);
    assert_eq!(request.history[0].subject, "历史提交");
    assert!(matches!(flow.phase, PreviewPhase::Retaining));
    assert!(flow.apply_retained(ticket, Ok(1)));
    assert!(matches!(flow.phase, PreviewPhase::Retained { count: 1 }));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn publish_request_carries_only_checked_files_and_history() {
    let dir = git_fixture("publish-request");
    std::fs::write(dir.join("code"), b"fn main() {}\n").unwrap();
    let expected = Preview::analyze_scope(&dir, &["code".to_string()], false)
        .unwrap()
        .sources()[0]
        .digest()
        .to_owned();
    let names = vec!["doc".to_string(), "code".to_string()];
    let preview = Preview::analyze_scope(&dir, &names, true).unwrap();
    let mut flow = PreviewFlow::new();
    flow.begin();
    let analyze_ticket = flow.ticket();
    assert!(flow.apply_analyzed(analyze_ticket, Ok(preview)));
    flow.toggle(0);
    flow.toggle_history(0);
    let (ticket, request) = flow.take_for_publish().unwrap();
    assert_eq!(request.files.len(), 1);
    assert_eq!(request.files[0].index, 2);
    assert_eq!(request.files[0].path, "code");
    assert_eq!(request.files[0].digest, expected);
    assert_eq!(request.history.len(), 1);
    assert!(matches!(flow.phase, PreviewPhase::Publishing));
    assert!(flow.apply_published(ticket, Ok(("rel-1".into(), true))));
    assert!(matches!(
        flow.phase,
        PreviewPhase::Published { ref release, changed: true } if release == "rel-1"
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn publish_requires_a_current_file_and_stale_result_is_ignored() {
    let dir = git_fixture("publish-empty");
    let mut flow = ready_flow(&dir, true);
    flow.toggle(0);
    flow.toggle_history(0);
    assert!(flow.selection_empty());
    assert!(flow.take_for_publish().is_none());
    assert!(matches!(flow.phase, PreviewPhase::Ready { .. }));
    flow.toggle(0);
    let (ticket, _) = flow.take_for_publish().unwrap();
    flow.reset();
    assert!(!flow.apply_published(ticket, Ok(("late".into(), true))));
    assert!(matches!(flow.phase, PreviewPhase::Idle));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn repeat_submit_in_flight_is_rejected_with_hint() {
    let dir = git_fixture("submit-in-flight");
    let mut flow = ready_flow(&dir, true);
    flow.toggle_history(0);
    let (_ticket, _) = flow.take_for_retain().unwrap();
    assert!(flow.take_for_retain().is_none());
    assert_eq!(flow.hint, "正在提交，请稍候");
    flow.hint.clear();
    assert!(flow.take_for_publish().is_none());
    assert_eq!(flow.hint, "正在提交，请稍候");
    std::fs::remove_dir_all(&dir).unwrap();
}
