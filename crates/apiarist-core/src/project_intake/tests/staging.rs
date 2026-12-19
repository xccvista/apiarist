use super::*;
use crate::knowledge::publication::{Authority, Phase, Publications, Right};
use crate::project_intake::confirm::run_with;

#[test]
fn file_change_during_staging_keeps_old_pointer_and_release() {
    let f = setup("MARKER_P7_STAGING");
    let first_preview = preview(&f, &["README.md"], true);
    let first = confirm_files(&f, &first_preview, "first", &[1], &[]).unwrap();
    let after_first = count(&f, "kn_releases");

    let second_preview = preview(&f, &["README.md", "src.rs"], true);
    let mut changed = false;
    let result = run_with(
        &f.store,
        &f.project,
        &second_preview,
        Confirm {
            key: "second",
            files: &[1, 2],
            history: &[],
        },
        |_, _| true,
        |phase| {
            if phase == Phase::Staged && !changed {
                std::fs::write(f.root.join("src.rs"), "fn main() { x }\n").unwrap();
                changed = true;
            }
            Ok(())
        },
    );

    let err = result.unwrap_err();
    assert!(err.to_string().contains("来源已变化，请重新分析"), "{err}");
    assert!(changed, "staging hook ran");
    assert_eq!(count(&f, "kn_releases"), after_first, "no new release");
    let cur = current(&f, &first.spec);
    assert_eq!(cur.stamp.version, first.release, "pointer not switched");
    assert_eq!(cur.catalog.nodes.len(), 2, "only root and first file");
}

#[test]
fn history_change_during_staging_blocks_publish() {
    let f = setup("MARKER_P7_HIST_STAGING");
    let p = preview(&f, &["README.md"], true);
    let mut changed = false;
    let result = run_with(
        &f.store,
        &f.project,
        &p,
        Confirm {
            key: "mixed",
            files: &[1],
            history: &[1],
        },
        |_, _| true,
        |phase| {
            if phase == Phase::Staged && !changed {
                git(
                    &f.root,
                    &[
                        "commit",
                        "--amend",
                        "-q",
                        "-m",
                        "暂存期改写 MARKER_P7_HIST_STAGING",
                    ],
                );
                changed = true;
            }
            Ok(())
        },
    );

    let err = result.unwrap_err();
    assert!(err.to_string().contains("历史已变化，请重新分析"), "{err}");
    assert!(changed, "staging hook ran");
    assert_eq!(count(&f, "kn_releases"), 0, "no release published");
    assert!(pending_history(&f.store, &f.project).unwrap().is_empty());
}

#[test]
fn reanalysis_after_staging_change_replaces_old_material() {
    let f = setup("MARKER_P7_REDO");
    let first_preview = preview(&f, &["README.md"], true);
    let first = confirm_files(&f, &first_preview, "first", &[1], &[]).unwrap();
    let second_preview = preview(&f, &["README.md", "src.rs"], true);
    let mut changed = false;
    let failed = run_with(
        &f.store,
        &f.project,
        &second_preview,
        Confirm {
            key: "second",
            files: &[1, 2],
            history: &[],
        },
        |_, _| true,
        |phase| {
            if phase == Phase::Staged && !changed {
                std::fs::write(f.root.join("src.rs"), "fn main() { x }\n").unwrap();
                changed = true;
            }
            Ok(())
        },
    );
    assert!(failed.is_err(), "staged source change rejected");

    let redo = preview(&f, &["README.md", "src.rs"], true);
    let out = confirm_files(&f, &redo, "redo", &[1, 2], &[]).unwrap();
    let cur = current(&f, &out.spec);
    let src = cur
        .catalog
        .materials
        .values()
        .flatten()
        .find(|m| m.path == "src.rs")
        .expect("new src material");
    assert_eq!(src.digest, redo.sources()[1].digest(), "new digest used");
    assert_ne!(out.release, first.release, "new version published");
    assert_eq!(count(&f, "kn_releases"), 2);
}

