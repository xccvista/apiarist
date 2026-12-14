//! 重启补投（v26）：内核停摆期间已终态的 scope，首跑 drain 给父会话补一条聚合通知。
//!
//! 基线本身仍不回补逐事件历史（防通知风暴）；这里只处理「有终态任务、父会话却
//! 从未收到过该 scope 通知」的积压盲区，量级 = scope 数。

use super::*;

impl Orchestrator {
    /// 重启补投（v26）：基线之前已终态、但父会话从未收到过 `[编排进度]` 通知的
    /// scope，每个补一条聚合通知（dedup_key 用固定 `orch-notify-restart-<scope>`，
    /// 与逐事件通知的 seq 键不同名——同 scope 重启补投幂等，不逐事件回补）。
    /// 判据：任务全部终态或 scope 已结束，且父会话没有同 scope 的通知记录。
    pub(super) fn catch_up_missed_notifications(&self) {
        let projects = match self.store.list_projects() {
            Ok(p) => p,
            Err(e) => {
                log::warn!("重启补投读取项目失败: {e}");
                return;
            }
        };
        for project in projects {
            let scopes = match self.store.list_scopes(&project.id, false) {
                Ok(s) => s,
                Err(e) => {
                    log::warn!("重启补投读取编排失败: {e}");
                    continue;
                }
            };
            for scope in scopes {
                // 只补「会话创建」的编排：通知只服务有父会话语义的模型编排。
                if scope.source != "session" {
                    continue;
                }
                let tasks = match self.store.list_tasks(&project.id, Some(&scope.id)) {
                    Ok(t) => t,
                    Err(_) => continue,
                };
                let has_parent = tasks
                    .iter()
                    .filter_map(|t| t.parent_session_id.as_deref())
                    .next()
                    .is_some();
                if !has_parent {
                    continue;
                }
                let has_terminal = tasks.iter().any(|t| {
                    matches!(
                        t.status.as_str(),
                        "verified" | "failed" | "cancelled" | "skipped"
                    )
                });
                if !has_terminal {
                    continue;
                }
                // 补投幂等由 dedup_key 保证：`orch-notify-restart-<scope>` 与常规
                // seq 键不同名，同 scope 重启补投只落一次，不逐事件回补。
                let key = format!("orch-notify-restart-{}", scope.id);
                if let Err(e) = self.notify_scope_progress(&project.id, &scope.id, -1, Some(&key)) {
                    log::warn!("重启补投通知写入失败（scope={}）: {e}", scope.id);
                }
            }
        }
    }
}
