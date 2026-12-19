//! 受控知识授权构造：由本地登记定义 + 当前已发布目录生成内核 `Grant`。

use super::config::KnowledgeGrantDef;
use super::error::ServiceError;
use super::service::AgentService;
use serde_json::{json, Value};
use std::collections::BTreeSet;

impl AgentService {
    /// 由受控授权定义 + 当前已发布目录构造内核 `Grant`（不向外部暴露哈希）。
    pub(super) fn build_scope_grant(
        def: &KnowledgeGrantDef,
        wrapper: &Value,
    ) -> Result<Value, ServiceError> {
        let page = &wrapper["page"];
        if page["state"].as_str() != Some("current") {
            return Err(ServiceError::new(
                "KNOWLEDGE_UNAVAILABLE",
                "需求当前没有已发布知识，无法建立授权",
            ));
        }
        let catalog = &page["catalog"];
        let sentences_map = catalog["sentences"]
            .as_object()
            .ok_or_else(|| ServiceError::new("KNOWLEDGE_UNAVAILABLE", "已发布目录缺少句子集合"))?;
        let nodes = catalog["nodes"]
            .as_object()
            .ok_or_else(|| ServiceError::new("KNOWLEDGE_UNAVAILABLE", "已发布目录缺少节点集合"))?;
        if !nodes.contains_key(&def.primary) {
            return Err(ServiceError::new(
                "KNOWLEDGE_UNAVAILABLE",
                format!("授权主节点不在当前已发布目录中: {}", def.primary),
            ));
        }
        let mut references = BTreeSet::new();
        for r in &def.references {
            if !nodes.contains_key(r) {
                return Err(ServiceError::new(
                    "KNOWLEDGE_UNAVAILABLE",
                    format!("授权引用节点不在当前已发布目录中: {r}"),
                ));
            }
            if r != &def.primary {
                references.insert(r.clone());
            }
        }
        let mut sentences = BTreeSet::new();
        let mut sources = BTreeSet::new();
        for (id, line) in sentences_map {
            let node = line["node"].as_str().unwrap_or("");
            if node != def.primary && !references.contains(node) {
                continue;
            }
            sentences.insert(id.clone());
            if let Some(origins) = line["origins"].as_array() {
                for origin in origins {
                    if let Some(reference) = origin["reference"].as_str() {
                        sources.insert(reference.to_string());
                    }
                }
            }
            if let Some(evidence) = line["proof"]["evidence"].as_str() {
                sources.insert(evidence.to_string());
            }
        }
        if sentences.is_empty() {
            return Err(ServiceError::new(
                "KNOWLEDGE_UNAVAILABLE",
                "授权范围内当前没有已发布句子",
            ));
        }
        let stamp = page["stamp"].clone();
        if stamp["version"].as_str().is_none() || stamp["effective_hash"].as_str().is_none() {
            return Err(ServiceError::new(
                "KNOWLEDGE_UNAVAILABLE",
                "已发布目录缺少版本戳",
            ));
        }
        Ok(json!({
            "specId": def.spec_id,
            "stamp": stamp,
            "primary": def.primary,
            "references": references,
            "sentences": sentences,
            "sources": sources,
            "budgetBytes": def.budget_bytes,
        }))
    }
}
