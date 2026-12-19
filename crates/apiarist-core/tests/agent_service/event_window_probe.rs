//! 真实内核事件窗口探测端到端回归（R10）：恰好 5000 条完整历史不误报，5001 满窗才判断档。

use super::harness::*;
use apiarist_core::state::TaskEventInput;
use serde_json::json;

fn append_events(store: &apiarist_core::state::Store, project: &str, count: usize) {
    for _ in 0..count {
        store
            .append_task_event(TaskEventInput {
                project_id: project,
                scope_id: Some("wf-r10"),
                task_id: None,
                kind: "task.progress",
                category: "scheduler",
                message: "progress",
                payload: None,
                dedupe_key: None,
            })
            .expect("追加事件");
    }
}

#[tokio::test]
async fn real_kernel_5000_events_no_false_gap_and_5002_reports_resync() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut svc = service(
        &kernel,
        base_config(&alpha, kernel.root.join("journal-r10")),
    )
    .await;

    append_events(&kernel.store, &alpha, 5_000);
    let exact = call(
        &mut svc,
        "apiarist_events",
        json!({"projectId": alpha, "limit": 1}),
    )
    .await
    .expect("恰好 5000 条事件查询");
    assert_eq!(exact["resyncRequired"], json!(false), "{exact}");
    assert_eq!(exact["cursor"], json!(1), "应从最早一条开始交付");
    assert_eq!(exact["hasMore"], json!(true));

    append_events(&kernel.store, &alpha, 2);
    let truncated = call(
        &mut svc,
        "apiarist_events",
        json!({"projectId": alpha, "limit": 1}),
    )
    .await
    .expect("5002 条事件查询");
    assert_eq!(
        truncated["resyncRequired"],
        json!(true),
        "返满 5001 且最早可见 seq=2 晚于 after+1=1，必须保守提示重同步: {truncated}"
    );
    assert_eq!(truncated["cursor"], json!(2), "只能交付窗口内最早可见事件");
}
