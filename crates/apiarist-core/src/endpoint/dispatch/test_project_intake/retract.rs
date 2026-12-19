//! dispatch 测试：待复核历史撤回 RPC。
#![cfg(test)]

use super::*;
use serde_json::json;

#[tokio::test]
async fn retract_rpc_removes_pending_entry_and_keeps_audit_row() {
    let f = fixture("MARKER_RPC_RETRACT");
    let preview = Preview::analyze_scope(&f.root, &[], true).unwrap();
    let retained = call(
        &f,
        "project/intake/retain",
        json!({
            "projectId": f.project,
            "root": preview.root(),
            "selectedHistory": history_claims(&preview, &[1]),
        }),
    );
    assert!(retained.get("error").is_none(), "{retained}");
    let id = retained["result"]["entries"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let out = call(
        &f,
        "project/intake/retract",
        json!({ "projectId": f.project, "ids": [id] }),
    );

    assert!(out.get("error").is_none(), "{out}");
    assert_eq!(out["result"]["retracted"][0], id.as_str());
    assert!(out["result"]["pendingHistory"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(count(&f, "kn_project_history"), 1, "row kept for audit");
    let status = call(
        &f,
        "project/intake/status",
        json!({ "projectId": f.project }),
    );
    assert!(status["result"]["pendingHistory"]
        .as_array()
        .unwrap()
        .is_empty());
    let other = call(
        &f,
        "project/intake/status",
        json!({ "projectId": "default" }),
    );
    assert!(
        other["result"]["pendingHistory"]
            .as_array()
            .unwrap()
            .is_empty(),
        "retracting in one project leaves other projects untouched: {other}"
    );

    let again = call(
        &f,
        "project/intake/retract",
        json!({ "projectId": f.project, "ids": [id] }),
    );
    assert!(again.get("error").is_none(), "idempotent retract: {again}");
    assert!(
        again["result"]["retracted"].as_array().unwrap().is_empty(),
        "already retracted id is not reported as newly retracted: {again}"
    );
    assert_eq!(count(&f, "kn_project_history"), 1);

    let restored = call(
        &f,
        "project/intake/retain",
        json!({
            "projectId": f.project,
            "root": preview.root(),
            "selectedHistory": history_claims(&preview, &[1]),
        }),
    );
    assert!(restored.get("error").is_none(), "{restored}");
    assert_eq!(
        restored["result"]["entries"][0]["id"],
        id.as_str(),
        "re-retaining same commit reuses the row"
    );
    let after = call(
        &f,
        "project/intake/status",
        json!({ "projectId": f.project }),
    );
    assert_eq!(
        after["result"]["pendingHistory"].as_array().unwrap().len(),
        1
    );
}

#[tokio::test]
async fn retract_rpc_rejects_empty_duplicate_and_oversized_lists() {
    let f = fixture("MARKER_RPC_RETRACT_BOUNDS");
    let preview = Preview::analyze_scope(&f.root, &[], true).unwrap();
    let retained = call(
        &f,
        "project/intake/retain",
        json!({
            "projectId": f.project,
            "root": preview.root(),
            "selectedHistory": history_claims(&preview, &[1]),
        }),
    );
    let id = retained["result"]["entries"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let empty = call(
        &f,
        "project/intake/retract",
        json!({ "projectId": f.project, "ids": [] }),
    );
    assert!(
        empty["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("请选择要撤回的待复核历史"),
        "{empty}"
    );
    let duplicate = call(
        &f,
        "project/intake/retract",
        json!({ "projectId": f.project, "ids": [id, id] }),
    );
    assert!(
        duplicate["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("重复的待复核记录编号"),
        "{duplicate}"
    );
    let oversized: Vec<&str> = (0..33).map(|_| id.as_str()).collect();
    let too_many = call(
        &f,
        "project/intake/retract",
        json!({ "projectId": f.project, "ids": oversized }),
    );
    assert!(
        too_many["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("一次最多撤回 32 条"),
        "{too_many}"
    );

    let status = call(
        &f,
        "project/intake/status",
        json!({ "projectId": f.project }),
    );
    assert_eq!(
        status["result"]["pendingHistory"].as_array().unwrap().len(),
        1,
        "rejected requests leave the entry pending"
    );
}

#[tokio::test]
async fn retract_rpc_rejects_foreign_unknown_and_malformed_requests() {
    let f = fixture("MARKER_RPC_RETRACT_BAD");
    let preview = Preview::analyze_scope(&f.root, &[], true).unwrap();
    let retained = call(
        &f,
        "project/intake/retain",
        json!({
            "projectId": f.project,
            "root": preview.root(),
            "selectedHistory": history_claims(&preview, &[1]),
        }),
    );
    let id = retained["result"]["entries"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let foreign = call(
        &f,
        "project/intake/retract",
        json!({ "projectId": "default", "ids": [id] }),
    );
    assert!(
        foreign["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("待复核记录不存在"),
        "another project must not retract this entry: {foreign}"
    );
    let unknown = call(
        &f,
        "project/intake/retract",
        json!({ "projectId": f.project, "ids": ["no-such-entry"] }),
    );
    assert!(
        unknown["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("待复核记录不存在"),
        "{unknown}"
    );
    let unknown_field = call(
        &f,
        "project/intake/retract",
        json!({ "projectId": f.project, "ids": [id], "extra": true }),
    );
    assert!(
        unknown_field["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("项目接入请求参数无效"),
        "{unknown_field}"
    );
    let pending = call(
        &f,
        "project/intake/status",
        json!({ "projectId": f.project }),
    );
    let pending = pending["result"]["pendingHistory"].as_array().unwrap();
    assert_eq!(pending.len(), 1, "rejected retractions leave the entry");
    assert_eq!(pending[0]["id"], id.as_str());
}
