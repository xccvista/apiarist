//! worker：单次补全调用。

use crate::models::ModelManager;

use crate::provider::{self, ChatMessage, ChatRequest, Delta};

use crate::tool_profile::ToolCallProfile;

use anyhow::{anyhow, Result};

use serde_json::Value;

use super::*;

pub(crate) async fn complete(
    models: &ModelManager,
    endpoint: &crate::state::EndpointRow,
    model: &str,
    messages: Vec<ChatMessage>,
    max_tokens: u32,
    check: Option<&dyn provider::RequestCheck>,
) -> Result<Completion> {
    let api_key = models.api_key(endpoint)?;
    let req = ChatRequest {
        model: model.to_string(),
        messages,
        max_tokens,
        temperature: Some(0.2),
        reasoning_effort: None,
        tools: None,
        profile: ToolCallProfile::Generic,
    };
    let mut rx =
        provider::stream_checked(&endpoint.base_url, api_key.as_deref(), &req, check).await?;
    let mut text = String::new();
    let mut usage = Value::Null;
    let collect = async {
        while let Some(delta) = rx.recv().await {
            match delta? {
                Delta::Content { text: t } => text.push_str(&t),
                Delta::Usage { usage: u } => usage = u,
                Delta::Done => break,
                _ => {}
            }
        }
        Ok::<(), anyhow::Error>(())
    };
    tokio::time::timeout(std::time::Duration::from_secs(120), collect)
        .await
        .map_err(|_| anyhow!("模型调用超时（120s）"))??;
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
