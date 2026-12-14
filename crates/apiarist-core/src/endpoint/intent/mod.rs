//! 第一方「意图识别」能力（ADR 0018）：主轮之前，用**当前会话已绑定的模型**
//! 对本轮输入做一次封闭词表判定，结论**只落盘与投影，不进提示词**。
//!
//! 四条边界（写在这里是为了让后来者不会顺手越线）：
//! 1. 判定结果**不参与**授权、工具子集裁剪、skill 自动激活——`IntentOutcome`
//!    字段私有、只暴露文案与落盘载荷，编译期就断掉「拿 intent 去判事」的路。
//! 2. 旁路失败（超时 / 取消 / 非 JSON / 词表外值）一律降级为「本轮没有这份参考」，
//!    **绝不把错误冒到主轮**——主轮不因意图旁路而中断。
//! 3. 提示词与词表文件化在 `<data_dir>/intent/PROMPT.md`，读文件优先、常量兜底
//!    （黑箱能力必须有可改的文本入口）。
//! 4. system 里只有与结论无关的**常驻机制段**（`mechanism`），结论写
//!    `<会话工作目录>/.apiarist/intent.json`，模型自主决定要不要 `read_file`。
//!    投影行 `kind='intent'` 被 `context::build_messages` 排除，只进界面。
//!
//! 触发面（一期裁定）：只在**会话首轮**与 **`/compact` 之后**调用模型，其余轮由
//! L0 确定性短路跳过。调研实测本地模型单次调用 10–90s，每轮前置会把交互拖死，
//! 而判定结果一期没有任何判定权，不值这个延迟。
//!
//! 拆分：`asset` 文本资产与能力位，`parse` 词表与输出解析，`recognize` 触发判定与
//! 旁路调用，`mechanism` 结论的对外摊开（机制段 / 落盘 / 投影）。

mod asset;
mod mechanism;
mod parse;
mod recognize;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use serde_json::json;
use tokio::sync::{mpsc, watch};

use super::*;
use crate::audit::{self, AuditEvent};
use crate::state::SessionRow;

use asset::intent_enabled;
use recognize::{is_fresh_context, needs_recognition, recognize_once};

pub(crate) use asset::ensure_intent_capability;

/// 组装本轮 system：编排摘要 → 行业包摘要 → 意图机制段 →（obscura 在场时）
/// 浏览器引擎工具摘要 → 命令贡献点（末位）→（按需）一次旁路判定。
///
/// **布局不变量（B2FU2）**：段按「易变性升序」拼装——常驻稳定段在前、每消息可变的
/// 命令贡献点恒在末位。这样稳定前缀跨轮字节级不变，推理端的前缀缓存
/// （vLLM automatic prefix caching）才能命中；把可变段放前面会一次作废整段前缀。
///
/// 判定结论**不拼进返回值**：它写文件 + 投影 + 审计，system 只多出机制段。
/// `sess` 传**落库本轮用户消息之前**的会话行：`message_count == 0` 即会话首轮；
/// `== 1` 且那条是摘要即 `/compact` 之后。两种情况都必须重新判定。
/// 结论落点取自 `sess.working_dir`（调用方已确保目录存在）。
pub(crate) async fn compose_turn_system(
    app: &Arc<App>,
    sess: &SessionRow,
    text: &str,
    extra: Option<String>,
    out_tx: &mpsc::Sender<String>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> String {
    // 编排 skill 摘要常驻注入（何时该编排、如何拆分），逻辑在 capability::append_orch_summary。
    let mut system_prompt =
        crate::capability::append_orch_summary(app.config.system_prompt.clone());
    // 行业包摘要同样常驻注入（阶段 / 业务流程 / 阶段门）：包声明的流程模型每轮都要知道，
    // 否则行业 tab 选的包对对话毫无影响。取不到就原样返回，不阻断本轮。
    system_prompt = crate::industry::append_industry_brief(system_prompt, &app.store, sess);

    let enabled = intent_enabled(&app.store);
    if enabled {
        // 机制段与本轮是否判定无关：上一轮的结论还在文件里，模型随时可能用得上。
        system_prompt = mechanism::append_mechanism(system_prompt);
    }

    // 浏览器引擎工具摘要：obscura 已连接时注入（模型需要知道当前环境可用的
    // 浏览器工具清单）；未连接注入空串原样，与接入前逐字节一致。
    // 落点在命令贡献点之前（布局不变量：贡献点恒在末位）。
    system_prompt = crate::browser::tool_summary::append_obscura_summary(
        system_prompt,
        &crate::browser::tool_summary::obscura_tool_names(&app.mcp.definitions()),
    );

    // 命令贡献点（Skill / 插件）注入本轮 system，**恒在末位**（布局不变量，见上）。
    // 不改写落库的用户消息。
    if let Some(extra) = extra {
        system_prompt = format!("{system_prompt}\n\n{extra}");
    }

    let session_id = sess.id.as_str();
    let fresh = is_fresh_context(&app.store, session_id, sess.message_count);
    if !enabled || !needs_recognition(text, fresh) || *cancel_rx.borrow() {
        return system_prompt;
    }
    let started = Instant::now();
    let outcome = match recognize_once(app, sess, text, out_tx, cancel_rx).await {
        Ok(outcome) => outcome,
        Err(e) => {
            // 主轮继续；原因进日志，不弹成错误（旁路失败不得影响本轮）。
            log::warn!("意图识别失败，本轮不留结论：{e}");
            return system_prompt;
        }
    };
    if outcome.is_unrecognized() {
        // 一期不自动追问：结构化澄清通道（ask_user 工具）还不存在，
        // 正文里问一句会直接结束本轮，体验更差。追问等 ask_user 落地再接。
        log::debug!("意图判定为 NONE（置信 {:.2}）", outcome.confidence());
    }
    let working_dir = PathBuf::from(sess.working_dir.clone().unwrap_or_default());
    mechanism::write_outcome(&working_dir, &outcome);
    mechanism::record_projection(&app.store, session_id, &outcome.as_context_note());
    let mut ev = AuditEvent::new(Some(session_id.to_string()), "intent.recognize");
    ev.detail = Some(json!({
        "intent": outcome.label(),
        "confidence": outcome.confidence(),
        "elapsedMs": started.elapsed().as_millis() as u64,
    }));
    audit::record(&app.store, ev);
    system_prompt
}
