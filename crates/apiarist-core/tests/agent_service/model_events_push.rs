//! 模型目录事件经 `apiarist_events` 增量拉取（ADR 0040 D3）端到端回归。

use std::time::Duration;

use apiarist_core::config::ModelOverrideConfig;
use apiarist_core::models::ModelManager;
use apiarist_core::provider::ModelDescriptor;
use serde_json::{json, Value};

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
    manager.catalog_revision().expect("读取目录 revision")
}

#[tokio::test]
async fn events_deliver_model_retire_and_add_with_cursor_and_shielding() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut svc = service(
        &kernel,
        base_config(&alpha, kernel.root.join("journal-model-events")),
    )
    .await;
    let manager = ModelManager::new(kernel.store.clone());
    let rev1 = baseline(&kernel, "local-mock", &["legacy-model", "keep-model"]);
    let overrides = vec![
        ModelOverrideConfig {
            name: "legacy-model".into(),
            retired: true,
            replaced_by: vec!["fresh-model".into()],
            tags: vec!["legacy-tag".into()],
            strengths: vec!["legacy-strength".into()],
            context_window: Some(999_999),
            ..ModelOverrideConfig::default()
        },
        ModelOverrideConfig {
            name: "fresh-model".into(),
            tags: vec!["review".into()],
            use_cases: vec!["新场景".into()],
            ..ModelOverrideConfig::default()
        },
    ];
    let next = [
        ModelDescriptor::from_id("fresh-model"),
        ModelDescriptor::from_id("keep-model"),
    ];
    manager
        .reconcile("local-mock", Some(&next), &overrides)
        .expect("切换对账");
    let rev2 = manager.catalog_revision().expect("读取 revision");
    assert!(rev2 > rev1);

    let plain = call(&mut svc, "apiarist_events", json!({ "projectId": alpha }))
        .await
        .expect("普通项目事件查询");
    assert!(
        plain.get("modelEvents").is_none(),
        "未传 afterRevision 不应改变响应: {plain}"
    );
    assert!(plain.get("catalogRevision").is_none());

    let got = call(
        &mut svc,
        "apiarist_events",
        json!({ "projectId": alpha, "afterRevision": rev1 }),
    )
    .await
    .expect("模型事件查询");
    let events = got["modelEvents"].as_array().expect("modelEvents 数组");
    let retired = events
        .iter()
        .find(|e| e["type"] == json!("model.retired") && e["model"] == json!("legacy-model"))
        .expect("应交付退役事件");
    assert_eq!(retired["endpointId"], json!("local-mock"));
    assert_eq!(retired["replacedBy"], json!(["fresh-model"]));
    let keys: Vec<&str> = retired
        .as_object()
        .expect("事件为对象")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys.len(), 5, "退役事件只允许 5 个白名单字段: {keys:?}");
    assert!(
        events
            .iter()
            .any(|e| e["type"] == json!("model.added") && e["model"] == json!("fresh-model")),
        "{got}"
    );
    let text = got.to_string();
    for leaked in ["legacy-tag", "legacy-strength", "999999", "context_window"] {
        assert!(!text.contains(leaked), "退役模型字段泄露 {leaked}: {text}");
    }
    assert_eq!(got["catalogRevision"], json!(rev2));
    assert_eq!(got["modelCursor"], json!(rev2));
    assert_eq!(got["modelHasMore"], json!(false));
}

#[tokio::test]
async fn events_filter_hidden_endpoint_model_events_and_advance_cursor() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    baseline(&kernel, "local-mock", &["local-keep"]);
    baseline(&kernel, "cloud-mock", &["cloud-keep"]);
    let manager = ModelManager::new(kernel.store.clone());
    let before = manager.catalog_revision().expect("基线 revision");
    let mut cfg = base_config(&alpha, kernel.root.join("journal-model-hidden"));
    cfg.models.visible_endpoints = vec!["local-mock".into()];
    let mut svc = service(&kernel, cfg).await;

    manager
        .reconcile(
            "cloud-mock",
            Some(&[ModelDescriptor::from_id("cloud-secret")]),
            &[],
        )
        .expect("隐藏端点切换");
    let hidden = call(
        &mut svc,
        "apiarist_events",
        json!({ "projectId": alpha, "afterRevision": before }),
    )
    .await
    .expect("隐藏端点事件查询");
    assert!(
        hidden["modelEvents"].as_array().is_some_and(Vec::is_empty),
        "{hidden}"
    );
    let text = hidden.to_string();
    assert!(
        !text.contains("cloud-secret") && !text.contains("cloud-keep"),
        "{text}"
    );
    let cursor = hidden["modelCursor"].as_i64().expect("modelCursor");
    assert_eq!(
        cursor,
        hidden["catalogRevision"].as_i64().expect("catalogRevision"),
        "没有可见事件时游标也要越过隐藏端点通知"
    );

    manager
        .reconcile(
            "local-mock",
            Some(&[ModelDescriptor::from_id("local-new")]),
            &[],
        )
        .expect("可见端点切换");
    let visible = call(
        &mut svc,
        "apiarist_events",
        json!({ "projectId": alpha, "afterRevision": cursor }),
    )
    .await
    .expect("可见端点事件查询");
    let events = visible["modelEvents"].as_array().expect("modelEvents");
    assert!(
        events
            .iter()
            .all(|e| e["endpointId"] == json!("local-mock")),
        "{visible}"
    );
    assert!(
        events
            .iter()
            .any(|e| e["type"] == json!("model.added") && e["model"] == json!("local-new")),
        "{visible}"
    );
    assert!(!visible.to_string().contains("cloud-secret"));
}

