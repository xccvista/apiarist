//! 活性判定：这一轮是在干活，还是在空转。
//!
//! 裁定（2026-12-08 用户）：异常判定**不能用整轮超时**，要看「有没有输出响应」
//! 与「输出是否异常（如循环输出）」。只要有输出就认为在干活——整轮时限掐死过的
//! 是正在写代码的模型（本机实测 120 行 Rust 用掉 210s，其中 94% 是思考）。
//!
//! # 三判里只有「循环输出」需要在这里算
//!
//! - **空响应**（empty）：收尾轮既无正文也无工具调用时由 [`super::turn`] 判出；
//! - **停摆**（stall）：由传输层的**空闲**超时兜——`provider::UPSTREAM_READ_SECS`
//!   每读到一次数据就重置，它等的正是「下一个增量」，不是整轮时限；
//! - **循环输出**：没有任何现成信号。模型连着几轮发出**完全相同**的 tool_calls，
//!   工具结果不会变，它也不会从结果里读出新信息，再跑下去只是烧预算。
//!
//! # 为什么不看正文重复
//!
//! 正文重复通常是思考模型在不同轮里复述同一段推理，停掉它是在跟「模型想得多」
//! 过不去；而**工具调用重复**必然意味着「上一轮的结果没被读进去」，那是确定性的
//! 空转，停下来不会误伤。
//!
//! 比对刻意**不含 call id**：服务端每轮给的 id 都不一样，带上它永远判不出重复。

use crate::provider::ToolCall;

/// 连续多少轮发出完全相同的 tool_calls 即判为循环输出。
///
/// 取 3 = 「原样重试了两次」。单轮重复可能只是模型没看清上一轮结果；连着三轮
/// 一模一样，说明它已经读不进新信息，再给一轮也只会是第四轮。
pub(crate) const LOOP_REPEAT_ROUNDS: usize = 3;

/// 跨轮跟踪「同样的工具调用是不是一模一样地在重复」。
///
/// 只在**一轮 agent 内**有效：每轮调用 [`LoopWatch::new`]。续跑（用户或编排者
/// 让它接着干）是一条新的轮次请求，计数从新账算起。
pub(crate) struct LoopWatch {
    /// 上一轮的调用签名（工具名 + 参数原文）。
    prev: Vec<Signature>,
    /// 连续重复的轮数（不含首次出现）。
    streak: usize,
}

type Signature = (String, String);

impl LoopWatch {
    pub(crate) fn new() -> Self {
        Self {
            prev: Vec::new(),
            streak: 0,
        }
    }

    /// 喂进本轮的 tool_calls；判为循环输出时返回已重复的轮数。
    ///
    /// 调用顺序不同不算重复（`[a, b]` 与 `[b, a]` 是两种批），顺序变了说明模型
    /// 换了策略，那就不是空转。
    pub(crate) fn observe(&mut self, calls: &[ToolCall]) -> Option<usize> {
        let sigs: Vec<Signature> = calls
            .iter()
            .map(|c| (c.function.name.clone(), c.function.arguments.clone()))
            .collect();
        if sigs.is_empty() {
            // 纯正文轮不打断连续计数：它没在空转，但也不能把「上一轮重复」的账抹平。
            return None;
        }
        if sigs == self.prev {
            self.streak += 1;
            if self.streak + 1 >= LOOP_REPEAT_ROUNDS {
                return Some(self.streak + 1);
            }
            return None;
        }
        self.prev = sigs;
        self.streak = 0;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calls(pairs: &[(&str, &str)]) -> Vec<ToolCall> {
        pairs
            .iter()
            .enumerate()
            .map(|(i, (name, args))| ToolCall {
                id: format!("id-{i}"),
                call_type: "function".into(),
                function: crate::provider::FunctionCall {
                    name: (*name).into(),
                    arguments: (*args).into(),
                },
            })
            .collect()
    }

    /// 连续三轮同样的调用判为循环输出；前两轮不判。
    #[test]
    fn identical_calls_across_three_rounds_are_looping() {
        let mut w = LoopWatch::new();
        let batch = calls(&[("read_file", "{\"path\":\"a.rs\"}")]);
        assert_eq!(w.observe(&batch), None, "首轮无从比较");
        assert_eq!(w.observe(&batch), None, "第二次重复还没到阈值");
        assert_eq!(w.observe(&batch), Some(3), "第三次即判循环输出");
    }

    /// 换了参数就不算重复：计数重置，重新累计。
    #[test]
    fn changed_arguments_reset_the_streak() {
        let mut w = LoopWatch::new();
        let a = calls(&[("read_file", "{\"path\":\"a.rs\"}")]);
        let b = calls(&[("read_file", "{\"path\":\"b.rs\"}")]);
        w.observe(&a);
        w.observe(&a);
        assert_eq!(w.observe(&b), None, "换了参数说明模型在换策略");
        assert_eq!(w.observe(&b), None);
        assert_eq!(w.observe(&b), Some(3));
    }

    /// call id 每轮都变，不得参与比对——否则永远判不出重复。
    #[test]
    fn call_ids_do_not_break_detection() {
        let mut w = LoopWatch::new();
        let mut batch = calls(&[("run_shell", "{\"cmd\":\"ls\"}")]);
        w.observe(&batch);
        batch[0].id = "另一个 id".into();
        w.observe(&batch);
        batch[0].id = "又一个 id".into();
        assert_eq!(w.observe(&batch), Some(3), "id 变化不得干扰判定");
    }

    /// 调用顺序变了不算重复：模型换了批法，不是空转。
    #[test]
    fn reordered_calls_are_not_a_loop() {
        let mut w = LoopWatch::new();
        let ab = calls(&[("a", "{}"), ("b", "{}")]);
        let ba = calls(&[("b", "{}"), ("a", "{}")]);
        w.observe(&ab);
        assert_eq!(w.observe(&ba), None);
        assert_eq!(w.observe(&ba), None);
        assert_eq!(w.observe(&ba), Some(3));
    }

    /// 纯正文轮不打断连续计数，也不单独触发判定。
    #[test]
    fn text_only_rounds_do_not_reset_the_count() {
        let mut w = LoopWatch::new();
        let batch = calls(&[("write_file", "{}")]);
        w.observe(&batch);
        assert_eq!(w.observe(&[]), None, "收尾轮没有调用可判");
        assert_eq!(w.observe(&batch), None, "第二次重复还没到阈值");
        assert_eq!(w.observe(&batch), Some(3), "中间的正文轮不应把账抹平");
    }
}
