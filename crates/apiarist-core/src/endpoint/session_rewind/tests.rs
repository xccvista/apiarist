use super::*;

fn fixture() -> (crate::testkit::TempDir, Store) {
    let dir = crate::testkit::temp_dir("rewind-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    (dir, store)
}

fn new_session(store: &Store) -> String {
    store
        .create_session("回滚", None, None, None, Some("default"), "main")
        .unwrap()
        .id
}

#[test]
fn rewind_session_restores_overwritten_file_and_deletes_suffix() {
    let (dir, store) = fixture();
    let s = new_session(&store);
    store.add_message(&s, "user", "第一问", None).unwrap();
    // a.txt 被覆盖：旧内容在回收区有副本，台账锚定当前 revision（=1）。
    let file = dir.join("a.txt");
    std::fs::write(&file, "新内容").unwrap();
    let snap = dir.join("trash-a.txt");
    std::fs::write(&snap, "旧内容").unwrap();
    store
        .record_file_snapshot(&s, file.to_str().unwrap(), snap.to_str().unwrap())
        .unwrap();
    store.add_message(&s, "user", "第二问", None).unwrap();
    store.add_message(&s, "assistant", "回答", None).unwrap();

    let report = rewind_session(&store, &s, 1).unwrap();

    assert_eq!(report.deleted_messages, 3, "目标消息及其后全部删除");
    assert_eq!(
        report.restored,
        vec![file.to_string_lossy().to_string()],
        "覆盖文件应还原"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "旧内容");
    assert!(store.list_messages(&s, None).unwrap().is_empty());
}

#[test]
fn rewind_session_reports_missing_snapshot_without_touching_file() {
    let (dir, store) = fixture();
    let s = new_session(&store);
    store.add_message(&s, "user", "第一问", None).unwrap();
    let file = dir.join("a.txt");
    std::fs::write(&file, "当前内容").unwrap();
    store
        .record_file_snapshot(
            &s,
            file.to_str().unwrap(),
            dir.join("gone.txt").to_str().unwrap(),
        )
        .unwrap();
    store.add_message(&s, "user", "第二问", None).unwrap();

    let report = rewind_session(&store, &s, 1).unwrap();

    assert!(report.restored.is_empty(), "快照文件缺失不得谎报还原");
    assert_eq!(report.missing_snapshots.len(), 1);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "当前内容",
        "缺失快照不动文件"
    );
    assert_eq!(report.deleted_messages, 2, "消息回滚不受快照缺失影响");
}

#[test]
fn rewind_session_reports_files_created_after_target() {
    let (dir, store) = fixture();
    let s = new_session(&store);
    store.add_message(&s, "user", "第一问", None).unwrap();
    store
        .record_change_set(crate::state::ChangeSetInput {
            session_id: &s,
            project_id: None,
            task_id: None,
            path: &(dir.join("new.txt").to_string_lossy()),
            kind: "create",
            hash_before: None,
            hash_after: Some("abc"),
            before_text: None,
            after_text: Some("新文件"),
        })
        .unwrap();
    store.add_message(&s, "user", "第二问", None).unwrap();

    let report = rewind_session(&store, &s, 1).unwrap();

    assert_eq!(
        report.created_files.len(),
        1,
        "回滚点之后新建的文件要报告（不删除）"
    );
    assert!(report.created_files[0].ends_with("new.txt"));
}

#[test]
fn rewind_preview_takes_first_line_and_truncates() {
    assert_eq!(preview_of("第一行\n第二行"), "第一行");
    let long = "很长".repeat(40);
    let p = preview_of(&long);
    assert_eq!(p.chars().count(), PREVIEW_CHARS + 1, "截断后带省略号");
    assert!(p.ends_with('…'));
}

#[test]
fn rewind_formatting_lists_points_and_report_facts() {
    let points = vec![RewindPointView {
        index: 1,
        revision: 1,
        preview: "第一问".into(),
    }];
    let text = format_rewind_points(&points);
    assert!(text.contains("/rewind <编号>"), "清单要给出用法");
    assert!(text.contains("1. revision 1"), "编号与 revision 都要列出");
    assert!(text.contains("第一问"));

    let report = RewindReport {
        target_revision: 1,
        deleted_messages: 2,
        restored: vec!["/p/a.txt".into()],
        missing_snapshots: vec!["/p/b.txt".into()],
        created_files: vec!["/p/c.txt".into()],
    };
    let text = format_rewind_report(&report);
    assert!(text.contains("删除 2 条消息"));
    assert!(text.contains("/p/a.txt"));
    assert!(text.contains("/p/b.txt"));
    assert!(text.contains("/p/c.txt"));
}
