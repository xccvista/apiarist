//! 热重载：端口变更 + 模型切换 + 显式覆盖刷新 + 探测缓存清理。

use std::path::Path;

use serde_json::json;

use crate::tool_profile::ToolCallProfile;

use super::super::reload_from;
use super::fixture::*;

#[tokio::test]
async fn reload_reconciles_model_swap_on_port_change_and_refreshes_overrides() {
    let (app, _dir) = test_app();
    let server1 = spawn_models_server(descriptors(&["old-model", "keep-model"])).await;
    let server2 = spawn_models_server(descriptors(&["new-model", "keep-model"])).await;
    let cfg1 = parse_config(&format!(
        r#"
default_model = "old-model"
[[provider]]
name = "lan-a"
base_url = "http://127.0.0.1:{}/v1"
default = true
tool_profile = "generic"
exclusive_model = true
default_max_concurrency = 1
context_window = 32768
[[provider.model]]
name = "old-model"
max_concurrency = 2
context_window = 65536
vision = false
"#,
        server1.port
    ));

    let first = reload_from(&app, Path::new("virtual.toml"), &cfg1)
        .await
        .expect("首次加载配置");
    assert_eq!(first["ok"], json!(true), "{first}");
    let rev1 = first["catalogRevision"].as_i64().expect("revision");
    assert!(rev1 > 0, "{first}");
    assert_eq!(
        first["defaultRoute"],
        json!({"endpointId": "lan-a", "model": "old-model"})
    );
    assert_eq!(
        app.runtime.endpoints.profile_override("lan-a"),
        Some(ToolCallProfile::Generic)
    );
    assert_eq!(
        app.runtime
            .endpoints
            .cached_window("lan-a", Some("old-model")),
        Some((65536, "配置"))
    );
    assert_eq!(
        app.runtime.endpoints.cached_vision("lan-a", "old-model"),
        Some(false)
    );

    // 预置另一条探测缓存，热重载后必须被清掉（旧端口的探测结果不可复用）。
    app.runtime
        .endpoints
        .remember_caps("lan-a", "probe-only", ToolCallProfile::Qwen3Strata, true);

    let cfg2 = parse_config(&format!(
        r#"
default_model = "new-model"
[[provider]]
name = "lan-a"
base_url = "http://127.0.0.1:{}/v1"
default = true
exclusive_model = false
default_max_concurrency = 3
[[provider.model]]
name = "old-model"
retired = true
replaced_by = ["new-model"]
[[provider.model]]
name = "new-model"
max_concurrency = 2
context_window = 131072
vision = true
tags = ["new-tag"]
use_cases = ["新场景"]
"#,
        server2.port
    ));

    let second = reload_from(&app, Path::new("virtual.toml"), &cfg2)
        .await
        .expect("热重载配置");
    let rev2 = second["catalogRevision"].as_i64().expect("revision");
    assert_eq!(second["previousRevision"], json!(rev1), "{second}");
    assert!(rev2 > rev1, "{second}");
    let endpoint = &second["endpoints"][0];
    assert_eq!(
        endpoint["baseUrl"],
        json!(format!("http://127.0.0.1:{}/v1", server2.port))
    );
    assert_eq!(endpoint["discovered"], json!(true));
    assert!(
        endpoint["retired"]
            .as_array()
            .is_some_and(|a| a.contains(&json!("old-model"))),
        "{second}"
    );
    assert!(
        endpoint["added"]
            .as_array()
            .is_some_and(|a| a.contains(&json!("new-model"))),
        "{second}"
    );
    assert_eq!(
        second["defaultRoute"],
        json!({"endpointId": "lan-a", "model": "new-model"})
    );
    let row = app.models.get("lan-a").expect("端点仍存在");
    assert_eq!(
        row.base_url,
        format!("http://127.0.0.1:{}/v1", server2.port)
    );
    assert_eq!(
        app.models.default_model().expect("默认模型"),
        Some("new-model".to_string())
    );

    let notices = app.store.catalog_changes(Some(rev1), 100).expect("通知");
    let retired = notices
        .iter()
        .find(|n| n.kind == "model_retired" && n.model == "old-model")
        .expect("旧模型退役通知");
    assert_eq!(retired.replaced_by, vec!["new-model".to_string()]);
    assert!(notices
        .iter()
        .any(|n| n.kind == "model_added" && n.model == "new-model"));

    // 新覆盖生效；旧模型覆盖、端点级覆盖与探测缓存都已清掉。
    assert_eq!(
        app.runtime
            .endpoints
            .cached_window("lan-a", Some("new-model")),
        Some((131072, "配置"))
    );
    assert_eq!(
        app.runtime.endpoints.cached_vision("lan-a", "new-model"),
        Some(true)
    );
    assert_eq!(
        app.runtime
            .endpoints
            .cached_window("lan-a", Some("old-model")),
        None
    );
    assert_eq!(app.runtime.endpoints.profile_override("lan-a"), None);
    assert_eq!(
        app.runtime.endpoints.cached_profile("lan-a", "probe-only"),
        None
    );
}
