//! industry：lifecycle。

use anyhow::{anyhow, Result};
use serde_json::{json, Value};

use crate::audit::{self, AuditEvent};
use crate::state::{InboxItemInput, PackRevisionRow, Store};

pub fn publish(
    store: &Store,
    pack_id: &str,
    author: &str,
    note: Option<&str>,
) -> Result<PackRevisionRow> {
    let revision = store.publish_pack_draft(pack_id, Some(author), note)?;
    let mut ev = AuditEvent::new(None, "industry.pack.publish");
    ev.detail = Some(json!({
        "pack_id": pack_id,
        "rev": revision.rev,
        "digest": revision.digest,
        "author": author,
    }));
    audit::record(store, ev);
    Ok(revision)
}

pub fn discard(store: &Store, pack_id: &str, author: &str) -> Result<bool> {
    let removed = store.discard_pack_draft(pack_id)?;
    if removed {
        let mut ev = AuditEvent::new(None, "industry.pack.draft.discard");
        ev.detail = Some(json!({ "pack_id": pack_id, "author": author }));
        audit::record(store, ev);
    }
    Ok(removed)
}

/// ADR 0014 D1：行业包被删除 / 解绑 / 切换时，暂停相关项目的定时并写 `notice`。
/// 不自动换包，恢复后也不自动恢复定时。
pub(crate) fn pause_schedules(
    store: &Store,
    project_id: &str,
    cause: &str,
    pack_id: Option<&str>,
    author: &str,
) -> Result<usize> {
    let ids = store.pause_project_schedules(project_id)?;
    if ids.is_empty() {
        return Ok(0);
    }
    store.create_inbox_item(InboxItemInput {
        project_id,
        session_id: None,
        kind: "notice",
        title: &format!("定时已自动暂停：{cause}"),
        reason: Some("行业包变更后不自动换包；请确认后再手动启用定时。"),
        risk: "low",
        payload: Some(&json!({
            "cause": cause,
            "pack_id": pack_id,
            "schedule_ids": ids,
        })),
        source: Some("industry"),
    })?;
    let mut ev = AuditEvent::new(None, "industry.schedule.auto_pause");
    ev.detail = Some(json!({
        "project_id": project_id,
        "pack_id": pack_id,
        "cause": cause,
        "schedule_ids": ids,
        "author": author,
    }));
    audit::record(store, ev);
    Ok(ids.len())
}

pub fn set_deleted(store: &Store, pack_id: &str, deleted: bool, author: &str) -> Result<()> {
    store.set_industry_pack_deleted(pack_id, deleted)?;
    if deleted {
        for project in store
            .list_projects()?
            .into_iter()
            .filter(|p| p.industry.as_deref() == Some(pack_id))
        {
            pause_schedules(store, &project.id, "行业包已软删除", Some(pack_id), author)?;
        }
    }
    let mut ev = AuditEvent::new(
        None,
        if deleted {
            "industry.pack.delete"
        } else {
            "industry.pack.restore"
        },
    );
    ev.detail = Some(json!({ "pack_id": pack_id, "author": author }));
    audit::record(store, ev);
    Ok(())
}

pub fn bind(store: &Store, project_id: &str, pack_id: &str, author: &str) -> Result<()> {
    let before = store.get_project(project_id)?;
    store.bind_project_industry(project_id, pack_id)?;
    let pack = store
        .get_industry_pack(pack_id)?
        .ok_or_else(|| anyhow!("行业包不存在: {pack_id}"))?;
    let mut ev = AuditEvent::new(None, "industry.project.bind");
    ev.detail = Some(json!({
        "project_id": project_id,
        "pack_id": pack_id,
        "rev": pack.rev,
        "author": author,
    }));
    audit::record(store, ev);
    // 切换到另一个行业包：旧定时不自动跟随新包。
    if let Some(old) = before.and_then(|p| p.industry).filter(|old| old != pack_id) {
        pause_schedules(
            store,
            project_id,
            &format!("项目已切换行业包（{old} → {pack_id}）"),
            Some(&old),
            author,
        )?;
    }
    Ok(())
}

/// 项目级「自动跟随行业包修订」开关的 settings 键（默认关，ADR 0014 D1）。
///
/// 放在 `settings` 表而不是新增项目列：开关是项目级配置、无独立生命周期，
/// 也不需要迁移。
pub(crate) fn auto_follow_key(project_id: &str) -> String {
    format!("project.{project_id}.industry.autoFollowRev")
}

/// 项目是否显式开启「自动跟随当前修订」。未写入 = 关闭（默认固定）。
pub fn auto_follow_enabled(store: &Store, project_id: &str) -> Result<bool> {
    Ok(store
        .settings_get(&auto_follow_key(project_id))?
        .and_then(|v| v.as_bool())
        .unwrap_or(false))
}

/// 设置「自动跟随」开关并写审计；`enabled=false` 时恢复为固定修订。
pub fn set_auto_follow(
    store: &Store,
    project_id: &str,
    enabled: bool,
    author: &str,
) -> Result<bool> {
    store
        .get_project(project_id)?
        .ok_or_else(|| anyhow!("项目不存在: {project_id}"))?;
    store.settings_set(&auto_follow_key(project_id), &json!(enabled))?;
    let mut ev = AuditEvent::new(None, "industry.project.auto_follow");
    ev.detail = Some(json!({
        "project_id": project_id,
        "enabled": enabled,
        "author": author,
    }));
    audit::record(store, ev);
    Ok(enabled)
}

pub fn unbind(store: &Store, project_id: &str, author: &str) -> Result<()> {
    let before = store.get_project(project_id)?;
    store.unbind_project_industry(project_id)?;
    let mut ev = AuditEvent::new(None, "industry.project.unbind");
    ev.detail = Some(json!({ "project_id": project_id, "author": author }));
    audit::record(store, ev);
    if let Some(pack_id) = before.and_then(|p| p.industry) {
        pause_schedules(
            store,
            project_id,
            "项目已解绑行业包",
            Some(&pack_id),
            author,
        )?;
    }
    Ok(())
}

/// 生命周期阶段表：每项 { index, name, output, entry }（FR-IND-38）。
pub fn lifecycle_stages(data: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let Some(arr) = data.get("lifecycle").and_then(|v| v.as_array()) else {
        return out;
    };
    for (i, item) in arr.iter().enumerate() {
        let (name, output, entry) = match item {
            Value::Array(a) => (
                a.first().and_then(Value::as_str).unwrap_or("").to_string(),
                a.get(1).and_then(Value::as_str).unwrap_or("").to_string(),
                a.get(2).and_then(Value::as_str).unwrap_or("").to_string(),
            ),
            Value::Object(o) => (
                o.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                o.get("output")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                o.get("entry")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ),
            _ => continue,
        };
        out.push(json!({ "index": i, "name": name, "output": output, "entry": entry }));
    }
    out
}
