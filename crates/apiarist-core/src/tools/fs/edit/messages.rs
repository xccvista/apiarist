//! edit_file 失败文案矩阵（设计文档 §5.4）：语义枚举 → 中文可行动文案。
//!
//! 原则：每条失败必须带下一步动作；统一中文面向用户；行号渲染成 L12、L48、L103
//! 形态。纯函数，无 IO；工具主体（tool.rs）由后续卡接入。

use super::matcher::EditFail;

/// §5.4：单条失败 → 可行动中文文案（不带批量上下文）。
pub fn fail_message(fail: &EditFail) -> String {
    match fail {
        EditFail::EmptyOld => {
            "old_string 不能为空；如需删除内容，请用包含上下文的多行 old_string".to_string()
        }
        EditFail::NotFound => {
            "未找到匹配。先用 read_file 重读该文件再重试（编辑不会隐式刷新你的上下文）"
                .to_string()
        }
        EditFail::Ambiguous { count, lines } => {
            let rendered: Vec<String> = lines.iter().take(3).map(|l| format!("L{l}")).collect();
            format!(
                "找到 {count} 处匹配，必须唯一。候选行号：{}。请扩上下文使其唯一，或显式 replace_all",
                rendered.join("、")
            )
        }
        EditFail::Unfaithful => {
            "匹配区域含无法保真还原的字符（归一化后不可复现），已拒绝。请用文件中的原文片段"
                .to_string()
        }
        EditFail::Disproportionate {
            span_lines,
            max_lines,
            span_chars,
            max_chars,
        } => format!(
            "模糊匹配跨度过大（{span_lines} 行 vs 期望 ≤{max_lines} 行；{span_chars} 字符 vs 期望 ≤{max_chars}），已拒绝以免误改。请提供更精确的 old_string"
        ),
    }
}

/// §5.4：批量中某条失败 → 「第 i/N 条替换失败（原因）；整次未落盘，修正后重发全部」。
/// index 是 0 起下标，渲染时 +1。
pub fn batch_fail_message(index: usize, total: usize, fail: &EditFail) -> String {
    format!(
        "第 {}/{} 条替换失败（{}）；整次未落盘，修正后重发全部",
        index + 1,
        total,
        fail_message(fail)
    )
}

/// §5.5 第 5 条：成功回显（替换计数自计数，不信模型自述）；
/// stripped_prefix=true 时追加「（已忽略行号前缀匹配）」。
pub fn success_message(path: &str, replacement_count: usize, stripped_prefix: bool) -> String {
    let mut msg = format!("已替换 {replacement_count} 处 → {path}");
    if stripped_prefix {
        msg.push_str("（已忽略行号前缀匹配）");
    }
    msg
}
