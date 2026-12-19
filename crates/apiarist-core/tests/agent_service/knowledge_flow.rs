//! 知识投影授权、撤销、候选提交与 Provider 实际请求验证（场景 C）。

use super::harness::*;
use serde_json::json;

fn texts(result: &serde_json::Value) -> Vec<String> {
    result["sentences"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|s| s["text"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn knowledge_query_filters_nodes_metadata_and_revoked_sentences() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _beta) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let seeded = seed_published_knowledge(&kernel.store, &kernel, &alpha);
    let mut cfg = base_config(&alpha, kernel.root.join("journal-k1"));
    cfg.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);
    let mut svc = service(&kernel, cfg).await;

    // v1：两个句子都在当前发布内。
    let v1 = call(
        &mut svc,
        "apiarist_knowledge_query",
        json!({"projectId": alpha, "specId": seeded.spec_id}),
    )
    .await
    .expect("查询知识投影");
    assert_eq!(v1["state"], json!("current"));
    let v1_texts = texts(&v1);
    assert!(v1_texts.contains(&seeded.keep_text), "应返回保留句: {v1}");
    assert!(
        v1_texts.contains(&seeded.revoked_text),
        "撤销前 v1 应包含旧句: {v1}"
    );
    let sentence = &v1["sentences"][0];
    assert_eq!(
        sentence["limits"],
        json!("仅限已授权项目"),
        "限制条件必须保留: {v1}"
    );
    let raw = v1.to_string();
    for forbidden in [
        "origins",
        "proof",
        "hash",
        "\"reference\"",
        "evidence-",
        "ignored-note",
    ] {
        assert!(
            !raw.contains(forbidden),
            "知识投影泄露内部字段 {forbidden}: {raw}"
        );
    }
    assert!(!raw.contains("ignored-note"), "不得返回未发布内容");

    // 未授权节点/需求、越界 maxBytes、其他项目一律拒绝。
    let denied_node = call(
        &mut svc,
        "apiarist_knowledge_query",
        json!({"projectId": alpha, "specId": seeded.spec_id, "nodeIds": ["secret-node"]}),
    )
    .await
    .expect_err("未授权节点必须拒绝");
    assert_eq!(denied_node.code, "POLICY_DENIED");

    let missing_spec = call(
        &mut svc,
        "apiarist_knowledge_query",
        json!({"projectId": alpha, "specId": "other-spec"}),
    )
    .await
    .expect_err("未登记需求必须拒绝");
    assert_eq!(missing_spec.code, "POLICY_DENIED");

    let bad_budget = call(
        &mut svc,
        "apiarist_knowledge_query",
        json!({"projectId": alpha, "specId": seeded.spec_id, "maxBytes": 10}),
    )
    .await
    .expect_err("maxBytes 越界应拒绝");
    assert_eq!(bad_budget.code, "INVALID_ARGUMENT");

    // 撤回并发布 v2：旧句不再出现，新查询立即反映。
    let _v2 = revoke_and_publish(&kernel.store, &alpha, &seeded);
    let after = call(
        &mut svc,
        "apiarist_knowledge_query",
        json!({"projectId": alpha, "specId": seeded.spec_id}),
    )
    .await
    .expect("查询撤销后的投影");
    let after_texts = texts(&after);
    assert!(
        after_texts.contains(&seeded.keep_text),
        "保留句仍应可见: {after}"
    );
    assert!(
        !after_texts.contains(&seeded.revoked_text),
        "撤销后的句子不得再返回: {after}"
    );
    assert!(
        !after.to_string().contains(&seeded.revoked_text),
        "不得通过其他字段泄露已撤销内容"
    );
}

#[tokio::test]
async fn knowledge_task_delivery_sends_only_authorized_sentences_to_local_provider() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let seeded = seed_published_knowledge(&kernel.store, &kernel, &alpha);
    let _v2 = revoke_and_publish(&kernel.store, &alpha, &seeded);
    let mut cfg = base_config(&alpha, kernel.root.join("journal-k2"));
    cfg.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);
    let mut svc = service(&kernel, cfg).await;

    let receipt = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "kn-task-1",
            "projectId": alpha,
            "title": "按契约检查接口",
            "knowledgeRef": "contract-v1",
            "localOnly": true,
            "tasks": [
                {"title": "检查返回格式", "description": "依据授权知识检查实现", "model": LOCAL_MODEL},
                {"title": "复核错误码", "model": LOCAL_MODEL}
            ]
        }),
    )
    .await
    .expect("带知识授权提交");
    assert_eq!(receipt["knowledgeRef"], json!("contract-v1"));
    let workflow = receipt["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    let status = wait_terminal(&mut svc, &alpha, &workflow, 20_000).await;
    assert!(
        status["tasks"]
            .as_array()
            .is_some_and(|t| t.iter().all(|x| x["status"] == "verified")),
        "带知识授权任务应完成并核对通过: {status}"
    );

    let local_texts = local_mock.request_texts();
    assert!(!local_texts.is_empty(), "本地 Provider 必须收到真实请求");
    assert!(
        local_texts.iter().any(|t| t.contains(&seeded.keep_text)),
        "授权句子应进入本地模型请求: {local_texts:?}"
    );
    assert!(
        local_texts
            .iter()
            .all(|t| !t.contains(&seeded.revoked_text)),
        "已撤销句子不得进入任何模型请求"
    );
    assert!(
        cloud_mock.requests().is_empty(),
        "localOnly 知识任务不得调用云端端点"
    );
}

