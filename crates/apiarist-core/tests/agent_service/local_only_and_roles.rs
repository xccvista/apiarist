//! 修复回归：localOnly 必须覆盖「非 llm 任务的角色绑定核对模型」。
//!
//! 内核 `resolve_for` 对 command / human 任务仍会按角色绑定解析语义核对模型；
//! 只校验 llm 执行模型会让核对请求落到云端端点。

use super::harness::*;
use serde_json::json;

#[tokio::test]
async fn local_only_rejects_command_task_whose_role_binds_remote_model() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    // 角色 review 绑定云端模型：command 任务自身不跑 worker，但核对会用到这个模型。
    raw_client(&kernel)
        .await
        .call(
            "orchestration/roles/set",
            json!({
                "bindings": {
                    "version": 1,
                    "roles": [{
                        "role": "review",
                        "name_zh": "复核",
                        "model": REMOTE_MODEL,
                        "prompt": "核对命令结果",
                        "source": "imported"
                    }]
                }
            }),
            |_| {},
        )
        .await
        .expect("写角色绑定");

    let mut cfg = base_config(&alpha, kernel.root.join("journal-lorole"));
    cfg.policy.allow_commands = true;
    let mut svc = service(&kernel, cfg).await;
    let before = scope_count(&kernel, &alpha).await;

    let err = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "cmd-role-1", "projectId": alpha, "title": "命令核对走云端",
            "localOnly": true,
            "tasks": [{"title": "检查", "kind": "command", "command": "echo hi", "role": "review"}]
        }),
    )
    .await
    .expect_err("核对模型在远端时 localOnly 必须拒绝");

    assert_eq!(err.code, "MODEL_NOT_LOCAL", "{}", err.message);
    assert_eq!(
        scope_count(&kernel, &alpha).await,
        before,
        "拒绝后不得建 scope"
    );
    assert!(cloud_mock.requests().is_empty(), "不得发生云端调用");
    assert!(local_mock.requests().is_empty(), "不得发生本地模型调用");
}

#[tokio::test]
async fn command_task_explicit_local_model_is_written_to_kernel_task() {
    // 预检与执行必须用同一个模型：本地显式模型既要通过 localOnly，也要真的写进
    // 内核任务，否则内核会自己按「角色 → 父会话 → 默认端点」重新选一个。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut cfg = base_config(&alpha, kernel.root.join("journal-lomodel"));
    cfg.policy.allow_commands = true;
    let mut svc = service(&kernel, cfg).await;

    let receipt = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "cmd-local-1", "projectId": alpha, "title": "本地显式模型",
            "localOnly": true,
            "tasks": [{"title": "检查", "kind": "command", "command": "echo hi", "model": LOCAL_MODEL}]
        }),
    )
    .await
    .expect("本地显式模型应被接受");

    let tasks = receipt["tasks"].as_array().cloned().unwrap_or_default();
    assert_eq!(tasks.len(), 1);
    assert_eq!(
        tasks[0]["model"],
        json!(LOCAL_MODEL),
        "显式模型必须写进内核任务，而不是留给内核重新解析: {receipt}"
    );
    assert!(cloud_mock.requests().is_empty(), "不得发生云端调用");
}

#[tokio::test]
async fn local_only_rejects_command_task_with_explicit_remote_model() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut cfg = base_config(&alpha, kernel.root.join("journal-lorole2"));
    cfg.policy.allow_commands = true;
    let mut svc = service(&kernel, cfg).await;

    let err = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "cmd-role-2", "projectId": alpha, "title": "显式远端",
            "localOnly": true,
            "tasks": [{"title": "检查", "kind": "command", "command": "echo hi", "model": REMOTE_MODEL}]
        }),
    )
    .await
    .expect_err("command 任务显式远端模型同样必须拒绝");

    assert_eq!(err.code, "MODEL_NOT_LOCAL", "{}", err.message);
    assert!(cloud_mock.requests().is_empty());
}

