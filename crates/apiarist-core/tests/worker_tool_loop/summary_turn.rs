//! 收尾摘要续写验收：模型全程用工具写文件、轮次耗尽时没有任何最终正文，
//! worker 应再发一次「禁用工具、只收正文」的收尾请求，而不是带着空 claim 进核对器。

use apiarist_core::worker::{ExecCtx, WorkerBackend};
use serde_json::json;

use crate::fakes::{text_round, tool_round};
use crate::fixtures::{scope_row, task_row};
use crate::harness::{run_worker, setup};

#[tokio::test]
async fn empty_final_text_after_delivered_files_gets_one_summary_turn() {
    // 默认轮次预算 8：8 个 write_file 轮恰好耗尽预算，最后一步落盘后无收尾轮。
    let mut script: Vec<String> = (0..8)
        .map(|i| {
            tool_round(
                &format!("call_w{i}"),
                "write_file",
                json!({ "path": "note.md", "content": format!("第 {i} 版交付内容") }),
            )
        })
        .collect();
    script.push(text_round(
        "交付摘要：已写入 note.md。\nCLAIM: 已写入交付文件",
    ));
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
        .expect("有交付文件时收尾摘要失败也不应上抛");
    assert_eq!(out.result.status, "succeeded");
    assert_eq!(
        out.result.claim()["text"],
        "已写入交付文件",
        "收尾续写产出的 CLAIM 应成为完成声明"
    );
    let files = out
        .result
        .artifacts
        .iter()
        .find(|a| a["kind"] == "delivered_files")
        .expect("应带交付文件清单");
    assert_eq!(files["files"][0]["name"], "note.md");

    let reqs = provider.requests.lock().unwrap();
    assert_eq!(
        reqs.len(),
        9,
        "8 个工具轮 + 1 个收尾摘要轮，不得再循环烧预算"
    );
    let tools_offered = reqs[8]
        .get("tools")
        .and_then(|t| t.as_array())
        .map_or(0, Vec::len);
    assert_eq!(tools_offered, 0, "收尾摘要轮不应再暴露工具定义");
    let last = reqs[8]["messages"]
        .as_array()
        .and_then(|m| m.last())
        .expect("收尾摘要轮应有消息");
    assert_eq!(last["role"], "user");
    let content = last["content"].as_str().unwrap();
    assert!(content.contains("不要再调用任何工具"), "{content}");
    assert!(content.contains("CLAIM:"), "{content}");
    drop(reqs);
    let _ = std::fs::remove_dir_all(&dir);
}
