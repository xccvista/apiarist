//! `agent::round` 的单元测试。
//!
//! 重点是 [`collect_round`]：它不碰数据库，所以可以用假流覆盖那些**平时很难手工
//! 复现、出错又要等到线上才发现**的分支 —— 分片合并、兜底 id、空名过滤、
//! 取消与错误中断。

use serde_json::Value;
use tokio::sync::{mpsc, watch};

use crate::provider::{Delta, FunctionCall, ToolCall};

use super::round::{collect_round, truncated_tool_calls, CollectedRound};

/// 把已入队的下行帧全部取出。
fn drain(out_rx: &mut mpsc::Receiver<String>) -> Vec<String> {
    let mut frames = Vec::new();
    while let Ok(f) = out_rx.try_recv() {
        frames.push(f);
    }
    frames
}

/// 用一个已关闭的假流跑一轮：发送完全部增量后丢弃 sender，`recv()` 返回 None 收尾。
async fn run_round(
    deltas: Vec<Delta>,
    round: usize,
) -> (super::round::CollectedRound, Vec<String>) {
    let (tx, rx) = mpsc::channel(32);
    let (out_tx, mut out_rx) = mpsc::channel(64);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    for d in deltas {
        tx.send(Ok(d)).await.expect("测试通道未满");
    }
    drop(tx);
    let collected = collect_round(rx, &mut cancel_rx, &out_tx, "sess-1", round).await;
    (collected, drain(&mut out_rx))
}

#[tokio::test]
async fn content_and_reasoning_accumulate_separately() {
    let (round, frames) = run_round(
        vec![
            Delta::Content {
                text: "你好".into(),
            },
            Delta::Reasoning {
                text: "先想一下".into(),
            },
            Delta::Content {
                text: "，世界".into(),
            },
            Delta::Done,
            // Done 之后的增量应当被忽略
            Delta::Content {
                text: "不应出现".into(),
            },
        ],
        0,
    )
    .await;

    assert_eq!(round.assistant, "你好，世界");
    assert_eq!(round.reasoning, "先想一下");
    assert!(round.calls.is_empty());
    assert!(round.interrupted.is_none());
    assert!(round.finish.is_none());
    // 每个增量各转发一帧，正文与思考走不同的字段
    assert_eq!(frames.len(), 3, "正文 2 帧 + 思考 1 帧");
    let first: Value = serde_json::from_str(&frames[0]).expect("帧是 JSON");
    assert_eq!(first["params"]["delta"]["text"], "你好");
    let second: Value = serde_json::from_str(&frames[1]).expect("帧是 JSON");
    assert_eq!(second["params"]["delta"]["reasoning"], "先想一下");
}

#[tokio::test]
async fn tool_call_fragments_merge_by_index() {
    let (round, _) = run_round(
        vec![
            // index 1 先到，验证结果按 index 排序而不是按到达顺序
            Delta::ToolCall {
                index: 1,
                id: Some("call_b".into()),
                name: Some("write_file".into()),
                arguments: "{}".into(),
            },
            Delta::ToolCall {
                index: 0,
                id: Some("call_a".into()),
                name: Some("read_file".into()),
                arguments: "{\"path\":".into(),
            },
            // 参数分片：id / name 为 None 时不能把已有值清空
            Delta::ToolCall {
                index: 0,
                id: None,
                name: None,
                arguments: "\"/tmp/x\"}".into(),
            },
            Delta::Done,
        ],
        0,
    )
    .await;

    assert_eq!(round.calls.len(), 2);
    assert_eq!(round.calls[0].id, "call_a");
    assert_eq!(round.calls[0].function.name, "read_file");
    assert_eq!(round.calls[0].function.arguments, "{\"path\":\"/tmp/x\"}");
    assert_eq!(round.calls[1].id, "call_b");
    assert_eq!(round.calls[1].function.name, "write_file");
}

#[tokio::test]
async fn fragments_without_name_are_dropped() {
    let (round, _) = run_round(
        vec![
            Delta::ToolCall {
                index: 0,
                id: Some("call_x".into()),
                name: None,
                arguments: "{\"a\":1}".into(),
            },
            Delta::Done,
        ],
        0,
    )
    .await;

    assert!(
        round.calls.is_empty(),
        "没有函数名的分片是脏数据，留着会导致下一轮协议违规"
    );
}

