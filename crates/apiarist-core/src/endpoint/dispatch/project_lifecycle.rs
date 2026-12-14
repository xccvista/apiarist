//! dispatch 分支：project 生命周期（create/list/rename/archive/delete/scaffold）。

use crate::logging::LogErr;

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_project_lifecycle(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "project/list" => match app.store.list_projects() {
            Ok(rows) => {
                let active = resolve_project(app, None).unwrap_or_else(|_| "default".into());
                result_frame(id, json!({ "projects": rows, "activeProjectId": active }))
            }
            Err(e) => error_frame(id, &e.to_string()),
        },

        "project/scaffold" => {
            let pid = params
                .get("projectId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match app.store.get_project(pid) {
                Ok(Some(row)) => {
                    let Some(root_dir) = row
                        .root_dir
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    else {
                        return error_frame(id, "项目未绑定工作目录");
                    };
                    let meta = crate::project_dir::ProjectMeta {
                        version: 1,
                        id: row.id,
                        name: row.name,
                        industry: row.industry,
                        industry_rev: row.industry_rev,
                        created_at: row.created_at,
                    };
                    match crate::project_dir::scaffold_at(std::path::Path::new(root_dir), &meta) {
                        Ok(outcome) => result_frame(
                            id,
                            json!({
                                "ok": true,
                                "dir": outcome.dir,
                                "created": outcome.created,
                                "wroteProjectJson": outcome.wrote_project_json,
                            }),
                        ),
                        Err(e) => error_frame(id, &e.to_string()),
                    }
                }
                Ok(None) => error_frame(id, "项目不存在"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "project/create" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let Some(root_dir) = params
                .get("rootDir")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return error_frame(id, "新建项目必须填写工作目录（绝对路径）");
            };
            // 未指定行业包时回退到内置通用底座：空库开箱即可建项目。
            // 显式指定时仍然必须有效（create_project_bound 会校验存在性与是否软删）。
            let pack_id = match params
                .get("packId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(id) => id.to_string(),
                None => match crate::industry::ensure_builtin_pack(&app.store) {
                    Ok(p) => p.id,
                    Err(e) => return error_frame(id, &format!("内置行业包不可用：{e}")),
                },
            };
            match app.store.create_project_bound(name, root_dir, &pack_id) {
                Ok(p) => {
                    let mut warn = None;
                    if let Some(root_dir) = p
                        .root_dir
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        let meta = crate::project_dir::ProjectMeta {
                            version: 1,
                            id: p.id.clone(),
                            name: p.name.clone(),
                            industry: p.industry.clone(),
                            industry_rev: p.industry_rev,
                            created_at: p.created_at,
                        };
                        if let Err(e) =
                            crate::project_dir::scaffold_at(std::path::Path::new(root_dir), &meta)
                        {
                            warn = Some(e.to_string());
                        }
                    }
                    result_frame(id, json!({ "project": p, "warn": warn }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "project/rebind-dir" => {
            let pid = params
                .get("projectId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let root_dir = params
                .get("rootDir")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("");
            if root_dir.is_empty() {
                return error_frame(id, "重绑目录必须填写工作目录（绝对路径）");
            }
            match app.store.set_project_root_dir(pid, root_dir) {
                Ok(p) => {
                    let mut warn = None;
                    let mut dir = json!(null);
                    let mut created = json!(null);
                    if let Some(root_dir) = p
                        .root_dir
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        dir = json!(root_dir);
                        let meta = crate::project_dir::ProjectMeta {
                            version: 1,
                            id: p.id.clone(),
                            name: p.name.clone(),
                            industry: p.industry.clone(),
                            industry_rev: p.industry_rev,
                            created_at: p.created_at,
                        };
                        match crate::project_dir::scaffold_at(std::path::Path::new(root_dir), &meta)
                        {
                            Ok(outcome) => created = json!(outcome.created),
                            Err(e) => warn = Some(e.to_string()),
                        }
                    }
                    result_frame(
                        id,
                        json!({
                            "project": p,
                            "warn": warn,
                            "dir": dir,
                            "created": created
                        }),
                    )
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "project/rename" => {
            let pid = params
                .get("projectId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            match app.store.rename_project(pid, name) {
                Ok(_) => result_frame(id, json!({ "ok": true })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "project/archive" => {
            // 破坏性动作走「申请 → 批准 → 执行」：此处只登记，不归档。
            let pid = params
                .get("projectId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match crate::approval::request_project_archive(&app.store, pid) {
                Ok(item) => result_frame(id, json!({ "ok": true, "pending": true, "item": item })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "project/delete" => {
            let pid = params
                .get("projectId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match app.store.delete_project(pid) {
                Ok(_) => {
                    // 删除当前选择的项目后回落到默认项目。
                    if let Ok(Some(serde_json::Value::String(cur))) =
                        app.store.settings_get("ui.activeProject")
                    {
                        if cur == pid {
                            let def = app
                                .store
                                .ensure_default_project()
                                .map(|p| p.id)
                                .unwrap_or_default();
                            app.store
                                .settings_set("ui.activeProject", &json!(def))
                                .ignore_with_log("设置写入");
                        }
                    }
                    result_frame(id, json!({ "ok": true }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
