//! 块级解析用例：`parse_markdown` 的事件折叠是否符合 CommonMark 口径。
//!
//! 期望值全部来自 CommonMark / GFM 规范文本手工推演，不是把解析器输出抄一遍。

use super::super::ast::{MdBlock, MdInline};
use super::super::parse::parse_markdown;

/// P1 空输入：没有块，也不 panic。
#[test]
fn empty_input_yields_no_blocks() {
    assert_eq!(parse_markdown(""), Vec::new());
    assert_eq!(parse_markdown("\n\n"), Vec::new());
}

/// P2 标题级别：ATX 1–6 级折成 Heading，级别原样保留。
#[test]
fn heading_levels_are_preserved() {
    assert_eq!(
        parse_markdown("# 甲"),
        vec![MdBlock::Heading {
            level: 1,
            inlines: vec![MdInline::Text("甲".into())]
        }]
    );
    assert_eq!(
        parse_markdown("## 乙"),
        vec![MdBlock::Heading {
            level: 2,
            inlines: vec![MdInline::Text("乙".into())]
        }]
    );
    assert_eq!(
        parse_markdown("###### 己"),
        vec![MdBlock::Heading {
            level: 6,
            inlines: vec![MdInline::Text("己".into())]
        }]
    );
}

/// P3 围栏代码块：内容是原文，语言取信息串首词；
/// 代码里的反引号与星号绝不能再被行内解析打碎（根因 2 的回归守卫）。
#[test]
fn fenced_code_block_keeps_content_verbatim() {
    let blocks = parse_markdown("```rust\nlet s = \"`x**y`\";\n```");
    assert_eq!(blocks.len(), 1, "围栏块应折成单块：{blocks:?}");
    match &blocks[0] {
        MdBlock::Code { lang, code } => {
            assert_eq!(lang, "rust", "语言取信息串首词");
            assert_eq!(code.trim_end_matches('\n'), "let s = \"`x**y`\";");
        }
        other => panic!("应为 Code 块，实际 {other:?}"),
    }
}

/// P4 未闭合围栏（流式中间态）：解析到文末收敛为代码块，不丢内容。
#[test]
fn unclosed_fence_converges_at_eof() {
    let blocks = parse_markdown("```rust\nlet x = `a`;");
    assert_eq!(blocks.len(), 1, "未闭合围栏应在 EOF 收敛：{blocks:?}");
    match &blocks[0] {
        MdBlock::Code { lang, code } => {
            assert_eq!(lang, "rust");
            assert_eq!(code.trim_end_matches('\n'), "let x = `a`;");
        }
        other => panic!("应为 Code 块，实际 {other:?}"),
    }
}

/// P5 缩进代码块：4 空格缩进折成无语言的 Code。
#[test]
fn indented_code_block_has_empty_lang() {
    let blocks = parse_markdown("    indented code");
    match blocks.first() {
        Some(MdBlock::Code { lang, code }) => {
            assert_eq!(lang, "");
            assert_eq!(code.trim_end_matches('\n'), "indented code");
        }
        other => panic!("应为 Code 块，实际 {other:?}"),
    }
}

/// P6 行内结构：粗体 / 行内代码 / 斜体的切分与相邻文本合并。
#[test]
fn inline_strong_code_emphasis_structure() {
    let blocks = parse_markdown("**粗** `码` *斜*");
    assert_eq!(
        blocks,
        vec![MdBlock::Paragraph(vec![
            MdInline::Strong(vec![MdInline::Text("粗".into())]),
            MdInline::Text(" ".into()),
            MdInline::Code("码".into()),
            MdInline::Text(" ".into()),
            MdInline::Emphasis(vec![MdInline::Text("斜".into())]),
        ])],
        "行内三段与两侧空格应逐一对上"
    );
}