#[tokio::test]
async fn missing_ids_get_round_scoped_fallback() {
    let (round, _) = run_round(
        vec![
            Delta::ToolCall {
                index: 0,
                id: None,
                name: Some("read_file".into()),
                arguments: "{}".into(),
            },
            Delta::ToolCall {
                index: 1,
                id: Some(String::new()), // 空串按缺失处理
                name: Some("list_dir".into()),
                arguments: "{}".into(),
            },
            Delta::Done,
        ],
        3,
    )
    .await;

    assert_eq!(round.calls[0].id, "call_3_0");
    assert_eq!(round.calls[1].id, "call_3_1");
}

#[tokio::test]
async fn finish_reason_and_usage_are_captured() {
    let (round, _) = run_round(
        vec![
            Delta::FinishReason {
                reason: "length".into(),
            },
            Delta::Usage {
                usage: serde_json::json!({"total_tokens": 42}),
            },
            Delta::Done,
        ],
        0,
    )
    .await;

    assert_eq!(round.finish.as_deref(), Some("length"));
    assert_eq!(round.usage.expect("usage 应被保留")["total_tokens"], 42);
}

#[tokio::test]
async fn stream_error_marks_interrupted_but_keeps_text() {
    let (tx, rx) = mpsc::channel(8);
    let (out_tx, _out_rx) = mpsc::channel(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    tx.send(Ok(Delta::Content {
        text: "已经收到的".into(),
    }))
    .await
    .expect("测试通道未满");
    tx.send(Err(anyhow::anyhow!("连接被重置")))
        .await
        .expect("测试通道未满");
    drop(tx);

    let round = collect_round(rx, &mut cancel_rx, &out_tx, "sess-1", 0).await;

    assert_eq!(round.assistant, "已经收到的");
    assert_eq!(round.interrupted.as_deref(), Some("连接被重置"));
}

#[tokio::test]
async fn cancel_before_any_delta_marks_interrupted() {
    let (_tx, rx) = mpsc::channel(8);
    let (out_tx, _out_rx) = mpsc::channel(8);
    let (cancel_tx, mut cancel_rx) = watch::channel(false);
    // 先置位再进入 collect_round：此时流为空、取消已就绪，select 会稳定走取消分支
    cancel_tx.send(true).expect("watch 接收端仍在");
    drop(cancel_tx);

    let round = collect_round(rx, &mut cancel_rx, &out_tx, "sess-1", 0).await;

    assert_eq!(round.interrupted.as_deref(), Some("cancelled"));
    assert!(round.assistant.is_empty());
}

fn round_with(finish: Option<&str>, calls: Vec<ToolCall>) -> CollectedRound {
    CollectedRound {
        assistant: String::new(),
        reasoning: String::new(),
        calls,
        usage: None,
        finish: finish.map(|s| s.to_string()),
        interrupted: None,
    }
}

fn call(name: &str, arguments: &str) -> ToolCall {
    ToolCall {
        id: "c1".into(),
        call_type: "function".into(),
        function: FunctionCall {
            name: name.into(),
            arguments: arguments.into(),
        },
    }
}

/// `finish=length` 且参数 JSON 残缺 → 判截断（落库会毒化下一轮请求）。
#[test]
fn length_with_broken_arguments_is_truncated() {
    let round = round_with(
        Some("length"),
        vec![call(
            "write_file",
            "{\"path\":\"a.md\",\"content\":\"# 记分",
        )],
    );
    assert!(truncated_tool_calls(&round));
}

/// 参数完整时 `finish=length` 不算截断（正文被截断走的是既有的空轮判定）。
#[test]
fn length_with_valid_arguments_is_not_truncated() {
    let round = round_with(
        Some("length"),
        vec![call("read_file", "{\"path\":\"a.rs\"}")],
    );
    assert!(!truncated_tool_calls(&round));
}

/// 非 `length` 收尾即使参数残缺也不按截断处理（那是别的失败路径的事）。
#[test]
fn non_length_finish_is_not_truncated() {
    let round = round_with(
        Some("stop"),
        vec![call(
            "write_file",
            "{\"path\":\"a.md\",\"content\":\"# 记分",
        )],
    );
    assert!(!truncated_tool_calls(&round));
}

/// 无调用轮永远不判截断。
#[test]
fn empty_calls_are_never_truncated() {
    let round = round_with(Some("length"), vec![]);
    assert!(!truncated_tool_calls(&round));
}
