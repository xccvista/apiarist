//! worktree：第一方 plugin 的 manifest 常量（spec §7）。
//!
//! 治理抽屉卡片**渲染时不发 RPC**，因此 `content` / `items` 只能是恒定说明文案，
//! 不能写「当前分支 / 活跃 worktree 数」这类会变的值。活数据走 `worktree/*` RPC 与
//! `worktree_status` 工具。

use serde_json::{json, Value};

/// 能力位 slug（同时是 manifest 的 `slug`、能力账本的 `id`）。
pub const SLUG: &str = "worktree";

/// worktree 隔离的 plugin manifest。
pub fn worktree_manifest() -> Value {
    json!({
        "slug": SLUG,
        "title": "worktree 隔离",
        "description": "探测项目 git 可用性，为并发 agent 任务提供独立工作区；合并需人工批准",
        "commands": [
            {
                "slug": "worktree-overview",
                "title": "worktree 隔离状态",
                "description": "查看当前项目的 git 可用性与活跃 worktree",
                "risk": "low",
                "effect": "none",
                "prompt": "先用 worktree_status 看当前活跃工作区，再决定是否为本次任务新开一个。不要手工执行 git 命令；合并必须经用户批准。"
            }
        ],
        "views": [
            {
                "slot": "governance-drawer",
                "view": "worktree-isolation",
                "title": "worktree 隔离",
                "content": "并发 agent 任务各自在独立工作区改代码，互不覆盖；改动以分支形式存在，合并回主线需人工批准。",
                "items": [
                    "工作区路径由内核生成，位于内核数据目录，不写入你的项目目录",
                    "查看现状：调用 worktree_status，或 worktree/probe RPC",
                    "发起合并：worktree/merge，只登记申请，批准后才执行",
                    "合并冲突不会自动化解，需人工处置",
                    "移除工作区不会删除分支，未合并的分支一律保留"
                ]
            }
        ]
    })
}
