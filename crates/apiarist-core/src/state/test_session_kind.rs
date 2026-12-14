//! 状态库测试：sessions.kind（会话出身，v28 / ADR 0020 §5）。
//!
//! 单独成片是因为它跨两条读路径：单条与列表各有一份 SQL，列序靠共用投影常量对齐，
//! 这里逐条验回，免得「加列只改一边」的漂移溜过去。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    /// 出身要能从两条读路径上原样取回；写错出身在落库时就失败（CHECK 白名单）。
    #[test]
    fn session_kind_round_trips_on_both_read_paths() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let main = store
            .create_session("用户会话", None, None, None, None, "main")
            .unwrap();
        let worker = store
            .create_session("worker: 跑一个子任务", None, None, None, None, "worker")
            .unwrap();

        assert_eq!(store.get_session(&main.id).unwrap().unwrap().kind, "main");
        assert_eq!(
            store.get_session(&worker.id).unwrap().unwrap().kind,
            "worker"
        );

        let listed = store.list_sessions_filtered(None).unwrap();
        let kind_of =
            |id: &str| -> String { listed.iter().find(|s| s.id == id).unwrap().kind.clone() };
        assert_eq!(kind_of(&main.id), "main");
        assert_eq!(kind_of(&worker.id), "worker");

        // 出身写错在落库时就失败，不留到有人按 kind 查询才发现。
        assert!(
            store
                .create_session("坏出身", None, None, None, None, "robot")
                .is_err(),
            "kind=robot 应被 CHECK 拒掉"
        );
        drop(store);
    }
}
