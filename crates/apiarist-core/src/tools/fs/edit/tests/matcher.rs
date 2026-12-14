//! edit_file 匹配纯函数层单元测试（MC3 / T1 第一步）。

use super::super::apply::apply_all_edits;
use super::super::matcher::{match_edit, EditFail, EditOk, EditSpec};

#[test]
fn exact_unique_match_replaces_once() {
    let content = "aaa\nbbb\nccc";
    let m = match_edit(
        content,
        &EditSpec {
            old_string: "bbb",
            new_string: "B",
            replace_all: false,
        },
    );
    match m {
        Ok(EditOk {
            spans,
            replacement_count,
            stripped_prefix,
        }) => {
            assert_eq!(spans, vec![(4, 7)]);
            assert_eq!(replacement_count, 1);
            assert!(!stripped_prefix, "精确命中不应标记为剥前缀");
        }
        other => panic!("应唯一命中，实际 {other:?}"),
    }
}

#[test]
fn multiple_matches_report_first_three_candidate_lines() {
    let content = "x\nx\nx\nx";
    let m = match_edit(
        content,
        &EditSpec {
            old_string: "x",
            new_string: "y",
            replace_all: false,
        },
    );
    match m {
        Err(EditFail::Ambiguous { count, lines }) => {
            assert_eq!(count, 4);
            assert_eq!(lines, vec![1, 2, 3]);
        }
        other => panic!("应多匹配，实际 {other:?}"),
    }
}

#[test]
fn empty_old_string_is_rejected() {
    let m = match_edit(
        "abc",
        &EditSpec {
            old_string: "",
            new_string: "x",
            replace_all: false,
        },
    );
    assert!(matches!(m, Err(EditFail::EmptyOld)));
}

#[test]
fn missing_old_string_reports_not_found() {
    let m = match_edit(
        "abc",
        &EditSpec {
            old_string: "zzz",
            new_string: "x",
            replace_all: false,
        },
    );
    assert!(matches!(m, Err(EditFail::NotFound)));
}

#[test]
fn prefix_stripped_old_string_matches_once() {
    let content = "alpha\nbeta\ngamma";
    let m = match_edit(
        content,
        &EditSpec {
            old_string: "2→ beta",
            new_string: "B",
            replace_all: false,
        },
    );
    match m {
        Ok(EditOk {
            spans,
            replacement_count,
            stripped_prefix,
        }) => {
            assert_eq!(spans, vec![(6, 10)]);
            assert_eq!(replacement_count, 1);
            assert!(stripped_prefix, "剥前缀命中应如实标记（§5.2 成功文案依据）");
        }
        other => panic!("应剥前缀后命中，实际 {other:?}"),
    }
}

#[test]
fn mixed_prefix_shape_does_not_retry() {
    let content = "alpha\nbeta";
    let m = match_edit(
        content,
        &EditSpec {
            old_string: "1→ alpha\nbeta",
            new_string: "x",
            replace_all: false,
        },
    );
    assert!(matches!(m, Err(EditFail::NotFound)));
}

#[test]
fn replace_all_counts_every_occurrence() {
    let content = "a\na\na";
    let m = match_edit(
        content,
        &EditSpec {
            old_string: "a",
            new_string: "b",
            replace_all: true,
        },
    );
    match m {
        Ok(EditOk {
            spans,
            replacement_count,
            stripped_prefix,
        }) => {
            assert_eq!(spans.len(), 3);
            assert_eq!(replacement_count, 3);
            assert!(!stripped_prefix, "精确 replace_all 不应标记为剥前缀");
        }
        other => panic!("应 replace_all 命中全部 3 处，实际 {other:?}"),
    }
}

#[test]
fn batch_edits_apply_in_reverse_without_offset_shift() {
    let content = "one\ntwo\nthree";
    let edits = vec![
        EditSpec {
            old_string: "one",
            new_string: "1",
            replace_all: false,
        },
        EditSpec {
            old_string: "three",
            new_string: "3",
            replace_all: false,
        },
    ];
    let out = apply_all_edits(content, &edits).expect("全部编辑应命中");
    assert_eq!(out, "1\ntwo\n3");
}

#[test]
fn batch_failure_returns_index_and_writes_nothing() {
    let content = "one\ntwo";
    let edits = vec![
        EditSpec {
            old_string: "one",
            new_string: "1",
            replace_all: false,
        },
        EditSpec {
            old_string: "missing",
            new_string: "2",
            replace_all: false,
        },
    ];
    let e = apply_all_edits(content, &edits).expect_err("第二条编辑应失败");
    assert_eq!(e.index, 1);
    assert!(matches!(e.fail, EditFail::NotFound));
    assert_eq!(content, "one\ntwo");
}

#[test]
fn replace_all_also_retries_after_prefix_strip() {
    let content = "aaa\nbbb";
    let m = match_edit(
        content,
        &EditSpec {
            old_string: "2→ bbb",
            new_string: "B",
            replace_all: true,
        },
    );
    match m {
        Ok(EditOk {
            spans,
            replacement_count,
            stripped_prefix,
        }) => {
            assert_eq!(spans, vec![(4, 7)]);
            assert_eq!(replacement_count, 1);
            assert!(stripped_prefix, "replace_all 剥前缀命中也应如实标记");
        }
        other => panic!("replace_all 也应走剥前缀重试，实际 {other:?}"),
    }
}

#[test]
fn non_digit_prefix_head_does_not_trigger_retry() {
    let content = "alpha";
    let m = match_edit(
        content,
        &EditSpec {
            old_string: "1x→ alpha",
            new_string: "B",
            replace_all: false,
        },
    );
    assert!(matches!(m, Err(EditFail::NotFound)));
}
