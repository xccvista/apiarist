//! 受控模糊回退梯单元测试（MC4 / 设计文档 §5.2）：归一化命中、span 映射、
//! 唯一性语义、前缀剥离交互与 Q1 配置开关。

use super::super::matcher::{
    match_edit, match_edit_with, EditFail, EditOk, EditSpec, MatchOptions,
};

fn spec(old: &'static str, new: &'static str, replace_all: bool) -> EditSpec<'static> {
    EditSpec {
        old_string: old,
        new_string: new,
        replace_all,
    }
}

#[test]
fn crlf_file_matches_lf_old_string_fuzzily() {
    let m = match_edit("alpha\r\nbeta", &spec("alpha\nbeta", "x", false));
    match m {
        Ok(EditOk {
            spans,
            replacement_count,
            ..
        }) => {
            assert_eq!(spans, vec![(0, 11)], "span 应覆盖 CRLF 整体");
            assert_eq!(replacement_count, 1);
        }
        other => panic!("应模糊命中，实际 {other:?}"),
    }
}

#[test]
fn trailing_whitespace_variant_matches() {
    let m = match_edit("foo  \nbar", &spec("foo\nbar", "X", false));
    match m {
        Ok(EditOk { spans, .. }) => {
            assert_eq!(spans, vec![(0, 9)], "span 应包含行尾空白区域");
        }
        other => panic!("应模糊命中，实际 {other:?}"),
    }
}

#[test]
fn bom_prefixed_file_matches_without_touching_bom() {
    let m = match_edit("\u{feff}abc def", &spec("abc def", "Z", false));
    match m {
        Ok(EditOk { spans, .. }) => {
            assert_eq!(spans, vec![(3, 10)], "span 应从 BOM 之后开始，不含 BOM");
        }
        other => panic!("应模糊命中，实际 {other:?}"),
    }
}

#[test]
fn ligature_file_matches_ascii_old_string() {
    // NFKC：ﬁ（U+FB01）展开为 f+i；模型打 ASCII "ofix"，文件里是配字。
    let m = match_edit("o\u{fb01}x", &spec("ofix", "fix", false));
    match m {
        Ok(EditOk { spans, .. }) => {
            assert_eq!(spans, vec![(0, 5)], "span 应覆盖配字字符整体（3 字节）");
        }
        other => panic!("配字文件应模糊命中，实际 {other:?}"),
    }
}

#[test]
fn fullwidth_variant_matches_ascii_old_string() {
    let m = match_edit(
        "\u{ff46}\u{ff55}\u{ff4c}\u{ff4c}",
        &spec("full", "FULL", false),
    );
    match m {
        Ok(EditOk { spans, .. }) => {
            assert_eq!(spans, vec![(0, 12)], "span 应覆盖 4 个全角字符（12 字节）");
        }
        other => panic!("全角文件应模糊命中，实际 {other:?}"),
    }
}

#[test]
fn smart_quote_variant_matches() {
    let m = match_edit("say \u{201c}hi\u{201d}", &spec("say \"hi\"", "S", false));
    match m {
        Ok(EditOk { spans, .. }) => {
            assert_eq!(spans, vec![(0, 12)], "span 应覆盖弯引号整体");
        }
        other => panic!("弯引号文件应模糊命中，实际 {other:?}"),
    }
}

#[test]
fn fuzzy_multiple_hits_report_ambiguous_with_lines() {
    let content = "a\r\nb\nmid\na\r\nb";
    let m = match_edit(content, &spec("a\nb", "x", false));
    match m {
        Err(EditFail::Ambiguous { count, lines }) => {
            assert_eq!(count, 2, "应报 2 处匹配");
            assert_eq!(lines, vec![1, 4], "候选行号应指向两处命中起始行");
        }
        other => panic!("应报多匹配，实际 {other:?}"),
    }
}

#[test]
fn fuzzy_replace_all_returns_every_span() {
    let content = "a\r\nb\nmid\na\r\nb";
    let m = match_edit(content, &spec("a\nb", "x", true));
    match m {
        Ok(EditOk {
            spans,
            replacement_count,
            ..
        }) => {
            assert_eq!(replacement_count, 2);
            assert_eq!(spans, vec![(0, 4), (9, 13)], "应返回全部原文 span");
        }
        other => panic!("replace_all 应命中全部，实际 {other:?}"),
    }
}

#[test]
fn fuzzy_not_found_stays_not_found() {
    let m = match_edit("abc", &spec("xyz", "q", false));
    assert!(
        matches!(m, Err(EditFail::NotFound)),
        "归一化空间无对应应 NotFound"
    );
}

#[test]
fn empty_old_string_never_enters_fuzzy() {
    // 空串不得在归一化空间「匹配所有位置」：精确梯 EmptyOld 短路，模糊梯不跑。
    let m = match_edit("abc", &spec("", "q", false));
    assert!(
        matches!(m, Err(EditFail::EmptyOld)),
        "空 old_string 应报 EmptyOld"
    );
}

#[test]
fn whitespace_only_old_string_is_not_found_via_fuzzy() {
    // 归一化后为空的非空 old_string（纯空白）同样不得匹配所有位置。
    let m = match_edit("abc", &spec("   ", "q", false));
    assert!(
        matches!(m, Err(EditFail::NotFound)),
        "纯空白 old_string 应 NotFound 而非全处命中"
    );
}

#[test]
fn prefix_strip_retry_reaches_fuzzy_rung() {
    // 设计文档 §5.2：精确与模糊都未命中才剥前缀重试一次——剥完仍走模糊（行尾空白差异）。
    let m = match_edit("foo  \nbar", &spec("1→ foo\n2→ bar", "X", false));
    match m {
        Ok(EditOk {
            spans,
            stripped_prefix,
            ..
        }) => {
            assert_eq!(spans, vec![(0, 9)], "剥前缀后应模糊命中");
            assert!(stripped_prefix, "应标记为剥前缀命中");
        }
        other => panic!("应剥前缀后模糊命中，实际 {other:?}"),
    }
}

#[test]
fn fuzzy_disabled_option_only_runs_exact_ladder() {
    // Q1 配置开关：fuzzy=false 时 CRLF 差异仍应 NotFound；默认选项则走模糊。
    let opts = MatchOptions { fuzzy: false };
    let m = match_edit_with("alpha\r\nbeta", &spec("alpha\nbeta", "x", false), &opts);
    assert!(
        matches!(m, Err(EditFail::NotFound)),
        "开关关闭时不应走模糊回退"
    );
    let m2 = match_edit("alpha\r\nbeta", &spec("alpha\nbeta", "x", false));
    assert!(m2.is_ok(), "默认选项应开启模糊回退");
}
