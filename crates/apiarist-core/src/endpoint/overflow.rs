//! 超窗 / 模板拒绝降级：请求被服务端拒绝时的两段兜底。
//!
//! 为什么不把错误直接抛给用户：历史是他一轮一轮攒下来的，一条超窗报错等于这轮白问。
//! 降级从轻到重分两段：
//!
//! 1. **裁历史工具输出**——工具结果是上下文里最大的可变成本，且旧结果大多已过期。
//!    只改内存里的请求体，库里的消息原样保留（下次仍能看到完整历史）；
//! 2. **压缩历史**（等价 `/compact`）后重建上下文。
//!
//! 两段各用一次、共 [`MAX_RESENDS`] 次重发；仍超窗就把原始错误附上本地尺寸
//! 诊断交回去（B3 显式准入失败语义，对齐 mcode POST_ADMISSION_FAILED：显式报错
//! + 无内容的尺寸诊断，绝不静默丢弃）。
//!
//! 不再往下压的理由与 `context_guard` 一致：宁可把服务端的超长错误暴露出来，
//! 也不要为了让这轮跑通而无限吃掉用户的话。

use anyhow::{anyhow, Result};
use std::path::Path;
use tokio::sync::{mpsc, watch};

use crate::agent::AgentRuntime;
use crate::provider::{self, is_context_overflow, is_template_refusal, Delta};
use crate::state::{EndpointRow, SessionRow};
use crate::tools::{archive_root, archive_text};

use super::context_guard;
use super::record_system_note;
use super::run_compact;

/// 一轮对话里最多降级重发几次。两次覆盖「裁工具输出」与「压缩」各一次。
const MAX_RESENDS: usize = 2;

/// 可降级重发的错误：超窗（裁/压缩直接有效）与模型端模板拒绝（裁剪后重渲可能通过）。
fn degradable(e: &anyhow::Error) -> bool {
    is_context_overflow(e) || is_template_refusal(e)
}

/// 裁剪占位哨兵：幂等判定用——已裁过的消息不再裁（也不重复归档）。
const TRIMMED_PREFIX: &str = "[工具输出已省略";
/// 归档失败（无可回取路径）时用的占位：告诉模型这里本来有结果、以及为什么没了。
const TRIMMED: &str = "[工具输出已省略：上下文超限，为继续本轮对话而裁剪]";

/// 发起一轮流式对话；命中超窗就先降级再重发。
///
/// `rebuild` 是「从库里重建上下文」的入口：压缩会整段替换历史，必须重新读一遍，
/// 不能拿降级前的旧消息继续发。
///
/// 入参是 [`AgentRuntime`]：编排 worker 复用这条路径，手里只有 store / models。
pub(crate) async fn stream(
    rt: &AgentRuntime,
    sess: &SessionRow,
    endpoint: &EndpointRow,
    req: &provider::ChatRequest,
    rebuild: &(dyn Fn() -> Result<Vec<provider::ChatMessage>> + Send + Sync),
    cancel_rx: &mut watch::Receiver<bool>,
    binding_revision: Option<crate::knowledge::delivery::BindingAtTurn>,
) -> Result<mpsc::Receiver<Result<Delta>>> {
    let api_key = rt.models.api_key(endpoint)?;
    // 降级只动这份副本：库里的历史与调用方手里的 req 都不受影响。
    let mut req = req.clone();
    let delivery = binding_revision.map(|binding| crate::knowledge::delivery::Delivery {
        store: &rt.store,
        sid: &sess.id,
        project: sess.project_id.as_deref().unwrap_or_default(),
        binding,
        endpoint,
        window: rt
            .endpoints
            .cached_window(&endpoint.id, Some(req.model.as_str()))
            .map_or(0, |v| v.0),
    });
    let mut resends = 0usize;
    loop {
        match provider::stream_checked(
            &endpoint.base_url,
            api_key.as_deref(),
            &req,
            delivery.as_ref().map(|d| d as &dyn provider::RequestCheck),
        )
        .await
        {
            Ok(rx) => return Ok(rx),
            Err(e) if degradable(&e) && resends < MAX_RESENDS => {
                // 第一段只在还没裁过时做；没得裁就直接跳到压缩，不拿同一请求再撞。
                let trimmed = if resends == 0 {
                    trim_history_tool_outputs(&mut req.messages, &archive_root(&rt.store))
                } else {
                    0
                };
                if trimmed > 0 {
                    resends += 1;
                    let note = format!("[系统] {e}——已省略 {trimmed} 条历史工具输出后重试。");
                    record_system_note(&rt.store, &sess.id, &note);
                    continue;
                }
                compact_and_rebuild(rt, sess, &mut req, rebuild, cancel_rx).await?;
                resends += 1;
            }
            Err(e) if is_context_overflow(&e) => {
                // 显式准入失败语义（B3）：降级耗尽仍超限 → 显式报错附本地尺寸诊断。
                let diag =
                    context_guard::admission_diagnostic(rt, sess, endpoint, api_key.as_deref())
                        .await;
                return Err(anyhow!("{e}\n{diag}"));
            }
            Err(e) => return Err(e),
        }
    }
}

/// 第二段降级：压缩历史（等价 `/compact`）后重建上下文。
async fn compact_and_rebuild(
    rt: &AgentRuntime,
    sess: &SessionRow,
    req: &mut provider::ChatRequest,
    rebuild: &(dyn Fn() -> Result<Vec<provider::ChatMessage>> + Send + Sync),
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<()> {
    let note = run_compact(rt, sess, cancel_rx, None).await?;
    // 与手动 /compact 一样留可见说明，否则用户只发现历史凭空变短了。
    record_system_note(
        &rt.store,
        &sess.id,
        &format!("[系统] 降级压缩后重试：{note}"),
    );
    req.messages = rebuild()?;
    Ok(())
}

/// 把历史工具输出裁成「省略 + 归档路径」占位符，返回裁掉几条（A3：裁后可回取）。
///
/// 只清空正文，不动 `tool_calls` / `tool_call_id` / `name`：OpenAI 兼容服务端要求
/// assistant 的每个 tool_call 都有对应结果的 tool 消息，删消息本身会直接 400。
/// **最近一组**工具调用的结果留着——那是模型刚拿到的东西，裁了只会让它重复调用。
/// 裁前把原文全文写入归档目录，占位符携带归档路径；归档失败退回纯占位并留痕。
fn trim_history_tool_outputs(msgs: &mut [provider::ChatMessage], root: &Path) -> usize {
    let keep_from = msgs
        .iter()
        .rposition(|m| m.tool_calls.as_ref().is_some_and(|c| !c.is_empty()))
        .map_or(msgs.len(), |i| i + 1);
    let mut n = 0;
    for (i, m) in msgs.iter_mut().enumerate() {
        if m.role == "tool" && i < keep_from && !m.content.starts_with(TRIMMED_PREFIX) {
            let original = std::mem::take(&mut m.content);
            let chars = original.chars().count();
            m.content = match archive_text(root, &original) {
                Ok(path) => format!(
                    "{TRIMMED_PREFIX}：上下文超限，为继续本轮对话而裁剪；原文 {chars} 字符已归档至 {}]",
                    path.display()
                ),
                Err(e) => {
                    log::warn!("历史工具输出归档失败，仅做省略：{e}");
                    TRIMMED.to_string()
                }
            };
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests;