#[test]
fn concurrent_confirmation_has_one_winner_and_keeps_its_pointer() {
    let f = setup("MARKER_P7_RACE");
    let path = f.store.path_for_test();
    let second = Store::open(&path).unwrap();
    let p1 = preview(&f, &["README.md"], true);
    let p2 = preview(&f, &["README.md"], true);
    let winner = std::cell::RefCell::new(None);

    let result = run_with(
        &f.store,
        &f.project,
        &p1,
        Confirm {
            key: "loser",
            files: &[1],
            history: &[],
        },
        |_, _| true,
        |phase| {
            if phase == Phase::Staged && winner.borrow().is_none() {
                let out = confirm(
                    &second,
                    &f.project,
                    &p2,
                    Confirm {
                        key: "winner",
                        files: &[1],
                        history: &[],
                    },
                    |_, _| true,
                )?;
                assert!(out.changed);
                winner.replace(Some(out));
            }
            Ok(())
        },
    );

    assert!(result.is_err(), "stale concurrent plan must lose");
    let winner = winner.into_inner().expect("winner ran during staging");
    let cur = current(&f, &winner.spec);
    assert_eq!(cur.stamp.version, winner.release);
    assert_eq!(count(&f, "kn_releases"), 1, "single published version");
}

#[test]
fn changed_source_is_filtered_from_current_catalog_but_keeps_gap() {
    let f = setup("MARKER_P7_FILTER");
    let p = preview(&f, &["README.md", "src.rs"], true);
    let out = confirm_files(&f, &p, "first", &[1, 2], &[]).unwrap();
    let before = current(&f, &out.spec);
    let readme_node = before
        .catalog
        .materials
        .iter()
        .find(|(_, list)| list.iter().any(|m| m.path == "README.md"))
        .map(|(node, _)| node.clone())
        .expect("README node");

    std::fs::write(f.root.join("README.md"), "new full doc body").unwrap();
    let after = current(&f, &out.spec);

    assert_eq!(after.stamp.version, out.release, "pointer unchanged");
    assert!(
        after
            .catalog
            .materials
            .get(&readme_node)
            .is_none_or(|list| list.is_empty()),
        "changed source removed from effective catalog"
    );
    assert!(after.catalog.gaps.contains(&readme_node), "gap retained");
    assert_ne!(after.stamp.effective_hash, before.stamp.effective_hash);
    assert_eq!(count(&f, "kn_releases"), 1);
}

#[test]
fn deleted_source_is_filtered_from_current_catalog_but_keeps_gap() {
    let f = setup("MARKER_P7_DELETED");
    let p = preview(&f, &["README.md", "src.rs"], true);
    let out = confirm_files(&f, &p, "first", &[1, 2], &[]).unwrap();
    let before = current(&f, &out.spec);
    let readme_node = before
        .catalog
        .materials
        .iter()
        .find(|(_, list)| list.iter().any(|m| m.path == "README.md"))
        .map(|(node, _)| node.clone())
        .expect("README node");

    std::fs::remove_file(f.root.join("README.md")).unwrap();
    let after = current(&f, &out.spec);

    assert_eq!(after.stamp.version, out.release, "pointer unchanged");
    assert!(
        after
            .catalog
            .materials
            .get(&readme_node)
            .is_none_or(|list| list.is_empty()),
        "deleted source removed from effective catalog"
    );
    assert!(after.catalog.gaps.contains(&readme_node), "gap retained");
    assert!(
        after
            .catalog
            .materials
            .values()
            .flatten()
            .any(|m| m.path == "src.rs"),
        "untouched source remains"
    );
}

struct DenySource<'a> {
    project: &'a str,
}

impl Authority for DenySource<'_> {
    fn subject(&self) -> &str {
        "user"
    }
    fn actor(&self) -> Actor {
        Actor::User
    }
    fn allows(&self, project: &str, _: &str, right: Right<'_>) -> bool {
        project == self.project && !matches!(right, Right::Source(_) | Right::Repair)
    }
}

#[test]
fn revoked_source_permission_hides_current_release() {
    let f = setup("MARKER_P7_DENY_READ");
    let p = preview(&f, &["README.md"], true);
    let out = confirm_files(&f, &p, "first", &[1], &[]).unwrap();
    let owner = DenySource {
        project: &f.project,
    };

    let read = Publications {
        store: &f.store,
        project: &f.project,
        spec: &out.spec,
        authority: &owner,
    }
    .current(None);

    assert!(read.is_err(), "revoked source permission must hide release");
    assert!(
        read.unwrap_err().to_string().contains("知识不可用"),
        "hidden like missing knowledge"
    );
}
