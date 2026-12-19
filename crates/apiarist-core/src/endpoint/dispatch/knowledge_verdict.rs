//! dispatch 分支：knowledge 裁决（verdict/decide、verdict/list）。
//!
//! D-3：`decidedBy` **不从入参读取**——门面固定写 "user"；模型即使在 params
//! 里构造 `decidedBy: "user"` 也没有入口。W1 不走审批（U-4）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;
use crate::knowledge::{EffectiveVerdict, StaleReason, StoredVerdict};

fn stored_label(s: StoredVerdict) -> &'static str {
    match s {
        StoredVerdict::Unverified => "Unverified",
        StoredVerdict::Confirmed => "Confirmed",
        StoredVerdict::Rejected => "Rejected",
        StoredVerdict::Superseded => "Superseded",
    }
}

fn reason_label(r: StaleReason) -> &'static str {
    match r {
        StaleReason::SourceChanged => "source_changed",
        StaleReason::SnapshotRevoked => "snapshot_revoked",
        StaleReason::AssetChanged => "asset_changed",
        StaleReason::AssetGone => "asset_gone",
        StaleReason::EvidenceGone => "evidence_gone",
        StaleReason::SupersedeTargetMissing => "supersede_target_missing",
    }
}

/// effectiveStatus 枚举：PascalCase；stale 原因 snake_case（16 号文 §10.2）。
fn effective_json(ev: &EffectiveVerdict) -> Value {
    match ev {
        EffectiveVerdict::Stored(s) => json!({ "effectiveStatus": stored_label(*s) }),
        EffectiveVerdict::Stale { from, reason } => json!({
            "effectiveStatus": "Stale",
            "from": stored_label(*from),
            "reason": reason_label(*reason),
        }),
    }
}

pub(super) async fn dispatch_knowledge_verdict(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "knowledge/verdict/decide" => {
            let card_id = params.get("cardId").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(project) = params.get("projectId").filter(|v| !v.is_null()) {
                match app.store.get_kn_card(card_id).and_then(|card| match card {
                    Some(c) => app.store.get_kn_snapshot(&c.snapshot_id),
                    None => Ok(None),
                }) {
                    Ok(Some(s)) if project.as_str() == Some(s.project_id.as_str()) => {}
                    Ok(_) => return error_frame(id, "知识卡不存在或不属于该项目"),
                    Err(e) => return error_frame(id, &e.to_string()),
                }
            }
            let status = params.get("status").and_then(|v| v.as_str()).unwrap_or("");
            let evidence_asset = params.get("evidenceAsset").and_then(|v| v.as_str());
            let superseded_by = params.get("supersededBy").and_then(|v| v.as_str());
            let note = params.get("note").and_then(|v| v.as_str());
            match crate::knowledge::decide_verdict(
                &app.store,
                card_id,
                status,
                evidence_asset,
                superseded_by,
                note,
            ) {
                Ok(row) => result_frame(id, json!({ "verdict": row })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/verdict/list" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let spec_id = params.get("specId").and_then(|v| v.as_str());
            match crate::knowledge::list_verdicts(&app.store, &pid, spec_id) {
                Ok(rows) => {
                    let items: Vec<Value> = rows
                        .into_iter()
                        .map(|(row, effective)| {
                            let mut v = json!(row);
                            if let (Value::Object(base), Value::Object(extra)) =
                                (&mut v, &effective_json(&effective))
                            {
                                for (k, val) in extra {
                                    base.insert(k.clone(), val.clone());
                                }
                            }
                            v
                        })
                        .collect();
                    result_frame(
                        id,
                        json!({ "projectId": pid, "specId": spec_id, "items": items }),
                    )
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