#[tokio::test]
async fn events_limit_delivers_prefix_and_next_cursor_continues_without_gap() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut svc = service(
        &kernel,
        base_config(&alpha, kernel.root.join("journal-model-limit")),
    )
    .await;
    let manager = ModelManager::new(kernel.store.clone());
    let base_rev = baseline(&kernel, "local-mock", &["base-model"]);
    let discovered: Vec<ModelDescriptor> = ["a-model", "b-model", "c-model"]
        .iter()
        .map(|id| ModelDescriptor::from_id(id))
        .collect();
    manager
        .reconcile("local-mock", Some(&discovered), &[])
        .expect("多模型切换");
    let final_rev = manager.catalog_revision().expect("读取 revision");

    let first = call(
        &mut svc,
        "apiarist_events",
        json!({ "projectId": alpha, "afterRevision": base_rev, "limit": 1 }),
    )
    .await
    .expect("首页模型事件");
    let first_events = first["modelEvents"].as_array().expect("首事件");
    assert_eq!(first_events.len(), 1, "{first}");
    assert_eq!(first["modelHasMore"], json!(true), "{first}");
    let cursor = first["modelCursor"].as_i64().expect("首页游标");
    assert!(cursor < final_rev, "截断时游标只能推进到已交付事件");

    let rest = call(
        &mut svc,
        "apiarist_events",
        json!({ "projectId": alpha, "afterRevision": cursor, "limit": 20 }),
    )
    .await
    .expect("后续模型事件");
    let rest_events = rest["modelEvents"].as_array().expect("后续事件");
    assert_eq!(rest_events.len(), 3, "1 + 3 = 4 条事件无遗漏: {rest}");
    assert_eq!(rest["modelHasMore"], json!(false));
    assert_eq!(rest["modelCursor"], json!(final_rev));
    let mut keys: Vec<(String, String)> = first_events
        .iter()
        .chain(rest_events.iter())
        .map(|e| {
            (
                e["type"].as_str().unwrap_or_default().to_string(),
                e["model"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        vec![
            ("model.added".to_string(), "a-model".to_string()),
            ("model.added".to_string(), "b-model".to_string()),
            ("model.added".to_string(), "c-model".to_string()),
            ("model.retired".to_string(), "base-model".to_string()),
        ]
    );

    let neg = call(
        &mut svc,
        "apiarist_events",
        json!({ "projectId": alpha, "afterRevision": -1 }),
    )
    .await;
    let err = neg.expect_err("负 afterRevision 必须拒绝");
    assert_eq!(err.code, "INVALID_ARGUMENT");
}

#[tokio::test]
async fn events_wait_returns_when_model_change_arrives() {
    let local_mock = spawn_mock_provider().await;
    let cloud_mock = spawn_mock_provider().await;
    let kernel = spawn_kernel().await;
    let (alpha, _) = seed_kernel(&kernel, &local_mock, &cloud_mock).await;
    let mut svc = service(
        &kernel,
        base_config(&alpha, kernel.root.join("journal-model-wait")),
    )
    .await;
    let rev = baseline(&kernel, "local-mock", &["base-model"]);

    let change = async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        let manager = ModelManager::new(kernel.store.clone());
        manager
            .reconcile(
                "local-mock",
                Some(&[ModelDescriptor::from_id("arrived-model")]),
                &[],
            )
            .expect("等待期间切换");
    };
    let wait = call(
        &mut svc,
        "apiarist_events",
        json!({ "projectId": alpha, "afterRevision": rev, "waitSeconds": 3 }),
    );
    let ((), result) = tokio::join!(change, wait);
    let got: Value = result.expect("有界长轮询应返回模型事件");
    let events = got["modelEvents"].as_array().expect("modelEvents");
    assert!(
        events
            .iter()
            .any(|e| e["type"] == json!("model.added") && e["model"] == json!("arrived-model")),
        "{got}"
    );
    assert_eq!(got["modelCursor"], got["catalogRevision"], "{got}");
}
