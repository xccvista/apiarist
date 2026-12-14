//! 归一化比较视图（MC4 / 设计文档 §5.2）：NFKC + 去行尾空白 + BOM 剥离 + CRLF→LF + smart-quote 折叠。
//! 视图逐字符记录原文来源区域，模糊命中据此换算回原文 span（只触碰匹配区域）。
//!
//! 已知近似：NFKC 按**单字符**展开（配字 ﬁ→fi、全角→半角等均正确），但跨字符的
//! 规范组合（分解变音符与基字符重新合成预组合形）不做——此类差异由保真守卫
//! fail-closed 拦截，不会被静默吞改。
//!
//! 折叠表保守裁定：smart-quote 只折叠引号（' ' → '，" " → "），不折叠破折号/省略号
//! （设计文档 §3.2 证据口径为 smart-quote folding；破折号在中文文本高频，折叠风险大）。

use unicode_normalization::UnicodeNormalization;

/// smart-quote 折叠：弯引号 → ASCII 直引号，其余原样。
fn fold_quote(c: char) -> char {
    match c {
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{201C}' | '\u{201D}' => '"',
        _ => c,
    }
}

/// 单字符展开：先 smart-quote 折叠，再 NFKC（一个字符可展开为多个，如 ﬁ → f + i）。
fn expand_char(c: char) -> impl Iterator<Item = char> {
    fold_quote(c).nfkc()
}

/// 去掉行尾空白（`str::trim_end` 的 whitespace 口径，覆盖空格/tab/CR/全角空格等）。
/// CRLF→LF 折叠由此达成：行尾的 `\r` 视作行尾空白被去掉，只剩 `\n` 入视图。
fn trim_line_end(line: &str) -> &str {
    line.trim_end()
}

fn push_char(
    text: &mut String,
    regions: &mut Vec<(usize, usize)>,
    c: char,
    orig_start: usize,
    orig_end: usize,
) {
    text.push(c);
    regions.push((orig_start, orig_end));
}

/// 归一化比较视图：`text` 为比较对象，`regions` 与 text 的字符一一对应，记录每个字符
/// 在原文中的来源区域 `[orig_start, orig_end)`；`bounds` 记录 text 各字符起始字节偏移
/// （含末尾哨兵），供 `orig_span` 做字符边界校验与二分定位。
#[derive(Debug, Clone)]
pub struct NormalizedView {
    text: String,
    regions: Vec<(usize, usize)>,
    bounds: Vec<usize>,
}

impl NormalizedView {
    /// 构建比较视图：BOM 剥离（仅文件头 U+FEFF）、逐行去行尾空白（含 CRLF 的 \r 折叠）、
    /// smart-quote 折叠、逐字符 NFKC 展开；每个入视图字符记录原文来源区域。
    pub fn new(content: &str) -> Self {
        let mut text = String::new();
        let mut regions: Vec<(usize, usize)> = Vec::new();
        let body = content.strip_prefix('\u{feff}').unwrap_or(content);
        let base = content.len() - body.len();
        let mut line_start = base; // 当前行行首的原文偏移
        for (idx, line) in body.split('\n').enumerate() {
            if idx > 0 {
                // 行分隔符 `\n` 入视图，区域指向原文中该 \n（上一行行尾的 \r 已被去掉）。
                push_char(&mut text, &mut regions, '\n', line_start - 1, line_start);
            }
            let mut off = line_start;
            for c in trim_line_end(line).chars() {
                for ec in expand_char(c) {
                    push_char(&mut text, &mut regions, ec, off, off + c.len_utf8());
                }
                off += c.len_utf8();
            }
            line_start += line.len() + 1; // 跳过本行内容与其行分隔符
        }
        let mut bounds = Vec::with_capacity(regions.len() + 1);
        let mut byte = 0usize;
        for ch in text.chars() {
            bounds.push(byte);
            byte += ch.len_utf8();
        }
        bounds.push(byte);
        Self {
            text,
            regions,
            bounds,
        }
    }

    /// 比较视图文本（诊断与测试用）。
    pub fn text(&self) -> &str {
        &self.text
    }

    /// 把归一化文本中的命中区间 `[norm_start, norm_end)`（字节偏移，须为字符边界）
    /// 换算回原文 span `[orig_start, orig_end)`。非字符边界或空区间返回 None，
    /// 由调用方 fail-closed。
    pub fn orig_span(&self, norm_start: usize, norm_end: usize) -> Option<(usize, usize)> {
        let i = self.bounds.binary_search(&norm_start).ok()?;
        let j = self.bounds.binary_search(&norm_end).ok()?;
        if j <= i {
            return None;
        }
        Some((self.regions[i].0, self.regions[j - 1].1))
    }
}

/// 片段（old_string）按与比较视图**同一管线**归一化（无需映射）：BOM 剥离、逐行去
/// 行尾空白、smart-quote 折叠、逐字符 NFKC，再以 `\n` 接回。保真守卫以本函数为真值。
pub fn normalize_fragment(fragment: &str) -> String {
    let body = fragment.strip_prefix('\u{feff}').unwrap_or(fragment);
    body.split('\n')
        .map(|line| {
            trim_line_end(line)
                .chars()
                .flat_map(expand_char)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
