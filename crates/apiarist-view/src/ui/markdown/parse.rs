//! pulldown-cmark 事件流 → [`MdBlock`] 树的折叠层（纯函数，无 gpui 依赖）。
//!
//! 事件先收进 `Vec` 再做递归下降：聊天尺度的文本事件量很小，换来的是
//! 引用 / 列表 / 表格的嵌套可以自然地用递归表达，不必手写显式栈。
//! 行内级折叠与边界判定在 [`super::parse_inline`]。
//!
//! 两个来自真实事件流的事实（2026-12-12 实测，见 tests 的期望值）：
//! 1. 紧凑列表项的内容**不带 Paragraph 包装**，行内事件直接落在 Item 里——
//!    块级收集遇到行内事件时隐式补一个段落，否则列表文字会被丢掉。
//! 2. 表头（TableHead）里的单元格**不带 TableRow 包装**，表体行才有。

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use super::ast::{MdAlign, MdBlock, MdInline, MdItem};
use super::parse_inline::{
    collect_inlines, ends_with, is_block_boundary, is_inline_event, skip_until,
};

/// 解析选项：只开聊天场景用得到的 GFM 扩展。
/// 不开 SMART_PUNCTUATION（原文保真是底线）、不开 FOOTNOTES / MATH（AST 不接）。
/// bitflags 的 `|` 不是 const 函数，只能放运行时取。
fn parse_options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// 解析入口：markdown 源文 → 块序列。空文本得到空序列。
pub(crate) fn parse_markdown(text: &str) -> Vec<MdBlock> {
    let events: Vec<Event> = Parser::new_ext(text, parse_options()).collect();
    let mut cursor = 0usize;
    let mut item_checked = None;
    collect_blocks(&events, &mut cursor, &mut item_checked)
}

/// 收集块级元素，遇调用方负责的 `End` 事件即停（该 End 留给调用方消费）。
/// `item_checked` 承接任务列表勾选标记（非列表项上下文传进去也会被忽略）。
fn collect_blocks(
    events: &[Event],
    i: &mut usize,
    item_checked: &mut Option<bool>,
) -> Vec<MdBlock> {
    let mut out: Vec<MdBlock> = Vec::new();
    while let Some(event) = events.get(*i) {
        match event {
            Event::Start(Tag::Paragraph) => {
                *i += 1;
                let inlines = collect_inlines(events, i, &ends_with(TagEnd::Paragraph));
                skip_until(events, i, &ends_with(TagEnd::Paragraph));
                out.push(MdBlock::Paragraph(inlines));
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let level = *level as u8;
                *i += 1;
                // 标题不可能嵌套标题，匹配任意 Heading 终止即可。
                let inlines = collect_inlines(events, i, &is_heading_end);
                skip_until(events, i, &is_heading_end);
                out.push(MdBlock::Heading { level, inlines });
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => first_word(info),
                    CodeBlockKind::Indented => String::new(),
                };
                *i += 1;
                let code = match events.get(*i) {
                    Some(Event::Text(t)) => {
                        *i += 1;
                        t.to_string()
                    }
                    _ => String::new(),
                };
                skip_until(events, i, &ends_with(TagEnd::CodeBlock));
                out.push(MdBlock::Code { lang, code });
            }
            Event::Start(Tag::BlockQuote(_)) => {
                *i += 1;
                let mut inner_checked = None;
                let inner = collect_blocks(events, i, &mut inner_checked);
                skip_until(events, i, &|e| {
                    matches!(e, Event::End(TagEnd::BlockQuote(_)))
                });
                out.push(MdBlock::Quote(inner));
            }
            Event::Start(Tag::List(start)) => {
                *i += 1;
                out.push(MdBlock::List {
                    ordered: start.is_some(),
                    start: start.unwrap_or(1),
                    items: collect_items(events, i),
                });
            }
            Event::Start(Tag::Table(alignments)) => {
                *i += 1;
                out.push(collect_table(events, i, alignments));
            }
            Event::Start(Tag::HtmlBlock) => {
                *i += 1;
                let mut raw = String::new();
                while let Some(Event::Html(text)) = events.get(*i) {
                    raw.push_str(text);
                    *i += 1;
                }
                skip_until(events, i, &ends_with(TagEnd::HtmlBlock));
                out.push(MdBlock::Html(raw));
            }
            Event::Rule => {
                *i += 1;
                out.push(MdBlock::ThematicBreak);
            }
            Event::TaskListMarker(checked) => {
                *item_checked = Some(*checked);
                *i += 1;
            }
            // 调用方的终止 End（Item / BlockQuote / Table 等）：交还上层处理。
            Event::End(_) => break,
            // 紧凑列表项里的松散行内内容：隐式补一个段落（事实 1）。
            _ if is_inline_event(event) => {
                let inlines = collect_inlines(events, i, &is_block_boundary);
                if !inlines.is_empty() {
                    out.push(MdBlock::Paragraph(inlines));
                }
            }
            // 块级位置不该出现的散件：跳过，绝不 panic。
            _ => *i += 1,
        }
    }
    out
}

