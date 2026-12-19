//! 活跃编排数量上限：共享日志目录下多服务实例并发提交仍须遵守 maxOpenWorkflowsPerProject。

use super::harness::*;
use serde_json::{json, Value};

fn open_scopes(raw: &Value) -> Vec<&Value> {
    raw["scopes"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter(|s| !matches!(s["status"].as_str(), Some("stopped" | "deleted")))
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn concurrent_submits_respect_open_workflow_limit_across_journal_dirs() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let journal = kernel.root.join("journal-admission");
    std::fs::create_dir_all(&journal).expect("建日志目录");

    let mut cfg1 = base_config(&alpha, journal.clone());
    cfg1.policy.max_open_workflows_per_project = 1;
    cfg1.policy.allow_human_tasks = true;
    // 故意使用不同的 journalDir：准入锁放在本机用户临时目录，跨日志目录也应互斥。
    let mut cfg2 = cfg1.clone();
    cfg2.journal_dir = Some(kernel.root.join("journal-admission-other"));
    let mut svc1 = service(&kernel, cfg1).await;
    let mut svc2 = service(&kernel, cfg2).await;
    // human 任务不会自动跑完，占住唯一活跃名额，保证并发检查落在同一窗口内。
    let task = |title: &str| {
        json!([{
            "title": title, "kind": "human",
            "ask": {
                "question": "继续？", "options": ["继续"],
                "branches": {"继续": [{"title": "后续任务"}]}
            }
        }])
    };
    let args1 = json!({
        "requestId": "admit-1", "projectId": alpha, "title": "并发名额一", "tasks": task("任务一")
    });
    let args2 = json!({
        "requestId": "admit-2", "projectId": alpha, "title": "并发名额二", "tasks": task("任务二")
    });
    let (r1, r2) = tokio::join!(
        call(&mut svc1, "apiarist_task_submit", args1),
        call(&mut svc2, "apiarist_task_submit", args2)
    );
    let ok_count = [&r1, &r2].iter().filter(|r| r.is_ok()).count();
    assert_eq!(ok_count, 1, "只能有一个提交获得名额: {r1:?} / {r2:?}");
    let rejected = [&r1, &r2]
        .into_iter()
        .find_map(|r| r.as_ref().err())
        .expect("另一方应被拒");
    assert_eq!(rejected.code, "CONFLICT");

    let mut raw = raw_client(&kernel).await;
    let scopes = raw
        .call(
            "orchestration/scope/list",
            json!({"projectId": alpha, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");
    assert_eq!(
        open_scopes(&scopes).len(),
        1,
        "最终活跃编排应恰为 1: {scopes}"
    );
}
