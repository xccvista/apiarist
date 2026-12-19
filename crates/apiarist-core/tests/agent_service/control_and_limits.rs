//! 取消 / 重试控制、活跃编排上限与跨项目隔离（场景 H）。

use super::harness::*;
use serde_json::json;

async fn create_paused_task(kernel: &Kernel, project: &str, title: &str) -> (String, String) {
    let mut raw = raw_client(kernel).await;
    let created = raw
        .call(
            "orchestration/scope/create",
            json!({
                "projectId": project, "name": title, "mode": "fanout", "joinSemantics": "all",
                "maxTasks": 1, "concurrency": 1, "isolation": "none", "budget": {}
            }),
            |_| {},
        )
        .await
        .expect("建手动 scope");
    let scope_id = created["scope"]["id"]
        .as_str()
        .expect("scope id")
        .to_string();
    raw.call(
        "orchestration/scope/pause",
        json!({"scopeId": scope_id}),
        |_| {},
    )
    .await
    .expect("暂停 scope");
    raw.call(
        "orchestration/task/create",
        json!({"scopeId": scope_id, "title": title, "kind": "llm", "model": LOCAL_MODEL}),
        |_| {},
    )
    .await
    .expect("建任务");
    let tasks = raw
        .call(
            "orchestration/task/list",
            json!({"projectId": project, "scopeId": scope_id}),
            |_| {},
        )
        .await
        .expect("列任务");
    let task_id = tasks["tasks"][0]["id"]
        .as_str()
        .expect("task id")
        .to_string();
    (scope_id, task_id)
}

#[tokio::test]
async fn task_control_requires_capability_and_cancel_retry_follow_kernel_state() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, beta) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let (scope_id, task_id) = create_paused_task(&kernel, &alpha, "控制测试").await;
    seed_submit_ownership(
        &kernel.root.join("journal-ctrl"),
        "external-test",
        &alpha,
        &scope_id,
    );

    let mut no_ctrl_cfg = base_config(&alpha, kernel.root.join("journal-ctrl-off"));
    no_ctrl_cfg.policy.allow_task_control = false;
    let mut no_ctrl = service(&kernel, no_ctrl_cfg).await;
    let err = call(
        &mut no_ctrl,
        "apiarist_task_control",
        json!({"requestId": "c0", "projectId": alpha, "taskId": task_id, "action": "cancel"}),
    )
    .await
    .expect_err("未开放控制能力应拒绝");
    assert_eq!(err.code, "POLICY_DENIED");

    let mut svc = service(
        &kernel,
        base_config(&alpha, kernel.root.join("journal-ctrl")),
    )
    .await;
    let wrong = call(
        &mut svc,
        "apiarist_task_control",
        json!({"requestId": "c-bad-action", "projectId": alpha, "taskId": task_id, "action": "approve"}),
    )
    .await
    .expect_err("未知 action 应拒绝");
    assert_eq!(wrong.code, "INVALID_ARGUMENT");

    let cancel = call(
        &mut svc,
        "apiarist_task_control",
        json!({"requestId": "cancel-1", "projectId": alpha, "taskId": task_id, "action": "cancel"}),
    )
    .await
    .expect("取消任务");
    assert_eq!(cancel["status"], json!("cancelled"));
    let replay = call(
        &mut svc,
        "apiarist_task_control",
        json!({"requestId": "cancel-1", "projectId": alpha, "taskId": task_id, "action": "cancel"}),
    )
    .await
    .expect("同 requestId 重放取消");
    assert_eq!(replay, cancel, "重放应返回同一回执");

    let status = call(
        &mut svc,
        "apiarist_task_status",
        json!({"projectId": alpha, "taskId": task_id}),
    )
    .await
    .expect("查询取消状态");
    assert_eq!(status["tasks"][0]["status"], json!("cancelled"));
    assert_eq!(
        status["tasks"][0]["verified"],
        json!(false),
        "取消不得被误判为已验证"
    );
    assert_eq!(status["tasks"][0]["terminal"], json!(true));

    let retry = call(
        &mut svc,
        "apiarist_task_control",
        json!({"requestId": "retry-1", "projectId": alpha, "taskId": task_id, "action": "retry"}),
    )
    .await
    .expect("重试已取消任务");
    assert!(
        retry["epoch"].as_i64().unwrap_or(0) >= 1,
        "重试应推进 epoch: {retry}"
    );

    let mut raw = raw_client(&kernel).await;
    raw.call(
        "orchestration/scope/resume",
        json!({"scopeId": scope_id}),
        |_| {},
    )
    .await
    .expect("恢复 scope");
    let done = wait_terminal(&mut svc, &alpha, &scope_id, 15_000).await;
    assert_eq!(
        done["tasks"][0]["status"],
        json!("verified"),
        "重试后应正常执行完成: {done}"
    );

    let err = call(
        &mut svc,
        "apiarist_task_control",
        json!({"requestId": "cancel-2", "projectId": alpha, "taskId": task_id, "action": "cancel"}),
    )
    .await
    .expect_err("已终态任务不能再取消");
    assert_eq!(err.code, "TASK_TERMINAL");

    // 同键重放必须保持同一结论：业务拒绝不能被后续重放洗成「取消成功」。
    let replay_err = call(
        &mut svc,
        "apiarist_task_control",
        json!({"requestId": "cancel-2", "projectId": alpha, "taskId": task_id, "action": "cancel"}),
    )
    .await
    .expect_err("失败的控制请求重放仍应失败，而不是返回成功回执");
    assert_eq!(replay_err.code, "TASK_TERMINAL", "{}", replay_err.message);

    let mut svc_b = service(
        &kernel,
        base_config(&beta, kernel.root.join("journal-ctrl-b")),
    )
    .await;
    let err = call(
        &mut svc_b,
        "apiarist_task_control",
        json!({"requestId": "cross-1", "projectId": beta, "taskId": task_id, "action": "cancel"}),
    )
    .await
    .expect_err("跨项目取消必须失败");
    assert_eq!(err.code, "NOT_FOUND");
}

