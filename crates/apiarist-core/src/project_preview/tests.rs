use super::*;
use crate::testkit::{temp_dir, TempDir};

fn fixture() -> (TempDir, Preview) {
    let root = temp_dir("preview");
    fs::write(root.join("doc"), "abc").unwrap();
    fs::write(root.join("code"), "def").unwrap();
    fs::write(root.join("excluded"), [255]).unwrap();
    let preview = Preview::analyze(&root, &["doc".into(), "code".into()]).unwrap();
    (root, preview)
}

#[test]
fn only_selected_documents_are_rechecked() {
    let (root, preview) = fixture();
    fs::remove_file(root.join("code")).unwrap();

    let result = preview.recheck(&[1], |_, path| path == "doc").unwrap();

    assert_eq!(result.len(), 1, "only one document selected");
    assert_eq!(result[0].path, "doc", "selected document");
}

#[test]
fn cancellation_never_checks_permissions_again() {
    let (_root, preview) = fixture();

    let result = preview
        .recheck(&[], |_, _| panic!("unexpected read"))
        .unwrap();

    assert!(result.is_empty(), "cancel must discard every source");
}

#[test]
fn same_length_change_invalidates_preview() {
    let (root, preview) = fixture();
    fs::write(root.join("doc"), "xyz").unwrap();

    let err = preview.recheck(&[1], |_, _| true).unwrap_err();

    assert!(err.to_string().contains("来源已变化"), "{err}");
}

#[test]
fn revoked_permission_blocks_before_opening() {
    let (root, preview) = fixture();
    fs::remove_file(root.join("doc")).unwrap();

    let err = preview.recheck(&[1], |_, _| false).unwrap_err();

    assert!(err.to_string().contains("授权已撤回"), "{err}");
}

#[test]
fn missing_source_cannot_be_reused() {
    let (root, preview) = fixture();
    fs::remove_file(root.join("doc")).unwrap();

    let err = preview.recheck(&[1], |_, _| true).unwrap_err();

    assert!(err.to_string().contains("重新分析"), "{err}");
}

#[test]
fn selection_must_reference_distinct_existing_sources() {
    for (ids, message) in [(vec![0], "无效"), (vec![3], "无效"), (vec![1, 1], "重复")] {
        let (_root, preview) = fixture();

        let err = preview.recheck(&ids, |_, _| true).unwrap_err();

        assert!(err.to_string().contains(message), "{err}");
    }
}

#[test]
fn forbidden_paths_fail_before_access() {
    for path in [
        "",
        "../file",
        "/abs",
        "doc.",
        "doc ",
        "a/./b",
        "a//b",
        "a\\.Git\\config",
        ".apiarist/data",
        "x:y",
        "a\nb",
    ] {
        let err = validate(path).unwrap_err();

        assert!(err.to_string().contains("路径"), "{path:?}: {err}");
    }
}

#[test]
fn scope_is_bounded_and_unique() {
    let root = temp_dir("scope");
    let files: Vec<_> = (0..32).map(|i| i.to_string()).collect();
    for name in &files {
        fs::write(root.join(name), "").unwrap();
    }

    let result = Preview::analyze(&root, &files).unwrap();

    assert_eq!(result.sources().len(), 32, "inclusive upper limit");
    for (bad, message) in [
        (vec![], "请选择"),
        (vec!["a".into(); 33], "请选择"),
        (vec!["a/b".into(), "a\\b".into()], "重复"),
    ] {
        let err = Preview::analyze(&root, &bad).err().expect("invalid scope");
        assert!(err.to_string().contains(message), "{err}");
    }
}

#[cfg(windows)]
#[test]
fn windows_device_names_are_rejected() {
    for path in ["con", "COM1", "con.txt", "nul", "lpt9", "com¹", "con .txt"] {
        let err = validate(path).unwrap_err();
        assert!(err.to_string().contains("设备"), "{path:?}: {err}");
    }
}

#[cfg(windows)]
#[test]
fn regular_names_are_not_mistaken_for_devices() {
    for path in ["console", "com10", "lptable"] {
        assert!(validate(path).is_ok(), "{path:?} should be allowed");
    }
}

#[cfg(windows)]
fn make_junction(link: &std::path::Path, target: &std::path::Path) {
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "mklink /J should succeed");
}

#[cfg(windows)]
#[test]
fn reparse_point_root_is_rejected() {
    let root = temp_dir("junction-root");
    let outside = temp_dir("outside");
    fs::write(outside.join("doc"), "abc").unwrap();
    let link = root.join("link");
    make_junction(&link, &outside);

    let err = Preview::analyze(&link, &["doc".into()])
        .err()
        .expect("junction root must be rejected");

    assert!(err.to_string().contains("重解析点"), "{err}");
}

#[cfg(windows)]
#[test]
fn reparse_point_segment_is_rejected() {
    let root = temp_dir("junction-seg");
    let outside = temp_dir("outside");
    fs::write(outside.join("doc"), "abc").unwrap();
    let link = root.join("link");
    make_junction(&link, &outside);

    let err = Preview::analyze(&root, &["link/doc".into()])
        .err()
        .expect("junction segment must be rejected");

    assert!(err.to_string().contains("重解析点"), "{err}");
}

#[test]
fn only_bounded_text_is_accepted() {
    let root = temp_dir("size");
    fs::write(root.join("doc"), vec![b'x'; 1024 * 1024]).unwrap();

    let canonical = root.canonicalize().unwrap();
    let source = inspect(&canonical, "doc").unwrap();

    assert_eq!(source.bytes, 1048576, "inclusive size limit");
    for (bytes, message) in [
        (vec![b'x'; 1048577], "1 MiB"),
        (vec![0], "二进制"),
        (vec![255], "UTF-8"),
    ] {
        fs::write(root.join("doc"), bytes).unwrap();
        let err = inspect(&canonical, "doc").unwrap_err();
        assert!(err.to_string().contains(message), "{err}");
    }
}
