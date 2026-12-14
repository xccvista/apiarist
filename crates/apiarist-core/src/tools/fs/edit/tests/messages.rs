//! 失败文案矩阵单元测试（设计文档 §5.4）：每个语义变体 → 可行动中文文案。

use super::super::matcher::EditFail;
use super::super::messages::{batch_fail_message, fail_message, success_message};

#[test]
fn empty_old_message_tells_to_use_contextual_old_string() {
    let msg = fail_message(&EditFail::EmptyOld);
    assert!(
        msg.contains("不能为空"),
        "EmptyOld 文案应含「不能为空」：{msg}"
    );
    assert!(
        msg.contains("包含上下文的多行 old_string"),
        "EmptyOld 文案应给出下一步动作：{msg}"
    );
}

#[test]
fn not_found_message_tells_to_reread_file() {
    let msg = fail_message(&EditFail::NotFound);
    assert!(
        msg.contains("未找到匹配"),
        "NotFound 文案应含「未找到匹配」：{msg}"
    );
    assert!(
        msg.contains("read_file 重读该文件"),
        "NotFound 文案应给出重读动作：{msg}"
    );
}

#[test]
fn ambiguous_message_renders_candidate_lines_and_replace_all() {
    let msg = fail_message(&EditFail::Ambiguous {
        count: 2,
        lines: vec![12, 48],
    });
    assert!(
        msg.contains("找到 2 处匹配"),
        "Ambiguous 文案应含计数：{msg}"
    );
    assert!(
        msg.contains("L12、L48"),
        "Ambiguous 文案应渲染候选行号：{msg}"
    );
    assert!(
        msg.contains("replace_all"),
        "Ambiguous 文案应给出 replace_all 动作：{msg}"
    );
}

#[test]
fn ambiguous_message_caps_candidate_lines_at_three() {
    let msg = fail_message(&EditFail::Ambiguous {
        count: 5,
        lines: vec![1, 2, 3, 4, 5],
    });
    assert!(msg.contains("L1、L2、L3"), "候选行号最多渲染 3 个：{msg}");
    assert!(!msg.contains("L4"), "第 4 个候选行号不应出现：{msg}");
}

#[test]
fn unfaithful_message_tells_to_use_verbatim_fragment() {
    let msg = fail_message(&EditFail::Unfaithful);
    assert!(
        msg.contains("无法保真还原的字符"),
        "Unfaithful 文案应说明拦截原因：{msg}"
    );
    assert!(
        msg.contains("文件中的原文片段"),
        "Unfaithful 文案应给出下一步动作：{msg}"
    );
}

#[test]
fn disproportionate_message_shows_both_dimensions() {
    let msg = fail_message(&EditFail::Disproportionate {
        span_lines: 8,
        max_lines: 7,
        span_chars: 505,
        max_chars: 504,
    });
    assert!(
        msg.contains("8 行 vs 期望 ≤7 行"),
        "Disproportionate 文案应含行数维度数值：{msg}"
    );
    assert!(
        msg.contains("505 字符 vs 期望 ≤504"),
        "Disproportionate 文案应含字符数维度数值：{msg}"
    );
    assert!(
        msg.contains("更精确的 old_string"),
        "Disproportionate 文案应给出下一步动作：{msg}"
    );
}

#[test]
fn batch_fail_message_numbers_from_one_and_says_nothing_written() {
    let msg = batch_fail_message(1, 3, &EditFail::NotFound);
    assert!(msg.contains("第 2/3 条"), "批量文案应 1 起编号：{msg}");
    assert!(msg.contains("整次未落盘"), "批量文案应说明原子性：{msg}");
    assert!(
        msg.contains("未找到匹配"),
        "批量文案应内嵌单条失败原因：{msg}"
    );
}

#[test]
fn success_message_echoes_count_and_path() {
    let msg = success_message("src/a.rs", 2, false);
    assert!(msg.contains("已替换 2 处"), "成功回显应含自计数：{msg}");
    assert!(msg.contains("src/a.rs"), "成功回显应含路径：{msg}");
    assert!(
        !msg.contains("已忽略行号前缀"),
        "未剥前缀时不应追加前缀提示：{msg}"
    );
}

#[test]
fn success_message_notes_stripped_prefix_when_set() {
    let msg = success_message("src/a.rs", 1, true);
    assert!(
        msg.contains("已忽略行号前缀匹配"),
        "stripped_prefix=true 应追加前缀提示：{msg}"
    );
}
