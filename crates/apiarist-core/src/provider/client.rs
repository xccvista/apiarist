//! provider：HTTP 客户端与模型列表。

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

/// 上游建连超时：只覆盖 TCP/TLS 建连阶段。连不上就是连不上，不值得等。
pub(crate) const UPSTREAM_CONNECT_SECS: u64 = 15;
/// 上游**空闲**超时：两次读到数据之间的上限，每读到一次就重置。
///
/// **为什么不是总时限**：`ClientBuilder::timeout` 是从发起请求算到响应体读完的
/// 总deadline，对 SSE 流式响应是错的工具——它会在生成中途把一条**还活着**的流掐断。
/// 2026-12-08 试点实测：worker 写代码档一轮要产出 32K token、思考强度 xhigh，
/// 3 个 worker 并发时两条任务死在「上游超时（120s 未完成响应）」，而模型侧其实还在写。
/// 挂流由 read_timeout 兜（真 stalls 才会触发）。**任务级不再有整轮总预算**：
/// 2026-12-08 裁定「异常判定看有没有输出，不看有没有跑完」，worker 侧的 600s
/// 总预算与 120s 单次调用超时已随之删除；空转由 `agent::liveness` 的循环输出
/// 判定拦，取消由 `session/cancel` 与看门狗的取消句柄管。
pub(crate) const UPSTREAM_READ_SECS: u64 = 120;

pub(crate) fn build_client() -> Result<reqwest::Client> {
    build_client_with_read_timeout(std::time::Duration::from_secs(UPSTREAM_READ_SECS))
}

/// 构造带指定**读空闲超时**的客户端（读空闲不是总 deadline，每次读到数据重置）。
pub(crate) fn build_client_with_read_timeout(
    read_timeout: std::time::Duration,
) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(UPSTREAM_CONNECT_SECS))
        .read_timeout(read_timeout)
        .build()
        .map_err(|e| anyhow!("构建 HTTP 客户端失败：{e}"))
}

/// `/models` 返回的单个模型描述（观测事实）：只保留与窗口、能力、就绪状态有关
/// 的字段；部署内部信息（显卡、槽位、权重等）不进目录。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelDescriptor {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vision: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calling: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasoning_efforts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}

impl ModelDescriptor {
    /// 仅凭模型名合成（CLI 静态清单或旧库迁移时的兜底描述，元数据留空）。
    pub fn from_id(id: &str) -> Self {
        Self {
            id: id.to_string(),
            ..Self::default()
        }
    }
}

/// 解析 `/models` 的 JSON 响应体。只认 `data[].id` 与通用能力字段，
/// 缺失字段留 `None`（由策展覆盖或端点默认补齐），不猜测。
pub fn parse_model_descriptors(body: &str) -> Result<Vec<ModelDescriptor>> {
    let parsed: serde_json::Value =
        serde_json::from_str(body).map_err(|e| anyhow!("模型清单不是合法 JSON：{e}"))?;
    let arr = parsed
        .get("data")
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(arr.iter().filter_map(descriptor_from_value).collect())
}

fn descriptor_from_value(m: &serde_json::Value) -> Option<ModelDescriptor> {
    let id = m
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();
    let caps = m.get("capabilities");
    let cap_bool = |key: &str| caps.and_then(|c| c.get(key)).and_then(|v| v.as_bool());
    let context_window = m
        .get("max_model_len")
        .and_then(|v| v.as_u64())
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n >= crate::endpoint::context_guard::MIN_WINDOW);
    let reasoning_efforts = caps
        .and_then(|c| c.get("reasoning_efforts"))
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let state = m
        .get("state")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .filter(|s| !s.is_empty());
    Some(ModelDescriptor {
        id,
        context_window,
        vision: cap_bool("image"),
        tool_calling: cap_bool("tools"),
        reasoning: cap_bool("reasoning"),
        reasoning_efforts,
        state,
    })
}

/// 列出服务端模型清单（完整描述）。`/models` 是「当前部署了哪些模型」的事实源。
pub async fn list_model_descriptors(
    base_url: &str,
    api_key: Option<&str>,
) -> Result<Vec<ModelDescriptor>> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let client = build_client()?;
    // 与 stream_chat 共享同一重试预算（A1）：429/5xx/连接抖动在预算内重发。
    let resp = super::retry::send_with_retry(|| {
        let mut req = client.get(&url);
        if let Some(key) = api_key {
            req = req.bearer_auth(key);
        }
        req
    })
    .await?;
    let body = resp.text().await.unwrap_or_default();
    parse_model_descriptors(&body)
}

/// 列出服务端模型清单（只要 id，保留给只需要名称的调用方与旧测试）。
pub async fn list_models(base_url: &str, api_key: Option<&str>) -> Result<Vec<String>> {
    Ok(list_model_descriptors(base_url, api_key)
        .await?
        .into_iter()
        .map(|m| m.id)
        .collect())
}

#[cfg(test)]
#[path = "tests_models.rs"]
mod tests_models;
