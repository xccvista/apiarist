//! 知识候选的掉电恢复：按 provenance 在快照全部卡片中查找（覆盖 finalized 等全部状态）。

use super::error::ServiceError;
use super::knowledge_propose::ProposeDraft;
use super::service::AgentService;
use serde_json::{json, Value};

impl AgentService {
    /// 掉电窗口恢复：按 provenance（callerId + requestId）在项目全部快照的卡片里找回。
    ///
    /// 只有标题、正文、项目、需求全部一致才认；否则视为不同请求，交给调用方换 requestId。
    /// **不能**走 `knowledge/pending/list`：它对未定稿清单有 `status != 'finalized'` 过滤，
    /// 候选被本地用户定稿后就查不到了，会重复建卡。这里按快照逐个读取全部卡片
    /// （`knowledge/snapshot/get` 返回快照下所有状态的卡片），再核对 provenance。
    pub(super) async fn recover_propose(
        &mut self,
        draft: &ProposeDraft<'_>,
    ) -> Result<Option<Value>, ServiceError> {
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
        // 显式指定 snapshotId 时只在该快照内恢复：同一个 requestId 可能在别的快照留下过
        // 相同标题正文的卡，跨快照匹配会认错候选。
        let snapshot_ids: Vec<String> = list["snapshots"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter(|s| s["project_id"].as_str() == Some(project_id))
                    .filter(|s| snapshot_arg.is_none_or(|want| s["id"].as_str() == Some(want)))
                    .filter_map(|s| s["id"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let caller = self.config.caller_id.trim().to_string();
        let mut hits: Vec<Value> = Vec::new();
        for snapshot_id in snapshot_ids {
            let got = self
                .rpc(
                    "knowledge/snapshot/get",
                    json!({ "snapshotId": snapshot_id }),
                )
                .await?;
            let matched: Vec<Value> = got["cards"]
                .as_array()
                .map(|cards| {
                    cards
                        .iter()
                        .filter(|card| {
                            let prov = &card["provenance"];
                            prov["source"].as_str() == Some("external-agent")
                                && prov["requestId"].as_str() == Some(request_id)
                                && prov["callerId"].as_str() == Some(caller.as_str())
                                && card["title"].as_str() == Some(title)
                                && card["body"].as_str() == Some(body)
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            hits.extend(matched);
        }
        match hits.len() {
            0 => Ok(None),
            1 => {
                let card = &hits[0];
                Ok(Some(json!({
                    "candidateId": card["id"],
                    "projectId": project_id,
                    "specId": spec_id,
                    "snapshotId": card["snapshot_id"],
                    "status": card["status"],
                    "requiresReview": json!(card["status"].as_str() == Some("draft")),
                    "recovered": true,
                    "note": "已从内核既有候选卡恢复回执（未重复建卡）；候选可能已被本地用户裁定，仍需以本地结论为准",
                })))
            }
            // 多张卡都满足同一 provenance 与正文：无法判断哪张才是原候选，不能静默取第一张。
            _ => Err(ServiceError::new(
                "CONFLICT",
                "同一 requestId 在内核匹配到多张候选卡，无法确定原候选；请人工核对",
            )),
        }
    }
}

/// 结果未知（内核可能已经执行）的错误：不能当作「没执行」处理。
pub(super) fn is_unknown_result(err: &ServiceError) -> bool {
    matches!(err.code, "KERNEL_UNAVAILABLE" | "KERNEL_ERROR")
}
