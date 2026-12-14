//! C5c 提交序列化的纯函数单测：deps 下标解析与逗号切分。
//!
//! ⚠️ 与 `tests_real_view.rs` 同一禁忌：本文件不得写 `use gpui_kit::*;` /
//! `use crate::ui::*;`——glob 会带进 gpui-kit 的 `test` 宏顶掉内置 `#[test]`
//! （被顶掉的展开在 `#[test]` 处爆 recursion limit，`orch_create_submit.rs`
//! 就地放测试已踩过）。被测函数因此放在本文件而非源文件内。

use crate::ui::app::orch_create_ask::split_list;
use crate::ui::app::orch_create_submit::parse_deps;

#[test]
fn deps_parse_dedupes_and_preserves_order() {
    assert_eq!(parse_deps("1,0").unwrap(), vec![1, 0]);
    assert_eq!(parse_deps("0，1,0").unwrap(), vec![0, 1]);
    assert_eq!(parse_deps("").unwrap(), Vec::<usize>::new());
}

#[test]
fn deps_rejects_non_integer_tokens() {
    assert!(parse_deps("x").is_err());
    assert!(parse_deps("0,x").is_err());
    assert!(parse_deps("-1").is_err());
    assert!(parse_deps("1.5").is_err());
}

#[test]
fn split_list_handles_both_commas_and_blanks() {
    assert_eq!(
        split_list(" a ，b ,, "),
        vec!["a".to_string(), "b".to_string()]
    );
    assert!(split_list("，, ").is_empty());
}
