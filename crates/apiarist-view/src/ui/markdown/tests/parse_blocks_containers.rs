//! 容器类块用例：列表（嵌套 / 有序 / 任务）与表格。
//!
//! 从 `parse_blocks.rs` 按职责拆出（300 行门禁）：文本类块留原文件，
//! 「有子结构的块」集中到这里。期望值同样来自规范文本手工推演。

use super::super::ast::{MdAlign, MdBlock, MdInline};
use super::super::parse::parse_markdown;

/// P9 嵌套列表：缩进两格的子列表挂进父项块序列。
#[test]
fn nested_list_attaches_to_parent_item() {
    let blocks = parse_markdown("- a\n- b\n  - c");
    let outer = match blocks.first() {
        Some(MdBlock::List {
            ordered,
            start,
            items,
        }) => {
            assert!(!ordered, "短横线列表应为无序");
            assert_eq!(*start, 1);
            assert_eq!(items.len(), 2, "外层应两项：{items:?}");
            items
        }
        other => panic!("应为 List 块，实际 {other:?}"),
    };
    let nested = match &outer[1].blocks[1] {
        MdBlock::List { items, .. } => items,
        other => panic!("第二项内应套嵌套列表，实际 {other:?}"),
    };
    assert_eq!(
        outer[1].blocks[0],
        MdBlock::Paragraph(vec![MdInline::Text("b".into())]),
        "紧凑列表项的裸行内内容应隐式补成段落"
    );
    assert_eq!(
        nested[0].blocks,
        vec![MdBlock::Paragraph(vec![MdInline::Text("c".into())])],
        "嵌套项内容应为段落 c"
    );
}

/// P10 有序列表：记录起始编号，逐项收集。
#[test]
fn ordered_list_keeps_start_number() {
    let blocks = parse_markdown("3. x\n4. y");
    match blocks.first() {
        Some(MdBlock::List {
            ordered,
            start,
            items,
        }) => {
            assert!(*ordered, "数字列表应为有序");
            assert_eq!(*start, 3, "起始编号应取首项");
            assert_eq!(items.len(), 2);
        }
        other => panic!("应为 List 块，实际 {other:?}"),
    }
}

/// P11 任务列表：勾选标记进 checked，普通列表项保持 None。
#[test]
fn task_list_records_checked_state() {
    let blocks = parse_markdown("- [x] 成\n- [ ] 败\n- 普通");
    match blocks.first() {
        Some(MdBlock::List { items, .. }) => {
            assert_eq!(items.len(), 3);
            assert_eq!(items[0].checked, Some(true), "[x] 应为已勾选");
            assert_eq!(items[1].checked, Some(false), "[ ] 应为未勾选");
            assert_eq!(items[2].checked, None, "普通项无勾选态");
        }
        other => panic!("应为 List 块，实际 {other:?}"),
    }
}

/// P14 表格：表头 / 表体 / 列对齐三样都要折对。
#[test]
fn table_captures_head_rows_and_alignment() {
    let blocks = parse_markdown("| a | b |\n|:---|---:|\n| 1 | 2 |");
    match blocks.first() {
        Some(MdBlock::Table {
            alignments,
            head,
            rows,
        }) => {
            assert_eq!(
                alignments,
                &vec![MdAlign::Left, MdAlign::Right],
                "对齐行应逐列解析"
            );
            assert_eq!(
                head,
                &vec![
                    vec![MdInline::Text("a".into())],
                    vec![MdInline::Text("b".into())]
                ],
                "表头两格"
            );
            assert_eq!(
                rows,
                &vec![vec![
                    vec![MdInline::Text("1".into())],
                    vec![MdInline::Text("2".into())]
                ]],
                "表体一行两格"
            );
        }
        other => panic!("应为 Table 块，实际 {other:?}"),
    }
}
