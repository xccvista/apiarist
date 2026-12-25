//! worker：提示词构建。
//!
//! worker 是「无人值守的执行者」，拿不到父会话与编排模型脑子里的上下文，
//! 所以任务定义、上游结果与环境边界必须在这里显式给全（v26 上下文增强波）：
//! - 任务正文 `description`（缺省回退标题）与语义核对共用同一份定义；
//! - pipeline 上游的完成声明与产物摘录按 `task_deps` 注入（有界）；
//! - 项目根（只读参考）与交付目录的写边界，避免 worker 派发/执行时踩空。

use std::path::Path;

use crate::provider::ChatMessage;
use crate::state::{ScopeRow, TaskRow};
use crate::worktree::ISOLATION_WORKTREE;
use serde_json::Value;

use super::verify_input::verify_artifacts;
use super::*;

/// 无角色时的通用 worker 人设（D5：有角色绑定时在其后追加「角色要求」行）。
///
/// 全文与理由在 `docs/design/worker-execution-spec.md`。这里只放**每轮都必须在场**的
/// 四条硬要求，长理由不进 system——它每轮都占预算。
const EXEC_SYSTEM_BASE: &str =
    "你是 apiarist 的编排 worker。只完成给定任务，输出可核对的交付正文；\
不要声称执行了未执行的动作，也不要补充与任务无关的内容。\
需要产出文件时，必须实际调用 write_file 工具（path 只写文件名，会自动落到交付目录）；\
只在正文里贴代码或写 shell 命令并声称已保存，都不算完成。\
边做边落盘：每完成一处就写一次盘，不要攒到最后一次性交付——\
你的输出可能被长度上限截断，攒着的结果是前面的工作全部作废。\
做不完就诚实收尾：明确写出「已完成 / 未完成 / 下一步」，\
绝不把没做完的说成做完了，也绝不为了收尾而编造结果。\
不要执行 git commit、git merge，也不要调用 worktree_request_merge：\
合并回主线是人工批准事件，不属于执行者的职责。";

/// 单个上游任务注入 worker 上下文的摘录上限（v26）：声明与产物都按此有界。
const UPSTREAM_EXCERPT: usize = 4_000;

/// 按 `task_deps` 收集**直接上游**已完成任务的声明与产物摘录（v26）。
/// 无上游 / 读取失败返回空串：上游上下文是增强，不是硬依赖。
/// `pub(crate)`：调度器派发面（`orchestrator::dispatch`）与降级路径共用。
pub(crate) fn collect_upstream_context(store: &crate::state::Store, task: &TaskRow) -> String {
    let deps = store.list_task_deps(&task.scope_id).unwrap_or_default();
    let mut out = String::new();
    for (_, up) in deps.iter().filter(|(d, _)| d == &task.id) {
        let Ok(Some(u)) = store.get_task(up) else {
            continue;
        };
        let claim = u
            .claim
            .as_ref()
            .and_then(|c| c.get("text"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if claim.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "\n### {}：{}\n{}",
            u.title,
            u.status,
            truncate(claim, UPSTREAM_EXCERPT)
        ));
        // 产物摘录：只取文本类产物的正文前段，让下游能接着做。
        if let Some(Value::Array(parts)) = &u.artifacts {
            for p in parts {
                if let Some(text) = p.get("text").and_then(|v| v.as_str()) {
                    out.push_str(&truncate(text, UPSTREAM_EXCERPT));
                    break;
                }
            }
        }
    }
    out
}

/// 任务定义：正文优先，缺省回退标题（v26）。
fn task_brief(task: &TaskRow) -> &str {
    task.description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .unwrap_or(&task.title)
}

/// worker 的 user 消息素材（[`ExecContext`]）：环境边界与上游结果，都可空。
pub(crate) struct ExecContext<'a> {
    /// 项目根目录：worker 的写边界是隔离工作目录，项目根只读参考；None = 不注入。
    pub project_root: Option<&'a Path>,
    /// 交付目录（worker 子会话 working_dir）：交付物写这里；None = 不注入
    /// （单次补全降级路径没有会话工作目录）。
    pub work_dir: Option<&'a Path>,
    /// 上游任务的完成声明摘录（按 `task_deps` 注入；无上游为空）。
    pub upstream: &'a str,
    /// 工作态账本活跃条目（D2；`ledger::collect_ledger` 渲染，无条目为空）。
    pub ledger: &'a str,
}

