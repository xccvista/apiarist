//! human 决策节点创建侧校验（B4 + A3）：ask 创建期定稿、单 scope human ≤ 2。

use super::super::{ask_json, setup};
use super::human_scope;
use serde_json::json;

#[test]
fn create_validates_ask_and_caps_human_count() {
    let (store, _dir) = setup();
    let sid = human_scope(&store, 5);

    // 缺 branches → 拒。
    let bad = json!({ "question": "q", "options": ["A"] });
    assert!(store.create_human_task(&sid, "决策", None, &bad).is_err());
    // branches 键不在选项里 → 拒。
    let bad2 = json!({
        "question": "q", "options": ["A"],
        "branches": { "B": [{ "title": "x" }] }
    });
    assert!(store.create_human_task(&sid, "决策", None, &bad2).is_err());
    // 空标题 → 拒。
    assert!(store
        .create_human_task(&sid, "  ", None, &ask_json())
        .is_err());

    // 两个 OK，第三个拒（A3 防误用）。
    let d1 = store
        .create_human_task(&sid, "决策一", None, &ask_json())
        .unwrap();
    let d2 = store
        .create_human_task(&sid, "决策二", None, &ask_json())
        .unwrap();
    assert_eq!(d1.kind, "human");
    assert_eq!(d2.kind, "human");
    let err = store
        .create_human_task(&sid, "决策三", None, &ask_json())
        .unwrap_err();
    assert!(err.to_string().contains("最多 2 个"), "实际: {err}");
}
