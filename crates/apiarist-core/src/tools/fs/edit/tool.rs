//! edit_file 工具主体（设计文档 §5）：参数解析 → 授权门 → 读原文 → 批量匹配
//! （整次原子）→ 快照 + 原子写 → 审计 → 文案矩阵渲染。
//!
//! 匹配梯 / 守卫 / 批量语义 / 文案都在纯函数层（matcher / guard / apply / messages），
//! 本文件只做 IO 与接线；与 write_file 共用同一条 gate_fs 路径（§5.6 零新授权语义），
//! 写路径复用回收区快照（§5.5 第 2 条）与原子写 helper（§5.5 第 3 条）。

use crate::audit;
use crate::logging::LogErr;
use crate::permission::covers_path;
use crate::state::{ChangeSetInput, WriteIntentClaim};
use crate::tools::auth::{audit_denied, audit_path, denied, Authz};
use crate::tools::fs::{
    archive_before_overwrite, gate_fs, gate_path, is_other_session, remember_as_asset, resolve,
    sha256_hex, short_hash, Archived,
};
use crate::tools::{arg_str, ToolEnv, ToolOutcome};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use tokio::sync::watch;

use super::apply::{apply_all_edits, ApplyError};
use super::atomic::atomic_write;
use super::matcher::{match_edit, EditFail, EditSpec};
use super::messages;

