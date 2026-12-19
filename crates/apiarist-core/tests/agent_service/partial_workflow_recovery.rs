//! 半成品编排恢复（R04/R05 恢复路径）：任务数不足的残骸必须先 stop 成功才重建。

use super::harness::*;
use serde_json::{json, Value};

async fn scope_status(kernel: &Kernel, project: &str, scope: &str) -> String {
    let res = raw_client(kernel)
        .await
        .call(
            "orchestration/scope/list",
            json!({"projectId": project, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");
    res["scopes"]
        .as_array()
        .and_then(|rows| {
            rows.iter()
                .find(|s| s["id"].as_str() == Some(scope))
                .and_then(|s| s["status"].as_str())
                .map(str::to_string)
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn stale_pending_with_partial_scope_stops_remnant_then_rebuilds_complete_workflow() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-r04");
    let mut svc = service(&kernel, base_config(&alpha, journal.clone())).await;
    let args = json!({
        "requestId": "partial-1", "projectId": alpha, "title": "半成品恢复",
        "tasks": [{"title": "任务一"}, {"title": "任务二"}], "localOnly": true
    });
    let first = call(&mut svc, "apiarist_task_submit", args.clone())
        .await
        .expect("首次提交取得同形日志");
    let original = first["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    wait_terminal(&mut svc, &alpha, &original, 15_000).await;

    // 模拟内核已建 scope、只建成 1/2 个任务就中断，且日志仍为陈旧 pending。
    let mut raw = raw_client(&kernel).await;
    let partial = raw
        .call(
            "orchestration/scope/create",
            json!({"projectId": alpha, "name": "半成品", "tasks": [{"title": "仅一个任务"}]}),
            |_| {},
        )
        .await
        .expect("手工建半成品 scope");
    let partial_id = partial["scope"]["id"]
        .as_str()
        .expect("partial scope id")
        .to_string();

    let file = single_journal_file(&journal);
    let mut rec: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    rec["state"] = json!("pending");
    rec["response"] = Value::Null;
    rec["scopeId"] = json!(partial_id);
    rec["phase"] = json!("tasks_created");
    rec["expectedTasks"] = json!(2);
    rec["updatedAtMs"] = json!(chrono::Utc::now().timestamp_millis() - 30_000);
    std::fs::write(&file, serde_json::to_string(&rec).expect("写日志")).expect("回写 pending");

    let mut svc2 = service(&kernel, base_config(&alpha, journal.clone())).await;
    let rebuilt = call(&mut svc2, "apiarist_task_submit", args)
        .await
        .expect("半成品 stop 成功后应重建完整工作流");
    let rebuilt_id = rebuilt["workflowId"].as_str().expect("workflowId");
    assert_ne!(rebuilt_id, partial_id, "不得把半成品当回执");
    assert_ne!(rebuilt_id, original, "应重建而不是复用另一编排");
    assert_eq!(rebuilt["tasks"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        scope_status(&kernel, &alpha, &partial_id).await,
        "stopped",
        "任务数不足的残骸必须先停止"
    );
    let rec_done: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    assert_eq!(rec_done["state"], json!("done"));
    assert_eq!(rec_done["scopeId"], json!(rebuilt_id));
}
