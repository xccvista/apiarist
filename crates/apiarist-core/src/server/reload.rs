//! `_apiarist/config/reload`：不重启内核，重读 `apiarist.toml` 并应用模型侧配置。
//!
//! 热重载覆盖：`[[provider]]`（端点地址/模型清单/并发与互斥规则/画像覆盖）、
//! `/models` 对账（新增/退役/变更通知）、`default_model`、端点缓存显式覆盖。
//! 启动期专属配置（MCP server、浏览器引擎、`compact_threshold_pct`）不在热重载范围，
//! 响应里的 `restartRequired` 会明确列出。配置文件解析/校验失败时不改动任何运行状态。

use std::path::Path;
use std::sync::Arc;

use anyhow::{bail, Result};
use serde_json::{json, Value};

use crate::config::{self, ApiaristConfig};
use crate::endpoint::App;

use super::config_apply::{self, EndpointApplySummary, LoadedConfig};

/// 按内核既定候选顺序读取最新 `apiarist.toml` 并应用。
pub(crate) async fn reload(app: &Arc<App>) -> Result<Value> {
    let Some((path, cfg)) = config::load()? else {
        bail!(
            "未找到 apiarist.toml（候选：{:?}）；未改动运行状态",
            config::config_candidates()
        );
    };
    reload_from(app, &path, &cfg).await
}

/// 应用一份已解析的配置；抽出来便于测试直接传入临时目录里的配置。
pub(crate) async fn reload_from(
    app: &Arc<App>,
    path: &Path,
    cfg: &ApiaristConfig,
) -> Result<Value> {
    let before = app.store.catalog_revision()?;
    let LoadedConfig {
        overrides,
        endpoints,
        warnings,
    } = config_apply::apply_loaded(&app.models, cfg).await?;
    app.runtime
        .replace_overrides(overrides.into_provider_overrides());
    let revision = app.store.catalog_revision()?;
    let default_route = app
        .models
        .default_route()?
        .map(|(endpoint_id, model)| json!({ "endpointId": endpoint_id, "model": model }));
    Ok(json!({
        "ok": true,
        "path": path.display().to_string(),
        "previousRevision": before,
        "catalogRevision": revision,
        "endpoints": endpoints.iter().map(endpoint_summary_json).collect::<Vec<_>>(),
        "defaultRoute": default_route,
        "warnings": warnings,
        "restartRequired": ["mcp", "browser", "compactThresholdPct"],
    }))
}

fn endpoint_summary_json(summary: &EndpointApplySummary) -> Value {
    let outcome = summary.outcome.as_ref();
    let mut out = json!({
        "endpointId": summary.endpoint_id,
        "baseUrl": summary.base_url,
        "discovered": summary.discovered,
        "revision": outcome.map(|o| o.revision),
        "added": outcome.map(|o| o.added.clone()).unwrap_or_default(),
        "retired": outcome.map(|o| o.retired.clone()).unwrap_or_default(),
        "changed": outcome.map(|o| o.changed.clone()).unwrap_or_default(),
    });
    if let Some(error) = &summary.error {
        out["error"] = json!(error);
    }
    out
}

#[cfg(test)]
#[path = "tests_reload/mod.rs"]
mod tests;
