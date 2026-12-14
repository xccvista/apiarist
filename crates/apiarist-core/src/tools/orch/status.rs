//! `orch_status`：只读查询编排与子任务进度。

use super::is_terminal;
use super::{ToolEnv, ToolOutcome};
use anyhow::{Context, Result};
use serde_json::Value;

/// 查询编排进度：不带 scopeId 列全部，带 scopeId 列单个编排的子任务明细。
pub(super) fn status(env: &ToolEnv<'_>, args: &Value) -> Result<ToolOutcome> {
    let session = env.store.get_session(env.session_id)?;
    let Some(project_id) = session.and_then(|s| s.project_id) else {
        return Ok(ToolOutcome::err("当前会话未绑定项目，无法查询编排。"));
    };
    let scope_filter = args
        .get("scopeId")
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let scopes = env.store.list_scopes(&project_id, false)?;
    let scope = match scope_filter {
        Some(sid) => scopes
            .into_iter()
            .find(|s| s.id == sid)
            .context("未找到该编排（scopeId 不存在或已删除）。")?,
        None => {
            if scopes.is_empty() {
                return Ok(ToolOutcome::ok(
                    "当前项目下还没有编排。可用 orch_create 创建。".to_string(),
                ));
            }
            let mut lines = vec![format!("当前项目共 {} 个编排：", scopes.len())];
            for s in &scopes {
                let tasks = env.store.list_tasks(&project_id, Some(&s.id))?;
                let total = tasks.len();
                let verified = tasks.iter().filter(|t| t.status == "verified").count();
                lines.push(format!(
                    "- {}「{}」{} · {} · 子任务 {verified}/{total} 已验证（scope={}）",
                    s.source, s.name, s.mode, s.status, s.id
                ));
            }
            lines.push("用 orch_status + scopeId 查看单个编排的子任务明细。".to_string());
            return Ok(ToolOutcome::ok(lines.join("\n")));
        }
    };

    let tasks = env.store.list_tasks(&project_id, Some(&scope.id))?;
    let total = tasks.len();
    let verified = tasks.iter().filter(|t| t.status == "verified").count();
    let failed = tasks.iter().filter(|t| t.status == "failed").count();
    let mut out = format!(
        "编排「{}」（{} · {} · join={}）：子任务 {verified}/{total} 已验证",
        scope.name, scope.mode, scope.status, scope.join_semantics
    );
    if failed > 0 {
        out.push_str(&format!("，{failed} 个失败"));
    }
    out.push('\n');
    for t in &tasks {
        // 终态任务标出来，非终态附看门狗档位，便于模型判断要不要 orch_cancel。
        let mark = if is_terminal(&t.status) {
            ""
        } else {
            " · 进行中"
        };
        // 命令子任务亮出命令本身；有结果时附一句摘要（claim.text 即 TaskResult.summary）。
        let mut line = format!("  - [{}] {}（task={}）{mark}", t.status, t.title, t.id);
        if t.kind == "command" {
            line.push_str(&format!(
                " · 命令执行：{}",
                t.command.as_deref().unwrap_or("")
            ));
        }
        if let Some(text) = t
            .claim
            .as_ref()
            .and_then(|c| c.get("text"))
            .and_then(|v| v.as_str())
        {
            let one_line = text.replace('\n', " ");
            line.push_str(&format!(" · 结果：{}", clip_summary(&one_line, 120)));
        }
        out.push_str(&line);
        out.push('\n');
    }
    Ok(ToolOutcome::ok(out))
}

/// 摘要单行化截断：超长按字符截断并加省略号。
fn clip_summary(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}
