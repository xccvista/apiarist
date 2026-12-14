//! 批量应用层（MC3 批量语义 × MC4 写回风格保留）：全部 edit 对原始内容匹配、
//! 逆序应用保偏移稳定；写回视图按原文件行尾风格还原（设计文档 §5.2：比较视图
//! 归一化、写回视图保留原风格，Codex 做法）。BOM 天然保留——span 映射不覆盖文件头。

use super::matcher::{
    has_line_number_prefix, match_edit_with, strip_line_number_prefix, EditFail, EditSpec,
    MatchOptions,
};

/// 批量应用失败：index 是失败条目在 edits 里的下标。
#[derive(Debug)]
pub struct ApplyError {
    pub index: usize,
    pub fail: EditFail,
}

/// 批量语义（整次原子，默认选项）：先全部对原始 content 匹配，任一失败零改动；
/// 全过后按 span 位置逆序应用保偏移稳定。
pub fn apply_all_edits(content: &str, edits: &[EditSpec<'_>]) -> Result<String, ApplyError> {
    apply_all_edits_with(content, edits, &MatchOptions::default())
}

/// 批量语义（带匹配梯选项；工具主体接配置后走本入口）。
pub fn apply_all_edits_with(
    content: &str,
    edits: &[EditSpec<'_>],
    opts: &MatchOptions,
) -> Result<String, ApplyError> {
    // 全部对原始 content 匹配；任一条失败 → 整次拒绝，零改动。
    let oks: Vec<_> = edits
        .iter()
        .enumerate()
        .map(|(i, spec)| {
            match_edit_with(content, spec, opts).map_err(|fail| ApplyError { index: i, fail })
        })
        .collect::<Result<Vec<_>, ApplyError>>()?;
    // 写回视图保留原风格：new_string 的行尾按原文件行尾风格还原。
    let crlf = uses_crlf(content);
    let mut ops: Vec<(usize, usize, String)> = Vec::new();
    for (spec, ok) in edits.iter().zip(oks.iter()) {
        for &(start, end) in &ok.spans {
            // 对称剥离（台账搭车项）：new_string 每一行都呈 `^\d+→` 形态视为模型
            // 从行号视图误粘，落盘前剥掉——与 old_string 走哪条命中路径无关；
            // 混合形态保守不剥（守卫与 old 侧同为严格全行形态）。
            let new = if has_line_number_prefix(spec.new_string) {
                std::borrow::Cow::Owned(strip_line_number_prefix(spec.new_string))
            } else {
                std::borrow::Cow::Borrowed(spec.new_string)
            };
            ops.push((start, end, adapt_newlines(&new, crlf)));
        }
    }
    // 汇总全部 spans 并按 (start, end) 逆序应用，保偏移稳定。
    ops.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let mut out = String::from(content);
    for (start, end, new) in ops {
        out.replace_range(start..end, &new);
    }
    Ok(out)
}

/// 原文件是否使用 CRLF 行尾。混合行尾文件保守按 CRLF 统一（新文本一律折成 CRLF）。
fn uses_crlf(content: &str) -> bool {
    content.contains("\r\n")
}

/// 把 new_string 的行尾折成文件风格：先统一为 LF，再按目标风格还原（孤立 `\r` 不属行尾对，原样保留）。
fn adapt_newlines(text: &str, crlf: bool) -> String {
    let unified = text.replace("\r\n", "\n");
    if crlf {
        unified.replace('\n', "\r\n")
    } else {
        unified
    }
}
