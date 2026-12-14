//! schedule：作业创建与修订绑定。

use crate::audit::{self, AuditEvent};
use crate::state::{ScheduleInput, ScheduleRow, Store};
use anyhow::{anyhow, Result};
use serde_json::json;

use super::*;

/// 新建定时：校验 cron / 行业归属 / 流程声明 → 计算下一次 → 落库 → 审计。
///
/// 比 `Store::create_schedule` 多 `store` 与 `author`、少 `next_run_at`（这里计算），
/// 字段集与 `ScheduleInput` 不重合；调用方只有 3 处且逐项传参可读性足够。
///
/// # Errors
///
/// - `cron` 非法，或在一年内没有可触发时间；
/// - 行业包 / 流程不存在或归属不符（`resolve_pack_rev`）；
/// - 落库 / 审计失败。
#[allow(clippy::too_many_arguments)]
pub fn create(
    store: &Store,
    project_id: &str,
    pack_id: &str,
    flow: &str,
    name: &str,
    cron: &str,
    output: Option<&str>,
    notify_session: Option<&str>,
    author: &str,
) -> Result<ScheduleRow> {
    validate_cron(cron)?;
    let next = next_run(cron, now_ms())?;
    anyhow::ensure!(next.is_some(), "cron 在一年内没有可触发时间；{CRON_HINT}");
    let pack_rev = resolve_pack_rev(store, project_id, pack_id, flow)?;
    let row = store.create_schedule(ScheduleInput {
        project_id,
        pack_id: &pack_rev,
        flow,
        name,
        cron,
        output,
        next_run_at: next,
        // 唤醒收件人 = 建规则的会话（v25，台账 D9b）；无会话语义的调用方传 None。
        notify_session: notify_session.map(str::trim).filter(|s| !s.is_empty()),
    })?;
    let mut ev = AuditEvent::new(None, "schedule.create");
    ev.detail = Some(json!({
        "schedule_id": row.id,
        "project_id": project_id,
        "pack_id": pack_id,
        "pack_rev": pack_rev,
        "flow": flow,
        "cron": cron,
        "next_run_at": next,
        "notify_session": row.notify_session,
        "author": author,
    }));
    audit::record(store, ev);
    Ok(row)
}

/// 校验行业归属并返回创建时应固定的修订标识。
///
/// - 项目已绑定其他行业包：直接拒绝（跨行业拦截，需求 §10.8）。
/// - 已注册行业包：流程必须在该修订中声明，`pack_rev` 固定为修订号（FR-ORCH-20）。
/// - 未注册行业包：保留既有行为（存包 id），供内置包与过渡期使用。
pub(crate) fn resolve_pack_rev(
    store: &Store,
    project_id: &str,
    pack_id: &str,
    flow: &str,
) -> Result<String> {
    let project = store
        .get_project(project_id)?
        .ok_or_else(|| anyhow!("项目不存在: {project_id}"))?;
    if let Some(bound) = project.industry.as_deref() {
        anyhow::ensure!(
            bound == pack_id,
            "该流程属于其他行业：项目绑定 {bound}，不能选择 {pack_id}"
        );
    }
    let Some(pack) = store.get_industry_pack(pack_id)?.filter(|p| !p.deleted) else {
        return Ok(pack_id.to_string());
    };
    let rev = if project.industry.as_deref() == Some(pack_id) {
        project.industry_rev.unwrap_or(pack.rev)
    } else {
        pack.rev
    };
    let Some(revision) = store.get_pack_revision(pack_id, rev)? else {
        return Ok(rev.to_string());
    };
    anyhow::ensure!(
        flow_declared(&revision.data, flow),
        "流程不属于行业包 {pack_id}（rev {rev}）：{flow}"
    );
    Ok(rev.to_string())
}

/// 流程是否在该行业包修订中声明（`flows` 每项为数组，首元素是流程名）。
pub(crate) fn flow_declared(data: &serde_json::Value, flow: &str) -> bool {
    data.get("flows")
        .and_then(|v| v.as_array())
        .map(|items| {
            items.iter().any(|item| {
                item.as_array()
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .is_some_and(|name| name == flow)
            })
        })
        .unwrap_or(false)
}

/// 编辑时按「固定修订」校验流程仍属于该包；无法定位修订时保持兼容（不拦截）。
pub(crate) fn validate_flow_at_revision(
    store: &Store,
    row: &ScheduleRow,
    flow: &str,
) -> Result<()> {
    let Some(pack_id) = row.pack_id.as_deref() else {
        return Ok(());
    };
    let Ok(rev) = row.pack_rev.parse::<i64>() else {
        return Ok(());
    };
    let Some(revision) = store.get_pack_revision(pack_id, rev)? else {
        return Ok(());
    };
    anyhow::ensure!(
        flow_declared(&revision.data, flow),
        "流程不属于行业包 {pack_id}（rev {rev}）：{flow}"
    );
    Ok(())
}

/// 编辑定时：名称 / 流程 / cron / 产出；cron 变化后重算下一次。
///
/// 行业包修订在创建时已固定，编辑不改变 `pack_rev`；流程必须仍属于该修订。
///
/// # Errors
///
/// - `id` 对应的定时不存在；
/// - `name` 或 `flow` 为空；
/// - `cron` 非法或一年内无可触发时间；
/// - `flow` 在该定时的行业修订下不合法（`validate_flow_at_revision`）；
/// - 状态前置条件不满足或落库失败。
pub fn update(
    store: &Store,
    id: &str,
    name: &str,
    flow: &str,
    cron: &str,
    output: Option<&str>,
    author: &str,
) -> Result<ScheduleRow> {
    let row = store
        .get_schedule(id)?
        .ok_or_else(|| anyhow!("定时不存在: {id}"))?;
    anyhow::ensure!(!name.trim().is_empty(), "定时名称不能为空");
    anyhow::ensure!(!flow.trim().is_empty(), "流程不能为空");
    validate_cron(cron)?;
    validate_flow_at_revision(store, &row, flow)?;
    let next = next_run(cron, now_ms())?;
    anyhow::ensure!(next.is_some(), "cron 在一年内没有可触发时间；{CRON_HINT}");
    anyhow::ensure!(
        store.update_schedule(id, name.trim(), flow.trim(), cron, output, next)?,
        "定时不存在: {id}"
    );
    let mut ev = AuditEvent::new(None, "schedule.update");
    ev.detail = Some(json!({
        "schedule_id": id,
        "project_id": row.project_id,
        "pack_id": row.pack_id,
        "pack_rev": row.pack_rev,
        "before": {
            "name": row.name,
            "flow": row.flow,
            "cron": row.cron,
            "output": row.output,
            "next_run_at": row.next_run_at,
        },
        "after": {
            "name": name.trim(),
            "flow": flow.trim(),
            "cron": cron,
            "output": output,
            "next_run_at": next,
        },
        "author": author,
    }));
    audit::record(store, ev);
    store
        .get_schedule(id)?
        .ok_or_else(|| anyhow!("定时不存在: {id}"))
}
