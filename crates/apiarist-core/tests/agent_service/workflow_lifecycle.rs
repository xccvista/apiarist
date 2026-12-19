//! 任务提交、真实 Worker 执行、DAG 与客户端重启后查询（场景 A/B）。

use super::harness::*;
use serde_json::json;

#[tokio::test]
async fn single_task_runs_on_local_model_and_survives_client_reconnect() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-a");
    let mut svc = service(&kernel, base_config(&alpha, journal.clone())).await;

    let receipt = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "scenario-a-1",
            "projectId": alpha,
            "title": "只读分析接口",
            "tasks": [{"title": "分析模块接口", "description": "只读分析，不修改代码", "kind": "llm"}],
            "localOnly": true
        }),
    )
    .await
    .expect("提交单任务");
    assert_eq!(receipt["accepted"], json!(true));
    assert_eq!(receipt["state"], json!("accepted"));
    assert_eq!(receipt["localOnly"], json!(true));
    let workflow = receipt["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    let task_id = receipt["tasks"][0]["taskId"]
        .as_str()
        .expect("taskId")
        .to_string();

    // 客户端断开/重启：丢弃原服务实例，新建连接与幂等日志目录。
    drop(svc);
    let mut svc2 = service(&kernel, base_config(&alpha, journal)).await;
    let status = wait_terminal(&mut svc2, &alpha, &workflow, 15_000).await;
    let task = &status["tasks"][0];
    assert_eq!(task["taskId"], json!(task_id));
    assert_eq!(
        task["status"],
        json!("verified"),
        "任务应由语义核对通过: {status}"
    );
    assert_eq!(task["verified"], json!(true));
    assert_eq!(
        task["model"],
        json!(LOCAL_MODEL),
        "实际使用解析后的本地模型"
    );

    let result = call(
        &mut svc2,
        "apiarist_task_result",
        json!({"projectId": alpha, "taskId": task_id}),
    )
    .await
    .expect("读取任务结果");
    assert_eq!(result["terminal"], json!(true));
    assert!(
        result["claim"].is_object() || result["claim"].is_string(),
        "claim 应可读: {result}"
    );
    assert!(result["evidence"].is_array(), "evidence 应保留: {result}");
    let artifacts = result["artifacts"].as_array().cloned().unwrap_or_default();
    assert!(
        artifacts
            .iter()
            .any(|a| a["kind"] == "model_output" && a["text"].is_string()),
        "应保存模型产出产物: {result}"
    );
    assert!(
        local_mock.requests().len() >= 2,
        "至少应有 worker 执行与语义核对两次真实 Provider 调用"
    );
    assert!(
        cloud_mock.requests().is_empty(),
        "localOnly 不得调用远端 mock 端点"
    );
    assert!(
        local_mock
            .request_texts()
            .iter()
            .any(|t| t.contains("分析模块接口")),
        "实际 Provider 请求应包含任务内容"
    );
}

#[tokio::test]
async fn dag_workflow_submits_all_tasks_and_verifies_them() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut svc = service(&kernel, base_config(&alpha, kernel.root.join("journal-b"))).await;

    let receipt = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "dag-1",
            "projectId": alpha,
            "title": "模块维护工作流",
            "mode": "custom",
            "concurrency": 2,
            "tasks": [
                {"title": "A 分析模块一接口"},
                {"title": "B 分析模块二覆盖"},
                {"title": "C 汇总维护建议", "deps": [0, 1], "role": "review"}
            ],
            "localOnly": true
        }),
    )
    .await
    .expect("提交 DAG 工作流");
    assert_eq!(receipt["tasks"].as_array().map(Vec::len), Some(3));
    let workflow = receipt["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();

    let status = wait_terminal(&mut svc, &alpha, &workflow, 20_000).await;
    let tasks = status["tasks"].as_array().expect("tasks");
    assert_eq!(tasks.len(), 3, "应创建 3 个任务: {status}");
    assert!(
        tasks.iter().all(|t| t["status"] == "verified"),
        "A/B/C 都应执行并核对通过: {status}"
    );
    assert_eq!(tasks[2]["role"], json!("review"));
    assert_eq!(status["workflowTerminal"], json!(true));
    assert!(
        cloud_mock.requests().is_empty(),
        "localOnly DAG 不得回退到云端端点"
    );
}

#[tokio::test]
async fn illegal_dag_and_explicit_model_errors_do_not_create_tasks() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut svc = service(&kernel, base_config(&alpha, kernel.root.join("journal-c"))).await;
    let before = raw_client(&kernel)
        .await
        .call(
            "orchestration/scope/list",
            json!({"projectId": alpha, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");

    let cyclic = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "bad-dag-1", "projectId": alpha, "title": "cyclic",
            "tasks": [{"title": "A", "deps": [1]}, {"title": "B", "deps": [0]}]
        }),
    )
    .await
    .expect_err("循环依赖应拒绝");
    assert_eq!(cyclic.code, "INVALID_ARGUMENT");

    let missing_model = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "bad-model-1", "projectId": alpha, "title": "missing-model",
            "tasks": [{"title": "A", "model": "does-not-exist"}]
        }),
    )
    .await
    .expect_err("不存在的模型应拒绝");
    assert_eq!(missing_model.code, "MODEL_NOT_FOUND");

    let remote = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "remote-1", "projectId": alpha, "title": "remote",
            "localOnly": true,
            "tasks": [{"title": "A", "model": REMOTE_MODEL}]
        }),
    )
    .await
    .expect_err("localOnly 指定远端模型应拒绝");
    assert_eq!(remote.code, "MODEL_NOT_LOCAL");

    let after = raw_client(&kernel)
        .await
        .call(
            "orchestration/scope/list",
            json!({"projectId": alpha, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");
    assert_eq!(
        before["scopes"].as_array().map(Vec::len),
        after["scopes"].as_array().map(Vec::len),
        "预检失败不应在内核创建任何编排"
    );
    assert!(local_mock.requests().is_empty(), "预检失败不应触发模型调用");
    assert!(cloud_mock.requests().is_empty(), "预检失败不应触发云端调用");
}

#[tokio::test]
async fn task_status_and_result_isolate_cross_project_access() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, beta) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut svc_a = service(&kernel, base_config(&alpha, kernel.root.join("journal-a"))).await;
    let receipt = call(
        &mut svc_a,
        "apiarist_task_submit",
        json!({
            "requestId": "iso-1", "projectId": alpha, "title": "隔离测试",
            "tasks": [{"title": "A"}], "localOnly": true
        }),
    )
    .await
    .expect("提交任务");
    let task_id = receipt["tasks"][0]["taskId"]
        .as_str()
        .expect("taskId")
        .to_string();
    let workflow = receipt["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    wait_terminal(&mut svc_a, &alpha, &workflow, 15_000).await;

    let mut svc_b = service(&kernel, base_config(&beta, kernel.root.join("journal-b"))).await;
    let err = call(
        &mut svc_b,
        "apiarist_task_status",
        json!({"projectId": beta, "taskId": task_id}),
    )
    .await
    .expect_err("跨项目查询任务必须返回不存在");
    assert_eq!(err.code, "NOT_FOUND");

    let err = call(
        &mut svc_b,
        "apiarist_task_result",
        json!({"projectId": beta, "workflowId": workflow}),
    )
    .await
    .expect_err("跨项目读取工作流结果必须失败");
    assert!(
        matches!(err.code, "NOT_FOUND" | "KERNEL_ERROR"),
        "{}",
        err.code
    );
}
