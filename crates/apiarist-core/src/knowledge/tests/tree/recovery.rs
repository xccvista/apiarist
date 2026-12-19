use super::*;
use std::{fs, process::Command};

#[test]
fn interrupted_publish_reopens_at_exact_commit_boundary() {
    const DB: &str = "APIARIST_K04_CHILD_DATABASE";
    if let Some(path) = std::env::var_os(DB) {
        let store = Store::open(std::path::Path::new(&path)).unwrap();
        let spec = std::env::var("K04_SPEC").unwrap();
        let stop = std::env::var("K04_PHASE").unwrap();
        let api = releases(&store, &spec);
        api.publish_with("crash", &api.prepare().unwrap(), |phase| {
            if format!("{phase:?}") == stop {
                std::process::exit(77)
            }
            Ok(())
        })
        .unwrap();
        panic!("未经过断点");
    }
    for previous in [false, true] {
        for phase in [
            Phase::BeforeWrite,
            Phase::Staged,
            Phase::BeforeCommit,
            Phase::Committed,
        ] {
            let f = Case::new();
            let api = f.publications();
            let prior = previous.then(|| api.publish("prior", &api.prepare().unwrap()).unwrap().id);
            let id = f.adopt(f.proven(&f.root, "active", "proof"));
            let plan = api.prepare().unwrap();
            let asset = &plan.catalog.sentences[&id].proof.as_ref().unwrap().evidence;
            let path = f.store.path_for_test();
            drop(f.store);
            let child = Command::new(std::env::current_exe().unwrap())
                .arg("interrupted_publish_reopens_at_exact_commit_boundary")
                .env(DB, &path)
                .env("K04_SPEC", &f.spec)
                .env("K04_PHASE", format!("{phase:?}"))
                .output()
                .unwrap();
            assert_eq!(
                child.status.code(),
                Some(77),
                "{phase:?}: {} {}",
                String::from_utf8_lossy(&child.stdout),
                String::from_utf8_lossy(&child.stderr)
            );
            let store = Store::open(&path).unwrap();
            let api = releases(&store, &f.spec);
            let seen = api.current(None).unwrap().map(|v| v.stamp.version);
            if phase == Phase::Committed {
                assert!(seen.is_some() && seen != prior);
            } else {
                assert_eq!(seen, prior);
                assert_eq!(store.get_asset(asset).unwrap().unwrap().ref_count, 0);
            }
            assert_eq!(
                api.isolate_orphans().unwrap(),
                usize::from(phase == Phase::BeforeCommit)
            );
            let retry = api.publish("crash", &plan).unwrap();
            if phase == Phase::Committed {
                assert_eq!(seen, Some(retry.id.clone()));
            }
            assert_eq!(api.publish("crash", &plan).unwrap(), retry);
            assert_eq!(store.get_asset(asset).unwrap().unwrap().ref_count, 1);
            let counts:(i64,i64,i64)=store.conn().query_row("SELECT (SELECT count(*) FROM audit_events WHERE action='knowledge.publish'),(SELECT count(*) FROM kn_release_assets),(SELECT count(*) FROM kn_publish_receipts)",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
            let total = 1 + i64::from(previous);
            assert_eq!(counts, (total, 1, total));
        }
    }
}
#[test]
fn tampered_derivatives_are_preserved_and_rebuilt_without_reviving_evidence() {
    let f = Case::new();
    let p = f.proven(&f.root, "all", "proof");
    let c = card(&p).to_owned();
    f.adopt(p);
    let api = f.publications();
    let id = api.publish("one", &api.prepare().unwrap()).unwrap().id;
    let dir = f.directory();
    let original = dir.join(&id);
    let file = original.join("index.md");
    let bytes = fs::read(&file).unwrap();
    assert!(file.metadata().unwrap().permissions().readonly());
    fs::rename(&file, f.dir.join("saved")).unwrap();
    fs::write(&file, "local changes").unwrap();
    assert!(api.current(None).is_err());
    decide_verdict(&f.store, &c, "unverified", None, None, None).unwrap();
    assert!(api.repair(&id).unwrap());
    assert!(!api.repair(&id).unwrap());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    let isolated = fs::read_dir(&dir)
        .unwrap()
        .map(|r| r.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("quarantine-")
        })
        .unwrap();
    assert_eq!(
        fs::read_to_string(isolated.join("index.md")).unwrap(),
        "local changes"
    );
    fs::rename(&file, f.dir.join("missing")).unwrap();
    assert!(api.current(None).is_err());
    assert!(api.repair(&id).unwrap());
    let now = api.current(None).unwrap().unwrap();
    assert_eq!(now.stamp.version, id);
    assert!(now.catalog.sentences.is_empty());
}
#[test]
fn bad_manifest_never_falls_back_to_previous_release() {
    let f = Case::new();
    let api = f.publications();
    let first = api.publish("first", &api.prepare().unwrap()).unwrap();
    f.node("next");
    let next = api.publish("next", &api.prepare().unwrap()).unwrap();
    f.store
        .conn()
        .execute(
            "UPDATE kn_releases SET manifest='{}' WHERE id=?1",
            [&next.id],
        )
        .unwrap();
    assert!(api.current(None).is_err());
    assert!(api.repair(&next.id).is_err());
    assert!(api.history(&first.id).is_ok());
    assert!(api.prepare().is_err());
}
#[test]
fn write_failure_and_database_abort_do_not_commit_a_receipt() {
    let f = Case::new();
    let api = f.publications();
    let plan = api.prepare().unwrap();
    let root = f.dir.join("knowledge-releases");
    fs::write(&root, "occupied").unwrap();
    assert!(api.publish("p", &plan).is_err());
    assert!(api.current(None).unwrap().is_none());
    fs::rename(&root, f.dir.join("blocker")).unwrap();
    f.store.conn().execute_batch("CREATE TEMP TRIGGER abort_receipt BEFORE INSERT ON kn_publish_receipts BEGIN SELECT RAISE(ABORT,'full'); END;").unwrap();
    assert!(api.publish("p", &plan).is_err());
    assert!(api.current(None).unwrap().is_none());
    f.store
        .conn()
        .execute_batch("DROP TRIGGER abort_receipt")
        .unwrap();
    assert_eq!(api.isolate_orphans().unwrap(), 1);
    assert!(api.publish("p", &plan).unwrap().changed);
}
#[test]
fn sqlite_full_preserves_the_old_pointer_and_allows_retry() {
    let f = Case::new();
    let api = f.publications();
    let old = api.publish("old", &api.prepare().unwrap()).unwrap();
    f.adopt(proposal(&f.root, &"x".repeat(128 * 1024), Kind::Goal));
    let plan = api.prepare().unwrap();
    let pages: i64 = f
        .store
        .conn()
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .unwrap();
    f.store
        .conn()
        .pragma_update(None, "max_page_count", pages)
        .unwrap();
    let err = api.publish("new", &plan).unwrap_err();
    assert_eq!(
        err.downcast_ref::<rusqlite::Error>()
            .and_then(|e| e.sqlite_error_code()),
        Some(rusqlite::ErrorCode::DiskFull)
    );
    assert_eq!(api.current(None).unwrap().unwrap().stamp.version, old.id);
    f.store
        .conn()
        .pragma_update(None, "max_page_count", pages + 1024)
        .unwrap();
    assert_ne!(api.publish("new", &plan).unwrap().id, old.id);
}
#[test]
fn v34_tree_remains_unpublished_on_upgrade() {
    let f = Case::new();
    f.adopt(f.proven(&f.root, "all", "asset"));
    f.store.conn().execute_batch("DROP TABLE kn_delivery_attempts;DROP TABLE kn_bindings;DROP TRIGGER kn_asset_invalidated;DROP TABLE kn_publish_receipts;DROP TABLE kn_release_assets;DROP TABLE kn_heads;DROP TABLE kn_releases;DELETE FROM schema_version;INSERT INTO schema_version VALUES(34,'old');DELETE FROM schema_migrations WHERE version>=35;").unwrap();
    let path = f.store.path_for_test();
    drop(f.store);
    let store = Store::open(&path).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        crate::state::SCHEMA_VERSION
    );
    let api = releases(&store, &f.spec);
    assert!(api.current(None).unwrap().is_none());
    assert_eq!(api.prepare().unwrap().catalog.sentences.len(), 1);
}
