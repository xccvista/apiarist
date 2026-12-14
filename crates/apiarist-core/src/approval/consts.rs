//! 审批：支持的动作白名单。

/// 支持批准后执行的动作白名单。
pub(crate) const SUPPORTED_ACTIONS: [&str; 6] = [
    "asset.delete",
    "project.archive",
    "schedule.delete",
    "schedule.disable",
    "industry.checker.approve",
    "worktree.merge",
];
