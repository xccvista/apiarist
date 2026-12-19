//! R12：真实 MCP stdio 会话下的并发长轮询与内核重启恢复。

use super::support::*;
use apiarist_core::client::Client;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::TokioChildProcess;
use rmcp::ServiceExt;
use serde_json::{json, Map};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

fn spawn_kernel_process(bin: &Path, data_dir: &Path, app_cfg: &Path) -> ChildGuard {
    let child = Command::new(bin)
        .arg("serve")
        .env("APIARIST_DATA_DIR", data_dir)
        .env("APIARIST_CONFIG", app_cfg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("启动真实内核二进制");
    ChildGuard(child)
}

async fn seed_project(
    bin: &Path,
    root: &Path,
    data_dir: &Path,
    app_cfg: &Path,
) -> (ChildGuard, String) {
    let guard = spawn_kernel_process(bin, data_dir, app_cfg);
    let (port, token) = wait_endpoint(data_dir).await;
    let mut rpc = Client::connect_endpoint(port, &token)
        .await
        .expect("连接真实内核");
    let created = rpc
        .call(
            "project/create",
            json!({"name": "alpha", "rootDir": root.join("ws-alpha").to_string_lossy()}),
            |_| {},
        )
        .await
        .expect("创建项目");
    let project = created["project"]["id"]
        .as_str()
        .expect("project id")
        .to_string();
    rpc.call(
        "_apiarist/model/add",
        json!({
            "id": "ep-cli", "name": "CLI 本地 mock",
            "baseUrl": "http://127.0.0.1:9/v1", "apiKey": null,
            "models": ["mock-cli"], "makeDefault": true
        }),
        |_| {},
    )
    .await
    .expect("登记模型端点");
    (guard, project)
}

async fn spawn_mcp(
    bin: &Path,
    data_dir: &Path,
    app_cfg: &Path,
    cfg: &Path,
) -> rmcp::service::RunningService<rmcp::RoleClient, ()> {
    let mut command = tokio::process::Command::new(bin);
    command
        .args([
            "mcp",
            "serve",
            "--config",
            cfg.to_str().expect("配置路径 UTF-8"),
        ])
        .env("APIARIST_DATA_DIR", data_dir)
        .env("APIARIST_CONFIG", app_cfg);
    let transport = TokioChildProcess::new(command).expect("启动 mcp serve 子进程");
    ().serve(transport).await.expect("MCP 握手成功")
}

#[tokio::test]
async fn mcp_long_poll_does_not_block_other_tool_calls() {
    let bin = std::path::PathBuf::from(env!("CARGO_BIN_EXE_apiarist"));
    let root = temp_root("mcp-longpoll");
    let data_dir = root.join("data");
    std::fs::create_dir_all(&data_dir).expect("建数据目录");
    let app_cfg = root.join("apiarist.toml");
    std::fs::write(&app_cfg, "").expect("写空应用配置");
    let (_kernel_guard, project) = seed_project(&bin, &root, &data_dir, &app_cfg).await;
    let cfg = write_config(&root, &project);
    let client = spawn_mcp(&bin, &data_dir, &app_cfg, &cfg).await;

    let mut events_args = Map::new();
    events_args.insert("projectId".into(), json!(project));
    events_args.insert("afterSeq".into(), json!(999_999));
    events_args.insert("waitSeconds".into(), json!(4));
    let events_params = CallToolRequestParams::new("apiarist_events").with_arguments(events_args);

    let events_call = async {
        let started = std::time::Instant::now();
        let res = client.peer().call_tool(events_params).await;
        (res, started.elapsed())
    };
    let capabilities_call = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let started = std::time::Instant::now();
        let res = client
            .peer()
            .call_tool(CallToolRequestParams::new("apiarist_capabilities"))
            .await;
        (res, started.elapsed())
    };
    let ((events_res, events_elapsed), (caps_res, caps_elapsed)) =
        tokio::join!(events_call, capabilities_call);

    let events = events_res.expect("长轮询调用不应断开");
    assert_ne!(events.is_error, Some(true), "{}", envelope_from(&events));
    assert!(
        events_elapsed >= Duration::from_millis(3_500),
        "长轮询应真实等待接近 4s，而不是立即返回: {events_elapsed:?}"
    );
    assert_eq!(envelope_from(&events)["result"]["events"], json!([]));

    let caps = caps_res.expect("并发 capabilities 调用不应被长轮询阻塞");
    assert_ne!(caps.is_error, Some(true), "{}", envelope_from(&caps));
    assert_eq!(envelope_from(&caps)["result"]["callerId"], json!("cli-e2e"));
    assert!(
        caps_elapsed < Duration::from_secs(2),
        "长轮询进行中其他工具调用必须很快返回，实际 {caps_elapsed:?}"
    );
    client.cancel().await.ok();
}

#[tokio::test]
async fn mcp_next_call_reconnects_after_kernel_restart() {
    let bin = std::path::PathBuf::from(env!("CARGO_BIN_EXE_apiarist"));
    let root = temp_root("mcp-restart");
    let data_dir = root.join("data");
    std::fs::create_dir_all(&data_dir).expect("建数据目录");
    let app_cfg = root.join("apiarist.toml");
    std::fs::write(&app_cfg, "").expect("写空应用配置");
    let (mut kernel_guard, project) = seed_project(&bin, &root, &data_dir, &app_cfg).await;
    let cfg = write_config(&root, &project);
    let client = spawn_mcp(&bin, &data_dir, &app_cfg, &cfg).await;

    let before = client
        .peer()
        .call_tool(CallToolRequestParams::new("apiarist_capabilities"))
        .await
        .expect("重启前 MCP capabilities");
    assert_ne!(before.is_error, Some(true), "{}", envelope_from(&before));

    // 强制终止旧内核并清掉旧 endpoint.json，再用同一数据目录启动新内核。
    let _ = kernel_guard.0.kill();
    let _ = kernel_guard.0.wait();
    drop(kernel_guard);
    let endpoint = data_dir.join("endpoint.json");
    if endpoint.exists() {
        std::fs::remove_file(&endpoint).expect("清理旧 endpoint.json");
    }
    let _new_guard = spawn_kernel_process(&bin, &data_dir, &app_cfg);
    let _new_endpoint = wait_endpoint(&data_dir).await;

    // 同一条 MCP 会话无需重启：下一调用重新读取新 endpoint.json 并成功。
    let after = client
        .peer()
        .call_tool(CallToolRequestParams::new("apiarist_capabilities"))
        .await
        .expect("内核重启后 MCP 下一调用应自动重连");
    let envelope = envelope_from(&after);
    assert_ne!(after.is_error, Some(true), "{envelope}");
    assert_eq!(envelope["ok"], json!(true), "{envelope}");
    assert_eq!(envelope["result"]["callerId"], json!("cli-e2e"));
    assert_eq!(
        envelope["result"]["policy"]["allowedProjects"],
        json!([project])
    );
    client.cancel().await.ok();
}