pub(crate) fn build_exec_messages(
    task: &TaskRow,
    scope: &ScopeRow,
    role_prompt: Option<&str>,
    ctx: &ExecContext<'_>,
) -> Vec<ChatMessage> {
    vec![
        ChatMessage {
            role: "system".into(),
            content: exec_head(role_prompt),
            ..Default::default()
        },
        ChatMessage {
            role: "user".into(),
            content: task_card(task, scope, ctx),
            ..Default::default()
        },
    ]
}

/// 角色 prompt（台账 D5）拼进人设：角色要求覆盖通用 worker 人设。
fn exec_head(role_prompt: Option<&str>) -> String {
    match role_prompt.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => format!("{EXEC_SYSTEM_BASE}\n角色要求：{p}"),
        None => EXEC_SYSTEM_BASE.to_string(),
    }
}

/// worker 每轮都要在场的 system：**人设 + 角色要求 +（obscura 在场时）工具摘要 + 任务卡全文**。
///
/// 任务卡必须进 system，不能只作为首条用户消息：上下文每轮从库里按条数预算从尾部
/// 重建，长任务跑久了首条用户消息会出窗，任务定义随之消失——模型于是忘了自己在干什么。
/// system 每轮重建，是唯一能保证「任务定义恒在场」的位置。
///
/// `obscura_tools` 是调用方从 MCP 注册表收集的 obscura 工具名（见
/// [`crate::browser::tool_summary`]）：与主会话 `compose_turn_system` 同一口径——
/// 在场注入、缺省逐字节与接入前一致。worker 与主会话共用同一 MCP 池
/// （`turn.rs` 统一装配工具），所以摘要口径也一致。
pub(crate) fn exec_system(
    task: &TaskRow,
    scope: &ScopeRow,
    role_prompt: Option<&str>,
    ctx: &ExecContext<'_>,
    obscura_tools: &[String],
) -> String {
    let head =
        crate::browser::tool_summary::append_obscura_summary(exec_head(role_prompt), obscura_tools);
    format!("{head}\n\n{}", task_card(task, scope, ctx))
}

/// 任务卡正文：任务定义 + 上游结果 + 环境边界 + 交付格式。
pub(crate) fn task_card(task: &TaskRow, scope: &ScopeRow, ctx: &ExecContext<'_>) -> String {
    let mut user = format!(
        "项目：{}\n编排：{}（模式 {}，并发 {}）\n任务：{}",
        task.project_id, scope.name, scope.mode, scope.concurrency, task.title,
    );
    // 任务正文与标题不同时才追加：避免同一句话重复两遍。
    if let Some(d) = task
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty() && *d != task.title.trim())
    {
        user.push_str(&format!("\n\n任务说明：\n{d}"));
    }
    if !ctx.upstream.is_empty() {
        user.push_str(&format!(
            "\n\n上游任务已完成，其结果可作为你的输入：\n{}",
            ctx.upstream
        ));
    }
    super::ledger::push_ledger_section(&mut user, ctx.ledger);
    if let Some(dir) = ctx.work_dir {
        if scope.isolation == ISOLATION_WORKTREE {
            user.push_str(&format!(
                "\n\n[工作目录] {}：这是项目仓库的一个 git worktree，由你独占。\n\
请直接用 write_file / read_file 在这里改源码（path 写相对路径即可）。\n\
改动结束后内核会自动把它们提交到你这条分支；合并回主线是人工批准事件，\n\
你不要尝试合并，也不要切换到别的分支。",
                dir.display()
            ));
        } else {
            user.push_str(&format!(
                "\n\n[交付目录] {}：你的中间产物与交付文件都写在这里。\
调用 write_file 时 path 直接写文件名（如 stats_mean.py），不要拼绝对路径、\
不要带目录名——工具会自动写到交付目录。",
                dir.display()
            ));
        }
    }
    match ctx.project_root {
        Some(root) if scope.isolation == ISOLATION_WORKTREE => user.push_str(&format!(
            "\n[项目目录] {}：主线检出，只读参考。你的改动只写上面那个工作区，\
不要写这里——写边界由内核强制，越界写入会被直接拒绝。",
            root.display()
        )),
        Some(root) => user.push_str(&format!(
            "\n[项目目录] {}：只读参考，禁止写入（跨会话硬边界）。需要产出改动时，\
把完整文件内容写进交付目录，由编排流程决定如何落回项目。",
            root.display()
        )),
        None => user.push_str("\n[项目目录] 本项目未配置根目录；除交付目录外不要写其他路径。"),
    }
    user.push_str(
        "\n\n请先用工具把交付文件写入交付目录，再给出交付正文（Markdown，尽量具体、可核对）。\
最后另起一行输出：CLAIM: 一句话说明你实际完成了什么。",
    );
    user
}

