//! 内核启动：单实例检查 → 绑定 loopback → 写运行信息 → 提供 WebSocket 端点。
//!
//! `providers` 负责启动期把 `apiarist.toml` 的 `[[provider]]` 块加载进模型管理。

use crate::endpoint::{ws_handler, App, AppConfig};
use crate::logging::LogErr;
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::paths;
use crate::permission::Broker;
use crate::state::Store;
use anyhow::{anyhow, Result};
use axum::routing::any;
use axum::Router;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub(crate) mod config_apply;
mod config_flags;
pub(crate) mod providers;
pub(crate) mod reload;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct EndpointInfo {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

pub fn read_endpoint_info() -> Option<EndpointInfo> {
    let raw = std::fs::read_to_string(paths::endpoint_path()).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn write_endpoint_info(info: &EndpointInfo) -> Result<()> {
    let raw = serde_json::to_string_pretty(info)?;
    let path = paths::endpoint_path();
    std::fs::write(&path, raw)?;
    // 文件含握手 token，显式收紧为 0600（NFR-15），不依赖父目录或 umask。
    paths::restrict_file(&path);
    Ok(())
}

/// 端口是否还活着（用来判断旧实例是否仍在运行）。
pub async fn probe_port(port: u16) -> bool {
    tokio::time::timeout(
        std::time::Duration::from_millis(400),
        tokio::net::TcpStream::connect(("127.0.0.1", port)),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false)
}

pub async fn run() -> Result<()> {
    paths::ensure_data_dir()?;

    // 单实例：旧运行信息存在且端口仍可连接 → 拒绝启动
    if let Some(info) = read_endpoint_info() {
        if probe_port(info.port).await {
            return Err(anyhow!(
                "已有内核实例在运行（端口 {}，pid {}）；如需重启请先结束该进程",
                info.port,
                info.pid
            ));
        }
    }

    let store = Arc::new(Store::open(&paths::db_path())?);
    let models = Arc::new(ModelManager::new(store.clone()));
    let token = random_token();
    // 停机信号：除 Ctrl-C / SIGTERM 外，loopback 上的 `kernel/shutdown` 也能触发优雅停机。
    // Windows 上没有 SIGTERM 等价物，视图关窗时靠这条通道让内核走完收尾（删 endpoint.json）。
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    // 配置文件在开放端口**之前**加载：否则客户端可能在端点尚未写入状态库时连上，
    // 看到「无模型端点」的短暂空窗。
    let overrides = match providers::apply_config(&models).await {
        Ok(v) => v,
        Err(e) => {
            log::warn!("配置加载出错: {e}");
            providers::StartOverrides::empty()
        }
    };
    let mcp_configs = overrides.mcp;

    // MCP server 同样在开放端口**之前**连接：单个失败只告警、不阻断启动。
    // 空配置时 registry 为空，工具定义与接入前完全一致（通用档零回归）。
    // 授权记忆随会话落库；跨内核重启续用由 auth.persistGrants 显式 opt-in。
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(McpRegistry::with_store(
        mcp_configs,
        broker.clone(),
        Some(store.clone()),
    ));
    mcp.connect_all().await;

    // 默认项目：空库首次启动即可在这里/编排/会话归属上工作。
    if let Err(e) = store.ensure_default_project() {
        log::warn!("初始化默认项目失败: {e}");
    }
    // 内置行业包：`project/create` 要求必须绑定有效包，空库不先注册就没法建项目。
    if let Err(e) = crate::industry::ensure_builtin_pack(&store) {
        log::warn!("初始化内置行业包失败: {e}");
    }
    // 内置编排 skill：编排工具（orch_create / orch_status / orch_cancel）的使用说明。
    // 落 data_dir 并注册为 builtin 能力（能力中心可查可改）；摘要由 prompt 侧常驻注入。
    if let Err(e) = crate::capability::ensure_orch_capability(&store) {
        log::warn!("初始化内置编排 skill 失败: {e}");
    }
    // 第一方意图识别（ADR 0018）：注册即启用，提示词落 data_dir 可改。
    crate::endpoint::intent::ensure_intent_capability(&store)
        .ignore_with_log("内置意图识别能力初始化");
    // 第一方 worktree 能力位：注册失败不影响内核启动，治理抽屉最多少一张卡片。
    if let Err(e) = crate::worktree::ensure_worktree_capability(&store) {
        log::warn!("初始化 worktree 能力位失败: {e}");
    }
    // 第一方 browser 能力位：卡片说明联网工具分层与引擎启用方式；浏览器工具本体
    // 由 `[browser]` 配置以 MCP 预设注入，两条线独立（见 crate::browser）。
    if let Err(e) = crate::browser::ensure_browser_capability(&store) {
        log::warn!("初始化 browser 能力位失败: {e}");
    }
    // 主会话与编排 worker 共用的执行依赖：端点级缓存等收在这里。
    // 显式配置按端点名键控（用户配的是端点），探测缓存另按模型键控，见 EndpointCache。
    // **必须先于 orch 构造**：worker 的执行依赖就是它，两条路径共用同一份。
    let runtime = crate::agent::AgentRuntime::new(
        store.clone(),
        models.clone(),
        broker.clone(),
        mcp.clone(),
        crate::agent::ProviderOverrides {
            profiles: overrides.profile_overrides,
            windows: overrides.windows,
            visions: overrides.visions,
            model_windows: overrides.model_windows,
            model_visions: overrides.model_visions,
        },
    );
    let orch = crate::orchestrator::Orchestrator::with_workers(store.clone(), runtime.clone());

    let app = Arc::new(App {
        store: store.clone(),
        models: models.clone(),
        config: AppConfig {
            compact_threshold_pct: overrides.compact_threshold_pct.unwrap_or(80),
            ..AppConfig::default()
        },
        token: token.clone(),
        runs: std::sync::Mutex::new(std::collections::HashMap::new()),
        broker: broker.clone(),
        mcp: mcp.clone(),
        shutdown: shutdown_tx,
        runtime: runtime.clone(),
        orch: orch.clone(),
    });

    // 避免和优雅停机抢订阅：先拿一个 clone 给调度器。
    orch.spawn(shutdown_rx.clone());
    // 推送唤醒中继（台账 D9）：消费 wake_outbox 未投递行 → 收件人会话起一轮。
    // 与调度器共用停机信号；orch.autoWake 默认关，关闭时中继空转。
    crate::endpoint::spawn_relay(app.clone(), shutdown_rx.clone());
    // 定时作业自动 tick：与内核共用停机信号；间隔可用环境变量调整。
    crate::schedule::spawn_loop(
        store.clone(),
        shutdown_rx.clone(),
        crate::schedule::interval_from_env(),
    );

    let router = Router::new().route("/ws", any(ws_handler)).with_state(app);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let addr = listener.local_addr()?;
    let info = EndpointInfo {
        port: addr.port(),
        token,
        pid: std::process::id(),
    };
    write_endpoint_info(&info)?;
    // 记录「谁拉起了这个内核」，供下次启动识别强杀残留（NFR-04）。
    // 手动 `apiarist serve` 无 APIARIST_KERNEL_OWNER，记为 external，只复用、不回收。
    let record = crate::runtime::PidRecord::current();
    if let Err(e) = crate::runtime::write(&record) {
        log::warn!("内核 PID 记录写入失败: {e}");
    }

    log::info!("apiarist-core 已启动： ws://127.0.0.1:{}/ws", addr.port());
    log::info!("状态库： {}", paths::db_path().display());
    log::info!("按 Ctrl-C 退出");

    let result = axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal(shutdown_rx))
        .await;
    // 先关 MCP 子进程（关 stdin → 限时等待 → kill），再删运行信息。
    // GUI 关窗路径下 Job Object 也会带走子进程，但显式收尾不依赖 Job 是否生效。
    mcp.shutdown().await;
    // 收尾/通知路径：失败无可补救（对端已断开、文件本就不在），刻意静默。
    let _ = std::fs::remove_file(paths::endpoint_path());
    crate::runtime::remove_if(std::process::id());
    result?;
    Ok(())
}

async fn shutdown_signal(mut shutdown: tokio::sync::watch::Receiver<bool>) {
    let ctrl_c = async {
        // 监听器创建失败就只剩 watch 一条停机通道，这里静默等待即可。
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
        // `kernel/shutdown`：值变化（或发送端意外释放）都视为停机请求
        _ = shutdown.changed() => {}
    }
}

fn random_token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}
