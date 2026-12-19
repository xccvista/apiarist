//! apiarist CLI —— V0 临时客户端。
//!
//! 与内核走同一条 loopback WebSocket / JSON-RPC 通道（V0 §1.3），
//! 与原生视图（L3）**共用同一套协议与同一个客户端实现**（`apiarist_core::client`）。
//! 原生视图落地后，本 CLI 降级为调试与应急入口。

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]
// 生产代码零 panic 的编译器强制门禁；策略与豁免写法见 apiarist-core/src/lib.rs 同名属性。
use anyhow::Result;
use clap::Parser;

mod args;
mod commands;
mod mcp_server;
mod output;
mod render;

use args::*;
use commands::*;

#[derive(Parser)]
#[command(
    name = "apiarist",
    version,
    about = "apiarist V0 CLI（临时客户端；内核请用 apiarist serve 启动）"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[tokio::main]
async fn main() -> Result<()> {
    // 第一件事安装 logger：apiarist-core 的诊断信息走 log 门面 → stderr，
    // 与 stdout 上的协议/结果输出分流（RUST_LOG 可调级别，缺省 info）。
    apiarist_core::logging::init_stderr();
    let cli = Cli::parse();
    match cli.command {
        Command::Serve => apiarist_core::server::run().await,
        Command::Session { cmd } => session_cmd(cmd).await,
        Command::Chat { session, text } => chat(session, text).await,
        Command::Model { cmd } => model_cmd(cmd).await,
        Command::Mcp { cmd } => mcp_cmd(cmd).await,
        Command::Agent { cmd } => agent_cmd(cmd).await,
        Command::Project { cmd } => project_cmd(cmd).await,
        Command::Orch { cmd } => orch_cmd(cmd).await,
        Command::Asset { cmd } => asset_cmd(cmd).await,
        Command::WriteIntent { cmd } => write_intent_cmd(cmd).await,
        Command::Knowledge { cmd } => knowledge_cmd(cmd).await,
        Command::Industry { cmd } => industry_cmd(cmd).await,
        Command::Inbox { cmd } => inbox_cmd(cmd).await,
        Command::Audit { cmd } => audit_cmd(cmd).await,
        Command::Capability { cmd } => capability_cmd(cmd).await,
        Command::Chain { cmd } => chain_cmd(cmd).await,
        Command::Schedule { cmd } => schedule_cmd(cmd).await,
        Command::Settings { cmd } => settings_cmd(cmd).await,
        Command::Sandbox { cmd } => sandbox_cmd(cmd).await,
        Command::Permission { cmd } => permission_cmd(cmd).await,
        Command::Events { cmd } => events_cmd(cmd).await,
        Command::Rpc {
            method,
            params,
            output_format,
            output_schema,
        } => {
            rpc_cmd(
                &method,
                &params,
                output_format.as_deref(),
                output_schema.as_deref(),
            )
            .await
        }
    }
}
