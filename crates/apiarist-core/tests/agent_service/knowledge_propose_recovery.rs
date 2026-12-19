//! 已定稿知识候选的掉电恢复（真实内核 + 真实 Store）。

use super::harness::*;
use serde_json::json;

#[tokio::test]
async fn knowledge_propose_recovers_finalized_candidate_without_duplicate_card() {
    // 回归：恢复曾走 `knowledge/pending/list`，而该查询的 SQL 排除 finalized。
    // 候选被本地用户定稿后查不到原记录 → 超过陈旧期重放会再建一张卡。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let seeded = seed_published_knowledge(&kernel.store, &kernel, &alpha);
    let journal = kernel.root.join("journal-k7");
    let mut cfg = base_config(&alpha, journal.clone());
    cfg.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);
    let mut svc = service(&kernel, cfg.clone()).await;
    let args = json!({
        "requestId": "prop-final-1",
        "projectId": alpha,
        "specId": seeded.spec_id,
        "title": "已定稿候选",
        "body": "外部 Agent 候选正文 FINALIZED_CANDIDATE_TEXT"
    });
    let first = call(&mut svc, "apiarist_knowledge_propose", args.clone())
        .await
        .expect("提交知识候选");
    let candidate_id = first["candidateId"]
        .as_str()
        .expect("candidateId")
        .to_string();
    let snapshot_id = first["snapshotId"]
        .as_str()
        .expect("snapshotId")
        .to_string();

    // 本地用户把候选定稿：`knowledge/pending/list` 从此查不到它。
    kernel
        .store
        .decide_kn_card(&candidate_id, "finalized")
        .expect("定稿候选");
    let before = kernel
        .store
        .list_kn_cards(&snapshot_id)
        .expect("列快照卡片")
        .len();

    // 模拟「候选已落库、适配层回执未保存就崩溃」：把日志改回陈旧 pending。
    let file = single_journal_file(&journal);
    let mut rec: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    rec["state"] = json!("pending");
    rec["response"] = serde_json::Value::Null;
    rec["updatedAtMs"] = json!(chrono::Utc::now().timestamp_millis() - 30_000);
    std::fs::write(&file, serde_json::to_string(&rec).expect("写日志")).expect("回写 pending");

    let mut svc2 = service(&kernel, cfg).await;
    let again = call(&mut svc2, "apiarist_knowledge_propose", args)
        .await
        .expect("已定稿候选也必须能被恢复查到");
    assert_eq!(again["candidateId"], json!(candidate_id), "不得重复建卡");
    assert_eq!(again["status"], json!("finalized"));
    assert_eq!(again["requiresReview"], json!(false));
    assert_eq!(again["recovered"], json!(true));
    let after = kernel
        .store
        .list_kn_cards(&snapshot_id)
        .expect("列快照卡片")
        .len();
    assert_eq!(after, before, "真实候选卡数量不得增加");
}

#[tokio::test]
async fn knowledge_propose_multi_snapshot_ambiguity_returns_conflict() {
    // R09：同一 provenance 与正文在多个快照各有一张候选卡时，恢复不得静默取第一张。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let seeded = seed_published_knowledge(&kernel.store, &kernel, &alpha);
    let journal = kernel.root.join("journal-k9");
    let mut cfg = base_config(&alpha, journal.clone());
    cfg.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);
    let mut svc = service(&kernel, cfg.clone()).await;
    let title = "多快照歧义候选";
    let body = "外部 Agent 候选正文 AMBIGUOUS_TEXT";
    let args = json!({
        "requestId": "prop-multi-1",
        "projectId": alpha,
        "specId": seeded.spec_id,
        "title": title,
        "body": body
    });
    let first = call(&mut svc, "apiarist_knowledge_propose", args.clone())
        .await
        .expect("提交知识候选");
    assert_eq!(first["status"], json!("draft"));

    // 在第二个快照里放入同 provenance、同标题正文的候选卡。
    let snap2 = kernel
        .store
        .lock_knowledge_snapshot(&alpha, &seeded.spec_id, "user", None, true)
        .expect("创建第二个快照");
    let provenance = json!({
        "source": "external-agent",
        "callerId": "external-test",
        "requestId": "prop-multi-1",
    });
    kernel
        .store
        .add_kn_card(&snap2.id, title, body, "draft", Some(&provenance))
        .expect("写入第二张候选卡");
    let before = kernel
        .store
        .list_kn_cards(first["snapshotId"].as_str().expect("snapshotId"))
        .expect("列原快照卡片")
        .len()
        + kernel
            .store
            .list_kn_cards(&snap2.id)
            .expect("列第二快照卡片")
            .len();

    // 模拟回执未保存：日志改回陈旧 pending。
    let file = single_journal_file(&journal);
    let mut rec: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    rec["state"] = json!("pending");
    rec["response"] = serde_json::Value::Null;
    rec["updatedAtMs"] = json!(chrono::Utc::now().timestamp_millis() - 30_000);
    std::fs::write(&file, serde_json::to_string(&rec).expect("写日志")).expect("回写 pending");

    let mut svc2 = service(&kernel, cfg).await;
    let err = call(&mut svc2, "apiarist_knowledge_propose", args)
        .await
        .expect_err("多快照命中必须返回 CONFLICT");
    assert_eq!(err.code, "CONFLICT");
    let after = kernel
        .store
        .list_kn_cards(first["snapshotId"].as_str().expect("snapshotId"))
        .expect("列原快照卡片")
        .len()
        + kernel
            .store
            .list_kn_cards(&snap2.id)
            .expect("列第二快照卡片")
            .len();
    assert_eq!(after, before, "歧义恢复不得再建新卡");
}
