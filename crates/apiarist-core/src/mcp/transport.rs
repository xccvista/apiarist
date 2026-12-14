//! V1 传输：stdio 子进程 + dual-era 生命周期。
//!
//! 规范事实（2026-07-28）：`server/discover` 是 server `MUST`，modern 版无握手、
//! 每请求自带 `_meta`；旧版（≤2025-11-25）仍走 `initialize`。SDK 的
//! `ClientLifecycleMode::Auto` 先发 discover，拿到可识别的 legacy 错误或 10s 无响应
//! 才回退握手，正好对应 ADR 0010 M1 的 dual-era 裁定。
//!
//! SDK 源码未设置 Windows `CREATE_NO_WINDOW`；这里按项目既有做法（见
//! `tools::run_script`）显式补上，避免拉起控制台窗口。

use crate::mcp::config::McpServerConfig;
use anyhow::Result;
use rmcp::model::ProtocolVersion;
use rmcp::transport::{ConfigureCommandExt, TokioChildProcess};
use rmcp::ClientLifecycleMode;

/// 停机时给 SDK 的清理等待上限（其内部会关 stdin → 等退出 → kill）。
pub const SHUTDOWN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

pub fn lifecycle(cfg: &McpServerConfig) -> ClientLifecycleMode {
    match cfg.protocol_version.trim().to_ascii_lowercase().as_str() {
        "" | "auto" => ClientLifecycleMode::Auto {
            preferred_versions: vec![ProtocolVersion::V_2026_07_28],
            legacy_version: Some(ProtocolVersion::V_2025_11_25),
        },
        "2026-07-28" => ClientLifecycleMode::Discover {
            preferred_versions: vec![ProtocolVersion::V_2026_07_28],
        },
        "2025-11-25" => ClientLifecycleMode::Initialize,
        other => {
            log::warn!(
                "MCP server {} 的 protocol_version={other:?} 无法识别，按 auto 处理",
                cfg.name
            );
            ClientLifecycleMode::Auto {
                preferred_versions: vec![ProtocolVersion::V_2026_07_28],
                legacy_version: Some(ProtocolVersion::V_2025_11_25),
            }
        }
    }
}

pub fn child_process(cfg: &McpServerConfig) -> Result<TokioChildProcess> {
    // `validate()` 会在连接前拦住缺 command 的配置，但这里不依赖那个跨函数约定：
    // 缺少 command 时返回错误，而不是在本函数内部 panic。
    let command = cfg
        .command
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("MCP server `{}` 未配置 command", cfg.name))?;
    let mut base = tokio::process::Command::new(command);
    base.args(&cfg.args);
    for (k, v) in cfg.resolved_env() {
        base.env(k, v);
    }
    if let Some(dir) = &cfg.cwd {
        base.current_dir(dir);
    }
    #[cfg(windows)]
    base.creation_flags(0x0800_0000); // CREATE_NO_WINDOW：不弹控制台
                                      // TokioChildProcess 自己接管 stdin/stdout 管道，这里不要覆盖 stdio 设置。
    Ok(TokioChildProcess::new(base.configure(|_| {}))?)
}
