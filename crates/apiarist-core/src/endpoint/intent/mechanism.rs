//! 判定结论的「对外摊开」：常驻机制段、结论落盘、会话流投影行。
//!
//! 核心裁定（ADR 0018 D3）：**判定文本不进 system**。system 里只放一段与结论无关、
//! 每轮字节相同的机制说明——类比内置编排 skill 的「摘要常驻 + 正文按需读」，
//! 让模型自己决定什么时候读、读什么。结论本身落在会话工作目录内的 `intent.json`，
//! 用现成的 `read_file` 读（目录内免授权，不会弹授权卡）。
//!
//! 这么做的原因：结论一旦进 system，就会在**之后每一轮**反复回灌上下文，
//! 而它只在首轮/压缩那一刻有意义；写文件则不占 token，模型不读就什么都不发生。

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};

use super::parse::IntentOutcome;
use crate::logging::LogErr;
use crate::state::{MessageInput, Store};

/// 常驻机制段。**刻意不含任何判定结论与词表取值**——含了就等于把结论塞回提示词，
/// 也让「模型自主决定读不读」变成一句空话。测试会逐词表值断言这些词不出现在 system
/// （连 `NONE` 这种只解释词表的字样也不行：护栏要能一句话说明白）。
const MECHANISM_MD: &str = "[意图识别 · 内置能力]\n\
本会话首轮与 /compact 后，内核用当前模型判定一次任务类型，结论写入 .apiarist/intent.json（intent / confidence / reason）。\n\
结论仅供参考，不作为授权或工具选择依据；判不出时文件里也会如实标出，不要替内核猜。\n\
觉得对判断有帮助再 read_file 读取，没帮助就别读。";

/// 结论文件相对会话工作目录的位置（`read_file` 的相对路径以此为基准）。
const REL_PATH: &str = ".apiarist/intent.json";

/// 追加常驻机制段。只在能力开启时调用——关着还宣传机制，等于提示词里说谎。
pub(super) fn append_mechanism(system_prompt: String) -> String {
    format!("{system_prompt}\n\n{MECHANISM_MD}")
}

/// 结论文件路径（会话工作目录已按会话隔离，不需要再按 sessionId 分文件）。
pub(super) fn outcome_path(working_dir: &Path) -> PathBuf {
    working_dir.join(REL_PATH)
}

/// 覆盖写结论文件（`/compact` 后重新判定即覆盖旧结论）。
///
/// 失败只告警不抛错：读不到文件的后果是「本轮模型没有这份参考」，
/// 不该把主轮拖下水（边界 2：旁路失败一律降级）。
pub(super) fn write_outcome(working_dir: &Path, outcome: &IntentOutcome) {
    let path = outcome_path(working_dir);
    let written: Result<()> = (|| {
        let parent = path
            .parent()
            .with_context(|| format!("结论文件没有父目录：{}", path.display()))?;
        std::fs::create_dir_all(parent)
            .with_context(|| format!("创建意图结论目录失败：{}", parent.display()))?;
        let text =
            serde_json::to_string_pretty(&outcome.as_payload()).context("序列化意图结论失败")?;
        std::fs::write(&path, text).with_context(|| format!("写入意图结论失败：{}", path.display()))
    })();
    if let Err(e) = written {
        log::warn!("意图结论落盘失败（本轮模型将读不到该文件）：{e}");
    }
}

/// 会话流投影行，`kind='intent'`：让用户在界面上看得见判了什么（看得见才关得掉）。
///
/// 该 kind 被 `context::build_messages` 排除，因此**只进界面、不进模型上下文**；
/// 借用 `kind='system'` 会把文本顺带喂回模型，这正是本模块要避免的事。
pub(super) fn record_projection(store: &Store, session_id: &str, text: &str) {
    store
        .add_message_typed(MessageInput {
            session_id,
            role: "assistant",
            content: text,
            usage: None,
            reasoning: None,
            tool_json: None,
            kind: "intent",
            dedup_key: None,
        })
        .ignore_with_log("意图投影落库");
}
