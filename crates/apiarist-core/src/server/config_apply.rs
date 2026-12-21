//! 把已解析的 `ApiaristConfig` 应用到状态库、模型目录与并发规则。
//!
//! 启动与热重载共用这一份实现：启动忽略摘要只取覆盖项；热重载把逐端点摘要与告警
//! 直接返回给 `_apiarist/config/reload`。`mcp`/`browser` 的启动装配仍留在 `providers.rs`。

use crate::catalog::{EndpointGatePolicy, ReconcileOutcome};
use crate::config::{ApiaristConfig, ProviderConfig};
use crate::models::ModelManager;
use crate::provider::{self, ConcurrencyRule};
use anyhow::Result;
use std::collections::HashMap;

use super::config_flags::{apply_endpoint_flags, warn};
use super::providers::StartOverrides;

/// 一次配置应用的结果：显式覆盖项 + 逐端点摘要 + 告警。
pub(crate) struct LoadedConfig {
    pub(crate) overrides: StartOverrides,
    pub(crate) endpoints: Vec<EndpointApplySummary>,
    pub(crate) warnings: Vec<String>,
}

/// 单个端点的应用结果（供热重载 RPC 回报）。
pub(crate) struct EndpointApplySummary {
    pub(crate) endpoint_id: String,
    pub(crate) base_url: String,
    pub(crate) discovered: bool,
    pub(crate) outcome: Option<ReconcileSummary>,
    pub(crate) error: Option<String>,
}

pub(crate) struct ReconcileSummary {
    pub(crate) revision: i64,
    pub(crate) added: Vec<String>,
    pub(crate) retired: Vec<String>,
    pub(crate) changed: Vec<String>,
}

pub(crate) async fn apply_loaded(
    models: &ModelManager,
    cfg: &ApiaristConfig,
) -> Result<LoadedConfig> {
    let mut out = StartOverrides::empty();
    let mut endpoints = Vec::with_capacity(cfg.provider.len());
    let mut warnings = Vec::new();

    for p in &cfg.provider {
        let summary = apply_provider(models, &mut out, p, &mut warnings).await;
        endpoints.push(summary);
    }

    if let Some(default_model) = cfg.default_model.as_deref() {
        if let Err(e) = models.set_default_model(Some(default_model)) {
            warnings.push(format!("默认模型设置失败: {e}"));
        }
        match models.resolve_default(&models.list()?) {
            Ok(_) => log::info!("默认路由模型：{default_model}（配置显式指定）"),
            Err(e) => warn(
                &mut warnings,
                format!("default_model = {default_model} 当前不可用: {e}"),
            ),
        }
    } else if let Err(e) = models.set_default_model(None) {
        warnings.push(format!("默认模型清空失败: {e}"));
    }
    out.compact_threshold_pct = cfg.compact_threshold_pct;
    if let Some(v) = out.compact_threshold_pct {
        log::info!("自动压缩阈值：上下文占用达到模型窗口的 {v}%");
    }
    Ok(LoadedConfig {
        overrides: out,
        endpoints,
        warnings,
    })
}

