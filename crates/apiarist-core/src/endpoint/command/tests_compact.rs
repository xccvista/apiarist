//! 压缩候选阶梯（B4）测试：纯决策矩阵 + 收集函数的截断 / 取消语义。
//! 端到端（run_compact 全链路）需要真实模型端点，不在自动化范围内——
//! 阶梯的输入侧（截断判定）与决策侧（降级 / 耗尽）已在本文件锁死。

use super::compact::{collect_summary, ladder_action, LadderAction, COMPACT_LADDER};
use crate::provider::Delta;
use anyhow::Result;
use tokio::sync::mpsc;

fn feed(items: Vec<Delta>) -> mpsc::Receiver<Result<Delta>> {
    let (tx, rx) = mpsc::channel(items.len().max(1));
    for item in items {
        // 通道容量按条数开满，try_send 不会 Full；Closed 只可能在接收端先 drop 时出现。
        tx.try_send(Ok(item)).expect("容量已满的通道发送不应失败");
    }
    rx
}

/// 未置位的取消句柄。**必须把发送端留在作用域里**：sender drop 后
/// `changed()` 立即就绪，select 会随机走进取消分支（实测踩坑）。
fn no_cancel() -> (
    tokio::sync::watch::Sender<bool>,
    tokio::sync::watch::Receiver<bool>,
) {
    tokio::sync::watch::channel(false)
}

#[tokio::test]
async fn complete_summary_with_stop_reason_is_not_truncated() {
    let mut rx = feed(vec![
        Delta::Content {
            text: "alpha".into(),
        },
        Delta::Content {
            text: "beta".into(),
        },
        Delta::FinishReason {
            reason: "stop".into(),
        },
        Delta::Done,
    ]);
    let (_keep, mut cancel_rx) = no_cancel();
    let (summary, truncated) = collect_summary(&mut rx, &mut cancel_rx)
        .await
        .expect("正常流应收集成功");
    assert_eq!(summary, "alphabeta");
    assert!(!truncated, "finish=stop 不算截断");
}

#[tokio::test]
async fn finish_reason_length_marks_summary_truncated() {
    let mut rx = feed(vec![
        Delta::Content {
            text: "half".into(),
        },
        Delta::FinishReason {
            reason: "length".into(),
        },
        Delta::Done,
    ]);
    let (_keep, mut cancel_rx) = no_cancel();
    let (summary, truncated) = collect_summary(&mut rx, &mut cancel_rx)
        .await
        .expect("截断流也应正常返回内容");
    assert_eq!(summary, "half", "已收内容保留，供阶梯判定");
    assert!(truncated, "finish=length 即截断");
}

#[tokio::test]
async fn preset_cancel_aborts_collection() {
    // 通道里不放任何消息：select 只有取消分支就绪，判定无歧义。
    let (_tx, mut rx) = mpsc::channel::<Result<Delta>>(1);
    let (cancel_tx, mut cancel_rx) = tokio::sync::watch::channel(false);
    cancel_tx.send(true).expect("取消置位应成功");
    let err = collect_summary(&mut rx, &mut cancel_rx)
        .await
        .expect_err("取消应立即中断收集");
    assert!(
        err.to_string().contains("压缩未完成"),
        "取消文案不变：{err}"
    );
}

#[tokio::test]
async fn accept_when_not_truncated_and_not_empty() {
    for attempt in 0..COMPACT_LADDER.len() {
        assert_eq!(
            ladder_action(false, false, attempt),
            LadderAction::Accept,
            "完整非空摘要在任何档都直接接受"
        );
    }
}

#[tokio::test]
async fn truncated_summary_descends_until_last_candidate_then_exhausts() {
    assert_eq!(ladder_action(true, false, 0), LadderAction::Retry(1));
    assert_eq!(ladder_action(true, false, 1), LadderAction::Retry(2));
    assert_eq!(
        ladder_action(true, false, COMPACT_LADDER.len() - 1),
        LadderAction::Exhausted,
        "最后一档仍截断 → 显式耗尽"
    );
}

#[tokio::test]
async fn empty_summary_descends_like_truncated() {
    assert_eq!(ladder_action(false, true, 0), LadderAction::Retry(1));
    assert_eq!(
        ladder_action(false, true, COMPACT_LADDER.len() - 1),
        LadderAction::Exhausted
    );
}

#[test]
fn ladder_contract_has_three_candidates() {
    assert_eq!(
        COMPACT_LADDER.len(),
        3,
        "阶梯档位是契约常量：增减须同步改用例与本注释"
    );
    assert!(
        COMPACT_LADDER.iter().all(|s| !s.trim().is_empty()),
        "每一档指令都不得为空"
    );
}
