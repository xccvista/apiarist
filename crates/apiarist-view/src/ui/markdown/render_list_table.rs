//! 结构化容器渲染：列表（含任务列表勾选）与 GFM 表格。
//!
//! 表格列宽本期取等分（flex_1）：GPUI 没有按内容量表的表格布局，
//! 等分列 + 单元格内折行是聊天场景下最稳的近似；列对齐按解析结果应用。

use super::ast::{MdAlign, MdInline, MdItem};
use super::render::InlineStyle;
use crate::ui::*;

impl ApiaristView {
    /// 列表：marker 列 + 内容列，内容列 `min_w(0)` 保证长条目在列内折行
    /// （悬挂缩进由两列结构天然给出）。
    pub(super) fn list_block(
        &mut self,
        id_base: &str,
        ordered: bool,
        start: u64,
        items: &[MdItem],
        order: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut col = div().flex().flex_col().pb_1().w_full();
        for (idx, item) in items.iter().enumerate() {
            let marker = match item.checked {
                Some(true) => "☑".to_string(),
                Some(false) => "☐".to_string(),
                None if ordered => format!("{}.", start + idx as u64),
                None => "•".to_string(),
            };
            let mut row = div().flex().flex_row().items_start().gap_1().w_full();
            row = row.child(
                div()
                    .flex_shrink_0()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(marker)),
            );
            let mut content = div().flex().flex_col().flex_1().min_w(px(0.));
            for (bi, block) in item.blocks.iter().enumerate() {
                if block.is_empty() {
                    continue;
                }
                content = content.child(self.markdown_block(
                    &format!("{id_base}-{idx}-{bi}"),
                    block,
                    order,
                    cx,
                ));
            }
            row = row.child(content);
            col = col.child(row);
        }
        col.into_any()
    }

    /// 表格：表头一行（可空）+ 表体若干行，外框描边、行间断线。
    pub(super) fn table_block(
        &mut self,
        id_base: &str,
        alignments: &[MdAlign],
        head: &[Vec<MdInline>],
        rows: &[Vec<Vec<MdInline>>],
        order: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut el = div()
            .flex()
            .flex_col()
            .pb_1()
            .w_full()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .overflow_hidden();
        if !head.is_empty() {
            el = el.child(self.table_row(
                &format!("{id_base}-h"),
                head,
                alignments,
                true,
                order,
                cx,
            ));
        }
        for (ri, row) in rows.iter().enumerate() {
            el = el.child(self.table_row(
                &format!("{id_base}-r{ri}"),
                row,
                alignments,
                false,
                order,
                cx,
            ));
        }
        el.into_any()
    }

    fn table_row(
        &mut self,
        id_base: &str,
        cells: &[Vec<MdInline>],
        alignments: &[MdAlign],
        header: bool,
        order: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut row = div().flex().flex_row().w_full();
        if header {
            row = row.bg(rgb(PANEL));
        } else {
            row = row.border_t_1().border_color(rgb(BORDER));
        }
        for (ci, cell) in cells.iter().enumerate() {
            let mut cell_el = div().flex_1().min_w(px(0.)).px_2().py_1();
            if ci + 1 < cells.len() {
                cell_el = cell_el.border_r_1().border_color(rgb(BORDER));
            }
            let mut inner = div().w_full();
            if header {
                inner = inner.font_weight(FontWeight::BOLD);
            }
            // 列对齐交给 inline_rows 用行级 justify 落实：文本原子是内容尺寸，
            // 继承的 text_center / text_right 对它们没有可见效果。
            let align = alignments.get(ci).copied().unwrap_or(MdAlign::None);
            cell_el = cell_el.child(inner.child(self.inline_rows(
                &format!("{id_base}-{ci}"),
                cell,
                order,
                InlineStyle::default().with_align(align),
                cx,
            )));
            row = row.child(cell_el);
        }
        row.into_any()
    }
}
