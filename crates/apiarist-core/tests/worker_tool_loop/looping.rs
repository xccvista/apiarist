//! 活性判定验收（2026-12-08 裁定）：worker 的异常判定看「有没有输出」与
//! 「输出是否异常」，不看整轮时限。这里覆盖其中的「循环输出」一判。

use apiarist_core::worker::{ExecCtx, WorkerBackend};
use serde_json::json;

use crate::fakes::tool_round_with_text;
use crate::fixtures::{scope_row, task_row};
use crate::harness::{audits, run_worker, setup};

/// 连着几轮发出完全相同的 tool_calls 判为循环输出，停在第三轮之前——
/// 工具只被执行两次，第三次被拦且不留工具审计。
///
/// call id 每轮不同，判定只看工具名与参数：服务端给的 id 从来不会重复。
#[tokio::test]
async fn identical_tool_calls_are_stopped_as_looping() {
    let (store, provider, dir) = setup(vec![
        tool_round_with_text(
            "c1",
            "read_file",
            json!({ "path": "loop.txt" }),
            "再读一次。",
        ),
        tool_round_with_text(
            "c2",
            "read_file",
            json!({ "path": "loop.txt" }),
            "再读一次。",
        ),
        tool_round_with_text(
            "c3",
            "read_file",
            json!({ "path": "loop.txt" }),
            "再读一次。",
        ),
    ])
    .await;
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
        .expect("循环输出应在第三轮停下并带着已有正文收尾");
    assert_eq!(out.result.status, "succeeded");

    // 恰好三次模型调用就停住，而不是一路烧到 MAX_ROUNDS = 8。
    assert_eq!(provider.requests.lock().unwrap().len(), 3);

    let tool_audits: Vec<_> = audits(&store)
        .into_iter()
        .filter(|a| a.action == "orch.worker.tool")
        .collect();
    assert_eq!(
        tool_audits.len(),
        2,
        "第三轮的同款调用不得再执行：{tool_audits:?}"
    );

    // 停轮要在账本上留下原因：worker 没人盯着看，注记是排查的唯一线索。
    let history = store.list_messages(&session.id, None).unwrap();
    assert!(
        history
            .iter()
            .any(|m| m.kind == "system" && m.content.contains("完全相同的工具调用")),
        "缺少循环输出的系统注记"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
