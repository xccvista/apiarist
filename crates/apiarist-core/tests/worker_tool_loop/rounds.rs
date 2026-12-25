//! 轮次预算自适应验收（2026-12-09 用户裁定）：大卡按 files_allow / selfcheck
//! 规模多给轮次，无卡 JSON 的任务仍按基线 8 停。公式的单测见
//! `src/worker/loop_chat/tests.rs`；这里验端到端接线（`LlmWorker::execute`
//! 公开路径）：预算真的传进了 `run_turn`，而不只是算对了放在一边。

use apiarist_core::worker::{ExecCtx, WorkerBackend};
use serde_json::json;

use crate::fakes::{text_round, tool_round};
use crate::fixtures::{scope_row, task_row};
use crate::harness::{run_worker, setup};

/// 大卡（files_allow 5 + selfcheck 3 → 预算 16）不再被基线 8 掐死：
/// 10 个工具轮 + 1 个收尾轮全部执行，provider 恰收 11 次请求。
/// 基线 8 下会在第 8 轮后 `tool_limit` 停轮并因「无正文、无文件」报无交付。
#[tokio::test]
async fn worker_round_budget_follows_card_scale() {
    let card = json!({
        "id": "BIG",
        "files_allow": ["a.rs", "b.rs", "c.rs", "d.rs", "e.rs"],
        "selfcheck": ["t1", "t2", "t3"],
    })
    .to_string();
    // 每轮路径不同：避开循环输出判定（那是 looping.rs 的被测行为）。
    let mut script: Vec<String> = (0..10)
        .map(|i| {
            tool_round(
                &format!("call_{i}"),
                "read_file",
                json!({ "path": format!("f{i}.txt") }),
            )
        })
        .collect();
    script.push(text_round("交付完成。"));
    let (store, provider, dir) = setup(script).await;
    let (worker, session) = run_worker(&store, &provider, &dir).await;
    let mut task = task_row();
    task.description = Some(card);

    let out = worker
        .execute(
            &task,
            &scope_row(),
            ExecCtx {
                worker_session: Some(&session),
                upstream: "",
                work_dir: None,
            },
        )
        .await
        .expect("大卡应有足够轮次跑到收尾轮");
    assert_eq!(
        out.result.status, "succeeded",
        "预算 16 应覆盖 10 工具轮 + 1 收尾轮"
    );
    assert_eq!(
        provider.requests.lock().unwrap().len(),
        11,
        "不应在基线 8 轮提前停轮"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 非 JSON 纯文本描述按字符数给额度：2003 字符 → 8 + 2003/200(10) = 18 轮，
/// 10 个工具轮 + 收尾轮全部执行（不再被旧的纯文本基线 8 轮掐死）。
#[tokio::test]
async fn worker_plain_text_description_scales_round_budget() {
    let description = format!("任务说明：{}", "步".repeat(2_000));
    let mut script: Vec<String> = (0..10)
        .map(|i| {
            tool_round(
                &format!("call_{i}"),
                "read_file",
                json!({ "path": format!("p{i}.txt") }),
            )
        })
        .collect();
    script.push(text_round("交付完成。"));
    let (store, provider, dir) = setup(script).await;
    let (worker, session) = run_worker(&store, &provider, &dir).await;
    let mut task = task_row();
    task.description = Some(description);

    let out = worker
        .execute(
            &task,
            &scope_row(),
            ExecCtx {
                worker_session: Some(&session),
                upstream: "",
                work_dir: None,
            },
        )
        .await
        .expect("纯文本长描述应按字符数获得足够轮次");
    assert_eq!(out.result.status, "succeeded", "预算 18 应覆盖 10 工具轮");
    assert_eq!(
        provider.requests.lock().unwrap().len(),
        11,
        "不应在基线 8 轮提前停轮"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 无卡 JSON 的任务（description=None）仍按基线 8 停：第 9 次模型调用不会发出，
/// 以部分交付成功收尾进核对——自适应不改变无卡任务的停轮轮次。
#[tokio::test]
async fn worker_without_card_json_still_stops_at_base_rounds() {
    let script: Vec<String> = (0..9)
        .map(|i| {
            tool_round(
                &format!("call_{i}"),
                "read_file",
                json!({ "path": format!("f{i}.txt") }),
            )
        })
        .collect();
    let (store, provider, dir) = setup(script).await;
    let (worker, session) = run_worker(&store, &provider, &dir).await;

    let out = worker
        .execute(
            &task_row(),
            &scope_row(),
            ExecCtx {
                worker_session: Some(&session),
                upstream: "",
                work_dir: None,
            },
        )
        .await
        .expect("撞工具轮次上限按部分交付进核对");
    assert_eq!(out.result.status, "succeeded", "部分交付交核对裁定");
    assert!(
        out.result.summary.contains("工具轮次上限"),
        "摘要应说明撞了工具轮次上限：{}",
        out.result.summary
    );
    assert!(
        out.result.summary.contains("部分交付"),
        "摘要应标注部分交付：{}",
        out.result.summary
    );
    assert_eq!(
        provider.requests.lock().unwrap().len(),
        8,
        "第 9 次模型调用不应发出"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
