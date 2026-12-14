//! 归一化比较视图单元测试（MC4 / 设计文档 §5.2）：视图构建与原文 span 映射。

use super::super::normalize::{normalize_fragment, NormalizedView};

#[test]
fn crlf_file_folds_to_lf_comparison_view() {
    let view = NormalizedView::new("alpha\r\nbeta");
    assert_eq!(view.text(), "alpha\nbeta", "CRLF 应在比较视图折成 LF");
}

#[test]
fn line_end_whitespace_is_dropped_from_view() {
    let view = NormalizedView::new("foo  \nbar\t");
    assert_eq!(
        view.text(),
        "foo\nbar",
        "行尾空白（空格/tab）不应进入比较视图"
    );
}

#[test]
fn leading_bom_is_stripped_from_view() {
    let view = NormalizedView::new("\u{feff}abc");
    assert_eq!(view.text(), "abc", "文件头 BOM 应被剥离");
}

#[test]
fn nfkc_expands_ligature_and_fullwidth_chars() {
    let view = NormalizedView::new("ｏﬁ");
    assert_eq!(
        view.text(),
        "ofi",
        "NFKC 应展开全角 o（→o）与配字 ﬁ（→f+i）"
    );
}

#[test]
fn smart_quotes_fold_to_ascii() {
    let view = NormalizedView::new("say \u{201c}hi\u{201d}");
    assert_eq!(view.text(), "say \"hi\"", "弯引号应折叠为 ASCII 直引号");
}

#[test]
fn orig_span_covers_crlf_region() {
    let content = "a\r\nb";
    let view = NormalizedView::new(content);
    // 整视图命中 [0,3) 应映射回原文 "a\r\nb"（0..4），\r 包含在 span 内。
    let (start, end) = view.orig_span(0, 3).expect("整视图区间应能映射");
    assert_eq!(&content[start..end], "a\r\nb", "span 应覆盖 CRLF 整体区域");
}

#[test]
fn orig_span_rejects_non_char_boundary() {
    let view = NormalizedView::new("\u{e9}"); // é，UTF-8 两字节
    assert_eq!(
        view.orig_span(0, 1),
        None,
        "非字符边界偏移应返回 None（调用方 fail-closed）"
    );
}

#[test]
fn normalize_fragment_uses_same_pipeline_as_view() {
    // 片段归一化与视图同管线：CRLF、行尾空白、弯引号、配字一律折叠。
    let fragment = normalize_fragment("a\r\nb  \n\u{201c}c\u{201d}\u{fb01}");
    assert_eq!(
        fragment, "a\nb\n\"c\"fi",
        "片段归一化应与比较视图口径一致（CRLF 折叠 + 行尾空白去除 + 弯引号/配字展开）"
    );
}
