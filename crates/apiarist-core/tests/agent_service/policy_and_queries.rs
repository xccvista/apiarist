//! 策略边界、项目隔离、服务发现与查询类工具的集成行为。

use super::harness::*;
use serde_json::json;

#[tokio::test]
async fn default_denied_capabilities_and_project_allowlist_are_enforced() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, beta) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut cfg = base_config(&alpha, kernel.root.join("journal"));
    cfg.policy.allow_task_submit = false;
    cfg.policy.allow_task_control = false;
    cfg.policy.allow_knowledge_query = false;
    cfg.policy.allow_knowledge_propose = false;
    let mut svc = service(&kernel, cfg).await;

    let cap = svc.call_tool_json("apiarist_capabilities", json!({})).await;
    assert_eq!(cap["ok"], json!(true));
    assert_eq!(cap["result"]["callerId"], json!("external-test"));
    assert_eq!(
        cap["result"]["policy"]["capabilities"]["taskSubmit"],
        json!(false)
    );
    let tools = cap["result"]["tools"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(tools.len(), 6, "默认只暴露 6 个只读工具: {tools:?}");
    assert!(
        !cap.to_string().contains("agent-svc-token"),
        "不得泄露内核 token"
    );

    let listed = call(&mut svc, "apiarist_project_list", json!({}))
        .await
        .expect("列出项目");
    let ids: Vec<&str> = listed["projects"]
        .as_array()
        .expect("projects 数组")
        .iter()
        .filter_map(|p| p["projectId"].as_str())
        .collect();
    assert_eq!(
        ids,
        vec![alpha.as_str()],
        "只应看到白名单项目，不包含 {beta}"
    );
    assert!(
        !listed.to_string().contains("ws-alpha"),
        "不得泄露本地路径: {listed}"
    );

    for (tool, args) in [
        (
            "apiarist_task_submit",
            json!({"requestId":"r1","projectId":alpha,"title":"x","tasks":[{"title":"a"}]}),
        ),
        (
            "apiarist_task_control",
            json!({"requestId":"r2","projectId":alpha,"taskId":"t","action":"cancel"}),
        ),
        (
            "apiarist_knowledge_query",
            json!({"projectId":alpha,"specId":"s"}),
        ),
        (
            "apiarist_knowledge_propose",
            json!({"requestId":"r3","projectId":alpha,"specId":"s","title":"t","body":"b"}),
        ),
    ] {
        let err = call(&mut svc, tool, args)
            .await
            .expect_err("未开启能力应拒绝");
        assert_eq!(err.code, "POLICY_DENIED", "{tool} 应被策略拒绝");
    }

    let denied = call(
        &mut svc,
        "apiarist_task_status",
        json!({"projectId": beta, "taskId": "whatever"}),
    )
    .await
    .expect_err("未授权项目必须拒绝");
    assert_eq!(denied.code, "POLICY_DENIED");
    assert!(denied.message.contains("项目未授权"), "{}", denied.message);
}

#[tokio::test]
async fn unknown_tool_invalid_args_and_extra_fields_have_stable_errors() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut svc = service(&kernel, base_config(&alpha, kernel.root.join("journal"))).await;

    let unknown = call(&mut svc, "apiarist_rpc_passthrough", json!({}))
        .await
        .expect_err("任意 RPC 透传不允许存在");
    assert_eq!(unknown.code, "NOT_FOUND");

    let extra = call(&mut svc, "apiarist_project_list", json!({"trusted": true}))
        .await
        .expect_err("未知参数必须拒绝");
    assert_eq!(extra.code, "INVALID_ARGUMENT");

    let status_no_filter = call(
        &mut svc,
        "apiarist_task_status",
        json!({"projectId": alpha}),
    )
    .await
    .expect_err("task_status 需要 workflowId 或 taskId");
    assert_eq!(status_no_filter.code, "INVALID_ARGUMENT");

    let bad_limit = call(
        &mut svc,
        "apiarist_events",
        json!({"projectId": alpha, "limit": 999}),
    )
    .await
    .expect_err("limit 越界应拒绝");
    assert_eq!(bad_limit.code, "INVALID_ARGUMENT");

    let envelope = svc
        .call_tool_json("apiarist_project_list", json!({"x": 1}))
        .await;
    assert_eq!(envelope["ok"], json!(false));
    assert_eq!(envelope["error"]["code"], json!("INVALID_ARGUMENT"));
    assert_eq!(envelope["error"]["retryable"], json!(false));
}

#[tokio::test]
async fn models_view_is_sanitized_and_marks_local_policy() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut svc = service(&kernel, base_config(&alpha, kernel.root.join("journal"))).await;

    let models = call(&mut svc, "apiarist_models", json!({}))
        .await
        .expect("列出模型");
    let text = models.to_string();
    assert!(!text.contains("127.0.0.1"), "不得返回模型真实地址: {text}");
    assert!(!text.contains("apiKey"), "不得返回密钥字段: {text}");
    let rows = models["endpoints"].as_array().expect("endpoints");
    let local = rows
        .iter()
        .find(|e| e["endpointId"] == "local-mock")
        .expect("local-mock 存在");
    let cloud = rows
        .iter()
        .find(|e| e["endpointId"] == "cloud-mock")
        .expect("cloud-mock 存在");
    assert_eq!(local["local"], json!(true));
    assert_eq!(local["isDefault"], json!(true));
    assert_eq!(cloud["local"], json!(false));
    assert_eq!(models["defaultEndpointId"], json!("local-mock"));
    assert_eq!(models["localOnlyReady"], json!(true));
}

#[tokio::test]
async fn explicit_model_requires_policy_permission() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;

    let mut cfg = base_config(&alpha, kernel.root.join("journal"));
    cfg.policy.allow_explicit_model = false;
    let mut svc = service(&kernel, cfg).await;
    let err = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "explicit-denied-1", "projectId": alpha, "title": "显式模型",
            "tasks": [{"title": "执行", "model": LOCAL_MODEL}], "localOnly": true
        }),
    )
    .await
    .expect_err("未许可时显式模型必须拒绝");
    assert_eq!(err.code, "POLICY_DENIED", "{}", err.message);
    assert_eq!(
        scope_count(&kernel, &alpha).await,
        0,
        "策略拒绝不得产生任何内核编排"
    );
}