#[tokio::test]
async fn knowledge_ref_requires_matching_model_and_registered_grant() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let seeded = seed_published_knowledge(&kernel.store, &kernel, &alpha);
    let mut cfg = base_config(&alpha, kernel.root.join("journal-k3"));
    cfg.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);
    let mut svc = service(&kernel, cfg).await;

    let err = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "kn-mixed-1", "projectId": alpha, "title": "混合模型",
            "knowledgeRef": "contract-v1",
            "tasks": [{"title": "A", "model": LOCAL_MODEL}, {"title": "B", "model": REMOTE_MODEL}]
        }),
    )
    .await
    .expect_err("知识授权任务混合模型/端点必须拒绝");
    assert_eq!(err.code, "INVALID_ARGUMENT");

    let err = call(
        &mut svc,
        "apiarist_task_submit",
        json!({
            "requestId": "kn-badref-1", "projectId": alpha, "title": "未知授权",
            "knowledgeRef": "not-registered",
            "tasks": [{"title": "A", "model": LOCAL_MODEL}]
        }),
    )
    .await
    .expect_err("未登记 knowledgeRef 必须拒绝");
    assert_eq!(err.code, "POLICY_DENIED");
    assert!(local_mock.requests().is_empty(), "拒绝前不得产生模型调用");
}

#[tokio::test]
async fn knowledge_propose_only_creates_draft_and_is_idempotent() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let seeded = seed_published_knowledge(&kernel.store, &kernel, &alpha);
    let mut cfg = base_config(&alpha, kernel.root.join("journal-k4"));
    cfg.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);
    let mut svc = service(&kernel, cfg).await;

    let before = call(
        &mut svc,
        "apiarist_knowledge_query",
        json!({"projectId": alpha, "specId": seeded.spec_id}),
    )
    .await
    .expect("变更前查询");
    let args = json!({
        "requestId": "prop-1",
        "projectId": alpha,
        "specId": seeded.spec_id,
        "title": "候选结论",
        "body": "外部 Agent 建议补充错误码兼容说明 CANDIDATE_ONLY_TEXT"
    });
    let first = call(&mut svc, "apiarist_knowledge_propose", args.clone())
        .await
        .expect("提交知识候选");
    assert_eq!(first["status"], json!("draft"));
    assert_eq!(first["requiresReview"], json!(true));
    let candidate_id = first["candidateId"]
        .as_str()
        .expect("candidateId")
        .to_string();
    assert!(!candidate_id.is_empty());

    let card = kernel
        .store
        .get_kn_card(&candidate_id)
        .expect("读候选卡")
        .expect("候选卡存在");
    assert_eq!(card.status, "draft", "外部候选只能是草稿");
    let provenance = card.provenance.as_ref().expect("候选卡应带 provenance");
    assert_eq!(provenance["source"], json!("external-agent"));
    assert_eq!(provenance["requestId"], json!("prop-1"));

    let again = call(&mut svc, "apiarist_knowledge_propose", args.clone())
        .await
        .expect("同 requestId 重放");
    assert_eq!(
        again["candidateId"],
        json!(candidate_id),
        "重放不得建第二张候选卡"
    );

    let mut conflict_args = args;
    conflict_args["body"] = json!("另一个候选正文");
    let err = call(&mut svc, "apiarist_knowledge_propose", conflict_args)
        .await
        .expect_err("同 requestId 不同内容应冲突");
    assert_eq!(err.code, "CONFLICT");

    let after = call(
        &mut svc,
        "apiarist_knowledge_query",
        json!({"projectId": alpha, "specId": seeded.spec_id}),
    )
    .await
    .expect("变更后查询");
    assert_eq!(
        before["sentences"], after["sentences"],
        "草稿候选不得改变已发布投影"
    );
    assert!(
        !after.to_string().contains("CANDIDATE_ONLY_TEXT"),
        "草稿候选内容不得直接对外可见"
    );
}
