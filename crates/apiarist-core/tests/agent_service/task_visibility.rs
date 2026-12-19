//! 修复回归：`policy.taskVisibility = caller` 时只暴露本调用方提交的编排。
//!
//! 默认 `project` 保持既有语义（同项目可见，适合单用户本机）；需要区分多个外部
//! 调用方共用一个项目时，操作员可切到 `caller`。

use super::harness::*;
use serde_json::json;

#[tokio::test]
async fn caller_visibility_hides_workflows_created_by_another_caller() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;

    let mut owner = service(
        &kernel,
        base_config(&alpha, kernel.root.join("journal-own-a")),
    )
    .await;
    let receipt = call(
        &mut owner,
        "apiarist_task_submit",
        json!({
            "requestId": "own-1", "projectId": alpha, "title": "A 调用方的任务",
            "tasks": [{"title": "执行"}], "localOnly": true
        }),
    )
    .await
    .expect("A 提交");
    let workflow = receipt["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    wait_terminal(&mut owner, &alpha, &workflow, 15_000).await;

    // B 使用独立日志目录 + caller 可见性：同一个项目，但看不到 A 的编排。
    let mut other_cfg = base_config(&alpha, kernel.root.join("journal-own-b"));
    other_cfg.caller_id = "external-agent-b".to_string();
    other_cfg.policy.task_visibility = "caller".to_string();
    let mut other = service(&kernel, other_cfg).await;

    let err = call(
        &mut other,
        "apiarist_task_status",
        json!({"projectId": alpha, "workflowId": workflow}),
    )
    .await
    .expect_err("caller 可见性下不得读取其他调用方的编排");
    assert_eq!(err.code, "NOT_FOUND", "{}", err.message);

    let err = call(
        &mut other,
        "apiarist_task_result",
        json!({"projectId": alpha, "workflowId": workflow}),
    )
    .await
    .expect_err("结果读取同样受限");
    assert_eq!(err.code, "NOT_FOUND");

    let err = call(
        &mut other,
        "apiarist_events",
        json!({"projectId": alpha, "workflowId": workflow}),
    )
    .await
    .expect_err("事件读取同样受限");
    assert_eq!(err.code, "NOT_FOUND");

    // 同一个调用方读自己的编排不受影响。
    let own = call(
        &mut owner,
        "apiarist_task_status",
        json!({"projectId": alpha, "workflowId": workflow}),
    )
    .await
    .expect("owner 可读");
    assert_eq!(own["workflowTerminal"], json!(true));
}

#[tokio::test]
async fn caller_visibility_isolates_callers_sharing_one_journal_dir() {
    // 回归：默认日志目录是全局共享的，归属判定必须看记录里的 callerId，
    // 不能只看「目录里有这条 workflowId」。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let shared = kernel.root.join("journal-shared");

    let mut owner_cfg = base_config(&alpha, shared.clone());
    owner_cfg.policy.task_visibility = "caller".to_string();
    let mut owner = service(&kernel, owner_cfg).await;
    let receipt = call(
        &mut owner,
        "apiarist_task_submit",
        json!({
            "requestId": "shared-own-1", "projectId": alpha, "title": "A 的编排",
            "tasks": [{"title": "执行"}], "localOnly": true
        }),
    )
    .await
    .expect("A 提交");
    let workflow = receipt["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    wait_terminal(&mut owner, &alpha, &workflow, 15_000).await;

    let mut other_cfg = base_config(&alpha, shared);
    other_cfg.caller_id = "external-agent-b".to_string();
    other_cfg.policy.task_visibility = "caller".to_string();
    let mut other = service(&kernel, other_cfg).await;

    let err = call(
        &mut other,
        "apiarist_task_status",
        json!({"projectId": alpha, "workflowId": workflow}),
    )
    .await
    .expect_err("共享日志目录时也必须按 callerId 隔离");
    assert_eq!(err.code, "NOT_FOUND", "{}", err.message);

    // 不带 workflowId 的项目级事件读取同样不能泄露别人的事件。
    let leak = call(
        &mut other,
        "apiarist_events",
        json!({"projectId": alpha, "afterSeq": 0, "limit": 200}),
    )
    .await
    .expect("项目级事件查询本身合法");
    assert_eq!(
        leak["events"].as_array().map(Vec::len),
        Some(0),
        "caller 模式下项目级事件查询必须按归属过滤: {leak}"
    );

    let own_events = call(
        &mut owner,
        "apiarist_events",
        json!({"projectId": alpha, "afterSeq": 0, "limit": 200}),
    )
    .await
    .expect("自己的事件可读");
    assert!(
        own_events["events"]
            .as_array()
            .is_some_and(|e| !e.is_empty()),
        "自己的编排事件不应被过滤掉: {own_events}"
    );
}

#[tokio::test]
async fn project_visibility_keeps_legacy_shared_access() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;

    let mut owner = service(
        &kernel,
        base_config(&alpha, kernel.root.join("journal-share-a")),
    )
    .await;
    let receipt = call(
        &mut owner,
        "apiarist_task_submit",
        json!({
            "requestId": "share-1", "projectId": alpha, "title": "共享可见",
            "tasks": [{"title": "执行"}], "localOnly": true
        }),
    )
    .await
    .expect("提交");
    let workflow = receipt["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    wait_terminal(&mut owner, &alpha, &workflow, 15_000).await;

    let mut other_cfg = base_config(&alpha, kernel.root.join("journal-share-b"));
    other_cfg.caller_id = "external-agent-b".to_string();
    let mut other = service(&kernel, other_cfg).await;
    let got = call(
        &mut other,
        "apiarist_task_status",
        json!({"projectId": alpha, "workflowId": workflow}),
    )
    .await
    .expect("默认 project 可见性保持同项目共享");
    assert_eq!(got["workflowTerminal"], json!(true));
}

#[tokio::test]
async fn project_visibility_restricts_control_to_the_submitting_caller() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;

    let mut owner = service(
        &kernel,
        base_config(&alpha, kernel.root.join("journal-own-ctl")),
    )
    .await;
    let receipt = call(
        &mut owner,
        "apiarist_task_submit",
        json!({
            "requestId": "own-ctl-1", "projectId": alpha, "title": "写归属",
            "tasks": [{"title": "执行"}], "localOnly": true
        }),
    )
    .await
    .expect("owner 提交");
    let workflow = receipt["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    wait_terminal(&mut owner, &alpha, &workflow, 15_000).await;
    let status = call(
        &mut owner,
        "apiarist_task_status",
        json!({"projectId": alpha, "workflowId": workflow}),
    )
    .await
    .expect("owner 查询状态");
    let task_id = status["tasks"][0]["taskId"]
        .as_str()
        .expect("taskId")
        .to_string();

    let mut other_cfg = base_config(&alpha, kernel.root.join("journal-other-ctl"));
    other_cfg.caller_id = "external-agent-b".to_string();
    let mut other = service(&kernel, other_cfg).await;
    let err = call(
        &mut other,
        "apiarist_task_control",
        json!({
            "requestId": "other-ctl-1", "projectId": alpha,
            "taskId": task_id, "action": "cancel"
        }),
    )
    .await
    .expect_err("同项目其他调用方不得取消非本人编排");
    assert_eq!(err.code, "POLICY_DENIED", "{}", err.message);
    let after = call(
        &mut owner,
        "apiarist_task_status",
        json!({"projectId": alpha, "taskId": task_id}),
    )
    .await
    .expect("owner 查询任务");
    assert_eq!(after["tasks"][0]["status"], json!("verified"));
}
