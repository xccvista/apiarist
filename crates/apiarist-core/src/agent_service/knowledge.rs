//! 知识投影查询与候选提交：外部只读受控节点、只写待裁定草稿候选。

use super::error::ServiceError;
use super::input::{deny_extra, opt_u64, req_str};
use super::inspect;
use super::service::AgentService;
use serde_json::{json, Map, Value};

impl AgentService {
    pub(super) async fn knowledge_query(
        &mut self,
        args: &Map<String, Value>,
    ) -> Result<Value, ServiceError> {
        deny_extra(args, &["projectId", "specId", "nodeIds", "maxBytes"])?;
        let project_id = req_str(args, "projectId")?;
        let spec_id = req_str(args, "specId")?;
        self.ensure_project(&project_id)?;
        let spec = self
            .config
            .external_spec(&project_id, &spec_id)
            .ok_or_else(|| ServiceError::denied("该需求未向外部调用者开放知识投影"))?
            .clone();
        let allowed: Vec<String> = match args.get("nodeIds") {
            None | Some(Value::Null) => spec.nodes.clone(),
            Some(v) => {
                let items = v
                    .as_array()
                    .ok_or_else(|| ServiceError::invalid("nodeIds 应为字符串数组"))?;
                if items.is_empty() {
                    return Err(ServiceError::invalid("nodeIds 不能为空数组"));
                }
                let mut picked = Vec::new();
                for item in items {
                    let node = item
                        .as_str()
                        .ok_or_else(|| ServiceError::invalid("nodeIds 只能包含字符串"))?;
                    if !spec.allows_node(node) {
                        return Err(ServiceError::denied(format!(
                            "节点未向外部调用者开放: {node}"
                        )));
                    }
                    if !picked.iter().any(|n| n == node) {
                        picked.push(node.to_string());
                    }
                }
                picked
            }
        };
        let cap = self.config.knowledge.max_bytes;
        let max_bytes = match opt_u64(args, "maxBytes")? {
            None => cap,
            Some(n) if (256..=cap as u64).contains(&n) => n as usize,
            Some(_) => {
                return Err(ServiceError::invalid(format!(
                    "maxBytes 超出范围（256–{cap}）"
                )));
            }
        };
        let wrapper = self.fetch_current_catalog(&project_id, &spec_id).await?;
        Ok(inspect::project_catalog(
            &wrapper,
            &project_id,
            &spec_id,
            &allowed,
            max_bytes,
        ))
    }

    /// 读取需求当前已发布目录（含 stamp 与 catalog）。
    pub(super) async fn fetch_current_catalog(
        &mut self,
        project_id: &str,
        spec_id: &str,
    ) -> Result<Value, ServiceError> {
        self.rpc(
            "knowledge/reader/get",
            json!({
                "projectId": project_id,
                "specId": spec_id,
                "request": { "action": "current" },
            }),
        )
        .await
    }
}
