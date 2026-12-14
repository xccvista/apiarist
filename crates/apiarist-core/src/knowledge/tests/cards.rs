//! 知识卡聚合与状态机测试：summary 水位 / pending 计数 / 未决重分类 / 吸收态。

use super::super::*;
use super::setup;

#[test]
fn summary_reports_ledger_watermark_and_pending_cards() {
    let (_dir, store, spec) = setup();
    create_source(&store, "default", &spec, "a.md", None, "x").unwrap();
    let snap = lock(&store, "default", &spec, "tester", None, false).unwrap();
    add_card(&store, &snap.id, "结论", "已定稿", "finalized", None).unwrap();
    add_card(&store, &snap.id, "冲突", "待裁定", "conflict", None).unwrap();
    let sum = summary(&store, "default").unwrap();
    assert_eq!(sum.max_seq, 1);
    assert_eq!(sum.locked_count, 1);
    assert_eq!(sum.source_count, 1);
    assert_eq!(sum.pending_count, 1);
    assert_eq!(sum.specs.len(), 1);
}

#[test]
fn pending_state_machine_and_shared_count() {
    let (_dir, store, spec) = setup();
    create_source(&store, "default", &spec, "a.md", None, "x").unwrap();
    let snap = lock(&store, "default", &spec, "tester", None, false).unwrap();
    let draft = add_card(&store, &snap.id, "草稿", "待裁定", "draft", None).unwrap();
    let conflict = add_card(&store, &snap.id, "冲突", "待裁定", "conflict", None).unwrap();
    let finalized = add_card(&store, &snap.id, "结论", "已定稿", "finalized", None).unwrap();

    let list = pending(&store, "default", Some(&spec)).unwrap();
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|c| c.seq == snap.seq));
    assert_eq!(
        store
            .count_pending_kn_cards("default", Some(&spec))
            .unwrap(),
        2,
        "知识与链路共用同一计数口径"
    );

    // 未决项可重分类，定稿后成为吸收态。
    let moved = decide_card(&store, &conflict.id, "unknown").unwrap();
    assert_eq!(moved.status, "unknown");
    assert!(decide_card(&store, &conflict.id, "unknown").is_err());
    let confirmed = decide_card(&store, &draft.id, "finalized").unwrap();
    assert_eq!(confirmed.status, "finalized");
    assert!(
        decide_card(&store, &draft.id, "draft").is_err(),
        "定稿不可回退"
    );
    assert!(store.decide_kn_card(&finalized.id, "conflict").is_err());
    assert_eq!(pending(&store, "default", Some(&spec)).unwrap().len(), 1);

    // 项目隔离：其他项目看不到。
    let other = store.create_project("另一个项目", None).unwrap();
    assert!(pending(&store, &other.id, None).unwrap().is_empty());
}
