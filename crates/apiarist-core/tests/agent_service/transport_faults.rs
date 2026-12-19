use super::fault_proxy::spawn_fault_proxy;
use super::harness::*;
use apiarist_core::agent_service::AgentService;
use serde_json::json;

#[tokio::test]
async fn knowledge_scope_transport_drop_keeps_unknown_result_and_recovers() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _beta) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let seeded = seed_published_knowledge(&kernel.store, &kernel, &alpha);
    let journal = kernel.root.join("journal-r16");
    let mut cfg1 = base_config(&alpha, journal.clone());
    cfg1.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);
    let mut cfg2 = base_config(&alpha, journal);
    cfg2.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);

    let proxy = spawn_fault_proxy(kernel.port).await;
    proxy.drop_next("knowledge/scope/set");
    let mut svc1 = AgentService::connect_endpoint(cfg1, proxy.port, &kernel.token)
        .await
        .expect("连接故障代理服务");

    let args = json!({
        "requestId": "r16-1",
        "projectId": alpha,
        "title": "知识路径传输故障恢复",
        "knowledgeRef": "contract-v1",
        "localOnly": true,
        "tasks": [
            {"title": "检查返回格式", "description": "依据授权知识检查实现", "model": LOCAL_MODEL},
            {"title": "复核错误码", "model": LOCAL_MODEL}
        ]
    });
    let err = call(&mut svc1, "apiarist_task_submit", args.clone())
        .await
        .expect_err("knowledge/scope/set 传输断开必须返回错误");
    assert_eq!(
        err.code, "KERNEL_UNAVAILABLE",
        "传输失败不能被包装成 KNOWLEDGE_UNAVAILABLE: {}",
        err.message
    );
    assert!(err.retryable, "传输失败必须可重试");

    let mut svc2 = service(&kernel, cfg2).await;
    let receipt = call(&mut svc2, "apiarist_task_submit", args)
        .await
        .expect("同 requestId 重放应经恢复流程成功");
    assert!(
        receipt["workflowId"]
            .as_str()
            .is_some_and(|id| !id.is_empty()),
        "恢复后应返回新 workflowId: {receipt}"
    );
    assert_eq!(receipt["knowledgeRef"], json!("contract-v1"));
    proxy.shutdown();
}
