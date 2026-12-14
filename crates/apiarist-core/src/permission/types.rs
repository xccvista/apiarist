//! 权限：授权凭证与请求负载。

use crate::state::Store;

use serde::{Deserialize, Serialize};

use std::collections::{HashMap, HashSet};

use std::path::PathBuf;

use std::sync::{Arc, Mutex};

use tokio::sync::oneshot;

use super::*;

/// 一次授权批准后写入会话的凭证。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) enum Grant {
    /// 目录外访问：记住的路径前缀（其子树免问）。
    PathPrefix(PathBuf),
    Exec,
    Env,
    /// MCP 工具：只记住**单个** `<server>__<tool>`，绝不按整个 server 记忆。
    /// 外部 server 是独立进程，批准一个工具不代表批准同一 server 的其它工具。
    Mcp(String, String),
}

/// 推给客户端的权限请求。
pub struct PermissionRequest {
    pub id: String,
    pub session_id: String,
    /// "fs" | "exec" | "env" | "mcp"
    pub kind: &'static str,
    /// 一行标题（如「读取工作目录外的文件」）。
    pub summary: String,
    /// 详情（具体路径 / 完整命令 / 变量名）。
    pub detail: String,
    /// AllowSession 将记住的范围说明（路径前缀或类别）。
    pub scope: String,
}

pub(crate) struct Pending {
    pub(crate) tx: oneshot::Sender<Decision>,
    pub(crate) grant: Option<Grant>,
    /// 发起该审批的轮次句柄（C3 轮次围栏）：reply 到达时校验轮次仍活跃，
    /// 失效轮次（已收尾/已取消）的回调直接 block，不得投进已关闭的投递缝。
    pub(crate) turn: TurnHandle,
}

#[derive(Default)]
pub(crate) struct Grants {
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) exec: bool,
    pub(crate) env: bool,
    /// 已按会话记忆的单个 MCP 工具键 (server, tool)。
    pub(crate) mcp: HashSet<(String, String)>,
}

pub struct Broker {
    pub(crate) pending: Mutex<HashMap<String, Pending>>,
    pub(crate) grants: Mutex<HashMap<String, Grants>>,
    /// 权限终态通知的进程内广播总线（WS 连接订阅后转发 `permission/resolved`）。
    /// 形状与编排 outbox 一致：每连接一个接收端，无订阅者时丢弃（事实已落库）。
    pub(crate) out: tokio::sync::broadcast::Sender<String>,
    /// 有 store 时授权记忆同时落库（ADR 0013 D2）；纯内存构造保持测试可用。
    pub(crate) store: Option<Arc<Store>>,
    /// 跨内核重启续用：仅 `auth.persistGrants` 显式开启时为 true。
    pub(crate) cross_restart: bool,
    /// 轮次代际计数（C3 轮次围栏）：每进入一轮 +1，pending 条目记住发起代际。
    pub(crate) turn_generation: std::sync::atomic::AtomicU64,
}

/// 轮次句柄（C3）：`ask` 发起审批时捕获，`reply` 到达时校验同一性。
/// `Drop` 语义挂在句柄上：轮次收尾（drop）即把会话标记为无活跃轮。
#[derive(Clone)]
pub(crate) struct TurnHandle {
    session_id: String,
    generation: u64,
    /// 共享的活跃标记：drop 时清除（幂等，重复 drop 无副作用）。
    active: Arc<ActiveFlag>,
}

/// 活跃标记：`true` = 轮次仍在；drop 置 false。reply 侧只看这个，
/// 不看 generation 数值大小（代际只用于诊断与日志）。
#[derive(Default)]
pub(crate) struct ActiveFlag(std::sync::atomic::AtomicBool);

impl ActiveFlag {
    pub(crate) fn is_active(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Acquire)
    }
}

impl TurnHandle {
    pub(crate) fn new(session_id: String, generation: u64) -> Self {
        Self {
            session_id,
            generation,
            active: Arc::new(ActiveFlag::default()),
        }
    }

    pub(crate) fn session_id(&self) -> &str {
        &self.session_id
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// 轮次是否仍活跃（reply 相位校验的唯一判据）。
    pub(crate) fn is_active(&self) -> bool {
        self.active.is_active()
    }

    /// 轮次收尾：清除活跃标记（幂等）。
    pub(crate) fn close(&self) {
        self.active
            .0
            .store(false, std::sync::atomic::Ordering::Release);
    }

    /// 登记为活跃（`begin` 专用：新句柄默认未激活）。
    pub(crate) fn mark_active(&self) {
        self.active
            .0
            .store(true, std::sync::atomic::Ordering::Release);
    }
}

impl Drop for TurnHandle {
    fn drop(&mut self) {
        self.close();
    }
}
