//! industry 测试：导入导出与目录扫描。

use super::super::*;
use super::common::*;
use serde_json::json;

#[test]
fn import_report_and_roundtrip_export() {
    let (_dir, store) = setup();
    let values = vec![sample("software"), sample("trading"), json!({"id": "Bad"})];
    let report = preview_import(&store, &values).unwrap();
    assert_eq!(report.total, 3);
    assert_eq!(report.new_count, 2);
    assert_eq!(report.invalid_count, 1);

    let summary = apply_import(&store, &values, "tester").unwrap();
    assert_eq!(summary.added, 2);
    assert_eq!(summary.invalid, 1);
    assert_eq!(store.list_industry_packs(false).unwrap().len(), 2);

    // 扩展字段往返一致。
    let exported = export(&store).unwrap();
    assert_eq!(exported.len(), 2);
    let software = exported
        .iter()
        .find(|v| v["id"] == "software")
        .unwrap()
        .clone();
    assert_eq!(software["generatedTools"][0]["name"], "保留扩展字段");
    let again = preview_import(&store, &[software]).unwrap();
    assert_eq!(again.unchanged_count, 1, "原样导出再导入应无变化");

    // 已存在且内容变化 → 草稿，不覆盖正式修订。
    let mut changed = sample("software");
    changed["summary"] = json!("新摘要");
    let summary = apply_import(&store, &[changed], "tester").unwrap();
    assert_eq!(summary.drafted, 1);
    assert_eq!(store.get_industry_pack("software").unwrap().unwrap().rev, 1);
    assert!(store.get_pack_draft("software").unwrap().is_some());
}

#[test]
fn import_rejects_all_invalid_and_deleted_targets() {
    let (_dir, store) = setup();
    assert!(apply_import(&store, &[json!({"id": "Bad"})], "tester").is_err());
    assert!(apply_import(&store, &[], "tester").is_err());
    register(&store, &sample("old"), "tester", None).unwrap();
    set_deleted(&store, "old", true, "tester").unwrap();
    let report = preview_import(&store, &[sample("old")]).unwrap();
    assert_eq!(report.invalid_count, 1);
    assert!(report.items[0]
        .reason
        .as_deref()
        .unwrap()
        .contains("软删除"));
}

#[test]
fn scan_directory_previews_and_imports() {
    let (dir, store) = setup();
    let packs = dir.join("packs");
    std::fs::create_dir_all(&packs).unwrap();
    std::fs::write(packs.join("a.json"), sample("software").to_string()).unwrap();
    std::fs::write(
        packs.join("b.json"),
        json!([sample("trading"), { "id": "broken" }]).to_string(),
    )
    .unwrap();
    std::fs::write(packs.join("bad.json"), "{not json").unwrap();
    std::fs::write(packs.join("note.txt"), "ignored").unwrap();

    let report = scan_dir(&store, packs.to_str().unwrap()).unwrap();
    assert_eq!(report.files, 3);
    assert_eq!(report.packs, 3);
    assert_eq!(report.new_count, 2);
    assert_eq!(report.invalid_count, 1);
    assert_eq!(report.errors.len(), 1);
    assert!(report.errors[0].contains("bad.json"));
    assert!(report.items.iter().all(|i| i.path.contains(".json")));

    let (_, summary) = scan_import(&store, packs.to_str().unwrap(), "tester").unwrap();
    assert_eq!(summary.added, 2);
    assert_eq!(summary.invalid, 1);
    assert!(store.get_industry_pack("software").unwrap().is_some());
    assert!(store.get_industry_pack("trading").unwrap().is_some());
}
