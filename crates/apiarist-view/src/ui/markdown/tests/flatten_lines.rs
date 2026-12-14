//! 行内拍平与切行用例：样式继承、换行切行、首尾空行处理。

use super::super::ast::MdInline;
use super::super::render::InlineStyle;
use super::super::render_inline::{flatten, split_lines};

/// F1 样式继承：Strong 里的 Code 同时带粗体与代码两个属性。
#[test]
fn flatten_inherits_style_into_nested_atoms() {
    let inlines = vec![MdInline::Strong(vec![MdInline::Code("c".into())])];
    let mut atoms = Vec::new();
    flatten(&inlines, InlineStyle::default(), &mut atoms);
    assert_eq!(atoms.len(), 1, "嵌套包装不应多切片段：{atoms:?}");
    assert_eq!(atoms[0].text, "c");
    assert!(atoms[0].code, "行内代码属性应保留");
    assert!(atoms[0].style.bold, "粗体属性应沿 Strong 继承");
}

/// F1b 链接样式：Link 内容原子带 link 标记（渲染侧据此上 ACCENT + 下划线）。
#[test]
fn flatten_marks_link_atoms() {
    let inlines = vec![MdInline::Link {
        url: "http://u".into(),
        inlines: vec![MdInline::Text("链".into())],
    }];
    let mut atoms = Vec::new();
    flatten(&inlines, InlineStyle::default(), &mut atoms);
    assert!(
        atoms.iter().all(|a| a.style.link),
        "链接内原子都应带 link 样式"
    );
}

/// F2 切行：换行原子切行，尾部换行不产生空尾行。
#[test]
fn split_lines_breaks_and_trims_trailing() {
    let mut atoms = Vec::new();
    flatten(
        &[
            MdInline::Text("a".into()),
            MdInline::Break,
            MdInline::Text("b".into()),
            MdInline::Break,
        ],
        InlineStyle::default(),
        &mut atoms,
    );
    let lines = split_lines(atoms);
    assert_eq!(lines.len(), 2, "尾部换行应被裁掉：{lines:?}");
    assert_eq!(lines[0].len(), 1);
    assert_eq!(lines[1].len(), 1);
}

/// F3 空行保留：中间的双换行切出空行（有意排版，如地址块）。
#[test]
fn split_lines_keeps_interior_blank_line() {
    let mut atoms = Vec::new();
    flatten(
        &[
            MdInline::Text("a".into()),
            MdInline::Break,
            MdInline::Break,
            MdInline::Text("b".into()),
        ],
        InlineStyle::default(),
        &mut atoms,
    );
    let lines = split_lines(atoms);
    assert_eq!(lines.len(), 3, "中间空行应保留：{lines:?}");
    assert!(lines[1].is_empty(), "第二行应为空行");
}

/// 图片占位文案：有 alt 显示 alt，无 alt 显示固定占位，不静默丢弃。
#[test]
fn image_atom_carries_placeholder_text() {
    let mut atoms = Vec::new();
    flatten(
        &[MdInline::Image { alt: String::new() }],
        InlineStyle::default(),
        &mut atoms,
    );
    assert_eq!(atoms[0].text, "[图片]", "空 alt 应落到固定占位文案");
}
