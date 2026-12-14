//! 保真与膨胀守卫单元测试（MC4 / 设计文档 §5.2）：含阈值边界矩阵与端到端拦截路径。

use super::super::guard::{check_bloat, faithful};
use super::super::matcher::{match_edit, EditFail, EditSpec};

#[test]
fn faithful_span_renormalizes_to_same_fragment() {
    // span 原文含行尾空白，归一化形与 old_string 一致 → 判保真放行。
    assert!(faithful("foo  \nbar", "foo\nbar"), "归一化形一致应判保真");
}

#[test]
fn unfaithful_pair_is_detected() {
    assert!(
        !faithful("baz", "qux"),
        "内容不同应判不保真（fail-closed 依据）"
    );
}

#[test]
fn bloat_line_dimension_rejects_over_threshold() {
    // old 2 行 → max_lines = 2×2+3 = 7；span 8 行超限被拦。
    let span = "a\nb\nc\nd\ne\nf\ng\nh";
    let e = check_bloat(span, "a\nb").expect_err("8 行 span 应被行数维度拦截");
    assert_eq!(e.span_lines, 8, "span 行数应为 8");
    assert_eq!(e.max_lines, 7, "行数阈值应为 old 行数×2+3");
}

#[test]
fn bloat_char_dimension_rejects_over_threshold() {
    // old 1 字符 → max_chars = 1×4+500 = 504；span 505 字符超限被拦。
    let span = "x".repeat(505);
    let e = check_bloat(&span, "x").expect_err("505 字符 span 应被字符维度拦截");
    assert_eq!(e.span_chars, 505, "span 字符数应为 505");
    assert_eq!(e.max_chars, 504, "字符阈值应为 old 字符数×4+500");
}

#[test]
fn bloat_threshold_boundary_is_inclusive() {
    // 恰在阈值上（7 行 / 504 字符）放行；+1 拒绝。
    let at_line_limit = "a\nb\nc\nd\ne\nf\ng";
    assert!(
        check_bloat(at_line_limit, "a\nb").is_ok(),
        "恰在行数阈值上应放行"
    );
    let over_line_limit = "a\nb\nc\nd\ne\nf\ng\nh";
    assert!(
        check_bloat(over_line_limit, "a\nb").is_err(),
        "超一行阈值应拒绝"
    );
    let at_char_limit = "x".repeat(504);
    assert!(
        check_bloat(&at_char_limit, "x").is_ok(),
        "恰在字符阈值上应放行"
    );
}

#[test]
fn trailing_whitespace_flood_trips_bloat_guard_e2e() {
    // 端到端：巨量行尾空白使原文 span 远超字符阈值 → 膨胀守卫经 match_edit 拦截。
    let content = format!("start{}\nend", " ".repeat(2000));
    let m = match_edit(
        &content,
        &EditSpec {
            old_string: "start\nend",
            new_string: "S",
            replace_all: false,
        },
    );
    match m {
        Err(EditFail::Disproportionate {
            span_chars,
            max_chars,
            ..
        }) => {
            assert_eq!(max_chars, 9 * 4 + 500, "字符阈值应为 old 字符数×4+500");
            assert!(span_chars > max_chars, "span 字符数应超阈值：{span_chars}");
        }
        other => panic!("应被膨胀守卫拦截，实际 {other:?}"),
    }
}
