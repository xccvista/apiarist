//! 真实二进制端到端：内核 `apiarist serve` + MCP stdio 客户端握手 + CLI JSON 信封。

mod resilience;
mod support;

use apiarist_core::client::Client;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::TokioChildProcess;
use rmcp::ServiceExt;
use serde_json::{json, Map};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use support::*;

#[tokio::test]
async fn mcp_stdio_handshake_tools_and_cli_envelope_work_against_real_kernel() {
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_apiarist"));
    let root = temp_root("e2e");
    let data_dir = root.join("data");
    std::fs::create_dir_all(&data_dir).expect("建数据目录");
    let app_cfg = root.join("apiarist.toml");
    std::fs::write(&app_cfg, "").expect("写空应用配置");

    let kernel = Command::new(&bin)
        .arg("serve")
        .env("APIARIST_DATA_DIR", &data_dir)
        .env("APIARIST_CONFIG", &app_cfg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("启动真实内核二进制");
    let _kernel_guard = ChildGuard(kernel);
    let (port, token) = wait_endpoint(&data_dir).await;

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
    let cfg = write_config(&root, &project);

    // ---- 真实 MCP stdio 客户端：握手、工具发现、调用与错误语义 ----
    let mut command = tokio::process::Command::new(&bin);
    command
        .args([
            "mcp",
            "serve",
            "--config",
            cfg.to_str().expect("配置路径 UTF-8"),
        ])
        .env("APIARIST_DATA_DIR", &data_dir)
        .env("APIARIST_CONFIG", &app_cfg);
    let transport = TokioChildProcess::new(command).expect("启动 mcp serve 子进程");
    let client = ().serve(transport).await.expect("MCP 握手成功（stdout 仅协议帧）");

    let tools = client
        .peer()
        .list_all_tools()
        .await
        .expect("MCP list_tools");
    let mut names: Vec<String> = tools.iter().map(|t| t.name.to_string()).collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "apiarist_capabilities",
            "apiarist_events",
            "apiarist_knowledge_propose",
            "apiarist_knowledge_query",
            "apiarist_models",
            "apiarist_project_list",
            "apiarist_task_control",
            "apiarist_task_result",
            "apiarist_task_status",
            "apiarist_task_submit",
        ],
        "MCP 应暴露策略允许的 10 个工具"
    );
    let submit_tool = tools
        .iter()
        .find(|t| t.name == "apiarist_task_submit")
        .expect("submit 工具存在");
    assert_eq!(
        submit_tool
            .annotations
            .as_ref()
            .and_then(|a| a.read_only_hint),
        Some(false),
        "写工具必须标注非只读"
    );

    let cap = client
        .peer()
        .call_tool(CallToolRequestParams::new("apiarist_capabilities"))
        .await
        .expect("MCP call capabilities");
    assert_ne!(cap.is_error, Some(true));
    let cap_env = envelope_from(&cap);
    assert_eq!(cap_env["ok"], json!(true));
    assert_eq!(cap_env["result"]["callerId"], json!("cli-e2e"));
    assert!(
        !cap_env.to_string().contains(&token),
        "不得泄露内核握手 token"
    );

    let projects = client
        .peer()
        .call_tool(CallToolRequestParams::new("apiarist_project_list"))
        .await
        .expect("MCP call project_list");
    let projects_env = envelope_from(&projects);
    assert_eq!(
        projects_env["result"]["projects"][0]["projectId"],
        json!(project)
    );

    let unknown = client
        .peer()
        .call_tool(CallToolRequestParams::new("apiarist_rpc_passthrough"))
        .await
        .expect("未知工具应返回工具级错误而不是断开协议");
    assert_eq!(
        unknown.is_error,
        Some(true),
        "工具错误必须以 isError=true 返回"
    );
    assert_eq!(envelope_from(&unknown)["error"]["code"], json!("NOT_FOUND"));

    let mut args = Map::new();
    args.insert("requestId".into(), json!("mcp-submit-1"));
    args.insert("projectId".into(), json!(project));
    args.insert("title".into(), json!("MCP 提交工作流"));
    args.insert("tasks".into(), json!([{"title": "分析"}]));
    args.insert("localOnly".into(), json!(true));
    let first = client
        .peer()
        .call_tool(CallToolRequestParams::new("apiarist_task_submit").with_arguments(args.clone()))
        .await
        .expect("MCP submit");
    assert_ne!(first.is_error, Some(true), "{}", envelope_from(&first));
    let first_env = envelope_from(&first);
    assert_eq!(first_env["result"]["accepted"], json!(true));
    let workflow = first_env["result"]["workflowId"]
        .as_str()
        .expect("workflowId")
        .to_string();

    let replay = client
        .peer()
        .call_tool(CallToolRequestParams::new("apiarist_task_submit").with_arguments(args))
        .await
        .expect("MCP submit replay");
    assert_eq!(
        envelope_from(&replay)["result"]["workflowId"],
        json!(workflow),
        "MCP 重放同一 requestId 应返回同一工作流"
    );

    let mut status_args = Map::new();
    status_args.insert("projectId".into(), json!(project));
    status_args.insert("workflowId".into(), json!(workflow));
    let status = client
        .peer()
        .call_tool(CallToolRequestParams::new("apiarist_task_status").with_arguments(status_args))
        .await
        .expect("MCP status");
    let status_env = envelope_from(&status);
    assert_eq!(status_env["ok"], json!(true), "{status_env}");
    assert!(
        status_env["result"]["tasks"]
            .as_array()
            .is_some_and(|t| t.len() == 1),
        "状态查询应看到已创建任务: {status_env}"
    );
    client.cancel().await.ok();

    // ---- CLI 机器可读信封：tools / call / stdin / 错误退出码 ----
    let (code, tools_out) = run_agent_cli(
        &bin,
        &data_dir,
        &["agent", "tools", "--config", cfg.to_str().expect("cfg")],
        None,
    );
    assert_eq!(code, 0, "{tools_out}");
    assert_eq!(tools_out["ok"], json!(true));
    assert_eq!(
        tools_out["result"]["tools"].as_array().map(Vec::len),
        Some(10)
    );

    let (code, cap_out) = run_agent_cli(
        &bin,
        &data_dir,
        &[
            "agent",
            "call",
            "apiarist_capabilities",
            "--json",
            "-",
            "--config",
            cfg.to_str().expect("cfg"),
        ],
        Some("{}"),
    );
    assert_eq!(code, 0, "{cap_out}");
    assert_eq!(cap_out["ok"], json!(true));
    assert_eq!(cap_out["result"]["callerId"], json!("cli-e2e"));

    let (code, err_out) = run_agent_cli(
        &bin,
        &data_dir,
        &[
            "agent",
            "call",
            "apiarist_project_list",
            "--json",
            r#"{"unexpected":true}"#,
            "--config",
            cfg.to_str().expect("cfg"),
        ],
        None,
    );
    assert_eq!(code, 2, "工具错误必须以退出码 2 结束: {err_out}");
    assert_eq!(err_out["ok"], json!(false));
    assert_eq!(err_out["error"]["code"], json!("INVALID_ARGUMENT"));
}
