//! scope 部分失败注入（真实 SQLite 触发器）：在真实 Store 的状态库上挂触发器，
//! 让 `orchestration/scope/create` 逐条建任务时第二个任务插入被确定性中止，
//! 验证适配层保留 pending；同 requestId 重放时先 stop 残骸再重建完整工作流。

use super::harness::*;
use rusqlite::Connection;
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
async fn scope_create_partial_failure_keeps_pending_then_replay_stops_remnant_and_rebuilds() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-partial-failure");

    // 在真实状态库上挂触发器：第二个任务插入时确定性失败，
    // 模拟内核「scope 已建、逐条建任务中途崩溃」的半成品残骸。
    let db = Connection::open(kernel.root.join("state.db")).expect("打开真实状态库");
    db.execute_batch(
        "CREATE TRIGGER fail_second_task
         BEFORE INSERT ON tasks
         WHEN NEW.title = '中途失败任务'
         BEGIN
             SELECT RAISE(ABORT, 'injected second task failure');
         END;",
    )
    .expect("建注入触发器");

    let mut svc = service(&kernel, base_config(&alpha, journal.clone())).await;
    let args = json!({
        "requestId": "partial-inject-1",
        "projectId": alpha,
        "title": "部分失败注入",
        "localOnly": true,
        "tasks": [
            {"title": "第一个任务", "model": LOCAL_MODEL},
            {"title": "中途失败任务", "model": LOCAL_MODEL}
        ]
    });

    // 首次提交：第二个任务插入被触发器中止，内核返回业务错误，适配层保留 pending。
    let err = call(&mut svc, "apiarist_task_submit", args.clone())
        .await
        .expect_err("第二个任务插入失败应返回 Err");
    assert_eq!(
        err.code, "KERNEL_ERROR",
        "内核逐条建任务中途失败应映射为 KERNEL_ERROR"
    );

    // 残骸：scope 已建、只建成 1/2 个任务。
    assert_eq!(
        scope_count(&kernel, &alpha).await,
        1,
        "应留下一个残骸 scope"
    );
    let mut raw = raw_client(&kernel).await;
    let scopes = raw
        .call(
            "orchestration/scope/list",
            json!({"projectId": alpha, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");
    let remnant_id = scopes["scopes"]
        .as_array()
        .and_then(|rows| rows.first())
        .and_then(|s| s["id"].as_str())
        .expect("唯一残骸 scope id")
        .to_string();
    let tasks = raw
        .call(
            "orchestration/task/list",
            json!({"projectId": alpha, "scopeId": remnant_id}),
            |_| {},
        )
        .await
        .expect("列残骸任务");
    assert_eq!(
        tasks["tasks"].as_array().map(Vec::len),
        Some(1),
        "残骸下应恰好 1 个任务"
    );

    // 日志保留 pending 且 scopeId 尚未落盘（scope/create 失败发生在 journal_save_scope 之前）。
    let file = single_journal_file(&journal);
    let rec: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    assert_eq!(rec["state"], json!("pending"), "内核业务错误应保留 pending");
    assert_eq!(rec["scopeId"], Value::Null, "scopeId 尚未写入日志");

    // 拆除触发器并关闭连接，让重放能完整建任务。
    db.execute_batch("DROP TRIGGER fail_second_task;")
        .expect("拆注入触发器");
    drop(db);

    // 同 requestId 重放：先 stop 残骸，再重建完整工作流。
    let mut svc2 = service(&kernel, base_config(&alpha, journal.clone())).await;
    let rebuilt = call(&mut svc2, "apiarist_task_submit", args)
        .await
        .expect("重放应 stop 残骸后重建完整工作流");
    let rebuilt_id = rebuilt["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    assert_ne!(rebuilt_id, remnant_id, "不得把残骸当回执");
    assert_eq!(rebuilt["tasks"].as_array().map(Vec::len), Some(2));
    assert_eq!(rebuilt["recovered"], json!(false), "应重建而非恢复残骸");

    assert_eq!(scope_count(&kernel, &alpha).await, 2, "残骸 + 新工作流");
    assert_eq!(
        scope_status(&kernel, &alpha, &remnant_id).await,
        "stopped",
        "任务数不足的残骸必须先停止"
    );
    assert_ne!(
        scope_status(&kernel, &alpha, &rebuilt_id).await,
        "stopped",
        "新工作流不应被停止"
    );

    let rec_done: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    assert_eq!(rec_done["state"], json!("done"));
    assert_eq!(rec_done["scopeId"], json!(rebuilt_id));
}
