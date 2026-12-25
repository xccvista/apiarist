//! 状态库测试：核对期禁覆盖与快照条件收口（ADR 0041 D4/D5，VT-15/16/17）。

#![cfg(test)]

mod tests {
    use super::super::tests_common::*;
    use crate::state::*;
    use serde_json::json;

    struct GuardFixture {
        _dir: crate::testkit::TempDir,
        store: Store,
        task_id: String,
    }

    fn fixture() -> GuardFixture {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).expect("打开测试库");
        store.ensure_default_project().expect("初始化默认项目");
        let scope = store
            .create_scope(ScopeInput {
                project_id: "default",
                name: "核对并发防护",
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 4,
                concurrency: 2,
                budget: &json!({}),
                source: "manual",
                isolation: "none",
                notify_session: None,
            })
            .expect("创建 scope");
        let task = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "核对样例任务",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "command",
                command: Some("echo ok"),
            })
            .expect("创建任务");
        store
            .start_task(
                &task.id,
                chrono::Utc::now().timestamp_millis() + 60_000,
                60_000,
            )
            .expect("启动任务进 running");
        GuardFixture {
            _dir: dir,
            store,
            task_id: task.id,
        }
    }

    #[test]
    fn verifying_submit_claim_is_rejected_and_preserves_material() {
        let f = fixture();
        let claim_a = json!({"status": "succeeded", "text": "声明A"});
        let ev_a = json!([{"exit_code": 0}]);
        assert!(
            f.store
                .submit_claim(&f.task_id, &claim_a, &ev_a)
                .expect("首次提交成功"),
            "running 任务首次提交 claim 应返回 true"
        );

        let err = f
            .store
            .submit_claim(
                &f.task_id,
                &json!({"status": "succeeded", "text": "声明B"}),
                &json!([]),
            )
            .expect_err("核对中覆盖材料必须返回 Err");
        assert!(
            err.to_string().contains("核对中不可改写材料"),
            "错误文案应说明核对中不可改写: {err}"
        );
        let task = f.store.get_task(&f.task_id).expect("查询").expect("存在");
        assert_eq!(task.claim, Some(claim_a), "原 claim 不得被覆盖");
        assert_eq!(task.evidence, Some(ev_a), "原 evidence 不得被覆盖");
        assert_eq!(task.status, "verifying", "任务仍处核对中");
    }

    #[test]
    fn terminal_submit_claim_returns_false_without_error() {
        let f = fixture();
        assert!(
            f.store
                .submit_claim(
                    &f.task_id,
                    &json!({"status": "succeeded"}),
                    &json!([{"exit_code": 0}])
                )
                .expect("提交"),
            "首次提交应成功"
        );
        assert!(
            f.store
                .finish_task(&f.task_id, "failed", Some("failed"))
                .expect("置 failed"),
            "非终态转 failed 应成功"
        );
        let again = f.store.submit_claim(
            &f.task_id,
            &json!({"status": "succeeded"}),
            &json!([{"exit_code": 0}]),
        );
        assert_eq!(again.ok(), Some(false), "终态后提交 claim 应保持 Ok(false)");
    }

    #[test]
    fn finish_verifying_if_snapshot_rejects_any_material_or_epoch_change() {
        let f = fixture();
        let claim = json!({"status": "succeeded", "text": "ok"});
        let ev = json!([{"exit_code": 0}]);
        f.store
            .submit_claim(&f.task_id, &claim, &ev)
            .expect("提交进入 verifying");
        let (raw_c, raw_e) = f
            .store
            .task_material_raw(&f.task_id)
            .expect("读快照")
            .expect("行存在");
        let epoch = f.store.get_task(&f.task_id).unwrap().unwrap().epoch;

        let wrong_claim = f.store.finish_verifying_if_snapshot(
            &f.task_id,
            "verified",
            Some("verified"),
            epoch,
            Some("{}"),
            raw_e.as_deref(),
        );
        assert_eq!(wrong_claim.ok(), Some(false), "claim 不一致不得落终态");

        let wrong_epoch = f.store.finish_verifying_if_snapshot(
            &f.task_id,
            "verified",
            Some("verified"),
            epoch + 1,
            raw_c.as_deref(),
            raw_e.as_deref(),
        );
        assert_eq!(wrong_epoch.ok(), Some(false), "epoch 不一致不得落终态");

        let wrong_ev = f.store.finish_verifying_if_snapshot(
            &f.task_id,
            "verified",
            Some("verified"),
            epoch,
            raw_c.as_deref(),
            Some("[]"),
        );
        assert_eq!(wrong_ev.ok(), Some(false), "evidence 不一致不得落终态");

        let task = f.store.get_task(&f.task_id).expect("查询").expect("存在");
        assert_eq!(task.status, "verifying", "两次未命中后任务状态不变");

        let ok = f.store.finish_verifying_if_snapshot(
            &f.task_id,
            "verified",
            Some("verified"),
            epoch,
            raw_c.as_deref(),
            raw_e.as_deref(),
        );
        assert_eq!(ok.ok(), Some(true), "快照完全匹配应原子落 verified");
        let task = f.store.get_task(&f.task_id).expect("查询").expect("存在");
        assert_eq!(task.status, "verified", "状态已落 verified");

        let second = f.store.finish_verifying_if_snapshot(
            &f.task_id,
            "failed",
            Some("failed"),
            epoch,
            raw_c.as_deref(),
            raw_e.as_deref(),
        );
        assert_eq!(second.ok(), Some(false), "已终态不得被再次改写");
    }

    #[test]
    fn finish_verifying_if_snapshot_rejects_cancelled_task() {
        let f = fixture();
        assert!(f
            .store
            .submit_claim(
                &f.task_id,
                &json!({"status": "succeeded"}),
                &json!([{"exit_code": 0}]),
            )
            .unwrap());
        let (raw_c, raw_e) = f.store.task_material_raw(&f.task_id).unwrap().unwrap();
        let epoch = f.store.get_task(&f.task_id).unwrap().unwrap().epoch;
        assert!(f.store.finish_task(&f.task_id, "cancelled", None).unwrap());

        let wrote = f
            .store
            .finish_verifying_if_snapshot(
                &f.task_id,
                "verified",
                Some("verified"),
                epoch,
                raw_c.as_deref(),
                raw_e.as_deref(),
            )
            .unwrap();

        assert!(!wrote, "已取消任务快照条件写不得成功");
        assert_eq!(
            f.store.get_task(&f.task_id).unwrap().unwrap().status,
            "cancelled",
            "取消终态保持不被覆盖"
        );
    }

    #[test]
    fn finish_task_if_status_enforces_source_status() {
        let f = fixture();
        let bad =
            f.store
                .finish_task_if_status(&f.task_id, "verified", Some("verified"), "verifying");
        assert_eq!(
            bad.ok(),
            Some(false),
            "pending 不能按 verifying 前提写 verified"
        );

        assert!(
            f.store
                .submit_claim(
                    &f.task_id,
                    &json!({"status": "succeeded"}),
                    &json!([{"exit_code": 0}])
                )
                .expect("提交 claim"),
            "running 任务提交成功"
        );
        let ok =
            f.store
                .finish_task_if_status(&f.task_id, "verified", Some("verified"), "verifying");
        assert_eq!(
            ok.ok(),
            Some(true),
            "verifying 任务满足前提写 verified 成功"
        );
    }
}
