//! intent 的触发判定（L0 确定性短路）与旁路模型调用。

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use serde_json::json;
use tokio::sync::{mpsc, watch};

use super::super::*;
use super::asset::intent_prompt;
use super::parse::{parse_intent, IntentOutcome};
use crate::provider;
use crate::state::{SessionRow, Store};

/// 旁路调用的硬超时。远小于 provider 的 120s：判定不该让「停止」按钮等两分钟。
const INTENT_TIMEOUT_SECS: u64 = 20;

/// 送给判定调用的原文上限（判定只需要任务形态，不需要全文）。
const INTENT_INPUT_MAX_CHARS: usize = 1200;

/// L0 短路词表：命中即**跳过模型调用**（不做任何判定，只决定要不要问模型）。
/// 续作类原话沿用上文意图，重新识别等于白付一次首字延迟。
const L0_SKIP_MARKERS: [&str; 10] = [
    "继续",
    "接着",
    "然后呢",
    "还有呢",
    "都做",
    "都改",
    "按建议",
    "按你说的",
    "同上",
    "照旧",
];

/// L0 跳过的最短长度：这么点字没有可判定的任务形态。
const L0_MIN_CHARS: usize = 8;

/// 是否「本会话第一次真正有内容可判」：空会话，或 `/compact` 之后只剩一条摘要行。
///
/// `/compact` 会清空历史并写入一条 `kind='summary'`，因此压缩后的下一轮同样算「新开始」，
/// 这时必须重新判定，否则会沿用已被压掉的旧意图。
pub(super) fn is_fresh_context(store: &Store, session_id: &str, prior_messages: i64) -> bool {
    match prior_messages {
        0 => true,
        1 => match store.list_messages(session_id, Some(1)) {
            Ok(rows) => rows.first().is_some_and(|row| row.kind == "summary"),
            Err(e) => {
                log::warn!("读取会话首条消息失败（本轮按非首轮处理）：{e}");
                false
            }
        },
        _ => false,
    }
}

/// L0 确定性短路：该不该问模型。**只做跳过**，命中即不调用、不注入。
pub(super) fn needs_recognition(text: &str, fresh: bool) -> bool {
    if !fresh {
        return false;
    }
    let trimmed = text.trim();
    trimmed.chars().count() >= L0_MIN_CHARS && !L0_SKIP_MARKERS.iter().any(|m| trimmed.contains(m))
}

/// 一次旁路判定。任何失败都返回 `Err`，由调用方降级；本函数不写库、不落投影。
pub(super) async fn recognize_once(
    app: &Arc<App>,
    sess: &SessionRow,
    text: &str,
    out_tx: &mpsc::Sender<String>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<IntentOutcome> {
    // 与主轮同源：会话绑定的端点与模型。这里重新读一遍会话行——主轮对「未绑定端点」
    // 的遗留会话会自动补绑，调用方手上的 `sess` 可能还是补绑前的旧值。
    let bound = app
        .store
        .get_session(&sess.id)?
        .unwrap_or_else(|| sess.clone());
    let Some(endpoint_id) = bound.provider_ref.clone() else {
        return Err(anyhow!("会话未绑定模型端点，跳过意图判定"));
    };
    let model = bound.model.clone().unwrap_or_else(|| "default".to_string());
    let endpoint = app.models.get(&endpoint_id)?;
    let api_key = app.models.api_key(&endpoint)?;
    let profile = app
        .runtime
        .profile(&endpoint_id, &model, &endpoint.base_url, api_key.as_deref())
        .await;

    // 等待期一条 delta 都没有，界面会以为卡死——先播一条进度。
    let frame = notification_frame(
        "session/update",
        json!({"sessionId": sess.id, "notice": "正在判定本轮意图…"}),
    );
    let _ = out_tx.try_send(frame); // 对端已消失即本轮已结束，静默合理

    let input: String = text.chars().take(INTENT_INPUT_MAX_CHARS).collect();
    let req = provider::ChatRequest {
        model,
        messages: vec![
            provider::ChatMessage {
                role: "system".into(),
                content: intent_prompt(),
                ..Default::default()
            },
            provider::ChatMessage {
                role: "user".into(),
                content: input,
                ..Default::default()
            },
        ],
        max_tokens: profile.min_max_tokens().max(512),
        temperature: Some(0.2),
        // 按档位归一：`low` 在两个档位的白名单内，能把思考压到不吞掉 JSON 的程度。
        reasoning_effort: profile.normalize_effort("low"),
        tools: None,
        profile,
    };
    let rx = provider::stream_chat(&endpoint.base_url, api_key.as_deref(), &req).await?;
    let raw = collect_raw(rx, cancel_rx, Duration::from_secs(INTENT_TIMEOUT_SECS)).await?;
    parse_intent(&raw)
}

/// 收干一条判定流：只关心正文，遇到 `Done` 收尾。
///
/// 总超时（不是空闲超时）：deadline 只建一次，触发即返回——旁路调用的硬上限必须
/// 显著小于主轮的 120s，否则「停止」按钮要等两分钟才生效。
pub(super) async fn collect_raw(
    mut rx: mpsc::Receiver<Result<provider::Delta>>,
    cancel_rx: &mut watch::Receiver<bool>,
    timeout: Duration,
) -> Result<String> {
    let deadline = tokio::time::sleep(timeout);
    tokio::pin!(deadline);
    let mut raw = String::new();
    loop {
        let item = tokio::select! {
            biased;
            _ = &mut deadline => {
                return Err(anyhow!("意图判定超时（{}s 未收到完整结果）", timeout.as_secs()));
            }
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() {
                    return Err(anyhow!("已停止：意图判定未完成"));
                }
                continue;
            }
            item = rx.recv() => item,
        };
        match item {
            Some(Ok(provider::Delta::Content { text })) => raw.push_str(&text),
            Some(Ok(provider::Delta::Done)) => break,
            Some(Ok(_)) => {}
            Some(Err(e)) => return Err(anyhow!("意图判定上游失败：{e}")),
            None => return Err(anyhow!("意图判定流未正常结束（缺 done 标记）")),
        }
    }
    Ok(raw)
}
