//! 保真守卫与膨胀守卫（MC4 / 设计文档 §5.2）：模糊回退梯落盘前的两道闸，
//! 任一拦截即 fail-closed（§8 Q1 裁定：护栏代码保留，回退路径留配置开关——
//! 开关在 `matcher::MatchOptions`，本层不做判断、只给裁定）。

/// 膨胀守卫行数维度：span 行数 > old 行数 × 系数 + 偏移量 → 拒绝（照 mcode/opencode）。
pub const BLOAT_LINE_FACTOR: usize = 2;
/// 膨胀守卫行数维度偏移量（与 `BLOAT_LINE_FACTOR` 同条阈值）。
pub const BLOAT_LINE_EXTRA: usize = 3;
/// 膨胀守卫字符维度：span 字符数 > old 字符数 × 系数 + 偏移量 → 拒绝（照 mcode/opencode）。
pub const BLOAT_CHAR_FACTOR: usize = 4;
/// 膨胀守卫字符维度偏移量（与 `BLOAT_CHAR_FACTOR` 同条阈值）。
pub const BLOAT_CHAR_EXTRA: usize = 500;

/// 膨胀守卫拦截详情：两维度的实际值与阈值（供调用方渲染 §5.4 文案）。
#[derive(Debug, Clone, Copy)]
pub struct Bloat {
    pub span_lines: usize,
    pub max_lines: usize,
    pub span_chars: usize,
    pub max_chars: usize,
}

/// 保真守卫（设计文档 §5.2）：span 原文按比较视图管线重新归一化后，必须复现
/// `old_string` 的归一化形，否则拒绝——防配字字符/全角标点被静默吞改（fail-closed）。
pub fn faithful(span_text: &str, old: &str) -> bool {
    super::normalize::normalize_fragment(span_text) == super::normalize::normalize_fragment(old)
}

/// 膨胀守卫（设计文档 §5.2）：span 行数或字符数超过按 `old_string` 折算的阈值即拒绝。
/// 字符数按 Unicode 标量计（`chars().count()`）而非字节——对齐 mcode 的字符口径。
/// 阈值用 `saturating_mul` 折算，杜绝理论上的溢出 panic。
pub fn check_bloat(span_text: &str, old: &str) -> Result<(), Bloat> {
    let span_lines = span_text.matches('\n').count() + 1;
    let old_lines = old.matches('\n').count() + 1;
    let max_lines = old_lines.saturating_mul(BLOAT_LINE_FACTOR) + BLOAT_LINE_EXTRA;
    let span_chars = span_text.chars().count();
    let old_chars = old.chars().count();
    let max_chars = old_chars.saturating_mul(BLOAT_CHAR_FACTOR) + BLOAT_CHAR_EXTRA;
    if span_lines > max_lines || span_chars > max_chars {
        Err(Bloat {
            span_lines,
            max_lines,
            span_chars,
            max_chars,
        })
    } else {
        Ok(())
    }
}
