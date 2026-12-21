//! 模型管理：端点配置、凭证存放、清单、切换、连通性校验。
//!
//! 凭证不落明文：API key 存进系统凭据库，状态库只保存引用 id（V0 §3.7）。

use crate::provider::{self, ChatRequest};
use crate::state::{EndpointInput, EndpointRow, Store};
use anyhow::{anyhow, Context, Result};
use std::sync::Arc;

mod routing;

const CREDENTIAL_SERVICE: &str = "apiarist";

pub struct ModelManager {
    store: Arc<Store>,
}

impl ModelManager {
    pub fn new(store: Arc<Store>) -> Self {
        Self { store }
    }

    pub fn list(&self) -> Result<Vec<EndpointRow>> {
        self.store.list_endpoints()
    }

    /// # Errors
    ///
    /// - 端点不存在（`模型端点不存在: {id}`）；
    /// - 底层查询失败。
    pub fn get(&self, id: &str) -> Result<EndpointRow> {
        self.store
            .get_endpoint(id)?
            .ok_or_else(|| anyhow!("模型端点不存在: {id}"))
    }

    /// 新增或更新一个端点。`api_key` 为 None 表示该端点不需要密钥。
    pub fn upsert(
        &self,
        id: &str,
        name: &str,
        base_url: &str,
        api_key: Option<&str>,
        models: &[String],
        make_default: bool,
    ) -> Result<EndpointRow> {
        // 空字符串按「未提供密钥」处理：CLI 上 `--api-key ""` 与不传等价。
        let api_key_ref = match api_key.filter(|s| !s.is_empty()) {
            Some(key) => {
                set_secret(id, key)?;
                Some(id.to_string())
            }
            None => None,
        };
        self.store.upsert_endpoint(EndpointInput {
            id,
            name,
            base_url: base_url.trim_end_matches('/'),
            api_kind: "openai_compatible",
            api_key_ref: api_key_ref.as_deref(),
            models,
            make_default,
        })?;
        self.get(id)
    }

    /// 仅更新端点的模型清单（不动名称 / 密钥 / 默认标记）。
    /// 配置加载与会话预检拉到新清单后走这里，避免重复处理密钥。
    pub fn set_models(&self, id: &str, models: &[String]) -> Result<EndpointRow> {
        let ep = self.get(id)?;
        self.store.upsert_endpoint(EndpointInput {
            id: &ep.id,
            name: &ep.name,
            base_url: &ep.base_url,
            api_kind: &ep.api_kind,
            api_key_ref: ep.api_key_ref.as_deref(),
            models,
            make_default: ep.is_default,
        })?;
        self.get(id)
    }

    pub fn api_key(&self, endpoint: &EndpointRow) -> Result<Option<String>> {
        match &endpoint.api_key_ref {
            None => Ok(None),
            Some(reference) => Ok(Some(get_secret(reference)?)),
        }
    }

    pub fn set_default(&self, id: &str) -> Result<()> {
        self.store.set_default_endpoint(id)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.store.delete_endpoint(id)
    }

    /// 会话级切换模型：校验端点存在、模型在清单内（清单为空时放行，交由服务端裁决）。
    pub fn use_for_session(
        &self,
        session_id: &str,
        endpoint_id: &str,
        model: &str,
    ) -> Result<EndpointRow> {
        let endpoint = self.get(endpoint_id)?;
        if !endpoint.models.is_empty() && !endpoint.models.iter().any(|m| m == model) {
            return Err(anyhow!(
                "模型 {model} 不在端点 {} 的清单内（可用：{}）",
                endpoint.name,
                endpoint.models.join(", ")
            ));
        }
        self.store
            .set_session_model(session_id, endpoint_id, model)?;
        Ok(endpoint)
    }

    /// 连通性校验：优先取服务端模型清单；失败则回退到一次最小 chat 请求。
    pub async fn check(&self, endpoint_id: &str) -> Result<CheckReport> {
        let endpoint = self.get(endpoint_id)?;
        let key = self.api_key(&endpoint)?;
        let mut report = CheckReport {
            endpoint_id: endpoint.id.clone(),
            reachable: false,
            models: Vec::new(),
            detail: String::new(),
        };

        match provider::list_model_descriptors(&endpoint.base_url, key.as_deref()).await {
            Ok(descriptors) => {
                let models: Vec<String> = descriptors.iter().map(|d| d.id.clone()).collect();
                report.reachable = true;
                report.models = models.clone();
                report.detail = format!("连通成功，模型清单 {} 个", models.len());
                if !descriptors.is_empty() {
                    self.reconcile_descriptors(&endpoint.id, &descriptors)?;
                }
                Ok(report)
            }
            Err(list_err) => {
                // 清单不可用时，用配置的默认模型做一次最小探测
                let probe_model = endpoint
                    .models
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "default".to_string());
                let req = ChatRequest {
                    model: probe_model,
                    messages: vec![provider::ChatMessage {
                        role: "user".into(),
                        content: "ping".into(),
                        ..Default::default()
                    }],
                    max_tokens: 8,
                    ..Default::default()
                };
                match provider::stream_chat(&endpoint.base_url, key.as_deref(), &req).await {
                    Ok(_) => {
                        report.reachable = true;
                        report.detail = format!("清单不可用（{list_err}），但最小 chat 请求成功");
                        Ok(report)
                    }
                    Err(chat_err) => Err(anyhow!(
                        "连通性校验失败：清单 {list_err}；chat 探测 {chat_err}"
                    )),
                }
            }
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CheckReport {
    pub endpoint_id: String,
    pub reachable: bool,
    pub models: Vec<String>,
    pub detail: String,
}

fn set_secret(id: &str, secret: &str) -> Result<()> {
    let entry = keyring::Entry::new(CREDENTIAL_SERVICE, id)
        .context("打开系统凭据库失败（凭据库不可用时无法保存密钥）")?;
    entry
        .set_password(secret)
        .context("写入系统凭据库失败（密钥不会落盘到状态库）")?;
    Ok(())
}

fn get_secret(id: &str) -> Result<String> {
    let entry = keyring::Entry::new(CREDENTIAL_SERVICE, id).context("打开系统凭据库失败")?;
    match entry.get_password() {
        Ok(s) => Ok(s),
        Err(keyring::Error::NoEntry) => Ok(String::new()),
        Err(e) => Err(anyhow!("读取系统凭据失败: {e}")),
    }
}
