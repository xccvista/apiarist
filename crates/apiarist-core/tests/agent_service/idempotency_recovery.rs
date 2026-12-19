//! 幂等提交、并发与崩溃恢复（场景 E）。

use super::harness::*;
use serde_json::{json, Value};

#[tokio::test]
async fn repeated_and_concurrent_submit_reuses_same_workflow() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-e");
    let mut svc1 = service(&kernel, base_config(&alpha, journal.clone())).await;
    let mut svc2 = service(&kernel, base_config(&alpha, journal.clone())).await;
    let args = json!({
        "requestId": "dup-1", "projectId": alpha, "title": "重复提交",
        "tasks": [{"title": "分析"}], "localOnly": true
    });

    let (first, second) = tokio::join!(
        call(&mut svc1, "apiarist_task_submit", args.clone()),
        call(&mut svc2, "apiarist_task_submit", args.clone())
    );
    let first = first.expect("第一路提交应成功");
    let second = second.expect("并发同请求应返回同一回执或进行中");
    assert_eq!(
        first["workflowId"], second["workflowId"],
        "并发相同 requestId 不得建两份任务"
    );
    let workflow = first["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();

    let again = call(&mut svc2, "apiarist_task_submit", args.clone())
        .await
        .expect("连续重复提交");
    assert_eq!(again["workflowId"], json!(workflow));
    assert_eq!(again["recovered"], json!(false), "已完成日志直接回放响应");

    let mut conflict_args = args.clone();
    conflict_args["title"] = json!("另一个请求体");
    let err = call(&mut svc1, "apiarist_task_submit", conflict_args)
        .await
        .expect_err("相同 requestId 不同请求体必须冲突");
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
        "内核只应有一个编排: {scopes}"
    );
    wait_terminal(&mut svc1, &alpha, &workflow, 15_000).await;
}

#[tokio::test]
async fn orphaned_pending_without_lock_recovers_without_waiting_stale_window() {
    // 原持有者退出后操作系统锁已释放：即使日志看起来刚写入（updatedAtMs 很新），
    // 同键重放也应立刻按内核既有编排恢复回执，而不是空等陈旧窗口后误报「进行中」。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-live");
    let mut svc = service(&kernel, base_config(&alpha, journal.clone())).await;
    let args = json!({
        "requestId": "live-1", "projectId": alpha, "title": "活跃提交",
        "tasks": [{"title": "任务一"}, {"title": "任务二"}], "localOnly": true
    });
    let first = call(&mut svc, "apiarist_task_submit", args.clone())
        .await
        .expect("首次提交");
    let workflow = first["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    wait_terminal(&mut svc, &alpha, &workflow, 15_000).await;

    let file = std::fs::read_dir(&journal)
        .expect("日志目录")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "json"))
        .expect("应有幂等日志文件");
    let mut rec: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    rec["state"] = json!("pending");
    rec["response"] = Value::Null;
    rec["updatedAtMs"] = json!(chrono::Utc::now().timestamp_millis());
    std::fs::write(&file, serde_json::to_string(&rec).expect("写日志")).expect("回写 pending");

    let mut svc2 = service(&kernel, base_config(&alpha, journal.clone())).await;
    let recovered = call(&mut svc2, "apiarist_task_submit", args)
        .await
        .expect("无锁持有者时应立即恢复既有编排");
    assert_eq!(recovered["workflowId"], json!(workflow));
    assert_eq!(recovered["recovered"], json!(true));

    let scopes = raw_client(&kernel)
        .await
        .call(
            "orchestration/scope/list",
            json!({"projectId": alpha, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");
    let rows = scopes["scopes"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 1, "不得因同键重放新建第二个编排: {scopes}");
    assert_eq!(rows[0]["id"], json!(workflow));
    assert_ne!(
        rows[0]["status"],
        json!("stopped"),
        "活跃编排不得被当成残骸停掉: {scopes}"
    );
}

#[tokio::test]
async fn pending_journal_with_existing_scope_recovers_without_duplicate() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-recover");
    let mut svc = service(&kernel, base_config(&alpha, journal.clone())).await;
    let args = json!({
        "requestId": "crash-1", "projectId": alpha, "title": "崩溃恢复",
        "tasks": [{"title": "恢复任务"}], "localOnly": true
    });
    let first = call(&mut svc, "apiarist_task_submit", args.clone())
        .await
        .expect("首次提交");
    let workflow = first["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    wait_terminal(&mut svc, &alpha, &workflow, 15_000).await;

    // 模拟「内核已建 scope、适配层还没来得及写 done 就崩溃」：把日志改写为 pending。
    let file = std::fs::read_dir(&journal)
        .expect("日志目录")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "json"))
        .expect("应有幂等日志文件");
    let mut rec: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    assert_eq!(rec["state"], json!("done"));
    rec["state"] = json!("pending");
    rec["response"] = Value::Null;
    // 真实崩溃后往往已经过了一段时间；把记录做旧，越过「陈旧期」才允许判定残骸。
    rec["updatedAtMs"] = json!(chrono::Utc::now().timestamp_millis() - 30_000);
    std::fs::write(&file, serde_json::to_string(&rec).expect("写日志")).expect("回写 pending");

    let mut svc2 = service(&kernel, base_config(&alpha, journal.clone())).await;
    let recovered = call(&mut svc2, "apiarist_task_submit", args)
        .await
        .expect("pending 且内核已有 scope 时应恢复回执");
    assert_eq!(recovered["workflowId"], json!(workflow));
    assert_eq!(recovered["recovered"], json!(true));
    assert_eq!(recovered["requestId"], json!("crash-1"));

    let rec_done: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    assert_eq!(rec_done["state"], json!("done"), "恢复后应补写 done");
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
        "恢复不得重复建 scope"
    );
}

#[tokio::test]
async fn lost_create_response_without_scope_id_recovers_by_tag_without_duplicate() {
    // 回归：`scope/create` 已受理但响应丢失（或落日志前崩溃）时 scopeId 还没写进日志。
    // 重放必须按名称 tag 找回既有编排，而不是放弃后重新创建一个。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-lost-response");
    let mut svc = service(&kernel, base_config(&alpha, journal.clone())).await;
    let args = json!({
        "requestId": "lost-1", "projectId": alpha, "title": "响应丢失",
        "tasks": [{"title": "恢复任务"}], "localOnly": true
    });
    let first = call(&mut svc, "apiarist_task_submit", args.clone())
        .await
        .expect("首次提交");
    let workflow = first["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    wait_terminal(&mut svc, &alpha, &workflow, 15_000).await;

    // 模拟「scope 已建、日志里还没有 scopeId 与响应」。
    let file = single_journal_file(&journal);
    let mut rec: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    rec["state"] = json!("pending");
    rec["response"] = Value::Null;
    rec["scopeId"] = Value::Null;
    rec["phase"] = Value::Null;
    rec["updatedAtMs"] = json!(chrono::Utc::now().timestamp_millis() - 30_000);
    std::fs::write(&file, serde_json::to_string(&rec).expect("写日志")).expect("回写 pending");

    let mut svc2 = service(&kernel, base_config(&alpha, journal.clone())).await;
    let recovered = call(&mut svc2, "apiarist_task_submit", args)
        .await
        .expect("无 scopeId 的陈旧 pending 应按名称 tag 恢复回执");
    assert_eq!(recovered["workflowId"], json!(workflow));
    assert_eq!(recovered["recovered"], json!(true));
    assert_eq!(
        scope_count(&kernel, &alpha).await,
        1,
        "创建响应丢失后的重放不得新建第二个编排"
    );
}