pub(crate) async fn edit_file(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let raw = arg_str(args, "path").ok_or_else(|| anyhow!("缺少 path"))?;
    let pairs = parse_edits(args)?;
    let replace_all = args
        .get("replace_all")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let target = gate_path(&resolve(&env.working_dir, raw));
    // worker 执行态（audit_only）没有人类审批环节：编辑操作硬限制在交付目录内
    // （与 write_file 同一边界，设计 §5.6）。
    if env.audit_only && !covers_path(&target, &env.working_dir) {
        audit_denied(
            env,
            "edit",
            Some(&target),
            json!({ "reason": "worker_scope", "working_dir": env.working_dir }),
        );
        return Ok(ToolOutcome::err(format!(
            "worker 只能编辑本会话交付目录 {}：拒绝编辑 {}。请改用交付目录内的相对路径。",
            env.working_dir.display(),
            target.display()
        )));
    }
    let approval = match gate_fs(env, cancel_rx, &target, true, false).await? {
        Authz::Allowed(a) => a,
        Authz::Denied(reason) => {
            audit_denied(
                env,
                "edit",
                Some(&target),
                json!({ "hard_boundary": is_other_session(env, &target) }),
            );
            return Ok(if is_other_session(env, &target) {
                ToolOutcome::err(format!(
                    "禁止写入其他会话的工作目录（ADR 0004 D2 硬边界）。\
本会话交付目录是 {}；调用 edit_file 时 path 只写文件名即可（如 stats_mean.py），\
不要拼绝对路径或猜其他目录。",
                    env.working_dir.display()
                ))
            } else {
                denied(reason, "编辑目录外文件")
            });
        }
        Authz::Cancelled => return Ok(ToolOutcome::cancelled()),
    };
    // edit 只改已有文件：不存在引导 write_file；非 UTF-8 直接拒绝（§5.4 编码守门）。
    let old_bytes = match std::fs::read(&target) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ToolOutcome::err(format!(
                "文件不存在：{}。edit_file 只编辑已有文件；新建文件请用 write_file。",
                target.display()
            )));
        }
        Err(e) => return Err(anyhow!("读取 {} 失败：{e}", target.display())),
    };
    let hash_before = sha256_hex(&old_bytes);
    let content = match String::from_utf8(old_bytes) {
        Ok(s) => s,
        Err(_) => {
            return Ok(ToolOutcome::err(format!(
                "文件不是合法 UTF-8，编辑工具拒绝处理：{}。请用 run_script 或转码后重试。",
                target.display()
            )));
        }
    };
    // 批量匹配（整次原子，§5.5 第 1 条）：先逐条对原始内容计数——任一失败整次拒绝、
    // 零落盘；计数结果用于成功回显的自计数（§5.5 第 5 条，不信模型自述）。
    let specs: Vec<EditSpec<'_>> = pairs
        .iter()
        .map(|(old, new)| EditSpec {
            old_string: old.as_str(),
            new_string: new.as_str(),
            replace_all,
        })
        .collect();
    let mut oks = Vec::with_capacity(specs.len());
    for (i, spec) in specs.iter().enumerate() {
        // 默认选项入口（精确 → 受控模糊 → 前缀剥离重试）；配置化开关落地时改走 _with。
        match match_edit(&content, spec) {
            Ok(ok) => oks.push(ok),
            Err(fail) => return Ok(ToolOutcome::err(fail_copy(&fail, i, specs.len()))),
        }
    }
    let new_content = match apply_all_edits(&content, &specs) {
        Ok(s) => s,
        // 计数阶段已逐条匹配过，apply 是确定性纯函数——此分支理论上不可达；
        // 万一命中仍按批量失败文案给出，不静默。
        Err(ApplyError { index, fail }) => {
            return Ok(ToolOutcome::err(fail_copy(&fail, index, specs.len())));
        }
    };
    // 写路径（匹配全通过才进入）：共享路径先登记写意图（单写者仲裁，与 write_file 同）。
    let mut intent_id: Option<String> = None;
    if !covers_path(&target, &env.working_dir) {
        let claim = env.store.claim_write_intent(
            env.session_id,
            &target.to_string_lossy(),
            Some(hash_before.as_str()),
            None,
        )?;
        match claim {
            WriteIntentClaim::Granted(row) => intent_id = Some(row.id),
            WriteIntentClaim::Conflict {
                holder_session,
                lease_until,
                queue_position,
                ..
            } => {
                audit_denied(
                    env,
                    "write_intent.conflict",
                    Some(&target),
                    json!({
                        "holder_session": holder_session,
                        "lease_until": lease_until,
                        "queue_position": queue_position,
                    }),
                );
                let held = lease_until
                    .map(|t| format!("（lease 至 {t}）"))
                    .unwrap_or_default();
                return Ok(ToolOutcome::err(format!(
                    "写入冲突：共享路径正被会话 {holder_session} 持有{held}；\
                     本次已排队（第 {queue_position} 位），释放后重试即可按 FIFO 获准"
                )));
            }
        }
    }
    let written = (|| -> Result<(String, Option<Archived>)> {
        // 覆盖按破坏性处理：内容不同则先把旧内容快照进会话回收区并记前后 hash
        // （§5.5 第 2 条，ADR 0013 D3；内容相同不产生快照的既有行为保留）。
        let archived = archive_before_overwrite(
            &env.sandbox.trash_root,
            env.session_id,
            &target,
            new_content.as_bytes(),
        )?;
        if let Some(a) = &archived {
            let mut ev = audit_path(env, "overwrite_snapshot", approval, &target);
            ev.hash_before = Some(a.old_hash.clone());
            ev.detail = Some(json!({ "snapshot_path": a.path.display().to_string() }));
            audit::record(env.store, ev);
            // D3 /rewind：快照登记进台账并锚定当前 revision——不登记则回滚还原不了本文件。
            env.store
                .record_file_snapshot(
                    env.session_id,
                    &target.to_string_lossy(),
                    &a.path.to_string_lossy(),
                )
                .ignore_with_log("覆盖快照台账登记（回滚可能无法还原该文件）");
        }
        // 落盘走原子写：temp + fsync + rename + 目录 fsync（§5.5 第 3 条）。
        atomic_write(&target, new_content.as_bytes())?;
        Ok((sha256_hex(new_content.as_bytes()), archived))
    })();
    let (hash_after, archived) = match written {
        Ok(v) => {
            if let Some(id) = &intent_id {
                env.store
                    .commit_write_intent(id)
                    .ignore_with_log("写意图提交落库");
            }
            v
        }
        Err(e) => {
            if let Some(id) = &intent_id {
                env.store
                    .abort_write_intent(id)
                    .ignore_with_log("写意图中止落库");
            }
            return Err(e);
        }
    };
    if let Err(e) = env.store.record_change_set(ChangeSetInput {
        session_id: env.session_id,
        project_id: None,
        task_id: None,
        path: &target.to_string_lossy(),
        kind: "modify",
        hash_before: Some(hash_before.as_str()),
        hash_after: Some(hash_after.as_str()),
        before_text: Some(content.as_str()),
        after_text: Some(new_content.as_str()),
    }) {
        log::warn!("record_change_set 失败：{e}");
    }
    env.store
        .append_client_event(
            Some(env.session_id),
            None,
            "session.changeset",
            true,
            &json!({"area":"sessions","path":target.to_string_lossy()}),
        )
        .ignore_with_log("客户端事件补记");
    let total: usize = oks.iter().map(|o| o.replacement_count).sum();
    let stripped = oks.iter().any(|o| o.stripped_prefix);
    // 审计事件名 `edit`，与 `write` / `overwrite_snapshot` 并列（§5.5 第 4 条）。
    let mut ev = audit_path(env, "edit", approval, &target);
    ev.hash_before = Some(hash_before);
    ev.hash_after = Some(hash_after);
    ev.detail = Some(json!({
        "bytes": new_content.len(),
        "replacements": total,
        "approval": approval.as_str(),
    }));
    audit::record(env.store, ev);
    let mut note = messages::success_message(&target.to_string_lossy(), total, stripped);
    // 产出即资产：与 write_file 同一登记路径（同路径幂等）。
    match remember_as_asset(env, &target) {
        Ok(Some(id)) => note.push_str(&format!("\n已登记为资产：{id}")),
        Ok(None) => {}
        Err(e) => log::warn!("登记资产失败：{e}"),
    }
    if let Some(a) = archived {
        note.push_str(&format!(
            "\n覆盖前旧内容已存入回收区：{}\nsha256 旧 {} → 新 {}",
            a.path.display(),
            short_hash(&a.old_hash),
            short_hash(&a.new_hash),
        ));
    }
    Ok(ToolOutcome::ok(note))
}

