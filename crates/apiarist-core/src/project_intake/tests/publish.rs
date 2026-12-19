use super::*;

#[test]
fn old_catalog_without_materials_deserializes_as_empty() {
    let catalog: crate::knowledge::publication::Catalog =
        serde_json::from_value(serde_json::json!({"nodes": {}, "sentences": {}, "gaps": []}))
            .unwrap();

    assert!(catalog.materials.is_empty());
}

#[test]
fn mixed_selection_publishes_only_current_materials_and_gaps() {
    let f = setup("MARKER_P6_HIDDEN");
    let p = preview(&f, &["README.md", "src.rs"], true);
    assert!(p.history()[0].subject.contains("MARKER_P6_HIDDEN"));

    let out = confirm_files(&f, &p, "quick", &[1, 2], &[1]).unwrap();

    assert!(out.changed, "first confirmation creates v1");
    let cur = current(&f, &out.spec);
    assert_eq!(cur.stamp.version, out.release);
    assert_eq!(cur.catalog.nodes.len(), 3, "root plus two current nodes");
    assert!(cur.catalog.sentences.is_empty(), "no unverified sentence");
    assert_eq!(cur.catalog.gaps.len(), 2, "both current nodes stay gaps");
    assert_eq!(cur.catalog.materials.len(), 2, "two source-backed nodes");
    let all: Vec<_> = cur
        .catalog
        .materials
        .values()
        .flatten()
        .map(|m| (m.path.as_str(), m.digest.as_str()))
        .collect();
    assert!(all.contains(&("README.md", p.sources()[0].digest())));
    assert!(all.contains(&("src.rs", p.sources()[1].digest())));
    let serialized = serde_json::to_string(&cur.catalog).unwrap();
    assert!(
        !serialized.contains("MARKER_P6_HIDDEN"),
        "history must not enter the published catalog"
    );
    assert_eq!(pending_history(&f.store, &f.project).unwrap().len(), 1);
}

#[test]
fn quick_and_full_entries_share_one_v1_and_reuse_the_release() {
    let f = setup("MARKER_P6_REUSE");
    let first_preview = preview(&f, &["README.md", "src.rs"], true);
    let first = confirm_files(&f, &first_preview, "quick", &[1, 2], &[1]).unwrap();
    let events = count(&f, "kn_tree_events");

    let second_preview = preview(&f, &["README.md", "src.rs"], true);
    let second = confirm_files(&f, &second_preview, "full", &[1, 2], &[1]).unwrap();

    assert_eq!(second.release, first.release, "same release id");
    assert_eq!(second.spec, first.spec, "same intake spec");
    assert!(!second.changed, "no empty version");
    assert_eq!(count(&f, "kn_releases"), 1, "only one v1 exists");
    assert_eq!(count(&f, "kn_tree_events"), events, "tree unchanged");
    assert_eq!(pending_history(&f.store, &f.project).unwrap().len(), 1);
}

#[test]
fn file_change_after_preview_blocks_before_any_spec_or_release() {
    let f = setup("MARKER_P7_CHANGED");
    let p = preview(&f, &["README.md", "src.rs"], true);
    std::fs::write(f.root.join("README.md"), "new full doc body").unwrap();

    let err = confirm_files(&f, &p, "changed", &[1], &[]).unwrap_err();

    assert!(err.to_string().contains("来源已变化，请重新分析"), "{err}");
    assert!(f.store.list_specs(&f.project).unwrap().is_empty());
    assert_eq!(count(&f, "kn_releases"), 0);
    assert_eq!(count(&f, "kn_project_sources"), 0);
}

#[test]
fn revoked_permission_blocks_before_any_spec_or_release() {
    let f = setup("MARKER_P7_DENIED");
    let p = preview(&f, &["README.md", "src.rs"], true);

    let err = confirm(
        &f.store,
        &f.project,
        &p,
        Confirm {
            key: "denied",
            files: &[1],
            history: &[1],
        },
        |_, path| path != "README.md",
    )
    .unwrap_err();

    assert!(err.to_string().contains("授权已撤回，请重新分析"), "{err}");
    assert!(f.store.list_specs(&f.project).unwrap().is_empty());
    assert_eq!(count(&f, "kn_releases"), 0);
}

#[test]
fn history_only_cannot_be_confirmed_as_current_knowledge() {
    let f = setup("MARKER_P7_HISTORY_ONLY");
    let p = preview(&f, &[], true);

    let err = confirm(
        &f.store,
        &f.project,
        &p,
        Confirm {
            key: "history",
            files: &[],
            history: &[1],
        },
        |_, _| true,
    )
    .unwrap_err();

    assert!(err.to_string().contains("请选择要保存的当前资料"), "{err}");
    assert_eq!(count(&f, "kn_releases"), 0);
    assert!(pending_history(&f.store, &f.project).unwrap().is_empty());
}
