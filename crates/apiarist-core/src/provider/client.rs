//! provider：HTTP 客户端与模型列表。

use anyhow::{anyhow, Result};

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
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(UPSTREAM_CONNECT_SECS))
        .read_timeout(std::time::Duration::from_secs(UPSTREAM_READ_SECS))
        .build()
        .map_err(|e| anyhow!("构建 HTTP 客户端失败：{e}"))
}

/// 列出服务端模型清单。
pub async fn list_models(base_url: &str, api_key: Option<&str>) -> Result<Vec<String>> {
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
    let parsed: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| anyhow!("模型清单不是合法 JSON：{e}"))?;
    let models = parsed
        .get("data")
        .and_then(|d| d.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("id").and_then(|i| i.as_str()).map(|s| s.to_string()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(models)
}
