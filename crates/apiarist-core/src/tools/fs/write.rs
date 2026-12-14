//! 文件系统工具：写文件。

use crate::logging::LogErr;

use crate::tools::auth::{audit_denied, audit_path, denied, Authz};

use crate::tools::{arg_str, ToolEnv, ToolOutcome};

use crate::audit;

use crate::permission::covers_path;

use crate::state::{ChangeSetInput, WriteIntentClaim};

use anyhow::{anyhow, Result};

use serde_json::{json, Value};

use tokio::sync::watch;

use super::*;

pub(crate) async fn write_file(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let raw = arg_str(args, "path").ok_or_else(|| anyhow!("缺少 path"))?;
    // 缺字段与非字符串都报错；显式空串仍允许，用于把文件清空。
    let content = args
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("缺少 content"))?;
    let target = gate_path(&resolve(&env.working_dir, raw));
    // worker 执行态（audit_only）没有人类审批环节：写操作硬限制在交付目录内。
    // 模型猜绝对路径（如把文件写到仓库根）会被直接拒绝，不发授权、不落盘。
    if env.audit_only && !covers_path(&target, &env.working_dir) {
        audit_denied(
            env,
            "write",
            Some(&target),
            json!({ "reason": "worker_scope", "working_dir": env.working_dir }),
        );
        return Ok(ToolOutcome::err(format!(
            "worker 只能写入本会话交付目录 {}：拒绝写入 {}。请改用交付目录内的相对路径。",
            env.working_dir.display(),
            target.display()
        )));
    }
    let approval = match gate_fs(env, cancel_rx, &target, true, false).await? {
        Authz::Allowed(a) => a,
        Authz::Denied(reason) => {
            audit_denied(
                env,
                "write",
                Some(&target),
                json!({
                    "hard_boundary": is_other_session(env, &target),
                }),
            );
            return Ok(if is_other_session(env, &target) {
                ToolOutcome::err(format!(
                    "禁止写入其他会话的工作目录（ADR 0004 D2 硬边界）。\
本会话交付目录是 {}；调用 write_file 时 path 只写文件名即可（如 stats_mean.py），\
不要拼绝对路径或猜其他目录。",
                    env.working_dir.display()
                ))
            } else {
                denied(reason, "写入目录外文件")
            });
        }
        Authz::Cancelled => return Ok(ToolOutcome::cancelled()),
    };
    // hash_before 必须在写之前取（新建文件为 None）。
    let old_bytes = std::fs::read(&target).ok();
    let hash_before = old_bytes.as_ref().map(|b| sha256_hex(b));
    // 共享路径（工作目录外）先登记写意图：文件级单写者仲裁，其他会话持有时直接拒绝，
    // 不静默覆盖（ADR 0013 D1 / NFR-12）。工作目录内天然独占，不写账本。
    let mut intent_id: Option<String> = None;
    if !covers_path(&target, &env.working_dir) {
        let claim = env.store.claim_write_intent(
            env.session_id,
            &target.to_string_lossy(),
            hash_before.as_deref(),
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
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| anyhow!("创建目录 {} 失败：{e}", parent.display()))?;
        }
        // 覆盖按破坏性处理：内容不同则先把旧内容快照进会话回收区并记前后 hash
        // （ADR 0013 D3）。内容相同不产生快照，避免重复覆盖污染回收区。
        let archived = archive_before_overwrite(
            &env.sandbox.trash_root,
            env.session_id,
            &target,
            content.as_bytes(),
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
        std::fs::write(&target, content)
            .map_err(|e| anyhow!("写入 {} 失败：{e}", target.display()))?;
        Ok((sha256_hex(content.as_bytes()), archived))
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
    let before_text = old_bytes
        .as_ref()
        .and_then(|b| String::from_utf8(b.clone()).ok());
    let kind = if old_bytes.is_none() {
        "create"
    } else {
        "modify"
    };
    if let Err(e) = env.store.record_change_set(ChangeSetInput {
        session_id: env.session_id,
        project_id: None,
        task_id: None,
        path: &target.to_string_lossy(),
        kind,
        hash_before: hash_before.as_deref(),
        hash_after: Some(hash_after.as_str()),
        before_text: before_text.as_deref(),
        after_text: Some(content),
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
    let mut ev = audit_path(env, "write", approval, &target);
    ev.hash_before = hash_before;
    ev.hash_after = Some(hash_after);
    ev.detail = Some(json!({
        "bytes": content.len(),
        "approval": approval.as_str(),
    }));
    audit::record(env.store, ev);
    let mut note = format!("已写入 {} 字节 → {}", content.len(), target.display());
    // 产出即资产：写成功后在项目账本登记为 scratch（同路径幂等，重复写不新增）。
    // 不登记的话，用户写完文件后资产页永远是空的，只能手动补登。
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
