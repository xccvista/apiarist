//! 行内内容渲染：把 [`MdInline`] 树拍平成带样式原子，按换行切行后逐片段渲染。
//!
//! 为什么拍平而不是递归渲染：粗体/链接里可以套代码、跨换行，递归渲染要在
//! 每一层重复处理换行切分；拍平后「切行」只发生一次，样式作为原子属性随行携带。

use gpui_kit::SharedString;

use super::ast::{MdAlign, MdInline};
use super::render::InlineStyle;
use crate::ui::app::message_card_widgets::inline_code;
use crate::ui::*;

/// 拍平后的最小渲染单元：一段同风格文本，或一个换行标记。
/// `pub(super)` 供测试模块直接驱动拍平 / 切行（渲染入口只经 `inline_rows`）。
#[derive(Debug)]
pub(super) struct Atom {
    pub(super) text: String,
    pub(super) style: InlineStyle,
    /// 行内代码片段：走 [`inline_code`] 小块，不进 selectable（与旧 rich_bubble 一致）。
    pub(super) code: bool,
    pub(super) brk: bool,
}

/// 行内树 → 原子序列（深度优先，样式随递归继承叠加）。
pub(super) fn flatten(inlines: &[MdInline], style: InlineStyle, out: &mut Vec<Atom>) {
    for inline in inlines {
        match inline {
            MdInline::Text(s) => out.push(Atom {
                text: s.clone(),
                style,
                code: false,
                brk: false,
            }),
            MdInline::Code(s) => out.push(Atom {
                text: s.clone(),
                style,
                code: true,
                brk: false,
            }),
            MdInline::Strong(v) => flatten(v, style.with_bold(), out),
            MdInline::Emphasis(v) => flatten(v, style.with_italic(), out),
            MdInline::Strike(v) => flatten(v, style.with_strike(), out),
            MdInline::Link { inlines: v, .. } => flatten(v, style.with_link(), out),
            MdInline::Image { alt } => out.push(Atom {
                // 本期不做图片渲染：alt 文案降级为文字占位，绝不静默丢弃。
                text: if alt.trim().is_empty() {
                    "[图片]".to_string()
                } else {
                    format!("[图片: {alt}]")
                },
                style,
                code: false,
                brk: false,
            }),
            MdInline::Break => out.push(Atom {
                text: String::new(),
                style,
                code: false,
                brk: true,
            }),
        }
    }
}

/// 按换行原子切行；去掉首尾空行，中间空行保留（有意排版，如地址块）。
pub(super) fn split_lines(atoms: Vec<Atom>) -> Vec<Vec<Atom>> {
    let mut lines: Vec<Vec<Atom>> = Vec::new();
    let mut current: Vec<Atom> = Vec::new();
    for atom in atoms {
        if atom.brk {
            lines.push(std::mem::take(&mut current));
        } else {
            current.push(atom);
        }
    }
    lines.push(current);
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines
}

impl ApiaristView {
    /// 一段行内内容 → 若干行；每行是基线对齐的 flex 行，片段各自可 selectable。
    ///
    /// 行用 `items_baseline` 而非旧的 `items_center`：行内代码小块与正文
    /// 字号不同，居中会让基线错位（本次排版异常的根因之一）。
    pub(super) fn inline_rows(
        &mut self,
        id_base: &str,
        inlines: &[MdInline],
        order: u64,
        style: InlineStyle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut atoms = Vec::new();
        flatten(inlines, style, &mut atoms);
        let lines = split_lines(atoms);
        let mut col = div().flex().flex_col().w_full();
        for (li, line) in lines.iter().enumerate() {
            let mut row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_baseline()
                .w_full();
            // 表格列对齐：整行 justify（文本原子是内容尺寸，text_align 不生效）。
            row = match style.align {
                MdAlign::Center => row.justify_center(),
                MdAlign::Right => row.justify_end(),
                _ => row,
            };
            if line.is_empty() {
                // 空行也要占一行高度，否则有意保留的空行会塌缩。
                row = row.child(SharedString::from(" "));
            }
            for (si, atom) in line.iter().enumerate() {
                row = row.child(self.inline_atom(&format!("{id_base}-{li}-{si}"), atom, order, cx));
            }
            col = col.child(row);
        }
        col.into_any()
    }

    fn inline_atom(
        &mut self,
        id: &str,
        atom: &Atom,
        order: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if atom.code {
            return inline_code(&atom.text);
        }
        let mut el = div().text_color(rgb(if atom.style.link { ACCENT } else { TEXT }));
        // 标题等块级容器可携带字号覆盖；缺省回落到正文字号。
        el = match atom.style.font_size {
            Some(size) => el.text_size(size),
            None => el.text_sm(),
        };
        if atom.style.bold {
            el = el.font_weight(FontWeight::BOLD);
        }
        if atom.style.italic {
            el = el.italic();
        }
        if atom.style.strike {
            el = el.line_through();
        }
        if atom.style.link {
            el = el.underline();
        }
        el.child(self.selectable(id.to_string(), atom.text.clone(), order, cx))
            .into_any()
    }
}
