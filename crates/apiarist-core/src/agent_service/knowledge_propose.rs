//! 知识候选提交：外部只能写待裁定草稿卡，并按 provenance 做掉电恢复。

use super::error::ServiceError;
use super::idempotency::{request_hash, Begin, JournalRecord};
use super::input::{deny_extra, opt_str, req_request_id, req_str};
use super::knowledge_propose_recover::is_unknown_result;
use super::service::AgentService;
use serde_json::{json, Map, Value};

/// 一次候选提交的全部业务入参（具名结构体，避免恢复与执行两条路径各接一长串位置参数）。
pub(super) struct ProposeDraft<'a> {
    pub project_id: &'a str,
    pub spec_id: &'a str,
    pub request_id: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub snapshot_arg: Option<&'a str>,
}

impl AgentService {
    pub(super) async fn knowledge_propose(
        &mut self,
        args: &Map<String, Value>,
    ) -> Result<Value, ServiceError> {
        deny_extra(
            args,
            &[
                "projectId",
                "specId",
                "requestId",
                "title",
                "body",
                "snapshotId",
            ],
        )?;
        let project_id = req_str(args, "projectId")?;
        let spec_id = req_str(args, "specId")?;
        let request_id = req_request_id(args)?;
        let title = req_str(args, "title")?;
        let body = args
            .get("body")
            .and_then(Value::as_str)
            .ok_or_else(|| ServiceError::invalid("缺少字符串参数: body"))?;
        if body.trim().is_empty() {
            return Err(ServiceError::invalid("body 不能为空"));
        }
        if title.chars().count() > 200 {
            return Err(ServiceError::invalid("title 最多 200 字符"));
        }
        if body.len() > self.config.policy.max_propose_bytes {
            return Err(ServiceError::invalid(format!(
                "body 超过上限 {} 字节",
                self.config.policy.max_propose_bytes
            )));
        }
        self.ensure_project(&project_id)?;
        if !self
            .config
            .knowledge_propose_specs(&project_id)
            .contains(&spec_id.as_str())
        {
            return Err(ServiceError::denied("该需求未向外部调用者开放候选提交"));
        }
        let snapshot_arg = opt_str(args, "snapshotId")?;
        let draft = ProposeDraft {
            project_id: &project_id,
            spec_id: &spec_id,
            request_id: &request_id,
            title: &title,
            body,
            snapshot_arg: snapshot_arg.as_deref(),
        };
        let key = format!(
            "propose\0{}\0{}\0{}",
            self.config.caller_id.trim(),
            project_id,
            request_id
        );
        let body_for_hash = json!({
            "projectId": project_id, "specId": spec_id, "title": title,
            "body": body, "snapshotId": snapshot_arg,
        });
        let hash = request_hash(&body_for_hash);
        let mut record = JournalRecord::new("apiarist_knowledge_propose", &project_id, &hash, None);
        record.caller = self.config.caller_id.trim().to_string();
        let claim = self.journal.try_claim(&key);
        let _guard = match self.begin_journal(&key, record.clone())? {
            Begin::Done(done) => {
                return done
                    .response
                    .ok_or_else(|| ServiceError::new("JOURNAL_ERROR", "幂等日志缺少响应"));
            }
            Begin::Pending(pending) => {
                // 原持有者若仍存活，文件锁在它手里：只能等待，不能去查内核或清理记录。
                let Some(guard) = claim else {
                    return self.await_pending(&key, pending).await;
                };
                // 已拿到该键的操作系统独占锁，说明原持有者已退出（或其他调用尚未开始）；
                // 直接按 provenance 查内核恢复，不再按记录新旧空等。
                let current = self
                    .journal
                    .record(&key)
                    .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))?;
                let Some(current) = current else {
                    return self.await_pending(&key, pending).await;
                };
                if current.is_done() {
                    return current
                        .response
                        .ok_or_else(|| ServiceError::new("JOURNAL_ERROR", "幂等日志缺少响应"));
                }
                // 内核侧可能已经建出候选卡（掉电窗口），按 provenance 找回。
                if let Some(recovered) = self.recover_propose(&draft).await? {
                    let mut done = current.clone();
                    self.journal
                        .complete(&key, &mut done, recovered.clone())
                        .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))?;
                    return Ok(recovered);
                }
                self.journal.abandon(&key);
                match self.begin_journal(&key, record.clone())? {
                    Begin::Fresh => guard,
                    Begin::Done(done) => {
                        return done
                            .response
                            .ok_or_else(|| ServiceError::new("JOURNAL_ERROR", "幂等日志缺少响应"));
                    }
                    Begin::Pending(other) => {
                        drop(guard);
                        return self.await_pending(&key, other).await;
                    }
                }
            }
            Begin::Fresh => match claim {
                Some(guard) => guard,
                None => {
                    return Err(ServiceError::new(
                        "IDEMPOTENCY_IN_PROGRESS",
                        "同一 requestId 的候选提交仍在处理中，请稍后用相同 requestId 重试",
                    )
                    .retryable(true));
                }
            },
        };
        record.task_id = snapshot_arg.clone();
        let result = self.do_propose(&draft).await;
        match result {
            Ok(response) => {
                if let Err(e) = self.journal.complete(&key, &mut record, response.clone()) {
                    return Err(ServiceError::new("JOURNAL_ERROR", e.to_string()));
                }
                Ok(response)
            }
            Err(err) => {
                // 建卡 RPC 若「结果未知」（连接断、超时），内核可能已经落库：
                // 保留 pending 让同键重放走 provenance 恢复，而不是直接放弃后重复建卡。
                if !is_unknown_result(&err) {
                    self.journal.abandon(&key);
                }
                Err(err)
            }
        }
    }

    async fn do_propose(&mut self, draft: &ProposeDraft<'_>) -> Result<Value, ServiceError> {
        let ProposeDraft {
            project_id,
            spec_id,
            request_id,
            title,
            body,
            snapshot_arg,
        } = *draft;
        let list = self
            .rpc("knowledge/snapshot/list", json!({ "specId": spec_id }))
            .await?;
        let snapshots: Vec<Value> = list["snapshots"].as_array().cloned().unwrap_or_default();
        let snapshot_id = match snapshot_arg {
            Some(id) => {
                let found = snapshots.iter().any(|s| {
                    s["id"].as_str() == Some(id) && s["project_id"].as_str() == Some(project_id)
                });
                if !found {
                    return Err(ServiceError::not_found(format!(
                        "快照不存在或不属于该项目/需求: {id}"
                    )));
                }
                id.to_string()
            }
            None => snapshots
                .iter()
                // 同一 spec 可能在不同项目各有快照，必须锁定本项目，否则会选错快照。
                .filter(|s| s["project_id"].as_str() == Some(project_id))
                .max_by_key(|s| s["seq"].as_i64().unwrap_or(0))
                .and_then(|s| s["id"].as_str())
                .map(str::to_string)
                .ok_or_else(|| ServiceError::not_found("该需求尚无快照，无法提交候选"))?,
        };
        let provenance = json!({
            "source": "external-agent",
            "callerId": self.config.caller_id.trim(),
            "requestId": request_id,
        });
        let res = self
            .rpc(
                "knowledge/card/create",
                json!({
                    "projectId": project_id,
                    "snapshotId": snapshot_id,
                    "title": title,
                    "body": body,
                    "status": "draft",
                    "provenance": provenance,
                }),
            )
            .await?;
        let candidate_id = res["card"]["id"].as_str().unwrap_or("").to_string();
        Ok(json!({
            "candidateId": candidate_id,
            "projectId": project_id,
            "specId": spec_id,
            "snapshotId": snapshot_id,
            "status": "draft",
            "requiresReview": true,
            "note": "仅提交草稿候选；已发布结论、快照与裁决未被修改，需用户在本地裁定",
        }))
    }
}
