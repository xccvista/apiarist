//! 热重载：发现失败保留目录、移除 default_model 清空默认模型。

use std::path::Path;

use serde_json::json;

use super::super::reload_from;
use super::fixture::*;

#[tokio::test]
async fn reload_keeps_catalog_active_when_models_discovery_fails() {
    let (app, _dir) = test_app();
    let closed = std::net::TcpListener::bind("127.0.0.1:0").expect("占位端口");
    let closed_port = closed.local_addr().expect("读取端口").port();
    drop(closed);
    let url = format!("http://127.0.0.1:{closed_port}/v1");
    app.models
        .upsert("lan-down", "lan-down", &url, None, &[], true)
        .expect("写端点");
    let keep = crate::provider::ModelDescriptor::from_id("keep-model");
    app.models
        .reconcile("lan-down", Some(&[keep]), &[])
        .expect("种目录");
    let cfg = parse_config(&format!(
        r#"
[[provider]]
name = "lan-down"
base_url = "{url}"
models = ["keep-model"]
"#
    ));

    let result = reload_from(&app, Path::new("virtual.toml"), &cfg)
        .await
        .expect("发现失败不阻断热重载");
    assert_eq!(
        result["endpoints"][0]["discovered"],
        json!(false),
        "{result}"
    );
    assert!(
        result["warnings"].as_array().is_some_and(|a| !a.is_empty()),
        "{result}"
    );
    let entries = app.store.catalog_entries().expect("目录");
    assert!(
        entries
            .iter()
            .any(|e| e.endpoint_id == "lan-down" && e.model == "keep-model" && e.is_active()),
        "发现失败时不得因缺失把已有模型误退役"
    );
}

#[tokio::test]
async fn reload_without_default_model_clears_previous_default() {
    let (app, _dir) = test_app();
    let server = spawn_models_server(descriptors(&["m1"])).await;
    let url = format!("http://127.0.0.1:{}/v1", server.port);
    let with_default = parse_config(&format!(
        "default_model = \"m1\"\n[[provider]]\nname = \"lan-b\"\nbase_url = \"{url}\"\ndefault = true\n"
    ));
    reload_from(&app, Path::new("virtual.toml"), &with_default)
        .await
        .expect("带默认模型加载");
    assert_eq!(
        app.models.default_model().expect("默认模型"),
        Some("m1".to_string())
    );

    let without_default = parse_config(&format!(
        "[[provider]]\nname = \"lan-b\"\nbase_url = \"{url}\"\ndefault = true\n"
    ));
    reload_from(&app, Path::new("virtual.toml"), &without_default)
        .await
        .expect("无默认模型重载");
    assert_eq!(app.models.default_model().expect("默认模型"), None);
    // 端点仍是默认端点，default_model 清空后退回端点默认可用模型。
    assert_eq!(
        app.models.default_route().expect("默认路由"),
        Some(("lan-b".to_string(), "m1".to_string()))
    );
}
