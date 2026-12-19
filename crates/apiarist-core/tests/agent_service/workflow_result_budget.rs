//! 工作流级 `task_result` 整体预算端到端回归（R11）。

use super::harness::*;
use serde_json::json;

#[tokio::test]
async fn five_task_workflow_result_stays_within_4096_bytes() {
    let big = "长输出".repeat(2_500); // 远超 4096 字节
    let local_mock = spawn_mock_provider_with_output(&big).await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut cfg = base_config(&alpha, kernel.root.join("journal-r11"));
    cfg.policy.max_tasks_per_workflow = 5;
    cfg.policy.max_result_bytes = 4096;
    let mut svc = service(&kernel, cfg).await;

    let receipt = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "r11-five-tasks",
            "projectId": alpha,
            "title": "五任务结果预算",
            "mode": "fanout",
            "tasks": [
                {"title": "任务一"},
                {"title": "任务二"},
                {"title": "任务三"},
                {"title": "任务四"},
                {"title": "任务五"}
            ],
            "localOnly": true
        }),
    )
    .await
    .expect("提交五任务工作流");
    let workflow = receipt["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    assert_eq!(
        receipt["tasks"].as_array().map(Vec::len),
        Some(5),
        "应创建 5 个任务"
    );

    let status = wait_terminal(&mut svc, &alpha, &workflow, 30_000).await;
    assert_eq!(status["tasks"].as_array().map(Vec::len), Some(5));
    assert!(
        status["tasks"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(|t| t["terminal"] == json!(true))),
        "五任务都应到达终态: {status}"
    );

    let result = call(
        &mut svc,
        "apiarist_task_result",
        json!({"projectId": alpha, "workflowId": workflow}),
    )
    .await
    .expect("读取工作流结果");
    let bytes = serde_json::to_string(&result).expect("序列化结果").len();
    assert!(
        bytes <= 4096,
        "最终响应不得超过 4096 字节，实际 {bytes}: {result}"
    );
    assert_eq!(result["workflowId"], json!(workflow));
    assert!(
        result["results"].is_array() || result["results"]["omitted"] == json!(true),
        "必须有结果列表或明确的省略摘要: {result}"
    );
}
