//! 核对输入渲染单测：delivered_files 全量清单不截断 + 正文摘录有界的契约。
//!
//! 回归基准来自 2026-12-10 批次 6 的 verdict 假阴性：旧实现对整个产物 8K 硬截断，
//! 清单尾部（`worktree::changed_files` 把未跟踪 ?? 新文件排在已跟踪 M 之后）的
//! 新建文件必然被截掉，核对器据此确定性地误判「新文件未落盘」。

use super::{scope, task};
use crate::worker::build_verify_messages;
use serde_json::{json, Value};

/// worktree 形态的大清单：前 count-1 个 M、末位 ??；每个正文 1500 字符带唯一标记。
fn big_worktree_files(count: usize) -> Value {
    let files: Vec<Value> = (1..=count)
        .map(|i| {
            let head = format!("正文标记-{i:02}：{}", "x".repeat(1_500));
            if i == count {
                json!({ "name": format!("fresh_{i:02}.rs"), "status": "??", "head": head })
            } else {
                json!({ "name": format!("mod_{i:02}.rs"), "status": "M", "head": head })
            }
        })
        .collect();
    json!({ "kind": "delivered_files", "files": files })
}

fn verify_prompt(artifacts: Value) -> String {
    let mut t = task();
    t.artifacts = Some(json!([artifacts]));
    let msgs = build_verify_messages(&t, &scope());
    msgs[1].content.clone()
}

#[test]
fn large_delivered_list_keeps_tail_new_files_visible() {
    // 根因回归：旧 8K 硬截断下，清单尾部的 ?? 新建文件必然被截掉（批次 6 假阴性）。
    let content = verify_prompt(big_worktree_files(20));
    assert!(content.contains("mod_01.rs"), "清单头部应在场");
    assert!(
        content.contains("fresh_20.rs"),
        "尾部新建文件不得被截掉，否则核对器只会看到清单头部"
    );
}

#[test]
fn every_listed_file_carries_its_status() {
    let content = verify_prompt(big_worktree_files(20));
    assert!(
        content.contains("- fresh_20.rs [??]"),
        "新建文件应带 ?? 状态"
    );
    assert!(content.contains("- mod_01.rs [M]"), "修改文件应带 M 状态");
}

#[test]
fn head_excerpts_stay_bounded_with_omission_note() {
    // 正文摘录仍受预算约束（2026-12-08 裁定：不撑爆核对器上下文），
    // 但超预算文件必须明示「未展示」，不让核对器把「没贴正文」误读成「文件不存在」。
    let content = verify_prompt(big_worktree_files(20));
    assert!(content.contains("正文标记-01"), "预算内首个正文应被摘录");
    assert!(
        !content.contains("正文标记-20"),
        "超预算正文不得整段进入提示"
    );
    assert!(content.contains("正文未展示"), "缺省注记应在场");
}

#[test]
fn directory_scan_entries_list_names_with_byte_counts() {
    // isolation=none 的交付目录扫描没有 status 字段，形态是 {name, bytes, head}。
    let content = verify_prompt(json!({
        "kind": "delivered_files",
        "files": [
            { "name": "report.md", "bytes": 1234, "head": "# 报告" },
            { "name": "data.csv", "bytes": 56, "head": "a,b,c" },
        ]
    }));
    assert!(content.contains("- report.md（1234 字节）"));
    assert!(content.contains("- data.csv（56 字节）"));
}

#[test]
fn non_file_artifacts_keep_the_excerpt_cap() {
    // model_output 等其余产物的 8K 截断是既有设计权衡，本次修复不动它。
    let long = "A".repeat(8_500) + "TAIL-MARKER";
    let content = verify_prompt(json!({ "kind": "model_output", "text": long }));
    assert!(content.contains('…'), "超长正文应按既有上限截断");
    assert!(
        !content.contains("TAIL-MARKER"),
        "超出上限的尾部不得进入提示"
    );
}
