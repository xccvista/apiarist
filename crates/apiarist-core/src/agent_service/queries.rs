//! 查询类工具：项目、模型、任务状态与结果投影。

use super::error::ServiceError;
use super::input::{deny_extra, opt_str, req_str};
use super::inspect;
use super::service::AgentService;
use serde_json::{json, Map, Value};

impl AgentService {
    pub(super) async fn project_list(&mut self) -> Result<Value, ServiceError> {
        let res = self.rpc("project/list", json!({})).await?;
        let projects: Vec<Value> = res["projects"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter(|p| {
                        p["id"]
                            .as_str()
                            .is_some_and(|id| self.config.project_allowed(id))
                    })
                    .map(inspect::project_view)
                    .collect()
            })
            .unwrap_or_default();
        let active = res["activeProjectId"]
            .as_str()
            .filter(|id| self.config.project_allowed(id));
        Ok(json!({ "projects": projects, "activeProjectId": active }))
    }

    pub(super) async fn models(
        &mut self,
        since_revision: Option<i64>,
    ) -> Result<Value, ServiceError> {
        let params = match since_revision {
            Some(v) => json!({ "sinceRevision": v }),
            None => json!({}),
        };
        let res = self.rpc("_apiarist/model/list", params).await?;
        let roles_res = self.rpc("orchestration/roles/get", json!({})).await?;
        let endpoints = inspect::parse_endpoints(&res);
        let roles = inspect::parse_roles(&roles_res);
        let catalog = super::inspect_catalog::parse_catalog(&res);
        Ok(super::inspect_catalog_view::models_view(
            &endpoints,
            &roles,
            &catalog,
            &self.config.models.local_endpoints,
            &self.config.models.visible_endpoints,
        ))
    }

    pub(super) async fn task_status(
        &mut self,
        args: &Map<String, Value>,
    ) -> Result<Value, ServiceError> {
        deny_extra(args, &["projectId", "workflowId", "taskId"])?;
        let project_id = req_str(args, "projectId")?;
        let workflow_id = opt_str(args, "workflowId")?;
        let task_id = opt_str(args, "taskId")?;
        self.ensure_project(&project_id)?;
        if workflow_id.is_none() && task_id.is_none() {
            return Err(ServiceError::invalid(
                "至少提供 workflowId 或 taskId 之一（不带过滤的全量查询请使用 task_result）",
            ));
        }
        let mut params = json!({ "projectId": project_id });
        if let Some(wid) = &workflow_id {
            self.ensure_workflow_visible(&project_id, wid)?;
            params["scopeId"] = json!(wid);
        }
        let res = self.rpc("orchestration/task/list", params).await?;
        let mut tasks: Vec<Value> = res["tasks"].as_array().cloned().unwrap_or_default();
        if let Some(tid) = &task_id {
            tasks.retain(|t| t["id"].as_str() == Some(tid.as_str()));
            if tasks.is_empty() {
                return Err(ServiceError::not_found(format!("任务不存在: {tid}")));
            }
            self.ensure_workflow_visible(
                &project_id,
                tasks[0]["scope_id"].as_str().unwrap_or_default(),
            )?;
        }
        let workflow = match &workflow_id {
            Some(wid) => Some(self.scope_summary(&project_id, wid).await?),
            None => None,
        };
        let local = &self.config.models.local_endpoints;
        let views: Vec<Value> = tasks
            .iter()
            .map(|t| {
                let mut view = inspect::task_view(t);
                view["metrics"] = inspect::metrics_view(t, local);
                view
            })
            .collect();
        let all_terminal = views
            .iter()
            .all(|v| v["terminal"].as_bool().unwrap_or(false));
        let mut out = json!({
            "projectId": project_id,
            "workflowId": workflow_id,
            "tasks": views,
            "allTerminal": all_terminal,
        });
        if let Some((status, terminal)) = &workflow {
            out["workflowStatus"] = json!(status);
            out["workflowTerminal"] = json!(terminal);
        }
        Ok(out)
    }

    pub(super) async fn task_result(
        &mut self,
        args: &Map<String, Value>,
    ) -> Result<Value, ServiceError> {
        deny_extra(args, &["projectId", "taskId", "workflowId"])?;
        let project_id = req_str(args, "projectId")?;
        let workflow_id = opt_str(args, "workflowId")?;
        let task_id = opt_str(args, "taskId")?;
        self.ensure_project(&project_id)?;
        if workflow_id.is_none() && task_id.is_none() {
            return Err(ServiceError::invalid("需要 taskId 或 workflowId"));
        }
        let mut params = json!({ "projectId": project_id });
        if let Some(wid) = &workflow_id {
            self.ensure_workflow_visible(&project_id, wid)?;
            params["scopeId"] = json!(wid);
        }
        let res = self.rpc("orchestration/task/list", params).await?;
        let mut tasks: Vec<Value> = res["tasks"].as_array().cloned().unwrap_or_default();
        let max_bytes = self.config.policy.max_result_bytes;
        if let Some(tid) = &task_id {
            tasks.retain(|t| t["id"].as_str() == Some(tid.as_str()));
            let task = tasks
                .first()
                .ok_or_else(|| ServiceError::not_found(format!("任务不存在: {tid}")))?;
            self.ensure_workflow_visible(
                &project_id,
                task["scope_id"].as_str().unwrap_or_default(),
            )?;
            let mut view = inspect::task_result_view(task, max_bytes);
            view["metrics"] = inspect::metrics_view(task, &self.config.models.local_endpoints);
            if !view["terminal"].as_bool().unwrap_or(false) {
                view["note"] = json!("任务尚未终态；受理回执不等于完成，请继续轮询 status/result");
            }
            if let Some(wid) = &workflow_id {
                let (status, terminal) = self.scope_summary(&project_id, wid).await?;
                view["workflowStatus"] = json!(status);
                view["workflowTerminal"] = json!(terminal);
            }
            // 附加字段是在裁剪之后加上的，必须对最终对象再复验一次预算。
            return Ok(inspect::clamp_result(view, max_bytes));
        }
        let wid = workflow_id.unwrap_or_default();
        let (status, terminal) = self.scope_summary(&project_id, &wid).await?;
        // 工作流结果整体受同一个上限约束：预算按**最终序列化对象**判定。均分到各任务
        // 只是起点——外层字段、数组逗号与 `per_task` 下限都会让总量超出，所以要迭代收缩，
        // 收缩到下限仍装不下时退化为摘要。
        let count = tasks.len();
        let mut per_task = (max_bytes / count.max(1)).max(256);
        let local = self.config.models.local_endpoints.clone();
        let build = |per_task: usize| -> (Vec<Value>, bool) {
            let results: Vec<Value> = tasks
                .iter()
                .map(|t| {
                    let mut view = inspect::task_result_view(t, per_task);
                    view["metrics"] = inspect::metrics_view(t, &local);
                    view
                })
                .collect();
            let all_terminal = results
                .iter()
                .all(|r| r["terminal"].as_bool().unwrap_or(false));
            (results, all_terminal)
        };
        let (mut results, mut all_terminal) = build(per_task);
        loop {
            let candidate = json!({
                "projectId": project_id,
                "workflowId": wid,
                "workflowStatus": status,
                "workflowTerminal": terminal,
                "allTerminal": all_terminal,
                "results": results,
            });
            if inspect::size_of(&candidate) <= max_bytes || per_task <= 256 {
                break;
            }
            per_task = (per_task * 3 / 4).max(256);
            (results, all_terminal) = build(per_task);
        }
        let mut out = json!({
            "projectId": project_id,
            "workflowId": wid,
            "workflowStatus": status,
            "workflowTerminal": terminal,
            "allTerminal": all_terminal,
            "results": results,
        });
        if inspect::size_of(&out) > max_bytes {
            out["results"] = json!({
                "omitted": true,
                "count": count,
                "note": "结果超出策略上限；请缩小查询范围或到本地 apiarist 查看",
            });
            out["truncated"] = json!(true);
        }
        // 摘要本身仍超限（极小 maxResultBytes 或超长 ID）时退化为固定最小响应。
        if inspect::size_of(&out) > max_bytes {
            out = json!({
                "projectId": project_id,
                "workflowId": wid,
                "truncated": true,
                "results": { "omitted": true, "count": count },
            });
        }
        Ok(out)
    }

    /// 读取编排 scope 状态：返回 `(status, terminal)`；不存在时按 NOT_FOUND。
    pub(super) async fn scope_summary(
        &mut self,
        project_id: &str,
        workflow_id: &str,
    ) -> Result<(String, bool), ServiceError> {
        let res = self
            .rpc(
                "orchestration/scope/list",
                json!({ "projectId": project_id, "includeDeleted": true }),
            )
            .await?;
        let scope = res["scopes"]
            .as_array()
            .and_then(|rows| rows.iter().find(|s| s["id"].as_str() == Some(workflow_id)))
            .ok_or_else(|| ServiceError::not_found(format!("工作流不存在: {workflow_id}")))?;
        let status = scope["status"].as_str().unwrap_or("").to_string();
        let terminal = matches!(status.as_str(), "done" | "failed" | "stopped" | "deleted");
        Ok((status, terminal))
    }
}
