//! 对外 MCP stdio 适配器（`apiarist mcp serve`）。
//!
//! 只做协议适配：工具清单来自 `agent_service` 策略，调用委托给 `AgentService`。
//! stdout 只承载 MCP 协议帧；诊断日志经 `apiarist_core::logging` 走 stderr。

use anyhow::{anyhow, Result};
use apiarist_core::agent_service::{
    enabled_tool_specs, load_config, AgentService, ServiceConfig, ToolSpec,
};
use rmcp::model::JsonObject;
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ContentBlock, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{serve_server, ServerHandler};
use serde_json::Value;
use std::future::Future;

#[derive(Clone)]
struct ApiaristMcpServer {
    /// 每次工具调用新建连接：`apiarist_events` 的长等待不会阻塞其他工具，
    /// 内核重启后下一次调用也能自动重连，而不是整条 MCP 会话持续失败。
    config: ServiceConfig,
    tools: Vec<Tool>,
}

pub(crate) async fn serve(config_path: Option<&str>) -> Result<()> {
    let config = load_config(config_path)?;
    let spec_tools = enabled_tool_specs(&config);
    let tools = build_tools(&spec_tools)?;
    // 启动时先连一次：内核没起就立刻给出可读错误，而不是等第一个工具调用失败。
    AgentService::connect(config.clone()).await.map_err(|e| {
        anyhow!(
            "[{}] {}（请确认内核已运行：apiarist serve）",
            e.code,
            e.message
        )
    })?;
    let server = ApiaristMcpServer { config, tools };
    let running = serve_server(server, rmcp::transport::io::stdio())
        .await
        .map_err(|e| anyhow!("MCP stdio 握手失败: {e}"))?;
    running
        .waiting()
        .await
        .map_err(|e| anyhow!("MCP 服务异常退出: {e}"))?;
    Ok(())
}

fn build_tools(specs: &[ToolSpec]) -> Result<Vec<Tool>> {
    specs
        .iter()
        .map(|spec| {
            let schema: JsonObject = spec
                .schema
                .as_object()
                .cloned()
                .ok_or_else(|| anyhow!("工具 {} 的 inputSchema 必须是对象", spec.name))?;
            let read_only = is_read_only(spec.name);
            Ok(Tool::new(spec.name, spec.description, schema)
                .with_title(spec.title)
                .with_annotations(ToolAnnotations::new().read_only(read_only)))
        })
        .collect()
}

fn is_read_only(name: &str) -> bool {
    matches!(
        name,
        "apiarist_capabilities"
            | "apiarist_project_list"
            | "apiarist_models"
            | "apiarist_task_status"
            | "apiarist_task_result"
            | "apiarist_events"
            | "apiarist_knowledge_query"
    )
}

impl ServerHandler for ApiaristMcpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Apiarist 外部 Agent 服务：先调用 apiarist_capabilities 查看授权范围；\
             提交用 apiarist_task_submit（传 requestId 幂等），回执不等于完成，\
             用 apiarist_task_status / apiarist_task_result / apiarist_events 跟踪。",
        )
    }

    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListToolsResult, rmcp::ErrorData>> + Send + '_ {
        let tools = self.tools.clone();
        std::future::ready(Ok(ListToolsResult::with_all_items(tools)))
    }

    fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<rmcp::model::CallToolResponse, rmcp::ErrorData>> + Send + '_
    {
        let config = self.config.clone();
        let name = request.name.to_string();
        let args = Value::Object(request.arguments.unwrap_or_default());
        async move {
            let envelope = match AgentService::connect(config).await {
                Ok(mut service) => service.call_tool_json(&name, args).await,
                Err(e) => serde_json::json!({
                    "ok": false,
                    "error": { "code": e.code, "message": e.message, "retryable": e.retryable },
                }),
            };
            let ok = envelope.get("ok").and_then(Value::as_bool).unwrap_or(false);
            let text = serde_json::to_string(&envelope).unwrap_or_else(|_| {
                "{\"ok\":false,\"error\":{\"code\":\"SERIALIZE_ERROR\",\"message\":\"响应序列化失败\",\"retryable\":false}}".to_string()
            });
            let content = vec![ContentBlock::text(text)];
            let result = if ok {
                CallToolResult::success(content)
            } else {
                CallToolResult::error(content)
            };
            Ok(result.into())
        }
    }
}