async fn apply_provider(
    models: &ModelManager,
    out: &mut StartOverrides,
    p: &ProviderConfig,
    warnings: &mut Vec<String>,
) -> EndpointApplySummary {
    let mut summary = EndpointApplySummary {
        endpoint_id: p.name.clone(),
        base_url: p.base_url.clone(),
        discovered: false,
        outcome: None,
        error: None,
    };
    apply_endpoint_flags(out, p, warnings);
    let key = p.resolved_api_key();
    let existing_models = models.get(&p.name).map(|e| e.models).unwrap_or_default();
    // 配置里的 models 只是旧式「初始清单」；active 清单由下面与 /models 的对账决定。
    let initial_models: Vec<String> = if p.models.is_empty() {
        existing_models
    } else {
        p.models.clone()
    };
    if let Err(e) = models.upsert(
        &p.name,
        &p.name,
        &p.base_url,
        key.as_deref(),
        &initial_models,
        p.default,
    ) {
        warn(warnings, format!("配置端点 {} 写入失败: {e}", p.name));
        summary.error = Some(format!("端点写入失败: {e}"));
        return summary;
    }

    // 模型目录：与服务端 /models 对账（配置写没写 models 都要对，部署会变）。
    let fetch = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        provider::list_model_descriptors(&p.base_url, key.as_deref()),
    )
    .await;
    let discovered = match fetch {
        Ok(Ok(list)) if !list.is_empty() => Some(list),
        Ok(Ok(_)) => {
            warn(
                warnings,
                format!(
                    "端点 {} 的 /models 返回空清单；保留现有目录，仅应用显式退役声明",
                    p.name
                ),
            );
            None
        }
        Ok(Err(e)) => {
            warn(
                warnings,
                format!(
                    "端点 {} 拉取 /models 失败（{e}）；保留现有目录，仅应用显式退役声明",
                    p.name
                ),
            );
            None
        }
        Err(_) => {
            warn(
                warnings,
                format!(
                    "端点 {} 拉取 /models 超时（8s）；保留现有目录，仅应用显式退役声明",
                    p.name
                ),
            );
            None
        }
    };
    summary.discovered = discovered.is_some();
    match models.reconcile(&p.name, discovered.as_deref(), &p.model) {
        Ok(outcome) => {
            log_reconcile(&p.name, &outcome);
            summary.outcome = Some(ReconcileSummary {
                revision: outcome.revision,
                added: outcome.added,
                retired: outcome.retired,
                changed: outcome.changed,
            });
        }
        Err(e) => {
            warn(warnings, format!("端点 {} 模型目录对账失败: {e}", p.name));
            summary.error = Some(format!("目录对账失败: {e}"));
        }
    }

    // 并发规则：组名缺省 = 端点 id；每个模型的上限来自 [[provider.model]]。
    let policy = EndpointGatePolicy {
        concurrency_group: p
            .concurrency_group
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&p.name)
            .to_string(),
        exclusive_model: p.exclusive_model.unwrap_or(false),
        default_max_concurrency: p.default_max_concurrency.unwrap_or(1).max(1),
    };
    if let Err(e) = models.set_endpoint_gate_policy(&p.name, &policy) {
        warn(warnings, format!("端点 {} 并发规则写入失败: {e}", p.name));
    }
    let mut model_limits: HashMap<String, usize> = HashMap::new();
    for m in &p.model {
        if let Some(n) = m.max_concurrency {
            model_limits.insert(m.name.trim().to_string(), n.max(1));
        }
    }
    provider::configure_concurrency(
        &p.base_url,
        ConcurrencyRule {
            group: policy.concurrency_group.clone(),
            exclusive_model: policy.exclusive_model,
            default_max_concurrency: policy.default_max_concurrency,
            model_limits,
        },
    );

    if p.default {
        if let Err(e) = models.set_default(&p.name) {
            warn(warnings, format!("默认端点设置失败: {e}"));
        }
    }
    log::info!(
        "端点 {} 已加载: {}（默认={}，并发组={}，互斥={}）",
        p.name,
        p.base_url,
        p.default,
        policy.concurrency_group,
        policy.exclusive_model
    );
    summary
}

fn log_reconcile(endpoint: &str, outcome: &ReconcileOutcome) {
    log::info!(
        "端点 {endpoint} 模型目录对账完成（revision {}）：新增 {}、退役 {}、变更 {}",
        outcome.revision,
        outcome.added.len(),
        outcome.retired.len(),
        outcome.changed.len()
    );
    if !outcome.added.is_empty() {
        log::info!("端点 {endpoint} 新增模型：{}", outcome.added.join(", "));
    }
    if !outcome.retired.is_empty() {
        log::warn!(
            "端点 {endpoint} 模型已下线并从可用清单移除：{}",
            outcome.retired.join(", ")
        );
    }
    if !outcome.changed.is_empty() {
        log::info!(
            "端点 {endpoint} 模型画像/观测更新：{}",
            outcome.changed.join(", ")
        );
    }
}
