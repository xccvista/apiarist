//! new_string 行号前缀对称剥离测试（台账搭车项：read_file 的 `N→` 前缀被模型
//! 误粘进 new_string 时不得原样写进文件；守卫为严格全行 `^\d+→` 形态，
//! 混合形态保守不剥）。

use super::super::apply::apply_all_edits;
use super::super::matcher::EditSpec;

#[test]
fn prefix_strip_retry_also_strips_new_string() {
    // old 与 new 都误粘了行号视图前缀：old 剥后命中，new 也须剥后落盘。
    let content = "alpha\nbeta\ngamma";
    let edits = vec![EditSpec {
        old_string: "2→ beta",
        new_string: "2→ BETA",
        replace_all: false,
    }];
    let out = apply_all_edits(content, &edits).expect("old 应剥前缀后命中");
    assert_eq!(out, "alpha\nBETA\ngamma", "new_string 的行号前缀应对称剥掉");
}

#[test]
fn prefixed_new_string_strips_even_when_old_matches_exactly() {
    // old 直接精确命中（无前缀），new 呈全前缀形态：同样视为误粘，剥后落盘。
    let content = "alpha\nbeta";
    let edits = vec![EditSpec {
        old_string: "beta",
        new_string: "2→ BETA",
        replace_all: false,
    }];
    let out = apply_all_edits(content, &edits).expect("old 应精确命中");
    assert_eq!(out, "alpha\nBETA", "全前缀形态的 new 应剥后落盘");
}

#[test]
fn mixed_form_new_string_kept_verbatim() {
    // new 不是全前缀形态（含普通行）：守卫不过，保守不剥、原样落盘。
    let content = "alpha\nbeta";
    let edits = vec![EditSpec {
        old_string: "beta",
        new_string: "1→ BETA\nsecond line",
        replace_all: false,
    }];
    let out = apply_all_edits(content, &edits).expect("old 应精确命中");
    assert_eq!(
        out, "alpha\n1→ BETA\nsecond line",
        "混合形态不得误剥（防止破坏含 '→' 的普通文本）"
    );
}
