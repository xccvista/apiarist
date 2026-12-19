//! agent::tools 测试夹具：临时目录 + 状态库 + 会话 + 执行运行时，与「跑一批」公共入口。

mod batch;
mod segments;

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tokio::sync::{mpsc, watch};

use crate::agent::policy::{DeniedTool, TurnPolicy};
use crate::agent::tools::ToolBatch;
use crate::agent::{AgentRuntime, ProviderOverrides};
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::permission::Broker;
use crate::provider::{FunctionCall, ToolCall};
use crate::state::{MessageRow, Store};
use crate::tools::Sandbox;

/// 测试夹具：临时目录（含交付目录 `work/`）+ 状态库 + 会话 + 执行运行时（不接 MCP）。
struct Fixture {
    dir: PathBuf,
    workdir: PathBuf,
    store: Arc<Store>,
    rt: Arc<AgentRuntime>,
    session_id: String,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn fixture() -> Fixture {
    let dir = std::env::temp_dir().join(format!("apiarist-agent-tools-{}", uuid::Uuid::new_v4()));
    let workdir = dir.join("work");
    std::fs::create_dir_all(&workdir).expect("临时交付目录应可创建");
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).expect("状态库应可打开"));
    store.ensure_default_project().expect("默认项目应可初始化");
    let session = store
        .create_session("工具批测试", None, None, None, Some("default"), "main")
        .expect("会话应可创建");
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(McpRegistry::with_store(
        vec![],
        broker.clone(),
        Some(store.clone()),
    ));
    let rt = AgentRuntime::new(
        store.clone(),
        Arc::new(ModelManager::new(store.clone())),
        broker,
        mcp,
        ProviderOverrides::default(),
    );
    Fixture {
        dir,
        workdir,
        store,
        rt,
        session_id: session.id,
    }
}

/// 构造一个工具调用；`id` 会进 `tool_json.toolCallId`，便于断言结果与调用一一对应。
fn call(id: &str, name: &str, args: Value) -> ToolCall {
    ToolCall {
        id: id.to_string(),
        call_type: "function".to_string(),
        function: FunctionCall {
            name: name.to_string(),
            arguments: args.to_string(),
        },
    }
}

/// 跑一轮工具批：`pre_cancel` = 执行前取消句柄已置位，`deny` = 工具禁用集。
/// 返回（批结果，视图帧，按落库顺序的消息）。
async fn run_batch(
    fx: &Fixture,
    calls: &[ToolCall],
    pre_cancel: bool,
    deny: &[DeniedTool],
) -> (ToolBatch, Vec<Value>, Vec<MessageRow>) {
    let (cancel_tx, mut cancel_rx) = watch::channel(false);
    if pre_cancel {
        cancel_tx.send(true).expect("取消信号应可置位");
    }
    let (out_tx, mut out_rx) = mpsc::channel(64);
    let sandbox = Sandbox {
        workspaces_root: fx.dir.join("ws"),
        session_dirs: vec![fx.workdir.clone()],
        trash_root: fx.dir.join("trash"),
    };
    let policy = TurnPolicy {
        audit_only: true,
        deny_tools: deny,
        out_tx: &out_tx,
        orch_task_id: None,
        orch_scope_id: None,
        max_rounds: 8,
        tools_enabled: true,
    };
    let batch = crate::agent::tools::run_tool_batch(
        &fx.rt,
        &policy,
        &fx.session_id,
        calls,
        &mut cancel_rx,
        &fx.workdir,
        &sandbox,
    )
    .await
    .expect("工具批执行应成功");
    let mut frames = Vec::new();
    while let Ok(frame) = out_rx.try_recv() {
        frames.push(serde_json::from_str(&frame).expect("帧应是合法 JSON"));
    }
    let msgs = fx
        .store
        .list_messages(&fx.session_id, None)
        .expect("消息应可列出");
    (batch, frames, msgs)
}