#[tokio::test]
async fn retry_with_missing_submit_receipt_cannot_skip_local_only_guard() {
    // 回归：重试从提交回执读 localOnly，回执缺失/读失败时当成 false，
    // 于是原任务单独要求的 localOnly 在重试时凭空消失。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-lo-missing");

    // 手工造一个已取消的任务（原始提交受 localOnly 约束、模型为本地 mock）。
    let mut raw = raw_client(&kernel).await;
    let scope = raw
        .call(
            "orchestration/scope/create",
            json!({
                "projectId": alpha, "name": "本地约束重试", "mode": "fanout",
                "joinSemantics": "all", "maxTasks": 1, "concurrency": 1,
                "isolation": "none", "budget": {}
            }),
            |_| {},
        )
        .await
        .expect("建 scope");
    let scope_id = scope["scope"]["id"].as_str().expect("scope id").to_string();
    raw.call(
        "orchestration/scope/pause",
        json!({"scopeId": scope_id}),
        |_| {},
    )
    .await
    .expect("暂停");
    let created = raw
        .call(
            "orchestration/task/create",
            json!({"scopeId": scope_id, "title": "需要本地模型", "kind": "llm", "model": LOCAL_MODEL}),
            |_| {},
        )
        .await
        .expect("建任务");
    let task_id = created["task"]["id"].as_str().expect("task id").to_string();
    raw.call(
        "orchestration/task/cancel",
        json!({"taskId": task_id}),
        |_| {},
    )
    .await
    .expect("取消任务");
    let tasks = raw
        .call(
            "orchestration/task/list",
            json!({"projectId": alpha, "scopeId": scope_id}),
            |_| {},
        )
        .await
        .expect("列任务");
    assert_eq!(
        tasks["tasks"][0]["status"],
        json!("cancelled"),
        "前置状态应为可重试的 cancelled: {tasks}"
    );

    // 端点仍在，但这份策略不再把 local-mock 标记为本地端点：若约束丢失，
    // 重试就会解析到「远端」端点并放行模型请求。
    let mut cfg = base_config(&alpha, journal.clone());
    cfg.policy.require_local_only = false;
    cfg.models.local_endpoints = Vec::new();
    seed_submit_ownership(&journal, "external-test", &alpha, &scope_id);
    let mut svc = service(&kernel, cfg).await;
    let before_local = local_mock.requests().len();
    let err = call(
        &mut svc,
        "apiarist_task_control",
        json!({"requestId": "retry-missing-receipt", "projectId": alpha, "taskId": task_id, "action": "retry"}),
    )
    .await
    .expect_err("提交回执缺少 localOnly 约束字段（约束未知）时不能证明允许远端，必须拒绝重试");
    assert_eq!(err.code, "POLICY_DENIED", "{}", err.message);
    assert!(cloud_mock.requests().is_empty(), "拒绝前不得产生云端请求");
    assert_eq!(
        local_mock.requests().len(),
        before_local,
        "拒绝前不得产生模型请求"
    );
}

#[tokio::test]
async fn retry_with_missing_receipt_rejects_remote_default_endpoint_too() {
    // 第四轮回归：任务显式模型仍是本地端点，但默认核对端点被改成远端时，
    // 约束未知的 retry 也必须拒绝（窗口核对可能回落到默认端点）。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-lo-default-remote");

    let mut raw = raw_client(&kernel).await;
    let scope = raw
        .call(
            "orchestration/scope/create",
            json!({
                "projectId": alpha, "name": "默认端点远端重试", "mode": "fanout",
                "joinSemantics": "all", "maxTasks": 1, "concurrency": 1,
                "isolation": "none", "budget": {}
            }),
            |_| {},
        )
        .await
        .expect("建 scope");
    let scope_id = scope["scope"]["id"].as_str().expect("scope id").to_string();
    raw.call(
        "orchestration/scope/pause",
        json!({"scopeId": scope_id}),
        |_| {},
    )
    .await
    .expect("暂停");
    let created = raw
        .call(
            "orchestration/task/create",
            json!({"scopeId": scope_id, "title": "本地模型任务", "kind": "llm", "model": LOCAL_MODEL}),
            |_| {},
        )
        .await
        .expect("建任务");
    let task_id = created["task"]["id"].as_str().expect("task id").to_string();
    raw.call(
        "orchestration/task/cancel",
        json!({"taskId": task_id}),
        |_| {},
    )
    .await
    .expect("取消任务");
    // 默认端点切到远端；local-mock 仍在本地白名单内，所以只查任务模型会误放行。
    raw.call(
        "_apiarist/model/default",
        json!({"endpointId": "cloud-mock"}),
        |_| {},
    )
    .await
    .expect("切换默认端点");

    let cfg = base_config(&alpha, journal.clone());
    assert!(!cfg.policy.require_local_only);
    seed_submit_ownership(&journal, "external-test", &alpha, &scope_id);
    let mut svc = service(&kernel, cfg).await;
    let err = call(
        &mut svc,
        "apiarist_task_control",
        json!({"requestId": "retry-default-remote", "projectId": alpha, "taskId": task_id, "action": "retry"}),
    )
    .await
    .expect_err("默认核对端点为远端且提交回执缺 localOnly 字段（约束未知）时必须拒绝");
    assert_eq!(err.code, "POLICY_DENIED", "{}", err.message);
    assert!(cloud_mock.requests().is_empty(), "拒绝前不得产生云端请求");
    assert!(local_mock.requests().is_empty(), "拒绝前不得产生模型请求");
}
