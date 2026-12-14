//! 行内级折叠：`collect_inlines` 与「行内 / 块级边界」判定、共用游标工具。
//!
//! 从 `parse.rs` 按职责拆出（300 行门禁）：块级折叠认块，行内折叠认片段，
//! 两者共用 `ends_with` / `skip_until` 这对游标工具与边界谓词。

use pulldown_cmark::{Event, Tag, TagEnd};

use super::ast::MdInline;

/// 收集行内元素，遇 `stop` 即停且**不消费**（消费权在调用方，避免跨层错位）。
pub(super) fn collect_inlines(
    events: &[Event],
    i: &mut usize,
    stop: &dyn Fn(&Event) -> bool,
) -> Vec<MdInline> {
    let mut out: Vec<MdInline> = Vec::new();
    while let Some(event) = events.get(*i) {
        if stop(event) {
            break;
        }
        match event {
            Event::Text(text) => {
                push_text(&mut out, text.to_string());
                *i += 1;
            }
            Event::Code(code) => {
                out.push(MdInline::Code(code.to_string()));
                *i += 1;
            }
            Event::SoftBreak | Event::HardBreak => {
                out.push(MdInline::Break);
                *i += 1;
            }
            Event::Start(Tag::Strong) => {
                *i += 1;
                let inner = collect_inlines(events, i, &ends_with(TagEnd::Strong));
                skip_until(events, i, &ends_with(TagEnd::Strong));
                out.push(MdInline::Strong(inner));
            }
            Event::Start(Tag::Emphasis) => {
                *i += 1;
                let inner = collect_inlines(events, i, &ends_with(TagEnd::Emphasis));
                skip_until(events, i, &ends_with(TagEnd::Emphasis));
                out.push(MdInline::Emphasis(inner));
            }
            Event::Start(Tag::Strikethrough) => {
                *i += 1;
                let inner = collect_inlines(events, i, &ends_with(TagEnd::Strikethrough));
                skip_until(events, i, &ends_with(TagEnd::Strikethrough));
                out.push(MdInline::Strike(inner));
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                let url = dest_url.to_string();
                *i += 1;
                let inner = collect_inlines(events, i, &ends_with(TagEnd::Link));
                skip_until(events, i, &ends_with(TagEnd::Link));
                out.push(MdInline::Link {
                    url,
                    inlines: inner,
                });
            }
            Event::Start(Tag::Image { .. }) => {
                *i += 1;
                let alt = collect_inlines(events, i, &ends_with(TagEnd::Image));
                skip_until(events, i, &ends_with(TagEnd::Image));
                out.push(MdInline::Image {
                    alt: flatten_alt(&alt),
                });
            }
            // 行内 HTML 降级为文本；脚注引用等未开启选项的事件一律跳过。
            Event::Html(text) | Event::InlineHtml(text) => {
                push_text(&mut out, text.to_string());
                *i += 1;
            }
            _ => *i += 1,
        }
    }
    out
}

/// 终止判定：是否为某类 End 事件（供 `skip_until` / `collect_inlines` 复用）。
pub(super) fn ends_with(end: TagEnd) -> impl Fn(&Event) -> bool {
    move |event| matches!(event, Event::End(e) if *e == end)
}

/// 块级边界：行内收集（松散内容路径）在此停下，交还块级循环。
/// 行内级 Start（Strong / Emphasis / Link 等）不是边界，由 collect_inlines 自耗。
pub(super) fn is_block_boundary(event: &Event) -> bool {
    matches!(
        event,
        Event::End(_)
            | Event::Start(Tag::Paragraph)
            | Event::Start(Tag::Heading { .. })
            | Event::Start(Tag::CodeBlock(_))
            | Event::Start(Tag::BlockQuote(_))
            | Event::Start(Tag::List(_))
            | Event::Start(Tag::Table(_))
            | Event::Start(Tag::HtmlBlock)
            | Event::Start(Tag::Item)
    )
}

/// 行内级事件：会出现在块级收集里的「散件」只有这些（事实 1 的判定面）。
/// 行内级 Start 也在内：紧凑列表项里的 `**粗体**` 同样不带段落包装。
pub(super) fn is_inline_event(event: &Event) -> bool {
    matches!(
        event,
        Event::Text(_)
            | Event::Code(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::Start(Tag::Strong)
            | Event::Start(Tag::Emphasis)
            | Event::Start(Tag::Strikethrough)
            | Event::Start(Tag::Link { .. })
            | Event::Start(Tag::Image { .. })
    )
}

/// 相邻 Text 合并，避免一个词被拆成多个片段（渲染侧片段即 flex 项，越少越好）。
fn push_text(out: &mut Vec<MdInline>, text: String) {
    match out.last_mut() {
        Some(MdInline::Text(last)) => last.push_str(&text),
        _ => out.push(MdInline::Text(text)),
    }
}

/// 图片 alt 拍平成字符串：图片占位只显示文字。
fn flatten_alt(inlines: &[MdInline]) -> String {
    let mut alt = String::new();
    for inline in inlines {
        match inline {
            MdInline::Text(s) | MdInline::Code(s) => alt.push_str(s),
            MdInline::Image { alt: inner } => alt.push_str(inner),
            _ => {}
        }
    }
    alt
}

/// 前进到满足条件的事件并消费它；找不到（残缺输入）就停在末尾。
pub(super) fn skip_until(events: &[Event], i: &mut usize, stop: &dyn Fn(&Event) -> bool) {
    while let Some(event) = events.get(*i) {
        *i += 1;
        if stop(event) {
            return;
        }
    }
}