pub(crate) fn build_verify_messages(task: &TaskRow, scope: &ScopeRow) -> Vec<ChatMessage> {
    let claim = task
        .claim
        .as_ref()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "null".into());
    let evidence = task
        .evidence
        .as_ref()
        .map(|v| truncate(&v.to_string(), 8_000))
        .unwrap_or_else(|| "[]".into());
    let artifacts = verify_artifacts(task);
    vec![
        ChatMessage {
            role: "system".into(),
            content: "你是独立的语义核对器。只依据任务要求与可核对证据判断是否真正完成；不得替 worker 补全，也不得把空洞声称当作完成。\
`delivered_files` 是交付目录的实际文件清单（含文件名与正文摘录），是文件已落盘的客观证据；\
正文里贴代码但清单为空，说明文件并未真正写入。\
完成声明 claim 由内核从最终正文提取（优先 CLAIM: 行，缺失时取正文前 200 字符），\
model_output 产物是去掉 CLAIM: 行后的正文；不要仅因缺少 CLAIM: 字样判 fail，\
也不要在正文摘录之外臆测未展示内容。\
判定规则：只有上方证据与产物摘录能逐项支撑任务要求时才判 pass；发现与任务要求明确不符判 fail；\
关键正文未展示或被截断、只有文件名缺内容、或缺必需的客观运行结果以致无法确认时，判 unknown 并在 reason 写明缺什么证据，不要猜 pass。\
完成声明是作者单方自述，放在最后仅供对照，不能单独作为 pass 依据。\
只输出严格 JSON：{\"reason\":\"不超过 300 字，先写核对依据\",\"verdict\":\"pass\"|\"fail\"|\"unknown\"}"
                .into(),
            ..Default::default()
        },
        ChatMessage {
            role: "user".into(),
            content: format!(
                "项目：{}\n编排：{}\n任务：{}\n\n任务定义：{}\n\n证据：{}\n\n产物与落盘清单：{}\n\n完成声明（作者单方自述，仅供参考，不得单独作为通过依据）：{}",
                task.project_id,
                scope.name,
                task.title,
                task_brief(task),
                evidence,
                artifacts,
                claim
            ),
            ..Default::default()
        },
    ]
}

/// 合并窗口核对提示：窗口内全部事件一次送入，禁止逐条唤醒模型。
pub(crate) fn build_window_messages(batch: &WindowBatch) -> Vec<ChatMessage> {
    let mut lines = String::new();
    for e in &batch.events {
        lines.push_str(&format!(
            "#{} [{}] {}：{}\n",
            e.seq, e.category, e.kind, e.message
        ));
    }
    vec![
        ChatMessage {
            role: "system".into(),
            content:
                "你是 apiarist 的编排窗口核对器。一批事件已在合并窗口内汇总，只做一次概要判断：\
是否出现重复失败、租约异常、谎报完成、终态冲突等风险。你只给建议，不改写任务终态。\
只输出严格 JSON：{\"risk\":\"none|low|high\",\"summary\":\"不超过 120 字\"}"
                    .into(),
            ..Default::default()
        },
        ChatMessage {
            role: "user".into(),
            content: format!(
                "项目：{}\n窗口事件（{} 条）：\n{}",
                batch.project_id,
                batch.events.len(),
                lines
            ),
            ..Default::default()
        },
    ]
}
