//! markdown 块渲染入口：气泡装配、块级分发与「文本类」块（段落 / 标题 /
//! 代码 / 引用 / 分隔线 / HTML）。列表与表格在 [`super::render_list_table`]。

use super::ast::{MdAlign, MdBlock, MdInline};
use super::parse::parse_markdown;
use crate::ui::*;

/// 行内样式的继承上下文：递归展开 Strong / Link 等包装时逐层叠加；
/// 也携带块级容器（标题 / 表格）下发的排版提示（字号 / 列对齐）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    /// 链接：ACCENT 色 + 下划线。
    pub link: bool,
    /// 标题字号覆盖：Some 时原子用该字号，而非缺省正文字号（text_sm）。
    pub font_size: Option<Pixels>,
    /// 表格列对齐：仅 inline_rows 用于行级 justify；段落 / 列表等保持 None。
    pub align: MdAlign,
}

impl InlineStyle {
    pub(super) const fn with_bold(self) -> Self {
        Self { bold: true, ..self }
    }
    pub(super) const fn with_italic(self) -> Self {
        Self {
            italic: true,
            ..self
        }
    }
    pub(super) const fn with_strike(self) -> Self {
        Self {
            strike: true,
            ..self
        }
    }
    pub(super) const fn with_link(self) -> Self {
        Self { link: true, ..self }
    }
    pub(super) const fn with_font_size(self, size: Pixels) -> Self {
        Self {
            font_size: Some(size),
            ..self
        }
    }
    pub(super) const fn with_align(self, align: MdAlign) -> Self {
        Self { align, ..self }
    }
}

impl ApiaristView {
    /// 正文气泡（markdown 版）：文本解析成块树后逐块排版。
    ///
    /// `key` 是消息稳定键（流式为 `streaming-text`），参与 selectable 句柄
    /// 编号；`order` 是文档流位置（跨段复制的排序键，见 `selectable`）。
    pub(crate) fn markdown_bubble(
        &mut self,
        key: &str,
        text: &str,
        order: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let blocks = parse_markdown(text);
        let mut col = div().flex().flex_col().w_full();
        for (bi, block) in blocks.iter().enumerate() {
            if block.is_empty() {
                continue;
            }
            col = col.child(self.markdown_block(&format!("msg-{key}-{bi}"), block, order, cx));
        }
        col.into_any()
    }

    /// 单块渲染分发。`id_base` 是该块的 selectable 编号前缀。
    pub(super) fn markdown_block(
        &mut self,
        id_base: &str,
        block: &MdBlock,
        order: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match block {
            MdBlock::Paragraph(inlines) => div()
                .pb_1()
                .w_full()
                .child(self.inline_rows(id_base, inlines, order, InlineStyle::default(), cx))
                .into_any(),
            MdBlock::Heading { level, inlines } => {
                self.heading_block(id_base, *level, inlines, order, cx)
            }
            MdBlock::Code { lang, code } => code_block(lang, code),
            MdBlock::Quote(blocks) => {
                let mut quote = div()
                    .flex()
                    .flex_col()
                    .pb_1()
                    .w_full()
                    .border_l_2()
                    .border_color(rgb(BORDER))
                    .pl_2();
                for (bi, inner) in blocks.iter().enumerate() {
                    if inner.is_empty() {
                        continue;
                    }
                    quote = quote.child(self.markdown_block(
                        &format!("{id_base}-q{bi}"),
                        inner,
                        order,
                        cx,
                    ));
                }
                quote.into_any()
            }
            MdBlock::List {
                ordered,
                start,
                items,
            } => self.list_block(id_base, *ordered, *start, items, order, cx),
            MdBlock::Table {
                alignments,
                head,
                rows,
            } => self.table_block(id_base, alignments, head, rows, order, cx),
            MdBlock::ThematicBreak => div().my_1().w_full().h(px(1.)).bg(rgb(BORDER)).into_any(),
            MdBlock::Html(raw) => div()
                .pb_1()
                .w_full()
                .text_xs()
                .text_color(rgb(MUTED))
                .whitespace_normal()
                .child(SharedString::from(raw.trim().to_string()))
                .into_any(),
        }
    }

    /// 标题：级别映射字号，统一加粗；上边距与上一段的下边距叠加出章节感。
    fn heading_block(
        &mut self,
        id_base: &str,
        level: u8,
        inlines: &[MdInline],
        order: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let size = match level {
            1 => px(18.),
            2 => px(16.),
            3 => px(15.),
            _ => px(14.),
        };
        div()
            .pt_1()
            .pb_1()
            .w_full()
            .text_size(size)
            .font_weight(FontWeight::BOLD)
            .child(self.inline_rows(
                id_base,
                inlines,
                order,
                InlineStyle::default().with_font_size(size),
                cx,
            ))
            .into_any()
    }
}

/// 代码块：等宽字体 + 浅底描边容器；内容是**原文**，不做任何行内解析。
/// 语言名（围栏信息串首词）非空时作为小标签显示在块内首行。
fn code_block(lang: &str, code: &str) -> AnyElement {
    let mut el = div()
        .flex()
        .flex_col()
        .gap_1()
        .pb_1()
        .w_full()
        .p_2()
        .rounded_md()
        .bg(rgb(BG))
        .border_1()
        .border_color(rgb(BORDER));
    if !lang.is_empty() {
        el = el.child(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(SharedString::from(lang.to_string())),
        );
    }
    el = el.child(
        div()
            .font_family("monospace")
            .text_xs()
            .text_color(rgb(TEXT))
            .whitespace_normal()
            .child(SharedString::from(code.trim_end_matches('\n').to_string())),
    );
    el.into_any()
}
