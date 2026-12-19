//! 撤回待复核历史的拒绝路径：混合清单整单回滚、空白编号、已归档项目。

use super::history::retracted_at;
use super::*;

#[test]
fn mixed_retraction_of_known_and_unknown_ids_rolls_back_every_row() {
    let f = setup("MARKER_RETRACT_MIXED");
    std::fs::write(f.root.join("README.md"), "second body").unwrap();
    git(&f.root, &["add", "."]);
    git(
        &f.root,
        &["commit", "-q", "-m", "第二次提交 MARKER_RETRACT_MIXED"],
    );
    let p = preview(&f, &[], true);
    let entries = retain_history(&f.store, &f.project, &p, &[1, 2], |_, _| true).unwrap();
    assert_eq!(entries.len(), 2);

    let err = retract_history(
        &f.store,
        &f.project,
        &[entries[0].id.clone(), "no-such-entry".into()],
    )
    .unwrap_err()
    .to_string();

    assert!(err.contains("待复核记录不存在"), "{err}");
    assert_eq!(
        pending_history(&f.store, &f.project).unwrap().len(),
        2,
        "a later unknown id rolls back the earlier valid one"
    );
    for entry in &entries {
        assert_eq!(
            retracted_at(&f, &entry.id),
            None,
            "no row keeps a retraction mark after rollback"
        );
    }
}

#[test]
fn retracting_rejects_a_blank_id() {
    let f = setup("MARKER_RETRACT_BLANK");
    let p = preview(&f, &[], true);
    let entries = retain_history(&f.store, &f.project, &p, &[1], |_, _| true).unwrap();

    let blank = retract_history(&f.store, &f.project, &["   ".into()])
        .unwrap_err()
        .to_string();

    assert!(blank.contains("待复核记录编号无效"), "{blank}");
    assert_eq!(pending_history(&f.store, &f.project).unwrap().len(), 1);
    assert_eq!(retracted_at(&f, &entries[0].id), None);
}

#[test]
fn retracting_from_an_archived_project_is_rejected() {
    let f = setup("MARKER_RETRACT_ARCHIVED");
    let p = preview(&f, &[], true);
    let entries = retain_history(&f.store, &f.project, &p, &[1], |_, _| true).unwrap();
    // 默认项目不能经 archive_project 归档，这里直接改状态模拟已归档项目。
    let changed = f
        .store
        .conn()
        .execute(
            "UPDATE projects SET status='archived' WHERE id=?1",
            [f.project.as_str()],
        )
        .unwrap();
    assert_eq!(changed, 1, "project is archived for the test");

    let err = retract_history(&f.store, &f.project, &[entries[0].id.clone()])
        .unwrap_err()
        .to_string();

    assert!(err.contains("项目不存在或不可用"), "{err}");
    assert_eq!(
        pending_history(&f.store, &f.project).unwrap().len(),
        1,
        "archived project rows stay pending"
    );
    assert_eq!(retracted_at(&f, &entries[0].id), None);
}
