//! 上下文用量（#25）：估算、百分比与头部用量条。
//!
//! 内核不提供「本轮真实进上下文的 token 数」，视图只能按字符数估算；
//! 因此所有面向用户的文案都必须自带「估算」字样，不能让估算值冒充精确值。

use crate::ui::*;

/// 估算进上下文的 token 数：字符数 / 4（中英文混排的粗略折算）。
pub(crate) fn ctx_est_tokens(chars: usize) -> usize {
    chars / 4
}

/// 进度条百分比（四舍五入并夹到 0..=100）。
/// `max` 缺失或为 0 时返回 `None`——画不出一根没有分母的条，宁可只出文本。
pub(crate) fn ctx_pct(est: usize, max: Option<u64>) -> Option<u32> {
    let max = max?;
    if max == 0 {
        return None;
    }
    let pct = (est as f64 / max as f64 * 100.0).round();
    Some(pct.clamp(0.0, 100.0) as u32)
}

/// 头部用量文本：`上下文 ≈ N tok / max（估算）`；max 未知时末位写「未知」。
pub(crate) fn ctx_usage_text(est: usize, max: Option<u64>) -> String {
    let max = max
        .map(|t| t.to_string())
        .unwrap_or_else(|| "未知".to_string());
    format!("上下文 ≈ {est} tok / {max}（估算）")
}

/// 头部上下文用量条（#25，原型 2867 的 `.ctxmeter`）：文本 + 一根短条。
/// `pct` 为 None（`maxTokens` 未知）时只出文本——没有分母就不画条，
/// 不画一根可能永远停在空槽上、让人误判余量的假进度。
pub(crate) fn ctx_meter_label(text: &str, pct: Option<u32>) -> AnyElement {
    let row = div().flex().flex_row().items_center().gap_1().child(
        div()
            .text_xs()
            .text_color(rgb(MUTED))
            .child(SharedString::from(text.to_string())),
    );
    let row = match pct {
        Some(p) => row.child(
            div()
                .w(px(64.))
                .h(px(6.))
                .flex_shrink_0()
                .rounded_full()
                .border_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .w(px(64. * p as f32 / 100.0))
                        .h(px(6.))
                        .rounded_full()
                        .bg(rgb(ctx_bar_color(p))),
                ),
        ),
        None => row,
    };
    row.into_any()
}

/// 用量条配色分档：接近上限（≥90%）转 WARN 琥珀，其余用 ACCENT。
/// 本仓常量表里没有独立的「橙色」档，不为这一个条新增颜色常量。
fn ctx_bar_color(pct: u32) -> u32 {
    if pct >= 90 {
        WARN
    } else {
        ACCENT
    }
}

#[cfg(test)]
mod tests {
    use super::{ctx_bar_color, ctx_est_tokens, ctx_pct, ctx_usage_text};

    #[test]
    fn est_tokens_is_quarter_of_chars() {
        assert_eq!(ctx_est_tokens(0), 0);
        assert_eq!(ctx_est_tokens(3), 0);
        assert_eq!(ctx_est_tokens(4000), 1000);
    }

    #[test]
    fn pct_rounds_and_clamps() {
        assert_eq!(ctx_pct(500, Some(1000)), Some(50));
        assert_eq!(ctx_pct(999, Some(1000)), Some(100));
        // 估算超上限时夹到 100，进度条不能溢出容器
        assert_eq!(ctx_pct(4000, Some(1000)), Some(100));
        assert_eq!(ctx_pct(0, Some(1000)), Some(0));
    }

    #[test]
    fn pct_none_when_max_missing_or_zero() {
        assert_eq!(ctx_pct(500, None), None);
        assert_eq!(ctx_pct(500, Some(0)), None);
    }

    #[test]
    fn usage_text_marks_estimate() {
        assert_eq!(
            ctx_usage_text(1200, Some(32000)),
            "上下文 ≈ 1200 tok / 32000（估算）"
        );
        assert_eq!(ctx_usage_text(0, None), "上下文 ≈ 0 tok / 未知（估算）");
    }

    #[test]
    fn bar_color_tightens_with_usage() {
        use crate::ui::{ACCENT, WARN};
        assert_eq!(ctx_bar_color(0), ACCENT);
        assert_eq!(ctx_bar_color(89), ACCENT);
        assert_eq!(ctx_bar_color(90), WARN);
        assert_eq!(ctx_bar_color(100), WARN);
    }
}
