//! clap 子命令定义：按命令域分文件，各文件用 `pub(crate) use *` 汇到 `args::` 根。
//!
//! - `command` 顶层 `Command` 与平台配置类小命令（chain/schedule/sandbox/settings/capability/write_intent）
//! - `records` 记录与资料域（inbox/audit/asset/knowledge）
//! - `orchestration` 编排与项目域（industry/project/orch/scope/task）
//! - `runtime` 运行时域（session/model/mcp/permission/events）

mod command;
pub(crate) use command::*;
mod records;
pub(crate) use records::*;
mod orchestration;
pub(crate) use orchestration::*;
mod runtime;
pub(crate) use runtime::*;

#[derive(clap::Args)]
pub(crate) struct PreviewArgs {
    #[arg(long)]
    pub root: std::path::PathBuf,
    #[arg(required = true)]
    pub files: Vec<String>,
}

#[derive(clap::Args)]
pub(crate) struct IntakePublishArgs {
    #[arg(long)]
    pub root: std::path::PathBuf,
    #[arg(long)]
    pub history: bool,
    #[arg(long)]
    pub project: Option<String>,
    #[arg(required = true)]
    pub files: Vec<String>,
}

#[derive(clap::Args)]
pub(crate) struct IntakeRetainArgs {
    #[arg(long)]
    pub root: std::path::PathBuf,
    #[arg(long)]
    pub project: Option<String>,
}

#[derive(clap::Subcommand)]
pub(crate) enum ProjectIntakeCmd {
    /// 确认保存当前资料并发布（可同时保留所选 Git 历史）
    Publish(IntakePublishArgs),
    /// 仅保留所选 Git 历史为待复核（不发布当前知识）
    RetainHistory(IntakeRetainArgs),
    /// 列出待复核历史（不会作为执行依据）
    PendingHistory {
        #[arg(long)]
        project: Option<String>,
    },
    /// 撤回待复核历史（记录保留作审计，不再列入待复核）
    RetractHistory {
        #[arg(long)]
        project: Option<String>,
    },
}
