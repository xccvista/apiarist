use super::*;
use crate::knowledge::reader::call;
use serde_json::Value;
use std::{fs, path::Path};
fn request(f: &Case, action: Value) -> anyhow::Result<Value> {
    let method = if action["action"] == "export" {
        "knowledge/reader/change"
    } else {
        "knowledge/reader/get"
    };
    call(
        &f.store,
        method,
        &json!({"projectId":"default","specId":f.spec,"request":action}),
    )
    .map(|v| v["page"].clone())
}
fn plan(f: &Case, root: &Path) -> Value {
    f.store
        .set_project_root_dir("default", root.to_str().unwrap())
        .unwrap();
    f.adopt(proposal(&f.root, "导出目标", Kind::Goal));
    let api = f.publications();
    api.publish("v1", &api.prepare().unwrap()).unwrap();
    request(f, json!({"action":"exportPreview"})).unwrap()["plan"].clone()
}
#[test]
fn export_never_overwrites_a_concurrent_edit_or_readme() {
    let f = Case::new();
    let dir = crate::testkit::temp_dir("export");
    let readme = dir.join("README.md");
    fs::write(&readme, "用户内容").unwrap();
    let p = plan(&f, &dir);
    let target = Path::new(p["destination"].as_str().unwrap());
    assert!(!target.exists());
    fs::write(target, "手改").unwrap();
    let err = request(&f, json!({"action":"export","plan":p})).unwrap_err();
    assert!(err.to_string().contains("手改"));
    assert_eq!(fs::read_to_string(target).unwrap(), "手改");
    assert_eq!(fs::read_to_string(readme).unwrap(), "用户内容");
    assert_eq!(
        request(&f, json!({"action":"exportPreview"})).unwrap()["plan"]["state"],
        "conflict"
    );
}
#[test]
fn retry_restores_missing_export_and_preserves_an_independent_copy() {
    let f = Case::new();
    let dir = crate::testkit::temp_dir("retry");
    let p = plan(&f, &dir);
    let target = Path::new(p["destination"].as_str().unwrap());
    let copy = Path::new(p["recovery"].as_str().unwrap());
    let run = || request(&f, json!({"action":"export","plan":p}));
    let first = run().unwrap();
    assert_eq!(run().unwrap(), first);
    let data = fs::read_to_string(copy).unwrap();
    assert!(data.contains("导出目标") && data.contains("仅有权的匹配订单"));
    fs::remove_file(target).unwrap();
    run().unwrap();
    assert_eq!(fs::read_to_string(target).unwrap(), data);
    fs::write(target, "改动").unwrap();
    assert!(run().unwrap_err().to_string().contains("手改"));
    assert_eq!(fs::read_to_string(copy).unwrap(), data);
}
#[test]
fn changed_evidence_or_forged_path_invalidates_preview() {
    let f = Case::new();
    let dir = crate::testkit::temp_dir("stale");
    let item = f.proven(&f.root, "已验证", dir.join("run").to_str().unwrap());
    let key = card(&item).to_owned();
    f.adopt(item);
    let p = plan(&f, &dir);
    assert!(
        p["content"].as_str().unwrap().contains("已验证"),
        "预览必须含仍有效的执行证据"
    );
    let mut forged = p.clone();
    forged["destination"] = json!(dir.join("README.md"));
    let run = |plan| {
        request(&f, json!({"action":"export","plan":plan}))
            .unwrap_err()
            .to_string()
    };
    assert!(run(forged).contains("计划变化"));
    decide_verdict(&f.store, &key, "unverified", None, None, None).unwrap();
    assert!(run(p).contains("计划变化"));
    assert_eq!(fs::read_dir(&*dir).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(dir.join("run")).unwrap(), "已验证");
}

#[test]
fn damaged_recovery_blocks_export_without_destroying_either_file() {
    let f = Case::new();
    let dir = crate::testkit::temp_dir("recovery");
    let p = plan(&f, &dir);
    let copy = Path::new(p["recovery"].as_str().unwrap());
    let target = Path::new(p["destination"].as_str().unwrap());
    fs::write(copy, "保留").unwrap();
    let run = || request(&f, json!({"action":"export","plan":p}));
    assert!(run().unwrap_err().to_string().contains("恢复副本"));
    assert!(!target.exists());
    assert_eq!(fs::read_to_string(copy).unwrap(), "保留");
    let saved = copy.with_extension("saved");
    fs::rename(copy, &saved).unwrap();
    run().unwrap();
    assert_eq!(fs::read_to_string(saved).unwrap(), "保留");
    assert_eq!(fs::read_to_string(target).unwrap(), p["content"]);
}
