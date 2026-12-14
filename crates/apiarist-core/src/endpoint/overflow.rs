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
) -> Result<mpsc::Receiver<Result<Delta>>> {
    let api_key = rt.models.api_key(endpoint)?;
    // 降级只动这份副本：库里的历史与调用方手里的 req 都不受影响。
    let mut req = req.clone();
    let mut resends = 0usize;
    loop {
        match provider::stream_chat(&endpoint.base_url, api_key.as_deref(), &req).await {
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
mod tests {
    use super::*;
    use crate::provider::ToolCall;
    use std::path::PathBuf;

    fn msg(role: &str, content: &str, calls: Vec<ToolCall>) -> provider::ChatMessage {
        provider::ChatMessage {
            role: role.into(),
            content: content.into(),
            tool_calls: (!calls.is_empty()).then_some(calls),
            ..Default::default()
        }
    }

    fn call(id: &str) -> ToolCall {
        ToolCall {
            id: id.into(),
            call_type: "function".into(),
            function: crate::provider::FunctionCall {
                name: "read_file".into(),
                arguments: "{}".into(),
            },
        }
    }

    /// 一轮工具调用的完整形状：assistant(带 tool_calls) + tool(结果)。
    fn tool_turn(id: &str, out: &str) -> Vec<provider::ChatMessage> {
        vec![
            msg("assistant", "", vec![call(id)]),
            msg("tool", out, vec![]),
        ]
    }

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("apiarist-overflow-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 读出 root 下全部归档内容（排序）——断言「裁后可回取」用。
    fn archive_contents(root: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|e| std::fs::read_to_string(e.path()).unwrap())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn trims_history_but_keeps_the_latest_tool_results() {
        let root = temp_root("trim");
        let mut msgs = vec![msg("system", "你是助手", vec![])];
        msgs.extend(tool_turn("c1", "第一轮的文件内容"));
        msgs.extend(tool_turn("c2", "第二轮的文件内容"));
        // 最后一组：模型刚拿到的结果，裁了它会让它再调一次
        msgs.extend(tool_turn("c3", "第三轮的文件内容"));

        assert_eq!(
            trim_history_tool_outputs(&mut msgs, &root),
            2,
            "只裁前两轮的 2 条"
        );
        for idx in [2, 4] {
            assert!(
                msgs[idx].content.starts_with(TRIMMED_PREFIX),
                "占位携带省略哨兵：{}",
                msgs[idx].content
            );
            assert!(
                msgs[idx].content.contains("已归档至"),
                "占位携带归档路径（裁后可回取）：{}",
                msgs[idx].content
            );
        }
        assert_eq!(
            archive_contents(&root),
            vec![
                "第一轮的文件内容".to_string(),
                "第二轮的文件内容".to_string()
            ],
            "归档内容与原输出一致（排序后）"
        );
        assert_eq!(msgs[6].content, "第三轮的文件内容");
        assert_eq!(msgs[0].content, "你是助手", "system 不在裁剪范围");
    }

    /// 裁的是正文，不是结构：tool_call_id / name / tool_calls 必须原样留着，
    /// 否则服务端会判协议违规（悬空 tool_call），比超窗更难查。
    #[test]
    fn trim_keeps_tool_protocol_structure() {
        let root = temp_root("struct");
        let mut msgs = tool_turn("c1", "很长的文件内容");
        msgs[1].tool_call_id = Some("c1".into());
        msgs[1].name = Some("read_file".into());
        trim_history_tool_outputs(&mut msgs, &root);
        assert_eq!(msgs.len(), 2, "消息条数不能变");
        assert_eq!(msgs[1].tool_call_id.as_deref(), Some("c1"));
        assert_eq!(msgs[1].name.as_deref(), Some("read_file"));
        assert_eq!(msgs[0].tool_calls.as_ref().unwrap()[0].id, "c1");
    }

    #[test]
    fn trim_is_idempotent_and_empty_when_nothing_to_trim() {
        let root = temp_root("idem");
        let mut msgs = tool_turn("c1", "结果");
        assert_eq!(
            trim_history_tool_outputs(&mut msgs, &root),
            0,
            "只有一组时全留着"
        );

        let mut msgs = vec![msg("user", "问", vec![])];
        msgs.extend(tool_turn("c1", "结果"));
        msgs.extend(tool_turn("c2", "结果"));
        assert_eq!(trim_history_tool_outputs(&mut msgs, &root), 1);
        let trimmed = msgs[2].content.clone();
        assert_eq!(
            trim_history_tool_outputs(&mut msgs, &root),
            0,
            "再裁一次没有新目标"
        );
        assert_eq!(msgs[2].content, trimmed, "已裁内容不被二次覆盖");
        assert_eq!(archive_contents(&root).len(), 1, "不重复归档");
    }

    /// 归档失败（根路径被文件占位）退回原纯占位——降级透明，裁剪计数不受影响。
    #[test]
    fn trim_falls_back_to_plain_placeholder_when_archive_fails() {
        let root = temp_root("fail");
        let blocker = root.join("blocker");
        std::fs::write(&blocker, "x").unwrap();

        let mut msgs = tool_turn("c1", "很长的文件内容");
        msgs.extend(tool_turn("c2", "第二轮"));
        assert_eq!(
            trim_history_tool_outputs(&mut msgs, &blocker),
            1,
            "归档失败不影响裁剪计数"
        );
        assert_eq!(msgs[1].content, TRIMMED, "归档失败退回原占位文案");
    }

    /// 降级链入口判定：超窗与模板拒绝放行，限流/鉴权不能进（会白压历史）。
    #[test]
    fn degradable_accepts_overflow_and_template_refusal_only() {
        assert!(degradable(&provider::classify_status(413, "too large")));
        assert!(degradable(&provider::classify_status(
            400,
            "chat template refused"
        )));
        assert!(!degradable(&provider::classify_status(429, "rate limit")));
    }
}
