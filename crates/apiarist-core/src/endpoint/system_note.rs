//! 写系统注记：让用户在图谱/历史里看见「这轮为什么没回你」。
//!
//! # 为什么单独一个文件
//!
//! 这条规则有独立的不变量——**落库失败不能盖掉原始错误**：调用这些位置时通常已经
//! 在返回另一个错误（模型调用失败、上下文超限、命令输出失败），落库失败再抛一次
//! 会把原始原因冲掉，排查时看到的是「注记写不进去」而不是真正的问题。
//!
//! 与编排 worker 的关系：worker 的执行循环也在 `crate::agent` 里，所以它同样会写
//! 系统注记（模型调用失败、循环输出停轮）。worker 子会话没人盯着看，但注记留着
//! 成本是一条消息，而排查「这个 worker 为什么没干完」时它是唯一的线索。

use crate::logging::LogErr;
use crate::state::{MessageInput, Store};

/// 把一条系统提示写进会话历史（`kind = "system"`）。
///
/// 刻意不返回错误：见模块文档。
pub(crate) fn record_system_note(store: &Store, session_id: &str, text: &str) {
    store
        .add_message_typed(MessageInput {
            session_id,
            role: "assistant",
            content: text,
            usage: None,
            reasoning: None,
            tool_json: None,
            kind: "system",
            dedup_key: None,
        })
        .ignore_with_log("系统消息落库");
}
