//! dispatch 分支：session 生命周期（list/load/close/reopen/cancel/delete/upgrade_industry）。

use crate::sync_ext::MutexExt;
use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_session_lifecycle(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "session/list" => {
            let project_id = params
                .get("projectId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let r = match project_id {
                Some(pid) => app.store.list_sessions_in_project(pid),
                None => app.store.list_sessions(),
            };
            match r {
                Ok(rows) => result_frame(id, json!({ "sessions": rows })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "session/mark_read" => {
            // #130 已读上报：游标由客户端在「打开会话」时推进，内核只记时刻。
            let Some(sid) = params.get("sessionId").and_then(|p| p.as_str()) else {
                return error_frame(id, "缺少 sessionId");
            };
            match app.store.mark_session_read(sid) {
                Ok(()) => result_frame(id, json!({ "ok": true })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }
        "session/load" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            match (
                app.store.get_session(sid),
                app.store.list_messages(sid, None),
            ) {
                (Ok(Some(sess)), Ok(mut msgs)) => {
                    // plan 不进 messages（§26.1：会话级单例、全量替换），读路径把它投影成
                    // 排在末尾的 `kind="plan"` 卡——重连即可重建，且不给消息表添脏数据。
                    // 模型上下文走 `list_messages`，不含这一行。
                    match app.store.session_plan_row(sid) {
                        Ok(Some(row)) => msgs.push(row),
                        Ok(None) => {}
                        Err(e) => {
                            log::warn!("会话 {sid} 的任务清单读取失败，会话流不显示清单卡：{e}")
                        }
                    }
                    result_frame(id, json!({ "session": sess, "messages": msgs }))
                }
                (Ok(None), _) => error_frame(id, &format!("会话不存在: {sid}")),
                (Err(e), _) => error_frame(id, &e.to_string()),
                (_, Err(e)) => error_frame(id, &e.to_string()),
            }
        }

        "session/close" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            // working → archived 应先停止（14 §4.1），否则后台轮次会在归档后继续写库。
            if run_active(&app.runs.lock_recover(), sid) {
                return error_frame(id, "会话正在生成，无法结束；请先停止（session/cancel）");
            }
            let force = params
                .get("force")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if !force {
                match app.store.pending_review_dirs(sid) {
                    Ok(dirs) if !dirs.is_empty() => {
                        let list = dirs.join("、");
                        return error_frame(
                            id,
                            &format!("还有 {} 个目录待确认：{}", dirs.len(), list),
                        );
                    }
                    Ok(_) => {}
                    Err(e) => return error_frame(id, &e.to_string()),
                }
            } else {
                let ev =
                    crate::audit::AuditEvent::new(Some(sid.to_string()), "change.review.forced");
                crate::audit::record(&app.store, ev);
            }
            match app.store.close_session(sid) {
                Ok(_) => {
                    // 会话结束：scratch 全部转冷归档（需求 §7.5）；失败不回滚结束状态，
                    // 只把数量与错误带给调用方。
                    match crate::assets::archive_session_scratch(&app.store, sid) {
                        Ok(n) => result_frame(id, json!({ "ok": true, "archivedAssets": n })),
                        Err(e) => result_frame(
                            id,
                            json!({ "ok": true, "archivedAssets": 0, "assetsWarning": e.to_string() }),
                        ),
                    }
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "session/reopen" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            match app.store.reopen_session(sid) {
                Ok(_) => result_frame(id, json!({ "ok": true, "status": "active" })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "session/fork" => {
            // D3：分叉会话——消息前缀复制进新会话（与 /fork 命令同一实现）。
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let upto = params.get("uptoRevision").and_then(|v| v.as_i64());
            match app.store.get_session(sid) {
                Ok(Some(sess)) => match execute_fork(app, &sess, upto) {
                    Ok(report) => result_frame(
                        id,
                        json!({
                            "ok": true,
                            "sessionId": report.session_id,
                            "name": report.name,
                            "copied": report.copied,
                            "workingDir": report.working_dir,
                        }),
                    ),
                    Err(e) => error_frame(id, &e.to_string()),
                },
                Ok(None) => error_frame(id, &format!("会话不存在: {sid}")),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "session/delete" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            // 活跃轮会在删除后继续写消息并撞外键；先拒绝，要求显式停止。
            if run_active(&app.runs.lock_recover(), sid) {
                return error_frame(id, "会话正在生成，无法删除；请先停止（session/cancel）");
            }
            match app.store.delete_session(sid) {
                Ok(true) => {
                    // 授权记忆随会话生命周期：删除后清空，避免凭证残留（ADR 0013 D2）。
                    app.broker.revoke_session(sid);
                    app.runs.lock_recover().remove(sid);
                    result_frame(id, json!({ "ok": true }))
                }
                Ok(false) => error_frame(id, &format!("会话不存在: {sid}")),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "session/cancel" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            let active = app
                .runs
                .lock_recover()
                .get(sid)
                .map(|h| h.cancel.send(true).is_ok())
                .unwrap_or(false);
            // C3 轮次围栏：取消即关闭该会话的审批投递缝——pending 的裁定
            // 不得再投进已取消轮次的缝（否则卡片显示已取消、内核还在等）。
            app.broker.close_session_turn(sid);
            result_frame(id, json!({ "ok": true, "active": active }))
        }

        "session/upgrade_industry" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let sess = match app.store.get_session(sid) {
                Ok(Some(s)) => s,
                Ok(None) => return error_frame(id, &format!("会话不存在: {sid}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let Some(pid) = sess.project_id.clone() else {
                return error_frame(id, "会话未归属项目，无法升级行业修订");
            };
            let project = match app.store.get_project(&pid) {
                Ok(Some(p)) => p,
                Ok(None) => return error_frame(id, &format!("项目不存在: {pid}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let Some(pack_id) = project.industry.clone() else {
                return error_frame(id, "项目未绑定行业包，无法升级");
            };
            let pack = match app.store.get_industry_pack(&pack_id) {
                Ok(Some(p)) => p,
                Ok(None) => return error_frame(id, &format!("行业包不存在: {pack_id}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            if pack.deleted {
                return error_frame(id, &format!("行业包已删除: {pack_id}"));
            }
            let target_rev = params
                .get("rev")
                .and_then(|v| v.as_i64())
                .unwrap_or(pack.rev);
            match app.store.get_pack_revision(&pack_id, target_rev) {
                Ok(Some(_)) => {}
                Ok(None) => {
                    return error_frame(id, &format!("目标修订不存在: {pack_id} rev {target_rev}"))
                }
                Err(e) => return error_frame(id, &e.to_string()),
            }
            if sess.industry_rev == Some(target_rev) {
                return result_frame(
                    id,
                    json!({ "ok": true, "changed": false, "packId": pack_id, "rev": target_rev }),
                );
            }
            let from_rev = sess.industry_rev;
            if let Err(e) = app.store.set_session_industry_rev(sid, target_rev) {
                return error_frame(id, &e.to_string());
            }
            let mut ev = crate::audit::AuditEvent::new(
                Some(sid.to_string()),
                "session.industry_rev.upgrade",
            );
            ev.detail = Some(json!({
                "session_id": sid,
                "project_id": pid,
                "pack_id": pack_id,
                "from_rev": from_rev,
                "to_rev": target_rev,
            }));
            crate::audit::record(&app.store, ev);
            result_frame(
                id,
                json!({ "ok": true, "changed": true, "packId": pack_id, "fromRev": from_rev, "rev": target_rev }),
            )
        }

        "session/rewind" => {
            // D3：按 revision 回滚——删消息后缀 + 还原被覆盖文件（与 /rewind 同一实现）。
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let Some(revision) = params.get("revision").and_then(|v| v.as_i64()) else {
                return error_frame(id, "缺少 revision");
            };
            match app.store.get_session(sid) {
                Ok(Some(sess)) => match execute_rewind(app, &sess, revision) {
                    Ok(report) => result_frame(
                        id,
                        json!({
                            "ok": true,
                            "targetRevision": report.target_revision,
                            "deletedMessages": report.deleted_messages,
                            "restored": report.restored,
                            "missingSnapshots": report.missing_snapshots,
                            "createdFiles": report.created_files,
                        }),
                    ),
                    Err(e) => error_frame(id, &e.to_string()),
                },
                Ok(None) => error_frame(id, &format!("会话不存在: {sid}")),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
