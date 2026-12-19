use super::*;
fn old_db() -> crate::testkit::TempDir {
    let (store, dir) = setup();
    sample(&store, "main", "user");
    store.conn().execute_batch("DROP TABLE requirement_source_ops; DROP TABLE requirement_sources;
        DELETE FROM schema_migrations WHERE version>=40; DELETE FROM schema_version WHERE version>=40;
        INSERT OR IGNORE INTO schema_version VALUES(39,'old');").unwrap();
    dir
}
#[test]
fn upgrade_keeps_chat_history_out_of_the_inbox() {
    let dir = old_db();
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        crate::state::SCHEMA_VERSION
    );
    assert_eq!(list(&store), json!([]));
    let path = std::fs::read_dir(&*dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("apiarist-backup-v39-")
        })
        .unwrap();
    let old = Connection::open(path).unwrap();
    assert_eq!(
        old.query_row("SELECT count(*) FROM messages", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}
#[test]
fn failure_on_the_second_table_rolls_back_the_first() {
    let dir = old_db();
    let path = dir.join("apiarist.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE INDEX requirement_source_ops ON messages(role)")
        .unwrap();
    drop(db);
    assert!(Store::open(&path).is_err());
    let db = Connection::open(&path).unwrap();
    assert_eq!(
        db.query_row("SELECT MAX(version) FROM schema_version", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        39
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='requirement_sources'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}
