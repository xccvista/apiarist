//! 只读段切分纯函数用例（S1–S5）：段边界、fail-closed、单调用段。

use serde_json::json;

use super::call;
use crate::agent::tools::batch::read_segments;

#[test]
fn empty_call_batch_splits_into_no_segments() {
    assert!(
        read_segments(&[]).is_empty(),
        "空批应切出空段（S1），实际：{:?}",
        read_segments(&[])
    );
}

#[test]
fn consecutive_read_only_calls_merge_into_one_segment() {
    let calls = [
        call("c1", "read_file", json!({ "path": "a.txt" })),
        call("c2", "grep", json!({ "pattern": "x" })),
        call("c3", "list_dir", json!({ "path": "." })),
    ];
    assert_eq!(
        read_segments(&calls),
        vec![(0, 3)],
        "连续只读调用应合并为一段（S2）"
    );
}

#[test]
fn write_call_between_reads_splits_into_three_segments() {
    let calls = [
        call("c1", "read_file", json!({ "path": "a.txt" })),
        call(
            "c2",
            "write_file",
            json!({ "path": "a.txt", "content": "x" }),
        ),
        call("c3", "glob", json!({ "pattern": "*" })),
    ];
    assert_eq!(
        read_segments(&calls),
        vec![(0, 1), (1, 2), (2, 3)],
        "读写读应切三段且保持原始顺序（S3）"
    );
}

#[test]
fn unregistered_tool_is_fail_closed_into_its_own_segment() {
    // list_env 免授权、看似只读，但不在 READ_ONLY_TOOLS 登记：fail-closed 按写侧处理。
    let calls = [
        call("c1", "list_env", json!({})),
        call("c2", "read_file", json!({ "path": "a.txt" })),
        call("c3", "list_env", json!({})),
    ];
    assert_eq!(
        read_segments(&calls),
        vec![(0, 1), (1, 2), (2, 3)],
        "未登记工具一律独立成段，不与相邻只读合并（S4）"
    );
}

#[test]
fn single_read_only_call_stays_single_call_segment() {
    let calls = [call("c1", "glob", json!({ "pattern": "*" }))];
    assert_eq!(
        read_segments(&calls),
        vec![(0, 1)],
        "单个只读调用应保持单调用段、走串行路径（S5）"
    );
}
