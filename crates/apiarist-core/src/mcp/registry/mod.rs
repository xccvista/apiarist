//! `McpRegistry`：server 生命周期、工具发现 / 快照、调用分发与停机清理。
//!
//! 接入点严格落在 tools 层：`definitions()` 给 `run_prompt` 拼进 `ChatRequest.tools`，
//! `lookup()` + `call()` 给 `tools::execute` 的未知工具分支；结果仍由 `record_tool_result`
//! 落库、`context::build_messages` 回灌。ACP 通道、`messages` 表、`tool/update` 形状全不动。
//!
//! pin 落库（v15，ADR 0010 M5）：`tools/list` 的名称 + 定义做指纹，变化时撤销该 server
//! 的全部 MCP 授权并要求重新确认。跨内核重启保留指纹，才能发现停机期间的定义漂移。
//!
//! 分文件职责：
//! - `lifecycle` —— 启动连接、启用/停用、reload、停机回收、失败降级；
//! - `discovery` —— 握手 + `tools/list` + 指纹 pin + 定义归一化 + 索引重建；
//! - `query`     —— 只读视图（定义快照 / 查找 / 状态 JSON / 预算提示）；
//! - `call`      —— `tools/call` 协议分发与超时 / 取消。
//!
//! 下面声明的结构体字段保持私有：子模块是本模块的后代，可直接读写这些字段，
//! 因此拆分不需要把任何字段放宽成 `pub(super)`。

mod call;
pub mod deferred;
mod discovery;
mod lease;
mod lifecycle;
mod query;

pub use lease::{LeaseGuard, LeaseRegistry, ServerPhase};

use crate::mcp::config::McpServerConfig;
use crate::permission::Broker;
use crate::state::Store;
use rmcp::service::RunningService;
use rmcp::RoleClient;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};
use tokio::sync::Mutex as AsyncMutex;

type Client = RunningService<RoleClient, ()>;

/// 一次 MCP 工具调用所需的定位信息（不含参数，参数由模型给出）。
#[derive(Clone, Debug)]
pub struct McpToolRef {
    pub full_name: String,
    pub server: String,
    pub tool: String,
    pub timeout_secs: u64,
}

#[derive(Clone, Debug)]
struct ServerStatus {
    name: String,
    transport: String,
    enabled: bool,
    status: String,
    era: String,
    version: String,
    tool_count: usize,
    excluded: Vec<String>,
    note: String,
}

impl ServerStatus {
    fn to_value(&self) -> Value {
        json!({
            "name": self.name,
            "transport": self.transport,
            "enabled": self.enabled,
            "status": self.status,
            "era": self.era,
            "version": self.version,
            "toolCount": self.tool_count,
            "excluded": self.excluded,
            "note": self.note,
        })
    }
}

struct Slot {
    cfg: McpServerConfig,
    valid: bool,
    problem: String,
    enabled: AtomicBool,
    client: AsyncMutex<Option<Client>>,
}

#[derive(Default)]
struct RegistryState {
    /// server id → 已放行的工具（顺序确定，利于 prompt cache）。
    by_server: HashMap<String, Vec<(McpToolRef, Value)>>,
    definitions: Vec<Value>,
    lookup: HashMap<String, McpToolRef>,
    statuses: Vec<ServerStatus>,
    pins: HashMap<String, String>,
}

pub struct McpRegistry {
    slots: Vec<Slot>,
    state: RwLock<RegistryState>,
    /// 能力租约（C1）：generation 计数 + 在租轮次。注册表内容变更推进代际，
    /// in-flight 轮持旧快照跑完（「本轮所见即本轮所用」）。
    leases: std::sync::Mutex<LeaseRegistry>,
    broker: Arc<Broker>,
    store: Option<Arc<Store>>,
}

impl McpRegistry {
    pub fn new(configs: Vec<McpServerConfig>, broker: Arc<Broker>) -> Self {
        Self::with_store(configs, broker, None)
    }

    /// 内核启动路径：携带状态库，pin 跨重启恢复与持久化。
    pub fn with_store(
        configs: Vec<McpServerConfig>,
        broker: Arc<Broker>,
        store: Option<Arc<Store>>,
    ) -> Self {
        let mut slots = Vec::new();
        let mut statuses = Vec::new();
        for cfg in configs {
            let (valid, problem) = match cfg.validate() {
                Ok(()) => (true, String::new()),
                Err(e) => {
                    log::warn!("MCP server 配置无效：{e}");
                    (false, e.to_string())
                }
            };
            let enabled = cfg.enabled && valid;
            statuses.push(ServerStatus {
                name: cfg.name.clone(),
                transport: cfg.transport.clone(),
                enabled,
                status: if !valid {
                    "invalid".into()
                } else if !cfg.enabled {
                    "disabled".into()
                } else {
                    "pending".into()
                },
                era: "unknown".into(),
                version: String::new(),
                tool_count: 0,
                excluded: Vec::new(),
                note: problem.clone(),
            });
            slots.push(Slot {
                cfg,
                valid,
                problem,
                enabled: AtomicBool::new(enabled),
                client: AsyncMutex::new(None),
            });
        }
        // 启动时把库里的 pin 恢复进内存镜像；纯内存构造（测试）保持空。
        let mut pins = HashMap::new();
        if let Some(store) = &store {
            for slot in &slots {
                if let Ok(Some(pin)) = store.mcp_pin_get(&slot.cfg.name) {
                    pins.insert(slot.cfg.name.clone(), pin);
                }
            }
        }
        Self {
            slots,
            state: RwLock::new(RegistryState {
                statuses,
                pins,
                ..Default::default()
            }),
            leases: std::sync::Mutex::new(LeaseRegistry::new()),
            broker,
            store,
        }
    }

    /// 能力租约（C1）：拍快照前登记在租，返回绑定的代际号。
    /// 轮次结束（含异常路径）须 [`McpRegistry::release_lease`] 归还——
    /// 对应 mcode 的同步临界区快照 + `finally` 释放。
    pub fn acquire_lease(&self) -> u64 {
        use crate::sync_ext::MutexExt;
        self.leases.lock_recover().acquire()
    }

    /// 归还租约（drop 语义的显式形态）。`generation` 取 [`McpRegistry::acquire_lease`] 返回值。
    pub fn release_lease(&self, generation: u64) {
        use crate::sync_ext::MutexExt;
        self.leases.lock_recover().release(generation);
    }

    /// 当前代际（诊断与测试用）。
    pub fn lease_generation(&self) -> u64 {
        use crate::sync_ext::MutexExt;
        self.leases.lock_recover().generation()
    }

    /// 在租轮次总数（诊断用：热更新后应能看到退役代际的残留租约）。
    pub fn active_leases(&self) -> u64 {
        use crate::sync_ext::MutexExt;
        self.leases.lock_recover().active_leases()
    }

    /// 注册表内容变更（供集成测试与未来扩展点使用）：推进能力租约代际。
    /// 生产路径的推进在 `discovery::apply_tools` / `lifecycle` 降级与停用分支。
    pub fn advance_leases(&self) {
        use crate::sync_ext::MutexExt;
        self.leases.lock_recover().advance();
    }
}
