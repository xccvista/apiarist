//! 批量应用与写回风格保留单元测试（MC4 / 设计文档 §5.2：写回视图保留原风格）。

use super::super::apply::apply_all_edits;
use super::super::matcher::{EditFail, EditSpec};

#[test]
fn crlf_file_writeback_converts_new_string_to_crlf() {
    // "alpha\npost" 只能模糊命中（原文是 CRLF）；new_string 的 LF 应还原为 CRLF。
    let content = "x\r\nalpha\r\npost";
    let edits = vec![EditSpec {
        old_string: "alpha\npost",
        new_string: "A\nB",
        replace_all: false,
    }];
    let out = apply_all_edits(content, &edits).expect("模糊编辑应命中");
    assert_eq!(
        out, "x\r\nA\r\nB",
        "new_string 行尾应还原为文件的 CRLF 风格"
    );
}

#[test]
fn lf_file_writeback_normalizes_crlf_new_string() {
    let content = "foo  \nbar";
    let edits = vec![EditSpec {
        old_string: "foo\nbar",
        new_string: "X\r\nY",
        replace_all: false,
    }];
    let out = apply_all_edits(content, &edits).expect("模糊编辑应命中");
    assert_eq!(out, "X\nY", "LF 文件应把 new_string 的 CRLF 折成 LF");
}

#[test]
fn bom_survives_fuzzy_edit() {
    // old 覆盖到行尾 'd'，span 映射到原文末尾；BOM 在 span 之外，必须原样保留。
    let content = "\u{feff}ab c  \nd";
    let edits = vec![EditSpec {
        old_string: "ab c\nd",
        new_string: "Z",
        replace_all: false,
    }];
    let out = apply_all_edits(content, &edits).expect("模糊编辑应命中");
    assert_eq!(out, "\u{feff}Z", "BOM 应保留，span 不得覆盖 BOM 区域");
}

#[test]
fn batch_mixed_exact_and_fuzzy_applies_in_reverse() {
    let content = "one\r\ntwo  \nthree";
    let edits = vec![
        EditSpec {
            old_string: "one",
            new_string: "1",
            replace_all: false,
        },
        EditSpec {
            old_string: "two\nthree",
            new_string: "2\n3",
            replace_all: false,
        },
    ];
    let out = apply_all_edits(content, &edits).expect("两条编辑都应命中");
    assert_eq!(out, "1\r\n2\r\n3", "混合批量应逆序应用并还原 CRLF 风格");
}

#[test]
fn batch_fuzzy_failure_writes_nothing() {
    let content = "one\r\ntwo";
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
    assert_eq!(e.index, 1, "失败下标应指向第二条");
    assert!(matches!(e.fail, EditFail::NotFound), "失败原因应为未命中");
}
