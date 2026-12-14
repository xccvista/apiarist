//! 状态库测试：会话任务清单（v21 `session_plan`）。
//!
//! 覆盖 §26.1 的两条裁定：plan 是**会话级单例**（一会话最多一行、全量替换），
//! 且**不是消息**（`messages` 表里不该出现它，读路径才投影成 `kind="plan"` 卡）。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;

    /// 建一个临时库和一个会话，返回 `(store, session_id, 临时目录)`。
    /// 临时目录由 TempDir 守卫在 Drop 时自动清理。
    fn store_with_session() -> (Store, String, TempDir) {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).expect("临时库应能打开");
        let project = store.ensure_default_project().expect("默认项目应能建出");
        let session = store
            .create_session("plan 测试", None, None, None, Some(&project.id), "main")
            .expect("会话应能建出");
        (store, session.id, dir)
    }

    /// 造清单：`tasks(&[("步骤一", false), ("步骤二", true)])`。
    fn tasks(items: &[(&str, bool)]) -> Vec<PlanTask> {
        items
            .iter()
            .map(|(text, done)| PlanTask {
                text: (*text).to_string(),
                done: *done,
            })
            .collect()
    }

    #[test]
    fn set_then_read_roundtrips_tasks() {
        let (store, sid, _dir) = store_with_session();
        store
            .set_session_plan(&sid, &tasks(&[("读代码", false), ("改代码", true)]))
            .expect("清单应能落库");
        let got = store.session_plan(&sid).expect("清单应能读出");
        assert_eq!(
            got,
            Some(tasks(&[("读代码", false), ("改代码", true)])),
            "读回的清单应与写入完全一致"
        );
        drop(store);
    }

    #[test]
    fn second_write_replaces_whole_list() {
        let (store, sid, _dir) = store_with_session();
        store
            .set_session_plan(&sid, &tasks(&[("旧步骤", false)]))
            .expect("首次清单应能落库");
        store
            .set_session_plan(&sid, &tasks(&[("新步骤", true)]))
            .expect("替换清单应能落库");
        let got = store.session_plan(&sid).expect("清单应能读出");
        assert_eq!(
            got,
            Some(tasks(&[("新步骤", true)])),
            "第二次提交必须**全量替换**，旧条目不该残留"
        );
        drop(store);
    }

    #[test]
    fn empty_tasks_clears_plan() {
        let (store, sid, _dir) = store_with_session();
        store
            .set_session_plan(&sid, &tasks(&[("步骤一", false)]))
            .expect("首次清单应能落库");
        store
            .set_session_plan(&sid, &tasks(&[]))
            .expect("空清单应能清空");
        assert!(
            store.session_plan(&sid).expect("读清单应成功").is_none(),
            "空清单必须清空"
        );
        assert!(
            store
                .session_plan_row(&sid)
                .expect("读投影应成功")
                .is_none(),
            "空清单不应投影"
        );
        drop(store);
    }

    #[test]
    fn projection_row_is_plan_singleton_card() {
        let (store, sid, _dir) = store_with_session();
        store
            .set_session_plan(&sid, &tasks(&[("读代码", false), ("改代码", true)]))
            .expect("清单应能落库");
        let row = store
            .session_plan_row(&sid)
            .expect("投影应成功")
            .expect("应有投影行");
        assert_eq!(row.id, -1, "投影行 id 应为 -1");
        assert_eq!(row.kind, "plan", "投影行 kind 应为 plan");
        assert_eq!(row.role, "assistant", "投影行 role 应为 assistant");
        assert_eq!(row.session_id, sid, "投影行 session_id 应等于会话 id");
        assert!(row.reasoning.is_none(), "投影行 reasoning 应为 None");
        assert!(row.usage.is_none(), "投影行 usage 应为 None");
        assert!(row.tool_json.is_none(), "投影行 tool_json 应为 None");
        let value: serde_json::Value =
            serde_json::from_str(&row.content).expect("投影正文应为合法 JSON");
        let items = value["items"].as_array().expect("items 应为数组");
        assert_eq!(items.len(), 2, "items 长度应为 2");
        assert_eq!(
            items[0]["text"],
            serde_json::json!("读代码"),
            "第一项文案应正确"
        );
        assert_eq!(
            items[0]["done"],
            serde_json::json!(false),
            "第一项完成状态应为 false"
        );
        assert_eq!(
            items[1]["done"],
            serde_json::json!(true),
            "第二项完成状态应为 true"
        );
        drop(store);
    }

    #[test]
    fn no_plan_projects_no_row() {
        let (store, sid, _dir) = store_with_session();
        assert!(
            store.session_plan(&sid).expect("读清单应成功").is_none(),
            "无清单时 session_plan 应为 None"
        );
        assert!(
            store
                .session_plan_row(&sid)
                .expect("读投影应成功")
                .is_none(),
            "无清单时 session_plan_row 应为 None"
        );
        drop(store);
    }

    #[test]
    fn plan_row_never_enters_list_messages() {
        let (store, sid, _dir) = store_with_session();
        store
            .set_session_plan(&sid, &tasks(&[("读代码", false), ("改代码", true)]))
            .expect("清单应能落库");
        let rows = store.list_messages(&sid, None).expect("消息应能读出");
        assert_eq!(rows.len(), 0, "清单不该变成消息");
        assert!(
            rows.iter().all(|m| m.kind != "plan"),
            "消息表不应包含 plan 行"
        );
        assert!(
            rows.iter().all(|m| m.id != -1),
            "消息表不应包含 id 为 -1 的行"
        );
        drop(store);
    }
}
