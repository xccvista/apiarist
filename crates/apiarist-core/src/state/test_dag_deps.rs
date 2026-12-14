//! 状态库测试：编排 DAG 依赖门控查询（台账 D4）。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;

    /// D4：依赖传播的两个 Store 查询——死上游反查（递归闭包）+ 单事务置 skipped。
    #[test]
    fn dag_gate_queries_find_and_skip_downstream_of_dead_upstream() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        let budget = serde_json::json!({"leaseMs": 30000, "budgetMs": 18000});
        let scope = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: "default",
                name: "链式编排",
                mode: "pipeline",
                join_semantics: "all",
                max_tasks: 3,
                concurrency: 1,
                budget: &budget,
                source: "manual",
                notify_session: None,
            })
            .unwrap();
        let ids: Vec<String> = ["A", "B", "C"]
            .iter()
            .map(|t| {
                store
                    .create_task(TaskInput {
                        scope_id: &scope.id,
                        title: t,
                        description: None,
                        model: None,
                        role: None,
                        parent_session_id: None,
                        kind: "llm",
                        command: None,
                    })
                    .unwrap()
                    .id
            })
            .collect();
        // 边 A→B、B→C（edges 为 (上游下标, 下游下标)）。
        store
            .add_task_deps(&scope.id, &ids, &[(0, 1), (1, 2)])
            .unwrap();

        // 无死上游：B、C 都满足。
        assert!(store.unsatisfied_task_ids(&scope.id).unwrap().is_empty());

        // A 失败 → 传递不可达的是 B 与 C（递归闭包）。
        assert!(store
            .finish_task(&ids[0], "failed", Some("failed"))
            .unwrap());
        let mut unsat = store.unsatisfied_task_ids(&scope.id).unwrap();
        unsat.sort();
        let mut expect = vec![ids[1].clone(), ids[2].clone()];
        expect.sort();
        assert_eq!(unsat, expect);

        // mark_skipped 只动 pending；重复调用幂等返回 0；skipped 不再算 unsatisfied。
        assert_eq!(store.mark_skipped(&ids[1..]).unwrap(), 2);
        assert_eq!(store.get_task(&ids[2]).unwrap().unwrap().status, "skipped");
        assert_eq!(store.mark_skipped(&ids[1..]).unwrap(), 0);
        assert!(store.unsatisfied_task_ids(&scope.id).unwrap().is_empty());
    }
}