#[tokio::test]
async fn open_workflow_limit_returns_conflict_before_creating_scope() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let (_scope, _task) = create_paused_task(&kernel, &alpha, "占位活跃编排").await;
    let mut cfg = base_config(&alpha, kernel.root.join("journal-limit"));
    cfg.policy.max_open_workflows_per_project = 1;
    let mut svc = service(&kernel, cfg).await;

    let err = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "over-limit", "projectId": alpha, "title": "超限",
            "tasks": [{"title": "A"}]
        }),
    )
    .await
    .expect_err("活跃编排达到上限应返回冲突");
    assert_eq!(err.code, "CONFLICT");

    let scopes = raw_client(&kernel)
        .await
        .call(
            "orchestration/scope/list",
            json!({"projectId": alpha, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");
    assert_eq!(
        scopes["scopes"].as_array().map(Vec::len),
        Some(1),
        "拒绝时不得新建编排"
    );
}

#[tokio::test]
async fn control_replay_fails_closed_when_task_lookup_fails() {
    // 回归：`recheck_replay_visibility` 对 `fetch_task` 任意 Err 都返回 Ok，
    // 任务不存在 / 查询失败时历史回执被当成复验通过。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-ctrl-replay");
    std::fs::create_dir_all(&journal).expect("建日志目录");
    let mut cfg = base_config(&alpha, journal.clone());
    cfg.caller_id = "caller-a".into();
    cfg.policy.task_visibility = "caller".into();
    let mut svc = service(&kernel, cfg).await;

    // 手工写一份 caller 模式下历史遗留的 done 控制回执，任务在内核中已不存在。
    let task_id = "missing-task";
    let canonical = format!(
        r#"{{"action":"cancel","projectId":"{alpha}","requestId":"ghost-1","taskId":"{task_id}"}}"#
    );
    let request_hash = sha256_hex(canonical.as_bytes());
    let key = format!("control\0caller-a\0{alpha}\0ghost-1");
    let now = chrono::Utc::now().timestamp_millis();
    let record = json!({
        "tool": "apiarist_task_control",
        "projectId": alpha,
        "requestHash": request_hash,
        "caller": "caller-a",
        "state": "done",
        "taskId": task_id,
        "requestId": "ghost-1",
        "response": {
            "taskId": task_id, "action": "cancel", "status": "cancelled",
            "epoch": 0, "recovered": false
        },
        "createdAtMs": now,
        "updatedAtMs": now,
    });
    let path = journal.join(format!("{}.json", sha256_hex(key.as_bytes())));
    std::fs::write(&path, serde_json::to_string(&record).expect("序列化记录")).expect("写历史回执");

    let err = call(
        &mut svc,
        "apiarist_task_control",
        json!({"requestId": "ghost-1", "projectId": alpha, "taskId": task_id, "action": "cancel"}),
    )
    .await
    .expect_err("任务查询失败时不能把历史回执当复验通过");
    assert_eq!(err.code, "NOT_FOUND", "{}", err.message);
}
