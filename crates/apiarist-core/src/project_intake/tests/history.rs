use super::*;

#[test]
fn history_only_retention_leaves_version_and_specs_uncreated() {
    let f = setup("MARKER_P5_RETAIN");
    let p = preview(&f, &[], true);

    let entries = retain_history(&f.store, &f.project, &p, &[1], |_, _| true).unwrap();

    assert_eq!(entries.len(), 1, "one retained history entry");
    assert!(entries[0].subject.contains("MARKER_P5_RETAIN"));
    assert_eq!(pending_history(&f.store, &f.project).unwrap(), entries);
    assert!(
        f.store.list_specs(&f.project).unwrap().is_empty(),
        "history-only must not create an intake spec"
    );
    assert_eq!(count(&f, "kn_releases"), 0, "no current version");
    assert_eq!(count(&f, "kn_heads"), 0, "no current pointer");
    assert_eq!(count(&f, "kn_project_sources"), 0, "no current sources");
}

#[test]
fn repeated_history_retention_reuses_the_same_pending_entry() {
    let f = setup("MARKER_P5_IDEMPOTENT");
    let p = preview(&f, &[], true);

    let first = retain_history(&f.store, &f.project, &p, &[1], |_, _| true).unwrap();
    let second = retain_history(&f.store, &f.project, &p, &[1], |_, _| true).unwrap();

    assert_eq!(second, first, "same commit must not duplicate");
    assert_eq!(pending_history(&f.store, &f.project).unwrap().len(), 1);
}

#[test]
fn history_retention_rechecks_permission_and_rewritten_commits() {
    let f = setup("MARKER_P5_RECHECK");
    let p = preview(&f, &[], true);

    let denied = retain_history(&f.store, &f.project, &p, &[1], |_, _| false)
        .unwrap_err()
        .to_string();
    assert!(denied.contains("授权已撤回"), "{denied}");
    assert!(pending_history(&f.store, &f.project).unwrap().is_empty());

    git(
        &f.root,
        &[
            "commit",
            "--amend",
            "-q",
            "-m",
            "改写后的历史 MARKER_P5_RECHECK",
        ],
    );
    let changed = retain_history(&f.store, &f.project, &p, &[1], |_, _| true)
        .unwrap_err()
        .to_string();
    assert!(changed.contains("历史已变化"), "{changed}");
    assert!(pending_history(&f.store, &f.project).unwrap().is_empty());
}

#[test]
fn multiple_selected_history_entries_are_rechecked_together() {
    let f = setup("MARKER_P5_MULTI");
    std::fs::write(f.root.join("README.md"), "second body").unwrap();
    git(&f.root, &["add", "."]);
    git(
        &f.root,
        &["commit", "-q", "-m", "第二次提交 MARKER_P5_MULTI"],
    );
    let p = preview(&f, &[], true);
    assert_eq!(p.history().len(), 2);

    let entries = retain_history(&f.store, &f.project, &p, &[1, 2], |_, _| true).unwrap();

    assert_eq!(entries.len(), 2, "both selected commits retained");
    assert_eq!(entries[0].subject, "第二次提交 MARKER_P5_MULTI");
    assert_eq!(pending_history(&f.store, &f.project).unwrap().len(), 2);
    assert_eq!(count(&f, "kn_releases"), 0);
}

#[test]
fn history_only_preview_requires_git_history_or_files() {
    let f = setup("MARKER_P5_EMPTY");
    let missing = Preview::analyze_scope(&f.root, &files(&["README.md"]), false).unwrap();
    assert!(missing.history().is_empty(), "history is off by default");

    let root = temp_dir("no-git");
    std::fs::write(root.join("doc"), "abc").unwrap();
    let err = Preview::analyze_scope(&root, &files(&["doc"]), true)
        .err()
        .expect("missing .git must fail");
    assert!(err.to_string().contains("Git 历史"), "{err}");
}

