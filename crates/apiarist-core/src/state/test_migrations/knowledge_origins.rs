//! K02：还原 v32 的原文和表结构，再走 Store::open 的完整升级路径。
#![cfg(test)]
use crate::state::tests_common::temp_dir;
use crate::state::*;
use serde_json::json;

fn legacy(path: &Path) -> String {
    let store = Store::open(path).unwrap();
    let project = store.ensure_default_project().unwrap();
    let spec = store.create_spec(&project.id, "old").unwrap();
    let source = store
        .create_kn_source(&project.id, &spec.id, "a", None, "text")
        .unwrap();
    let snap = store
        .lock_knowledge_snapshot(&project.id, &spec.id, "user", None, false)
        .unwrap();
    let quote = json!({"kind":"source","refId":source.id,"docHash":source.content_hash,"quoteText":"text","quoteOffset":0});
    let conn = store.conn();
    conn.execute_batch("DROP TABLE kn_origin_checks; DELETE FROM schema_version;
        INSERT INTO schema_version VALUES(32,'old'); DELETE FROM schema_migrations WHERE version=33;").unwrap();
    for (id,raw) in [("display",Some(json!({"source":"a","seq":1}).to_string())),
        ("none",None),("exact",Some(json!([quote,quote]).to_string())),("bad",Some("{".to_owned())),
        ("wrong",Some(json!({"quoteText":"wrong", "kind":"source","refId":source.id,"docHash":source.content_hash,"quoteOffset":0}).to_string()))] {
        conn.execute("INSERT INTO kn_cards(id,snapshot_id,title,body,status,provenance_json,created_at)
        VALUES(?1,?2,?1,'old','draft',?3,1)",params![id,snap.id,raw]).unwrap();
    }
    snap.id
}

#[test]
fn upgrade_preserves_legacy_rows_and_maps_only_verified_quotes_once() {
    let dir = temp_dir();
    let db = dir.join("store.db");
    let sid = legacy(&db);

    for _ in 0..2 {
        let store = Store::open(&db).unwrap();
        let results: Vec<(String, String, i64)> = store
            .conn()
            .prepare("SELECT card_id,outcome,anchor_count FROM kn_origin_checks ORDER BY card_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();

        assert_eq!(
            results,
            vec![
                ("bad".into(), "invalid".into(), 0),
                ("display".into(), "gap".into(), 0),
                ("exact".into(), "verified".into(), 1),
                ("none".into(), "gap".into(), 0),
                ("wrong".into(), "invalid".into(), 0)
            ]
        );
        assert_eq!(
            store.list_kn_cards(&sid).unwrap().len(),
            5,
            "旧快照卡片必须完整"
        );
        assert_eq!(
            store.list_kn_provenance("exact").unwrap().len(),
            1,
            "不得重复映射"
        );
        assert_eq!(
            store.get_kn_card("display").unwrap().unwrap().provenance,
            Some(json!({"source":"a","seq":1}))
        );
        assert!(
            store.list_kn_provenance("wrong").unwrap().is_empty(),
            "错引不得补造"
        );
    }
}

#[test]
fn interrupted_upgrade_leaves_v32_database_and_restorable_backup() {
    let dir = temp_dir();
    let db = dir.join("store.db");
    let sid = legacy(&db);
    Connection::open(&db)
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER fail_upgrade BEFORE INSERT ON kn_provenance
        BEGIN SELECT RAISE(ABORT,'migration fault'); END;",
        )
        .unwrap();

    let err = Store::open(&db).err().expect("故障必须阻断升级");

    assert!(format!("{err:#}").contains("migration fault"), "{err:#}");
    let backup = std::fs::read_dir(dir.join("."))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("apiarist-backup-v32-")
        })
        .expect("应有独立备份");
    for path in [&db, &backup] {
        let conn = Connection::open(path).unwrap();
        assert_eq!(read_version(&conn).unwrap(), 32);
        assert_eq!(
            conn.query_row(
                "SELECT count(*) FROM sqlite_master WHERE name='kn_origin_checks'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0,
            "DDL 也必须回滚"
        );
        assert_eq!(
            conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
    }
    let restored = dir.join("restored.db");
    std::fs::copy(backup, &restored).unwrap();
    Connection::open(&restored)
        .unwrap()
        .execute_batch("DROP TRIGGER fail_upgrade")
        .unwrap();
    let recovered = Store::open(&restored).unwrap();
    assert_eq!(
        recovered.list_kn_cards(&sid).unwrap().len(),
        5,
        "备份应可重新升级"
    );
}
