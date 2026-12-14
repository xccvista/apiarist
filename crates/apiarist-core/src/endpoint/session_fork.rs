//! /fork（D3）：会话分叉——把消息前缀复制进一个新会话，独立工作目录继续聊。
//!
//! 单一实现：斜杠命令 `/fork` 与 RPC `session/fork` 都走本模块。
//! 命令侧的编号（保留到第 N 条用户消息）在这里换算成 revision；RPC 侧直接给。

use anyhow::Result;
use std::sync::Arc;

use crate::state::SessionRow;

use super::*;

/// 分叉结果：新会话 id、名称、复制的消息条数、新工作目录。
#[derive(Debug, Clone)]
pub(crate) struct ForkReport {
    pub session_id: String,
    pub name: String,
    pub copied: usize,
    pub working_dir: Option<String>,
}

/// 命令与 RPC 的共同入口：新会话沿用源会话的端点 / 模型 / 项目，
/// 工作目录独立分配（分叉里写文件不碰源会话的目录）。
pub(crate) fn execute_fork(
    app: &Arc<App>,
    sess: &SessionRow,
    upto_revision: Option<i64>,
) -> Result<ForkReport> {
    if let Some(r) = upto_revision {
        anyhow::ensure!(r >= 1, "分叉版本号须 ≥ 1");
    }
    let name = format!("分叉自 {}", sess.name);
    let created = app.store.create_session(
        &name,
        sess.provider_ref.as_deref(),
        sess.model.as_deref(),
        None,
        sess.project_id.as_deref(),
        "main",
    )?;
    let created = assign_working_dir(app, &created, None)?;
    let copied = app
        .store
        .copy_messages_prefix(&sess.id, &created.id, upto_revision)?;
    Ok(ForkReport {
        session_id: created.id,
        name,
        copied,
        working_dir: created.working_dir,
    })
}

/// 分叉报告文案（命令输出；RPC 走结构化 JSON，不用它）。
pub(crate) fn format_fork_report(report: &ForkReport) -> String {
    format!(
        "已分叉出新会话 {}（{}，复制 {} 条消息，工作目录 {}）。\n源会话不受影响；新会话里可继续对话。",
        report.session_id,
        report.name,
        report.copied,
        report.working_dir.as_deref().unwrap_or("?")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fork_report_formatting_mentions_session_name_and_count() {
        let report = ForkReport {
            session_id: "s-new".into(),
            name: "分叉自 旧会话".into(),
            copied: 3,
            working_dir: Some("/w/s-new".into()),
        };
        let text = format_fork_report(&report);
        assert!(text.contains("s-new"), "报告要带新会话 id");
        assert!(text.contains("旧会话"));
        assert!(text.contains("3 条消息"));
        assert!(text.contains("/w/s-new"));
    }
}