#[test]
fn retracting_pending_history_marks_audit_row_and_returns_the_rest() {
    let f = setup("MARKER_RETRACT_ONE");
    std::fs::write(f.root.join("README.md"), "second body").unwrap();
    git(&f.root, &["add", "."]);
    git(
        &f.root,
        &["commit", "-q", "-m", "第二次提交 MARKER_RETRACT_ONE"],
    );
    let p = preview(&f, &[], true);
    let entries = retain_history(&f.store, &f.project, &p, &[1, 2], |_, _| true).unwrap();
    assert_eq!(entries.len(), 2);

    let out = retract_history(&f.store, &f.project, &[entries[0].id.clone()]).unwrap();

    assert_eq!(
        out.ids,
        vec![entries[0].id.clone()],
        "newly retracted id is reported"
    );
    assert_eq!(out.pending.len(), 1, "only the other entry stays pending");
    assert_eq!(out.pending[0].id, entries[1].id);
    assert_eq!(
        pending_history(&f.store, &f.project).unwrap(),
        out.pending,
        "pending list agrees with the returned remainder"
    );
    assert_eq!(
        count(&f, "kn_project_history"),
        2,
        "retraction keeps the row for audit instead of deleting it"
    );
    let retracted_at: Option<i64> = f
        .store
        .conn()
        .query_row(
            "SELECT retracted_at FROM kn_project_history WHERE id=?1",
            [&entries[0].id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(retracted_at.is_some(), "retraction is recorded with a time");
}

#[test]
fn retaining_a_retracted_commit_makes_it_pending_again() {
    let f = setup("MARKER_RETRACT_RETAIN");
    let p = preview(&f, &[], true);
    let first = retain_history(&f.store, &f.project, &p, &[1], |_, _| true).unwrap();
    let before = retained_at(&f, &first[0].id);
    retract_history(&f.store, &f.project, &[first[0].id.clone()]).unwrap();
    assert!(pending_history(&f.store, &f.project).unwrap().is_empty());
    assert!(retracted_at(&f, &first[0].id).is_some());
    std::thread::sleep(std::time::Duration::from_millis(20));

    let again = retain_history(&f.store, &f.project, &p, &[1], |_, _| true).unwrap();

    assert_eq!(again.len(), 1);
    assert_eq!(again[0].id, first[0].id, "same commit reuses the row");
    assert_eq!(count(&f, "kn_project_history"), 1);
    assert_eq!(
        retracted_at(&f, &first[0].id),
        None,
        "re-retain clears the mark"
    );
    assert!(
        retained_at(&f, &first[0].id) > before,
        "re-retain refreshes the retention time"
    );
    let pending = pending_history(&f.store, &f.project).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, first[0].id);
}

pub(super) fn retracted_at(f: &Fixture, id: &str) -> Option<i64> {
    f.store
        .conn()
        .query_row(
            "SELECT retracted_at FROM kn_project_history WHERE id=?1",
            [id],
            |r| r.get(0),
        )
        .unwrap()
}

fn retained_at(f: &Fixture, id: &str) -> i64 {
    f.store
        .conn()
        .query_row(
            "SELECT retained_at FROM kn_project_history WHERE id=?1",
            [id],
            |r| r.get(0),
        )
        .unwrap()
}

#[test]
fn retracting_rejects_empty_duplicate_and_unknown_ids() {
    let f = setup("MARKER_RETRACT_REJECT");
    let p = preview(&f, &[], true);
    let entries = retain_history(&f.store, &f.project, &p, &[1], |_, _| true).unwrap();

    let empty = retract_history(&f.store, &f.project, &[])
        .unwrap_err()
        .to_string();
    assert!(empty.contains("请选择要撤回"), "{empty}");

    let duplicate = retract_history(
        &f.store,
        &f.project,
        &[entries[0].id.clone(), entries[0].id.clone()],
    )
    .unwrap_err()
    .to_string();
    assert!(duplicate.contains("重复"), "{duplicate}");

    let unknown = retract_history(&f.store, &f.project, &["no-such-entry".into()])
        .unwrap_err()
        .to_string();
    assert!(unknown.contains("待复核记录不存在"), "{unknown}");
    assert_eq!(
        pending_history(&f.store, &f.project).unwrap().len(),
        1,
        "rejected retraction leaves the entry pending"
    );
}

#[test]
fn retracting_twice_is_idempotent() {
    let f = setup("MARKER_RETRACT_TWICE");
    let p = preview(&f, &[], true);
    let entries = retain_history(&f.store, &f.project, &p, &[1], |_, _| true).unwrap();

    retract_history(&f.store, &f.project, &[entries[0].id.clone()]).unwrap();
    let second = retract_history(&f.store, &f.project, &[entries[0].id.clone()]).unwrap();

    assert!(
        second.ids.is_empty(),
        "already retracted is not counted again"
    );
    assert!(second.pending.is_empty());
    assert_eq!(count(&f, "kn_project_history"), 1);
}
