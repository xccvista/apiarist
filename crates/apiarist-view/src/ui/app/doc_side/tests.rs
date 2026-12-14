//! 侧栏口径的单测：详情缺与不缺、`0` 与「没有」的分别都在这里锁住。

use chrono::TimeZone;
use serde_json::json;

use super::{doc_side_cards, DocCard, DASH, DETAIL_PENDING};

fn card<'a>(cards: &'a [DocCard], title: &str) -> &'a DocCard {
    cards
        .iter()
        .find(|c| c.title == title)
        .expect("侧栏应有该卡")
}

fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::FixedOffset::east_opt(0)
        .and_then(|of| of.with_ymd_and_hms(2026, 12, 5, 12, 0, 0).single())
        .map(|at| at.with_timezone(&chrono::Utc))
        .unwrap_or_else(chrono::Utc::now)
}

#[test]
fn missing_asset_row_yields_no_cards() {
    assert!(doc_side_cards(None, None, now()).is_empty());
}

#[test]
fn asset_row_without_detail_shows_six_cards_with_pending_placeholders() {
    let row = json!({
        "id": "a1", "kind": "doc", "state": "artifact", "origin": "tool",
        "size": 2048, "ref_count": 0, "restorable": true,
        "content_hash": "0123456789abcdef0123456789abcdef",
        "created_at": 1_700_000_000_i64, "updated_at": 1_700_000_000_i64,
        "session_id": "s1", "path": "/tmp/a.md"
    });
    let cards = doc_side_cards(Some(&row), None, now());
    assert_eq!(cards.len(), 6);
    // 详情没到：变动分析 / 删除条件 / 引用对象三处写「详情未加载」，不是「无」。
    assert_eq!(card(&cards, "变动分析").rows[0].1, DETAIL_PENDING);
    assert_eq!(card(&cards, "什么时候可以删除").rows[0].1, DETAIL_PENDING);
    assert_eq!(card(&cards, "引用信号").rows[1].1, DETAIL_PENDING);
    // 行上就有的事实照写：大小走 fmt_size，指纹只留前缀。
    assert_eq!(card(&cards, "修改信息").rows[0].1, "2.0 KB");
    assert_eq!(card(&cards, "修改信息").rows[1].1, "0123456789ab");
}

#[test]
fn detail_fills_changes_refs_and_condition() {
    let row = json!({
        "id": "a1",
        "kind": "doc",
        "state": "artifact",
        "origin": "tool",
        "size": 2048,
        "content_hash": "0123456789abcdef0123456789abcdef",
        "ref_count": 0,
        "restorable": true,
        "created_at": 1_700_000_000_i64,
        "updated_at": 1_700_000_000_i64,
        "session_id": "s1",
        "path": "/tmp/a.md"
    });
    let detail = json!({
        "events": [
            {"at": 1_700_000_000_i64, "action": "create"},
            {"at": 1_700_000_060_i64, "action": "update"}
        ],
        "refs": [
            {"kind": "session", "ref_id": "s9"}
        ],
        "delete_condition": "零引用且已过保留期"
    });
    let cards = doc_side_cards(Some(&row), Some(&detail), now());

    let changes = card(&cards, "变动分析");
    assert_eq!(changes.rows.len(), 2, "详情到位时变动分析应列出两条事件");
    assert_eq!(changes.rows[0].1, "create", "变动分析第一行应取事件动作");
    assert_eq!(changes.rows[1].1, "update", "变动分析第二行应取事件动作");
    assert!(!changes.rows[0].0.is_empty(), "变动分析时间标签不应为空");
    assert_ne!(changes.rows[0].0, DASH, "变动分析时间标签不应为占位");
    assert!(!changes.rows[1].0.is_empty(), "变动分析时间标签不应为空");
    assert_ne!(changes.rows[1].0, DASH, "变动分析时间标签不应为占位");

    let refs = card(&cards, "引用信号");
    assert_eq!(refs.rows.len(), 2, "引用信号应包含引用数与一条引用对象");
    assert_eq!(refs.rows[1].0, "session", "引用对象标签应取 kind");
    assert_eq!(refs.rows[1].1, "s9", "引用对象值应取 ref_id");

    let purge = card(&cards, "什么时候可以删除");
    assert_eq!(
        purge.rows[0].1, "零引用且已过保留期",
        "可删除条件应取详情字段"
    );
}

#[test]
fn missing_fields_render_dash_not_zero() {
    let row = json!({"id": "a1"});
    let cards = doc_side_cards(Some(&row), None, now());

    let tags = card(&cards, "标签");
    assert_eq!(tags.rows.len(), 3, "标签卡应有三行");
    assert!(
        tags.rows.iter().all(|(_, value)| value.as_str() == DASH),
        "标签缺失字段应全为占位"
    );

    let revision = card(&cards, "修改信息");
    assert!(
        revision
            .rows
            .iter()
            .all(|(_, value)| value.as_str() == DASH),
        "修改信息缺失字段应全为占位"
    );

    let purge = card(&cards, "什么时候可以删除");
    assert_eq!(purge.rows[1].1, DASH, "可恢复缺失时不应默认成否");
}

#[test]
fn zero_ref_count_is_not_missing() {
    let row = json!({"id": "a1", "ref_count": 0, "size": 0});
    let cards = doc_side_cards(Some(&row), None, now());

    let refs = card(&cards, "引用信号");
    assert_eq!(refs.rows[0].1, "0", "引用数为 0 时应显示 0");
    assert_ne!(refs.rows[0].1, DASH, "引用数为 0 时不应显示占位");

    let revision = card(&cards, "修改信息");
    assert_eq!(revision.rows[0].1, "0 B", "大小为 0 时应显示 0 B");
    assert_eq!(revision.rows[2].1, "0", "引用数为 0 时应显示 0");
}

#[test]
fn detail_lists_are_capped_and_empty_lists_say_none() {
    let row = json!({"id": "a1", "ref_count": 0});
    let events = (0_i64..8)
        .map(|i| json!({"at": 1_700_000_000_i64 + i * 60, "action": format!("e{i}")}))
        .collect::<Vec<_>>();
    let refs = (0_i64..8)
        .map(|i| json!({"kind": format!("k{i}"), "ref_id": format!("r{i}")}))
        .collect::<Vec<_>>();
    let detail = json!({"events": events, "refs": refs});
    let cards = doc_side_cards(Some(&row), Some(&detail), now());

    assert_eq!(card(&cards, "变动分析").rows.len(), 5, "变动分析最多列五条");
    assert_eq!(
        card(&cards, "引用信号").rows.len(),
        6,
        "引用信号最多列引用数加五条引用对象"
    );

    let empty_detail = json!({});
    let cards = doc_side_cards(Some(&row), Some(&empty_detail), now());
    assert_eq!(
        card(&cards, "变动分析").rows[0].1,
        "无记录",
        "详情到位但事件为空应写无记录"
    );
    assert_eq!(
        card(&cards, "引用信号").rows[1].1,
        "无引用",
        "详情到位但引用为空应写无引用"
    );
    assert_eq!(
        card(&cards, "什么时候可以删除").rows[0].1,
        DASH,
        "详情到位但缺可删除条件应写占位"
    );
    assert_ne!(
        card(&cards, "什么时候可以删除").rows[0].1,
        DETAIL_PENDING,
        "详情已到位时不应写详情未加载"
    );
}
