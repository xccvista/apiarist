//! worker：单次补全调用。

use crate::models::ModelManager;

use crate::provider::{self, ChatMessage, ChatRequest, Delta};

use crate::tool_profile::ToolCallProfile;

use anyhow::Result;

use serde_json::Value;

use super::*;

/// 单次补全参数：输出预算、采样温度与上游读空闲超时（ADR 0041 D6）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct CompleteOptions {
    pub(crate) max_tokens: u32,
    pub(crate) temperature: Option<f64>,
    pub(crate) read_timeout: std::time::Duration,
}

impl CompleteOptions {
    pub(crate) fn for_call(max_tokens: u32, temperature: Option<f64>) -> Self {
        Self {
            max_tokens,
            temperature,
            read_timeout: std::time::Duration::from_secs(provider::UPSTREAM_READ_SECS),
        }
    }
}

/// 单次非工具补全：**不包外层整轮超时**（判活看有没有输出，活跃流不被总时长掐断）；
/// 完全无输出静默由 reqwest `read_timeout` 按读空闲兜底（每次读到数据重置），
/// 空闲超时经 channel 发送 `Err` 由下方 `delta?` 原样上抛。
pub(crate) async fn complete(
    models: &ModelManager,
    endpoint: &crate::state::EndpointRow,
    model: &str,
    messages: Vec<ChatMessage>,
    opts: CompleteOptions,
    check: Option<&dyn provider::RequestCheck>,
) -> Result<Completion> {
    let api_key = models.api_key(endpoint)?;
    let req = ChatRequest {
        model: model.to_string(),
        messages,
        max_tokens: opts.max_tokens,
        temperature: opts.temperature,
        reasoning_effort: None,
        tools: None,
        profile: ToolCallProfile::Generic,
    };
    let mut rx = provider::stream_checked_with_read_timeout(
        &endpoint.base_url,
        api_key.as_deref(),
        &req,
        check,
        opts.read_timeout,
    )
    .await?;
    let mut text = String::new();
    let mut usage = Value::Null;
    while let Some(delta) = rx.recv().await {
        match delta? {
            Delta::Content { text: t } => text.push_str(&t),
            Delta::Usage { usage: u } => usage = u,
            Delta::Done => break,
            _ => {}
        }
    }
    let text = text.trim().to_string();
    anyhow::ensure!(!text.is_empty(), "模型返回空内容");
    Ok(Completion {
        text,
        usage,
        model: req.model,
        endpoint: endpoint.id.clone(),
        // 单次补全没有隔离工作目录，不产生落盘清单。
        files: Vec::new(),
    })
}
