//! 陈旧 pending 的并发接管：两个适配器同时恢复同一请求，只能一个重建。

use super::harness::*;
use serde_json::{json, Value};

#[tokio::test]
async fn concurrent_stale_takeover_lets_only_one_adapter_recreate() {
    // 回归：两个请求同时判定同一陈旧 pending，清理与重新登记之间没有互斥，
    // 会把先到者刚登记的 pending 删掉并重复建编排。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-takeover");
    std::fs::create_dir_all(&journal).expect("建日志目录");

    let args = json!({
        "requestId": "take-1", "projectId": alpha, "title": "并发接管",
        "tasks": [{"title": "唯一任务"}]
    });
    let key = format!("submit\0external-test\0{alpha}\0take-1");
    let key_digest = sha256_hex(key.as_bytes());
    let tag: String = key_digest.chars().take(16).collect();
    let canonical = format!(
        r#"{{"projectId":"{alpha}","requestId":"take-1","tasks":[{{"title":"唯一任务"}}],"title":"并发接管"}}"#
    );
    let request_hash = sha256_hex(canonical.as_bytes());

    // 内核里留一个与 tag 同名、0 任务的掉电残骸。
    let mut raw = raw_client(&kernel).await;
    let wreck = raw
        .call(
            "orchestration/scope/create",
            json!({
                "projectId": alpha, "name": format!("并发接管 [ext:{tag}]"),
                "mode": "fanout", "joinSemantics": "all", "maxTasks": 1,
                "concurrency": 1, "isolation": "none", "budget": {}
            }),
            |_| {},
        )
        .await
        .expect("建残骸 scope");
    let wreck_id = wreck["scope"]["id"].as_str().expect("残骸 id").to_string();

    // 陈旧 pending 日志指向这个残骸。
    let old = chrono::Utc::now().timestamp_millis() - 30_000;
    let record = json!({
        "tool": "apiarist_task_submit",
        "projectId": alpha,
        "requestHash": request_hash,
        "caller": "external-test",
        "state": "pending",
        "tag": tag,
        "scopeId": wreck_id,
        "requestId": "take-1",
        "expectedTasks": 1,
        "localOnly": false,
        "createdAtMs": old,
        "updatedAtMs": old,
    });
    std::fs::write(
        journal.join(format!("{key_digest}.json")),
        serde_json::to_string(&record).expect("序列化日志"),
    )
    .expect("写陈旧 pending");

    let mut svc1 = service(&kernel, base_config(&alpha, journal.clone())).await;
    let mut svc2 = service(&kernel, base_config(&alpha, journal.clone())).await;
    let (r1, r2) = tokio::join!(
        call(&mut svc1, "apiarist_task_submit", args.clone()),
        call(&mut svc2, "apiarist_task_submit", args.clone())
    );
    let mut ok: Vec<Value> = Vec::new();
    for res in [r1, r2] {
        match res {
            Ok(v) => ok.push(v),
            Err(err) => {
                assert!(
                    err.code == "IDEMPOTENCY_IN_PROGRESS",
                    "失败方只能是「进行中」而不是意外错误: {} {}",
                    err.code,
                    err.message
                );
            }
        }
    }
    assert!(!ok.is_empty(), "至少一路应完成提交");
    let workflow = ok[0]["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();
    assert_ne!(workflow, wreck_id, "不得把残骸当回执返回");
    for other in &ok {
        assert_eq!(
            other["workflowId"],
            json!(workflow),
            "两路成功必须指向同一编排"
        );
    }

    // 同一 tag 下存活的编排恰好一个；残骸已被停掉。
    let scopes = raw_client(&kernel)
        .await
        .call(
            "orchestration/scope/list",
            json!({"projectId": alpha, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");
    let suffix = format!("[ext:{tag}]");
    let rows: Vec<&Value> = scopes["scopes"]
        .as_array()
        .map(|r| r.iter().collect())
        .unwrap_or_default();
    let alive: Vec<&&Value> = rows
        .iter()
        .filter(|s| s["name"].as_str().is_some_and(|n| n.ends_with(&suffix)))
        .filter(|s| !matches!(s["status"].as_str(), Some("stopped" | "deleted")))
        .collect();
    assert_eq!(alive.len(), 1, "并发接管后只应剩一个活跃编排: {scopes}");
    assert_eq!(alive[0]["id"], json!(workflow));
    wait_terminal(&mut svc1, &alpha, &workflow, 15_000).await;
}

#[tokio::test]
async fn live_lock_holder_blocks_takeover_even_when_record_is_old() {
    // 第四轮回归：原持有者进程仍存活（持有操作系统文件锁）时，即使记录超过陈旧期，
    // 恢复者也不能判定残骸并清理内核编排——慢提交不能被误停。
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-live-lock");
    std::fs::create_dir_all(&journal).expect("建日志目录");
    let request_id = "live-lock-1";
    let args = json!({
        "requestId": request_id, "projectId": alpha, "title": "慢提交",
        "tasks": [{"title": "唯一任务"}]
    });
    let key = format!("submit\0external-test\0{alpha}\0{request_id}");
    let key_digest = sha256_hex(key.as_bytes());
    let tag: String = key_digest.chars().take(16).collect();
    let canonical = format!(
        r#"{{"projectId":"{alpha}","requestId":"{request_id}","tasks":[{{"title":"唯一任务"}}],"title":"慢提交"}}"#
    );
    let request_hash = sha256_hex(canonical.as_bytes());

    let mut raw = raw_client(&kernel).await;
    let created = raw
        .call(
            "orchestration/scope/create",
            json!({
                "projectId": alpha, "name": format!("慢提交 [ext:{tag}]"),
                "mode": "fanout", "joinSemantics": "all", "maxTasks": 1,
                "concurrency": 1, "isolation": "none", "budget": {}
            }),
            |_| {},
        )
        .await
        .expect("建半成品 scope");
    let scope_id = created["scope"]["id"]
        .as_str()
        .expect("scope id")
        .to_string();
    let old = chrono::Utc::now().timestamp_millis() - 120_000;
    let record = json!({
        "tool": "apiarist_task_submit", "projectId": alpha,
        "requestHash": request_hash, "caller": "external-test",
        "state": "pending", "tag": tag, "scopeId": scope_id,
        "requestId": request_id, "expectedTasks": 1, "localOnly": false,
        "phase": "paused_for_grant", "createdAtMs": old, "updatedAtMs": old,
    });
    std::fs::write(
        journal.join(format!("{key_digest}.json")),
        serde_json::to_string(&record).expect("序列化日志"),
    )
    .expect("写陈旧 pending");

    // 模拟仍存活的原持有者：自己打开锁文件并拿住独占锁。
    let lock_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(journal.join(format!("{key_digest}.lock")))
        .expect("打开锁文件");
    lock_file.try_lock().expect("测试拿到文件锁");

    let mut svc = service(&kernel, base_config(&alpha, journal.clone())).await;
    let err = call(&mut svc, "apiarist_task_submit", args)
        .await
        .expect_err("原持有者仍持锁时恢复者只能等待");
    assert_eq!(err.code, "IDEMPOTENCY_IN_PROGRESS", "{}", err.message);

    // 半成品 scope 不能被停掉。
    let scopes = raw
        .call(
            "orchestration/scope/list",
            json!({"projectId": alpha, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");
    let row = scopes["scopes"]
        .as_array()
        .and_then(|r| {
            r.iter()
                .find(|s| s["id"].as_str() == Some(scope_id.as_str()))
        })
        .cloned()
        .expect("scope 仍在");
    assert_ne!(row["status"], json!("stopped"), "慢提交的编排不得被误停");
    drop(lock_file);
}