/// 收集一个列表的全部项，消费到 `End(List)` 为止。
fn collect_items(events: &[Event], i: &mut usize) -> Vec<MdItem> {
    let mut items: Vec<MdItem> = Vec::new();
    while let Some(event) = events.get(*i) {
        match event {
            Event::Start(Tag::Item) => {
                *i += 1;
                let mut checked = None;
                let blocks = collect_blocks(events, i, &mut checked);
                skip_until(events, i, &ends_with(TagEnd::Item));
                items.push(MdItem { checked, blocks });
            }
            Event::End(TagEnd::List(_)) => {
                *i += 1;
                break;
            }
            _ => *i += 1,
        }
    }
    items
}

/// 收集表格：表头一行（无 TableRow 包装，事实 2）+ 表体若干行。
fn collect_table(
    events: &[Event],
    i: &mut usize,
    alignments: &[pulldown_cmark::Alignment],
) -> MdBlock {
    let alignments = alignments.iter().map(md_align).collect();
    let mut head: Vec<Vec<MdInline>> = Vec::new();
    let mut rows: Vec<Vec<Vec<MdInline>>> = Vec::new();
    while let Some(event) = events.get(*i) {
        match event {
            Event::Start(Tag::TableHead) => {
                *i += 1;
                head = collect_cells(events, i, &ends_with(TagEnd::TableHead));
                skip_until(events, i, &ends_with(TagEnd::TableHead));
            }
            Event::Start(Tag::TableRow) => {
                *i += 1;
                rows.push(collect_cells(events, i, &ends_with(TagEnd::TableRow)));
                skip_until(events, i, &ends_with(TagEnd::TableRow));
            }
            Event::End(TagEnd::Table) => {
                *i += 1;
                break;
            }
            _ => *i += 1,
        }
    }
    MdBlock::Table {
        alignments,
        head,
        rows,
    }
}

/// 收集一段容器（表头 / 表体行）里的单元格，遇 `stop` 即停不消费。
fn collect_cells(
    events: &[Event],
    i: &mut usize,
    stop: &dyn Fn(&Event) -> bool,
) -> Vec<Vec<MdInline>> {
    let mut cells: Vec<Vec<MdInline>> = Vec::new();
    while let Some(event) = events.get(*i) {
        if stop(event) {
            break;
        }
        match event {
            Event::Start(Tag::TableCell) => {
                *i += 1;
                cells.push(collect_inlines(events, i, &ends_with(TagEnd::TableCell)));
                skip_until(events, i, &ends_with(TagEnd::TableCell));
            }
            _ => *i += 1,
        }
    }
    cells
}

fn is_heading_end(event: &Event) -> bool {
    matches!(event, Event::End(TagEnd::Heading(_)))
}

/// 围栏信息串只取首词作语言名（`rust ignore` → `rust`）。
fn first_word(info: &str) -> String {
    info.split_whitespace().next().unwrap_or("").to_string()
}

fn md_align(align: &pulldown_cmark::Alignment) -> MdAlign {
    match align {
        pulldown_cmark::Alignment::None => MdAlign::None,
        pulldown_cmark::Alignment::Left => MdAlign::Left,
        pulldown_cmark::Alignment::Center => MdAlign::Center,
        pulldown_cmark::Alignment::Right => MdAlign::Right,
    }
}
