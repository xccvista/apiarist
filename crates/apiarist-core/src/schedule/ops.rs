//! schedule：启停、删除与立即执行。

use crate::logging::LogErr;

use crate::audit::{self, AuditEvent};
use crate::state::{ScheduleRow, ScopeInput, Store, TaskInput};
use anyhow::{anyhow, Result};
use serde_json::json;

use super::*;

pub fn toggle(store: &Store, id: &str, enabled: bool, author: &str) -> Result<ScheduleRow> {
    let row = store
        .get_schedule(id)?
        .ok_or_else(|| anyhow!("定时不存在: {id}"))?;
    let next = if enabled {
        next_run(&row.cron, now_ms())?
    } else {
        row.next_run_at
    };
    store.set_schedule_enabled(id, enabled, next)?;
    let mut ev = AuditEvent::new(None, "schedule.toggle");
    ev.detail = Some(json!({ "schedule_id": id, "enabled": enabled, "author": author }));
    audit::record(store, ev);
    store
        .get_schedule(id)?
        .ok_or_else(|| anyhow!("定时不存在: {id}"))
}

pub fn delete(store: &Store, id: &str, author: &str) -> Result<bool> {
    let removed = store.delete_schedule(id)?;
    if removed {
        let mut ev = AuditEvent::new(None, "schedule.delete");
        ev.detail = Some(json!({ "schedule_id": id, "author": author }));
        audit::record(store, ev);
    }
    Ok(removed)
}

/// 本次运行实际使用的行业包修订。
///
/// 默认使用创建时固定的 `pack_rev`；只有项目显式开启「自动跟随」且仍绑定同一行业包时，
/// 才取该包当前正式修订（ADR 0014 D1）。解绑 / 切包时定时已被暂停，这里再守一道，
/// 绝不用另一个行业的包运行。最新修订缺少该流程时直接报错，不静默回退。
pub(crate) fn used_rev(store: &Store, row: &ScheduleRow) -> Result<String> {
    if !crate::industry::auto_follow_enabled(store, &row.project_id)? {
        return Ok(row.pack_rev.clone());
    }
    let Some(pack_id) = row.pack_id.as_deref() else {
        return Ok(row.pack_rev.clone());
    };
    let bound = store.get_project(&row.project_id)?.and_then(|p| p.industry);
    if bound.as_deref() != Some(pack_id) {
        return Ok(row.pack_rev.clone());
    }
    let Some(pack) = store.get_industry_pack(pack_id)?.filter(|p| !p.deleted) else {
        return Ok(row.pack_rev.clone());
    };
    let Some(revision) = store.get_pack_revision(pack_id, pack.rev)? else {
        return Ok(row.pack_rev.clone());
    };
    anyhow::ensure!(
        flow_declared(&revision.data, &row.flow),
        "自动跟随修订失败：流程 {} 不在行业包 {pack_id} rev {} 中",
        row.flow,
        pack.rev
    );
    Ok(pack.rev.to_string())
}

/// 以项目为作用域发起一次定时编排：Scope + 一个承载流程的任务。
///
/// 任务标题优先使用「流程：预期产出」，无产出时退回「流程：定时名称」，
/// 让 worker 与语义核对拿到足够上下文。Scope 固定 pipeline 1/1，
/// 之后由编排器按并发上限与双时钟推进到终态。
///
/// 返回 `(scope_id, task_id, used_rev)`；`used_rev` 供调用方写入事件与审计。
pub(crate) fn launch_scope(store: &Store, row: &ScheduleRow) -> Result<(String, String, String)> {
    let rev = used_rev(store, row)?;
    let budget = json!({
        "note": "schedule",
        "scheduleId": row.id,
        "packRev": rev,
        "usedRev": rev,
        "fixedRev": row.pack_rev,
        "flow": row.flow,
        "output": row.output,
    });
    let scope = store.create_scope(ScopeInput {
        isolation: "none",
        project_id: &row.project_id,
        name: &format!("{} · 定时触发", row.name),
        mode: "pipeline",
        join_semantics: "all",
        max_tasks: 1,
        concurrency: 1,
        budget: &budget,
        source: "schedule",
        // 唤醒收件人：建规则时固化的会话（v25，台账 D9b）。旧行 / 无会话语义的创建面
        // 为 None → 收敛时走收件箱 + warn 兜底，不静默丢弃（D9 既定语义）。
        notify_session: row.notify_session.as_deref(),
    })?;
    let output = row
        .output
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let title = match output {
        Some(out) => format!("{}：{}", row.flow, out),
        None => format!("{}：{}", row.flow, row.name),
    };
    match store.create_task(TaskInput {
        scope_id: &scope.id,
        title: &title,
        description: None,
        model: None,
        role: None,
        parent_session_id: None,
        kind: "llm",
        command: None,
    }) {
        Ok(task) => Ok((scope.id, task.id, rev)),
        Err(e) => {
            // 不能留下永久停在 running 的空 Scope：任务建不出来就收敛为失败。
            store
                .set_scope_status(&scope.id, "failed")
                .ignore_with_log("调度范围状态写入");
            Err(e)
        }
    }
}

/// 立即运行：以该项目为作用域发起一次编排（不推进定时）。
pub fn run_now(store: &Store, id: &str, author: &str) -> Result<String> {
    let row = store
        .get_schedule(id)?
        .ok_or_else(|| anyhow!("定时不存在: {id}"))?;
    let (scope_id, task_id, used_rev) = launch_scope(store, &row)?;
    let mut ev = AuditEvent::new(None, "schedule.run");
    ev.detail = Some(json!({
        "schedule_id": row.id,
        "project_id": row.project_id,
        "scope_id": scope_id.clone(),
        "task_id": task_id,
        "fixed_rev": row.pack_rev,
        "used_rev": used_rev,
        "author": author,
    }));
    audit::record(store, ev);
    Ok(scope_id)
}
