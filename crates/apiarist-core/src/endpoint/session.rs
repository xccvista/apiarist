//! 会话创建、工作目录与沙箱解析。

use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::state::SessionRow;

use super::*;

pub(crate) async fn new_session(
    app: &Arc<App>,
    params: &Value,
    out_tx: &mpsc::Sender<String>,
) -> Result<Value> {
    // 显式指定端点（`providerRef`）：用于「同一内核挂多个端点、各端点档位不同」
    // 的场景；不指定则沿用默认端点。
    let requested_ep = params
        .get("providerRef")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let (provider_ref, model, model_check) = match requested_ep {
        Some(ep_id) => {
            let ep = app.models.get(&ep_id)?;
            let model = ep
                .models
                .first()
                .cloned()
                .unwrap_or_else(|| "default".to_string());
            (
                Some(ep_id),
                Some(model.clone()),
                json!({ "ok": true, "endpoint": ep.id, "model": model, "source": "显式指定端点" }),
            )
        }
        None => pick_model_cached(app),
    };
    let context_check = check_context(app);

    let project_id = resolve_project(app, params.get("projectId").and_then(|v| v.as_str()))?;
    // 会话名可显式给（界面的「新建会话」弹窗），缺省仍是「新会话」。
    let session_name = params
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("新会话");
    let sess = app.store.create_session(
        session_name,
        provider_ref.as_deref(),
        model.as_deref(),
        None,
        Some(&project_id),
        "main",
    )?;
    // 工作目录：用户指定（须已存在的绝对目录）或自动分配 data_dir/workspaces/<id>
    let requested = params.get("workingDir").and_then(|v| v.as_str());
    let sess = assign_working_dir(app, &sess, requested)?;

    // 后台在线校验：完成（或失败）后推送通知，不打扰建会话速度
    {
        let app = app.clone();
        let out_tx = out_tx.clone();
        let sid = sess.id.clone();
        let endpoint_id = provider_ref.clone();
        tokio::spawn(async move {
            if let Some(ep_id) = endpoint_id {
                let note = online_model_check(&app, &ep_id).await;
                let _ = out_tx
                    .send(notification_frame(
                        "session/checks",
                        json!({ "sessionId": sid, "model": note }),
                    ))
                    .await;
            }
        });
    }

    Ok(json!({
        "sessionId": sess.id,
        "session": sess,
        "checks": { "model": model_check, "context": context_check },
    }))
}

/// 绑定 / 改绑工作目录：自动分配 + 可改绑（用户裁定 2026-11-10）。
///
/// 指定路径须为已存在的绝对目录。改绑时做跨会话硬边界校验（ADR 0004 D2）：
/// 不得与其他会话目录（含历史自动分配目录）互相包含，不得绑定内核数据目录
/// 或其祖先——否则「目录内免确认」会顺带放开状态库、握手 token 与整个会话私有区。
pub(crate) fn assign_working_dir(
    app: &Arc<App>,
    sess: &SessionRow,
    requested: Option<&str>,
) -> Result<SessionRow> {
    use crate::permission::covers_path;
    use crate::tools::canonical;

    let data_dir = canonical(&crate::paths::data_dir());
    let workspaces_root = data_dir.join("workspaces");
    let dir = match requested.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(p) => {
            let raw = PathBuf::from(p);
            anyhow::ensure!(
                raw.is_absolute(),
                "工作目录必须是绝对路径：{}",
                raw.display()
            );
            anyhow::ensure!(raw.is_dir(), "工作目录不存在或不是目录：{}", raw.display());
            let path = canonical(&raw);
            // 与其他会话目录有包含关系就会让「本会话目录内免确认」踩到别人的私有区
            for other in app.store.list_sessions().unwrap_or_default() {
                if other.id == sess.id {
                    continue;
                }
                let mut protected = Vec::new();
                if let Some(d) = other.working_dir.map(PathBuf::from) {
                    protected.push(canonical(&d));
                }
                let legacy = workspaces_root.join(&other.id);
                if legacy.is_dir() {
                    protected.push(legacy);
                }
                for od in protected {
                    anyhow::ensure!(
                        !covers_path(&path, &od) && !covers_path(&od, &path),
                        "工作目录与会话 {} 的目录重叠（ADR 0004 D2 硬边界）：{}",
                        other.id,
                        path.display()
                    );
                }
            }
            // 内核数据目录（状态库 / endpoint.json / 日志 / 会话私有区）不开放为工作目录
            anyhow::ensure!(
                !covers_path(&path, &data_dir) && !covers_path(&data_dir, &path),
                "禁止把内核数据目录（或其上级）绑定为会话工作目录：{}",
                path.display()
            );
            path
        }
        None => {
            let d = workspaces_root.join(&sess.id);
            std::fs::create_dir_all(&d)
                .map_err(|e| anyhow!("创建会话工作目录失败 {}: {e}", d.display()))?;
            d
        }
    };
    app.store
        .set_session_working_dir(&sess.id, &dir.to_string_lossy())?;
    app.store
        .get_session(&sess.id)?
        .ok_or_else(|| anyhow!("会话不存在: {}", sess.id))
}

/// 遗留会话（无 working_dir）在首次 prompt 时懒分配自动目录，不改历史数据。
pub(crate) fn ensure_working_dir(app: &Arc<App>, sess: &SessionRow) -> Result<SessionRow> {
    if sess.working_dir.is_some() {
        return Ok(sess.clone());
    }
    assign_working_dir(app, sess, None)
}

pub(crate) fn is_terminal_status(s: &str) -> bool {
    matches!(s, "verified" | "failed" | "cancelled")
}

/// 解析目标项目：显式指定 → 当前选择（settings.ui.activeProject）→ 默认项目。
/// 所有按项目过滤的查询都从这里拿 projectId，避免前端隐藏而服务端漏过滤（15 §10）。
pub(crate) fn resolve_project(app: &Arc<App>, requested: Option<&str>) -> Result<String> {
    if let Some(p) = requested.map(str::trim).filter(|s| !s.is_empty()) {
        let row = app
            .store
            .get_project(p)?
            .ok_or_else(|| anyhow!("项目不存在: {p}"))?;
        return Ok(row.id);
    }
    if let Some(serde_json::Value::String(id)) = app.store.settings_get("ui.activeProject")? {
        if app.store.get_project(&id)?.is_some() {
            return Ok(id);
        }
    }
    Ok(app.store.ensure_default_project()?.id)
}
