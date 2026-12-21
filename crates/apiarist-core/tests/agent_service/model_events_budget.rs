//! 模型事件在 maxResultBytes 预算下按前缀裁剪，游标不跳过未交付事件。

use apiarist_core::models::ModelManager;
use apiarist_core::provider::ModelDescriptor;
use serde_json::json;

use super::harness::*;

fn baseline(kernel: &Kernel, endpoint: &str, models: &[&str]) -> i64 {
    let manager = ModelManager::new(kernel.store.clone());
    let discovered: Vec<ModelDescriptor> = models
        .iter()
        .map(|id| ModelDescriptor::from_id(id))
        .collect();
    manager
        .reconcile(endpoint, Some(&discovered), &[])
        .expect("基线对账");
    manager.catalog_revision().expect("读取 revision")
}

#[tokio::test]
async fn events_budget_trims_model_events_without_skipping_cursor() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut cfg = base_config(&alpha, kernel.root.join("journal-model-budget"));
    cfg.policy.max_result_bytes = 4096;
    let mut svc = service(&kernel, cfg).await;
    let manager = ModelManager::new(kernel.store.clone());
    let base_rev = baseline(&kernel, "local-mock", &["seed-model"]);
    let ids: Vec<String> = (0..80).map(|i| format!("bulk-{i:02}")).collect();
    let discovered: Vec<ModelDescriptor> =
        ids.iter().map(|id| ModelDescriptor::from_id(id)).collect();
    manager
        .reconcile("local-mock", Some(&discovered), &[])
        .expect("批量模型切换");
    let final_rev = manager.catalog_revision().expect("读取 revision");

    let mut cursor = base_rev;
    let mut collected: Vec<(String, String)> = Vec::new();
    let mut pages = 0usize;
    loop {
        pages += 1;
        assert!(pages <= 20, "预算裁剪不应导致死循环");
        let page = call(
            &mut svc,
            "apiarist_events",
            json!({
                "projectId": alpha,
                "afterRevision": cursor,
                "limit": 200
            }),
        )
        .await
        .expect("预算内模型事件页");
        let bytes = serde_json::to_string(&page).expect("序列化响应").len();
        assert!(
            bytes <= 4096,
            "响应 {bytes} 字节超过 maxResultBytes 4096: {page}"
        );
        let events = page["modelEvents"].as_array().expect("modelEvents");
        for event in events {
            collected.push((
                event["type"].as_str().unwrap_or_default().to_string(),
                event["model"].as_str().unwrap_or_default().to_string(),
            ));
        }
        let next = page["modelCursor"].as_i64().expect("modelCursor");
        assert!(next >= cursor, "游标不得倒退");
        cursor = next;
        if page["modelHasMore"] == json!(false) {
            break;
        }
        assert!(next > base_rev, "仍有更多时必须交付至少一条并推进游标");
    }
    assert!(
        pages > 1,
        "81 条事件不应在一页内装下（验证预算确实触发裁剪）"
    );
    collected.sort();
    collected.dedup();
    assert_eq!(collected.len(), 81, "补齐后应覆盖全部 81 条事件");
    assert!(collected
        .iter()
        .any(|(kind, model)| kind == "model.retired" && model == "seed-model"));
    assert!(collected
        .iter()
        .any(|(kind, model)| kind == "model.added" && model == "bulk-79"));
    assert_eq!(cursor, final_rev);
}
