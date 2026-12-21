//! 上下文窗口解析：显式配置（模型级 → 端点级）→ 进程缓存 → `/props` 探测 → 兜底。
//!
//! 显式配置与探测结果都**按 `(端点, 模型)` 隔离**（模型目录 ADR 0040）：同端点混挂
//! 不同窗口的模型（如 262144 与 1048576）不能再共用一份端点级缓存。每模型每进程只
//! 探测一次并连来源一起缓存（重启重新探测）。探测请求**必须带 `model`**：多模型网关
//! 不带 model 会直接 400，探测落空只能退回兜底窗口，占用率被放大几十倍、每轮假触发
//! 压缩。

use serde_json::Value;

use crate::agent::AgentRuntime;

/// 既探测不到也不配置时的兜底窗口。取保守的小值：宁可提前压缩，也不要越界报错。
pub(crate) const FALLBACK_WINDOW: u32 = 8192;

/// 合理窗口的下限。低于它的配置值/探测值一律不当真——小窗口只会让每轮都触发压缩，
/// 更像配置写错了，不如回到探测/兜底路径。
pub(crate) const MIN_WINDOW: u32 = 1024;

/// 解析该端点上该模型的上下文窗口：显式配置 → 进程内缓存 → `/props` 探测 → 兜底。
/// 返回值第二位是来源标注，供 JSON 与日志说明这个数字从哪来。
///
/// `model` 透传给 `/props` 探测：多模型网关（radiance / Strata 系）不带 model 会直接
/// 400，探测落空只能退回兜底窗口——占用率被放大几十倍、每轮假触发压缩。与
/// [`detect`](crate::tool_profile::detect) 的能力探测同一教训。
pub(crate) async fn resolve_window(
    runtime: &AgentRuntime,
    endpoint_id: &str,
    model: Option<&str>,
    base_url: &str,
    api_key: Option<&str>,
) -> (u32, &'static str) {
    if let Some(v) = runtime.endpoints.cached_window(endpoint_id, model) {
        return v;
    }
    let resolved = match probe_window_tokens(base_url, model, api_key).await {
        Some(v) => (v, "props 探测"),
        None => (FALLBACK_WINDOW, "兜底默认"),
    };
    runtime
        .endpoints
        .remember_window(endpoint_id, model, resolved);
    resolved
}

/// 从 `{root}/props` 读上下文窗口（llama.cpp / Strata 系）。
/// 这不是 OpenAI 标准端点：非 2xx / 超时 / 非 JSON / 缺字段一律 `None`，安静降级。
///
/// `model` 用于多模型部署：网关在请求未带 `model` 时直接 400，带上才能拿到对应模型的
/// `props`；单模型端点带上也无副作用（与 [`detect`](crate::tool_profile::detect) 同口径）。
pub(super) async fn probe_window_tokens(
    base_url: &str,
    model: Option<&str>,
    api_key: Option<&str>,
) -> Option<u32> {
    let trimmed = base_url.trim_end_matches('/');
    let root = trimmed.strip_suffix("/v1").unwrap_or(trimmed);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
        .ok()?;
    let mut req = client.get(format!("{root}/props"));
    if let Some(m) = model.filter(|s| !s.trim().is_empty()) {
        req = req.query(&[("model", m.trim())]);
    }
    if let Some(k) = api_key.filter(|s| !s.is_empty()) {
        req = req.bearer_auth(k);
    }
    let resp = tokio::time::timeout(std::time::Duration::from_secs(2), req.send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let v: Value = resp.json::<Value>().await.ok()?;
    let picked = v
        .pointer("/default_generation_settings/n_ctx")
        .or_else(|| v.get("n_ctx"))
        .and_then(Value::as_u64)?;
    // 0 与明显不合理的值不当成有效窗口，交给兜底而不是算出 100% 占用
    u32::try_from(picked).ok().filter(|n| *n >= MIN_WINDOW)
}

/// `check_context` 用：已解析到的窗口（配置或缓存）。这里**不主动探测**——探测是异步
/// IO，不该塞进 `session/new` 的同步路径；没探测到就报「未探测」，由轮前闸门补齐。
pub(crate) fn cached_window(
    runtime: &AgentRuntime,
    endpoint_id: &str,
    model: Option<&str>,
) -> Option<(u32, &'static str)> {
    runtime.endpoints.cached_window(endpoint_id, model)
}
