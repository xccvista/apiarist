//! 审批：发起审批请求。

use crate::audit::{self, AuditEvent};

use crate::state::{InboxItemInput, InboxItemRow, Store};

use anyhow::{Context, Result};

use serde_json::json;

use super::*;

// ---------- 申请阶段（只登记，不执行） ----------

/// 申请归档项目：只登记高风险收件箱条目。
pub fn request_project_archive(store: &Store, project_id: &str) -> Result<InboxItemRow> {
    anyhow::ensure!(project_id != "default", "默认项目不可归档");
    let project = store
        .get_project(project_id)?
        .with_context(|| format!("项目不存在: {project_id}"))?;
    anyhow::ensure!(project.status != "archived", "项目已归档: {project_id}");
    if let Some(item) = find_pending(store, project_id, "project.archive", project_id)? {
        return Ok(item);
    }
    let item = store.create_inbox_item(InboxItemInput {
        project_id,
        session_id: None,
        kind: "risk",
        title: &format!("申请归档项目：{}", project.name),
        reason: Some("归档后停止新建会话与定时；批准前不改项目状态"),
        risk: "high",
        payload: Some(&json!({
            "action": "project.archive",
            "projectId": project.id,
            "projectName": project.name,
        })),
        source: Some("project.archive"),
    })?;
    let mut ev = AuditEvent::new(None, "project.archive.request");
    ev.detail = Some(json!({
        "project_id": project.id,
        "inbox_item_id": item.id,
    }));
    audit::record(store, ev);
    Ok(item)
}

/// 申请删除定时：只登记，不删除。
pub fn request_schedule_delete(store: &Store, schedule_id: &str) -> Result<InboxItemRow> {
    let row = store
        .get_schedule(schedule_id)?
        .with_context(|| format!("定时不存在: {schedule_id}"))?;
    if let Some(item) = find_pending(store, &row.project_id, "schedule.delete", schedule_id)? {
        return Ok(item);
    }
    let item = store.create_inbox_item(InboxItemInput {
        project_id: &row.project_id,
        session_id: None,
        kind: "risk",
        title: &format!("申请删除定时：{}", row.name),
        reason: Some("删除后无法恢复；批准前定时保持原状"),
        risk: "high",
        payload: Some(&json!({
            "action": "schedule.delete",
            "scheduleId": row.id,
            "scheduleName": row.name,
            "projectId": row.project_id,
        })),
        source: Some("schedule.delete"),
    })?;
    let mut ev = AuditEvent::new(None, "schedule.delete.request");
    ev.detail = Some(json!({
        "schedule_id": row.id,
        "project_id": row.project_id,
        "inbox_item_id": item.id,
    }));
    audit::record(store, ev);
    Ok(item)
}

/// 申请停用定时：只登记，不改 `enabled`。
pub fn request_schedule_disable(store: &Store, schedule_id: &str) -> Result<InboxItemRow> {
    let row = store
        .get_schedule(schedule_id)?
        .with_context(|| format!("定时不存在: {schedule_id}"))?;
    if let Some(item) = find_pending(store, &row.project_id, "schedule.disable", schedule_id)? {
        return Ok(item);
    }
    let item = store.create_inbox_item(InboxItemInput {
        project_id: &row.project_id,
        session_id: None,
        kind: "risk",
        title: &format!("申请停用定时：{}", row.name),
        reason: Some("停用后不再自动触发；批准前保持启用"),
        risk: "medium",
        payload: Some(&json!({
            "action": "schedule.disable",
            "scheduleId": row.id,
            "scheduleName": row.name,
            "projectId": row.project_id,
        })),
        source: Some("schedule.disable"),
    })?;
    let mut ev = AuditEvent::new(None, "schedule.disable.request");
    ev.detail = Some(json!({
        "schedule_id": row.id,
        "project_id": row.project_id,
        "inbox_item_id": item.id,
    }));
    audit::record(store, ev);
    Ok(item)
}

/// 申请人工批准检查工具：只登记风险项，不写草稿（FR-IND-29）。
pub fn request_checker_approve(
    store: &Store,
    project_id: &str,
    pack_id: &str,
    tool_id: &str,
) -> Result<InboxItemRow> {
    let project = store
        .get_project(project_id)?
        .with_context(|| format!("项目不存在: {project_id}"))?;
    anyhow::ensure!(
        project.industry.as_deref() == Some(pack_id),
        "行业包 {pack_id} 未绑定到项目 {project_id}"
    );
    let checker_key = format!("{pack_id}/{tool_id}");
    if let Some(item) = find_pending(store, project_id, "industry.checker.approve", &checker_key)? {
        return Ok(item);
    }
    let item = store.create_inbox_item(InboxItemInput {
        project_id,
        session_id: None,
        kind: "risk",
        title: &format!("申请批准检查工具：{tool_id}"),
        reason: Some("模型只生成工具草案；沙箱试跑通过后由人批准"),
        risk: "high",
        payload: Some(&json!({
            "action": "industry.checker.approve",
            "checkerKey": checker_key,
            "packId": pack_id,
            "toolId": tool_id,
            "projectId": project_id,
        })),
        source: Some("industry.checker.approve"),
    })?;
    let mut ev = AuditEvent::new(None, "industry.checker.request");
    ev.detail = Some(json!({
        "project_id": project_id,
        "pack_id": pack_id,
        "tool_id": tool_id,
        "inbox_item_id": item.id,
    }));
    audit::record(store, ev);
    Ok(item)
}