/// 失败文案分叉（§5.4）：单条 → 单场景文案；批量 → 「第 i/N 条失败……整次未落盘」。
fn fail_copy(fail: &EditFail, index: usize, total: usize) -> String {
    if total == 1 {
        messages::fail_message(fail)
    } else {
        messages::batch_fail_message(index, total, fail)
    }
}

/// edits 参数解析（§5.1 输入容错）：数组或 JSON 字符串形态的数组；每条要求
/// old_string / new_string（new_string 允许空串 = 删除）。legacy oldText/newText
/// 兼容不做（apiarist 无历史调用方，§5.1）。
fn parse_edits(args: &Value) -> Result<Vec<(String, String)>> {
    let raw = args.get("edits").ok_or_else(|| anyhow!("缺少 edits"))?;
    let value: Value = match raw {
        Value::String(s) => serde_json::from_str(s)
            .map_err(|e| anyhow!("edits 不是合法 JSON（字符串形态）：{e}"))?,
        other => other.clone(),
    };
    let arr = value
        .as_array()
        .ok_or_else(|| anyhow!("edits 必须是数组（或 JSON 字符串形态的数组）"))?;
    if arr.is_empty() {
        return Err(anyhow!("edits 不能为空"));
    }
    arr.iter()
        .enumerate()
        .map(|(i, item)| {
            let old = item
                .get("old_string")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("edits 第 {} 条缺少 old_string", i + 1))?;
            let new = item
                .get("new_string")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("edits 第 {} 条缺少 new_string", i + 1))?;
            Ok((old.to_string(), new.to_string()))
        })
        .collect()
}