/// P6b 删除线与链接：GFM 删除线进 Strike，链接保留 url。
#[test]
fn strikethrough_and_link_carry_payload() {
    let blocks = parse_markdown("~~删~~ [链](http://u)");
    assert_eq!(
        blocks,
        vec![MdBlock::Paragraph(vec![
            MdInline::Strike(vec![MdInline::Text("删".into())]),
            MdInline::Text(" ".into()),
            MdInline::Link {
                url: "http://u".into(),
                inlines: vec![MdInline::Text("链".into())],
            },
        ])],
        "删除线与链接结构应逐一对上"
    );
}

/// P7 段内软换行保留为 Break（与本模块注释的裁定一致：聊天按换行渲染）。
#[test]
fn soft_break_inside_paragraph_is_kept() {
    assert_eq!(
        parse_markdown("a\nb"),
        vec![MdBlock::Paragraph(vec![
            MdInline::Text("a".into()),
            MdInline::Break,
            MdInline::Text("b".into()),
        ])],
        "相邻两行应是同段内的换行，不拆段"
    );
}

/// P8 空行分段：双换行拆成两个独立段落。
#[test]
fn blank_line_splits_paragraphs() {
    assert_eq!(
        parse_markdown("a\n\nb"),
        vec![
            MdBlock::Paragraph(vec![MdInline::Text("a".into())]),
            MdBlock::Paragraph(vec![MdInline::Text("b".into())]),
        ],
        "空行两侧应是两个段落"
    );
}

/// P12 引用块：内部照常解析行内结构。
#[test]
fn quote_wraps_parsed_blocks() {
    let blocks = parse_markdown("> 引用 **粗**");
    assert_eq!(
        blocks,
        vec![MdBlock::Quote(vec![MdBlock::Paragraph(vec![
            MdInline::Text("引用 ".into()),
            MdInline::Strong(vec![MdInline::Text("粗".into())]),
        ])])],
        "引用应包一个已解析的段落"
    );
}

/// P13 分隔线：夹在段落之间折成 ThematicBreak。
#[test]
fn thematic_break_between_paragraphs() {
    assert_eq!(
        parse_markdown("上文\n\n---\n\n下文"),
        vec![
            MdBlock::Paragraph(vec![MdInline::Text("上文".into())]),
            MdBlock::ThematicBreak,
            MdBlock::Paragraph(vec![MdInline::Text("下文".into())]),
        ],
        "分隔线应独立成块"
    );
}

/// P15 HTML 块降级：原文保留成 Html 块，不执行不吞掉。
#[test]
fn html_block_degrades_to_raw_text() {
    let blocks = parse_markdown("<div>hi</div>");
    match blocks.first() {
        Some(MdBlock::Html(raw)) => assert_eq!(raw.trim(), "<div>hi</div>"),
        other => panic!("应为 Html 块，实际 {other:?}"),
    }
}

/// P16 图片占位：alt 文案进 Image，url 不显示但解析不报错。
#[test]
fn image_degrades_to_alt_placeholder() {
    assert_eq!(
        parse_markdown("![图](http://u)"),
        vec![MdBlock::Paragraph(vec![MdInline::Image {
            alt: "图".into()
        }])],
        "图片应折成带 alt 的占位"
    );
}

/// P17 相邻文本合并：中英混排 + 粗体只切出必要片段，不碎片化。
#[test]
fn adjacent_text_is_merged() {
    assert_eq!(
        parse_markdown("中文**粗**中文"),
        vec![MdBlock::Paragraph(vec![
            MdInline::Text("中文".into()),
            MdInline::Strong(vec![MdInline::Text("粗".into())]),
            MdInline::Text("中文".into()),
        ])],
        "应恰好三段，不多切"
    );
}

/// P18 参考链接：定义在别处的 url 要解析进 Link。
#[test]
fn reference_link_resolves_url() {
    let blocks = parse_markdown("[a][ref]\n\n[ref]: http://u");
    assert_eq!(
        blocks,
        vec![MdBlock::Paragraph(vec![MdInline::Link {
            url: "http://u".into(),
            inlines: vec![MdInline::Text("a".into())],
        }])],
        "参考链接的 url 应从定义处解析"
    );
}
