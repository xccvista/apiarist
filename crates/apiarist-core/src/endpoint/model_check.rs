//! 模型端点挑选与在线校验。

use crate::logging::LogErr;

use serde_json::{json, Value};
use std::sync::Arc;

use crate::provider::{self};

use super::*;

pub(crate) fn pick_model_cached(app: &Arc<App>) -> (Option<String>, Option<String>, Value) {
    // 默认路由：显式 default_model 优先，其次默认端点首个 active 模型。
    let route = app
        .models
        .default_route()
        .ok()
        .flatten()
        .and_then(|(ep_id, model)| app.models.get(&ep_id).ok().map(|ep| (ep, model)));
    let Some((ep, model)) = route else {
        return (
            None,
            None,
            json!({ "ok": false, "detail": "未配置模型服务（apiarist.toml 或 apiarist model add）" }),
        );
    };
    let note = if ep.models.is_empty() {
        json!({
            "ok": false, "endpoint": ep.id, "model": model, "source": "缓存清单为空",
            "detail": "模型清单未知（后台校验中，或端点不可达）；首次对话由服务端裁决",
        })
    } else {
        json!({
            "ok": true, "endpoint": ep.id, "model": model, "source": "库内缓存清单",
            "detail": format!("模型 {} 在缓存清单内（共 {} 个）；在线校验后台进行", model, ep.models.len()),
        })
    };
    (Some(ep.id), Some(model), note)
}

/// 后台在线校验：拉 /models 刷新缓存清单（走目录对账），返回结果说明（供通知）。
pub(crate) async fn online_model_check(app: &Arc<App>, endpoint_id: &str) -> Value {
    let Ok(ep) = app.models.get(endpoint_id) else {
        return json!({ "ok": false, "detail": "端点不存在" });
    };
    let key = app.models.api_key(&ep).ok().flatten();
    let fetch = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        provider::list_model_descriptors(&ep.base_url, key.as_deref()),
    )
    .await;
    match fetch {
        Ok(Ok(descs)) if !descs.is_empty() => {
            let list: Vec<String> = descs.iter().map(|d| d.id.clone()).collect();
            app.models
                .reconcile_descriptors(&ep.id, &descs)
                .ignore_with_log("模型目录对账");
            json!({
                "ok": true, "endpoint": ep.id, "source": "在线校验通过",
                "detail": format!("在线校验通过，清单 {} 个（{}）", list.len(), list.join(", ")),
            })
        }
        Ok(Ok(_)) => {
            json!({ "ok": false, "endpoint": ep.id, "source": "在线校验", "detail": "在线清单为空" })
        }
        Ok(Err(e)) => {
            json!({ "ok": false, "endpoint": ep.id, "source": "在线校验失败", "detail": format!("{e}；沿用库内缓存清单") })
        }
        Err(_) => {
            json!({ "ok": false, "endpoint": ep.id, "source": "在线校验超时", "detail": "超过 5s；沿用库内缓存清单" })
        }
    }
}

/// 上下文检查：装配参数合法性 + 占用摘要（新会话为 0 条）。
pub(crate) fn check_context(app: &Arc<App>) -> Value {
    let cfg = &app.config;
    let mut problems: Vec<String> = Vec::new();
    if cfg.max_context_messages < 1 {
        problems.push("max_context_messages < 1".into());
    }
    if cfg.max_tokens < 1 {
        problems.push("max_tokens < 1".into());
    }
    if cfg.system_prompt.trim().is_empty() {
        problems.push("system_prompt 为空".into());
    }
    // 自动压缩按**模型窗口百分比**判定，窗口是按端点的：这里只报默认端点已解析到的值。
    // 不主动探测（探测是异步 IO，不进 session/new 的同步路径），新会话报「未探测」，
    // 首轮对话由 context_guard 补齐并缓存。
    let default_ep = app
        .models
        .list()
        .ok()
        .and_then(|l| l.into_iter().find(|e| e.is_default))
        .map(|e| e.id);
    let default_model = app.models.default_route().ok().flatten().map(|(_, m)| m);
    let window = default_ep.as_deref().and_then(|ep| {
        super::context_guard::cached_window(&app.runtime, ep, default_model.as_deref())
    });
    json!({
        "ok": problems.is_empty(),
        "limit": cfg.max_context_messages,
        "used": 0,
        "max_tokens": cfg.max_tokens,
        "system_prompt_chars": cfg.system_prompt.chars().count(),
        "context_window": window.map(|(n, _)| n),
        "context_window_source": window.map(|(_, s)| s).unwrap_or("未探测"),
        "compact_threshold_pct": super::context_guard::effective_threshold(app),
        "compact_basis": "按端点模型上下文窗口的百分比；窗口取配置 → /props 探测 → 兜底",
        "fallback_window": super::context_guard::FALLBACK_WINDOW,
        "detail": if problems.is_empty() {
            format!("上下文装配参数正常（保留最近 {} 条，系统提示 {} 字）",
                cfg.max_context_messages, cfg.system_prompt.chars().count())
        } else {
            problems.join("；")
        },
    })
}
