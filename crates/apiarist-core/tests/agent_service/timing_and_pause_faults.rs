//! R06/R15：真实 >15s 慢提交与 resume 响应丢失后用户暂停的计时级故障注入。

use super::fault_proxy::spawn_fault_proxy;
use super::harness::*;
use apiarist_core::agent_service::AgentService;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 本地端点只接受连接不返回响应：即使调度 tick 启动 worker，任务也不会抢先进入终态。
async fn spawn_hanging_provider() -> MockProvider {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定挂起 Provider 端口");
    let port = listener.local_addr().expect("读取挂起端口").port();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let _hold = socket;
                tokio::time::sleep(Duration::from_secs(120)).await;
            });
        }
    });
    MockProvider {
        port,
        requests: Arc::new(Mutex::new(Vec::new())),
    }
}

fn knowledge_submit_args(project: &str, request_id: &str, title: &str) -> Value {
    json!({
        "requestId": request_id,
        "projectId": project,
        "title": title,
        "knowledgeRef": "contract-v1",
        "localOnly": true,
        "tasks": [
            {"title": "检查返回格式", "description": "依据授权知识检查实现", "model": LOCAL_MODEL},
            {"title": "复核错误码", "model": LOCAL_MODEL}
        ]
    })
}

/// 等 pending 日志的 `updatedAtMs` 真实超过 15s，再发并发同键请求。
async fn wait_until_pending_older_than(file: &Path, min_age: Duration) -> u64 {
    loop {
        if let Ok(text) = std::fs::read_to_string(file) {
            if let Ok(rec) = serde_json::from_str::<Value>(&text) {
                if let Some(updated) = rec["updatedAtMs"].as_i64() {
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .expect("系统时间不早于 Unix epoch")
                        .as_millis() as i64;
                    let age = (now - updated).max(0) as u64;
                    if age >= min_age.as_millis() as u64 {
                        return age;
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn scope_row(kernel: &Kernel, project: &str, scope: &str) -> Value {
    let res = raw_client(kernel)
        .await
        .call(
            "orchestration/scope/list",
            json!({"projectId": project, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");
    res["scopes"]
        .as_array()
        .and_then(|rows| {
            rows.iter()
                .find(|row| row["id"].as_str() == Some(scope))
                .cloned()
        })
        .expect("scope 应存在")
}

async fn scope_tasks(kernel: &Kernel, project: &str, scope: &str) -> Vec<Value> {
    let res = raw_client(kernel)
        .await
        .call(
            "orchestration/task/list",
            json!({"projectId": project, "scopeId": scope}),
            |_| {},
        )
        .await
        .expect("列 scope 任务");
    res["tasks"].as_array().cloned().unwrap_or_default()
}

#[tokio::test]
async fn slow_knowledge_submit_beyond_fifteen_seconds_holds_lock_without_being_stopped() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let seeded = seed_published_knowledge(&kernel.store, &kernel, &alpha);
    let journal = kernel.root.join("journal-r06");
    let mut cfg1 = base_config(&alpha, journal.clone());
    cfg1.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);
    let mut cfg2 = base_config(&alpha, journal.clone());
    cfg2.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);

    let proxy = spawn_fault_proxy(kernel.port).await;
    // 延迟 22s：等记录真实陈旧超过 15s 后再发并发请求，且并发请求 3s 等待窗口结束时
    // 首个慢提交仍在内核调用中，用于检出旧版「15s 后由第二个请求接管并停止活跃编排」回归。
    proxy.delay_next("knowledge/scope/set", Duration::from_millis(22_000));
    let mut svc1 = AgentService::connect_endpoint(cfg1, proxy.port, &kernel.token)
        .await
        .expect("连接延迟代理");
    let mut svc2 = service(&kernel, cfg2).await;
    let args = knowledge_submit_args(&alpha, "r06-slow-1", "超过15秒慢提交");
    let started = Instant::now();

    let (first, second) = tokio::join!(
        async { call(&mut svc1, "apiarist_task_submit", args.clone()).await },
        async {
            proxy.wait_delay_started().await;
            let file = single_journal_file(&journal);
            let stale_age = wait_until_pending_older_than(&file, Duration::from_secs(15)).await;
            let call_started = Instant::now();
            let result = call(&mut svc2, "apiarist_task_submit", args.clone()).await;
            (result, call_started.elapsed(), started.elapsed(), stale_age)
        }
    );

    let first_elapsed = started.elapsed();
    assert!(
        first_elapsed >= Duration::from_secs(20),
        "故障延迟必须真实超过 15s 并让首个请求继续存活: {first_elapsed:?}"
    );
    let receipt = first.expect("慢提交最终应成功");
    assert_eq!(receipt["accepted"], json!(true), "{receipt}");
    assert_eq!(receipt["recovered"], json!(false), "{receipt}");
    assert_eq!(receipt["tasks"].as_array().map(Vec::len), Some(2));

    let (second_result, wait_elapsed, second_returned_at, stale_age) = second;
    assert!(
        stale_age >= 15_000,
        "并发请求发起时记录必须已陈旧超过 15s: {stale_age}ms"
    );
    let err = second_result.expect_err("同键并发请求不能抢占仍存活的慢提交");
    assert_eq!(err.code, "IDEMPOTENCY_IN_PROGRESS", "{}", err.message);
    assert!(err.retryable, "进行中错误必须可重试");
    assert!(
        wait_elapsed >= Duration::from_secs(2) && wait_elapsed < Duration::from_secs(10),
        "并发请求应在等待窗口后提前返回，而不是等慢提交结束: {wait_elapsed:?}"
    );
    assert!(
        second_returned_at < Duration::from_secs(21),
        "陈旧窗口后的并发请求也必须在慢提交完成前返回: {second_returned_at:?}"
    );

    let workflow = receipt["workflowId"].as_str().expect("workflowId");
    assert_eq!(scope_count(&kernel, &alpha).await, 1, "只能有一个编排");
    let scope = scope_row(&kernel, &alpha, workflow).await;
    assert_ne!(scope["status"], json!("stopped"), "慢提交编排不得被误停");
    assert_eq!(scope_tasks(&kernel, &alpha, workflow).await.len(), 2);

    let file = single_journal_file(&journal);
    let rec: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    assert_eq!(rec["state"], json!("done"), "慢提交结束后日志应完成");
    proxy.shutdown();
}

#[tokio::test]
async fn resume_response_loss_then_user_pause_is_not_auto_resumed_on_replay() {
    let local_mock = spawn_hanging_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let seeded = seed_published_knowledge(&kernel.store, &kernel, &alpha);
    let journal = kernel.root.join("journal-r15");
    let mut cfg1 = base_config(&alpha, journal.clone());
    cfg1.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);
    let mut cfg2 = base_config(&alpha, journal.clone());
    cfg2.knowledge = knowledge_config(&alpha, &seeded.spec_id, &seeded.node_id);

    let proxy = spawn_fault_proxy(kernel.port).await;
    proxy.drop_response_next("orchestration/scope/resume");
    // resume 响应丢失后适配层会尝试两次清理 stop（主动 stop + cleanup_scope），都令其断连，
    // 保留 scopeId 与 phase=tasks_created，模拟「结果已生效但清理也失败」的现场。
    proxy.drop_next_n("orchestration/scope/stop", 2);
    let mut svc1 = AgentService::connect_endpoint(cfg1, proxy.port, &kernel.token)
        .await
        .expect("连接故障代理");
    let args = knowledge_submit_args(&alpha, "r15-pause-1", "resume响应丢失后用户暂停");
    let err = call(&mut svc1, "apiarist_task_submit", args.clone())
        .await
        .expect_err("resume 响应丢失必须返回可重试错误");
    assert_eq!(err.code, "KERNEL_UNAVAILABLE", "{}", err.message);
    assert!(err.retryable);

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
    assert_eq!(rows.len(), 1, "应只有一个半成品阶段 scope: {scopes}");
    let workflow = rows[0]["id"].as_str().expect("scope id").to_string();
    assert_eq!(scope_tasks(&kernel, &alpha, &workflow).await.len(), 2);

    let file = single_journal_file(&journal);
    let pending: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    assert_eq!(pending["state"], json!("pending"));
    assert_eq!(pending["phase"], json!("tasks_created"));

    // 内核已实际处理 resume（scope running），随后用户主动暂停。
    raw_client(&kernel)
        .await
        .call(
            "orchestration/scope/pause",
            json!({"scopeId": workflow}),
            |_| {},
        )
        .await
        .expect("用户暂停 scope");
    assert_eq!(
        scope_row(&kernel, &alpha, &workflow).await["status"],
        json!("paused")
    );

    // 同键重放：任务数已齐，只能恢复回执，不得替用户自动 resume。
    let mut svc2 = service(&kernel, cfg2).await;
    let receipt = call(&mut svc2, "apiarist_task_submit", args)
        .await
        .expect("同键重放应恢复原回执");
    assert_eq!(receipt["workflowId"], json!(workflow));
    assert_eq!(receipt["recovered"], json!(true));
    assert_eq!(receipt["tasks"].as_array().map(Vec::len), Some(2));
    assert_eq!(receipt["knowledgeRef"], json!("contract-v1"));
    assert_eq!(
        scope_row(&kernel, &alpha, &workflow).await["status"],
        json!("paused"),
        "用户主动暂停不得被恢复流程解除"
    );
    assert_eq!(scope_count(&kernel, &alpha).await, 1, "不得重复创建编排");
    assert_eq!(scope_tasks(&kernel, &alpha, &workflow).await.len(), 2);
    let done: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("读日志")).expect("日志 JSON");
    assert_eq!(done["state"], json!("done"));
    proxy.shutdown();
}
