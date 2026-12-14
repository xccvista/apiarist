//! 会话正文的 markdown 渲染（方案 B，2026-12-12）：
//! pulldown-cmark 标准解析 → [`ast`] 中间树 → GPUI 元素。
//!
//! 取代旧的 `parse_rich`（最小富文本：仅行内 code / 粗体 / 换行）——
//! 标题、列表、引用、围栏代码块、表格不再以原始符号露出，代码块内容
//! 也不再被行内标记打碎。用户气泡不走这里（保持纯文本原样）。

mod ast;
mod parse;
mod parse_inline;
mod render;
mod render_inline;
mod render_list_table;

#[cfg(test)]
mod tests;
