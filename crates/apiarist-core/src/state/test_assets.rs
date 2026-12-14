//! 状态库测试：assets（第 1/1 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;
    use rusqlite::params;

    /// 会话列表必须带上 `asset_count`：单条查询有这个子查询，列表查询一度漏了它，
    /// 行映射读第 13 列时直接 `Invalid column index`，界面表现为「会话列表永远为空」。
    #[test]
    fn list_sessions_reports_asset_count_and_skips_deleted() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let project = store.ensure_default_project().unwrap();
        let s = store
            .create_session("列表回归", None, None, None, Some(&project.id), "main")
            .unwrap();
        {
            let conn = Connection::open(dir.join("apiarist.db")).unwrap();
            for (id, state) in [("a-live", "artifact"), ("a-gone", "deleted")] {
                conn.execute(
                    "INSERT INTO assets(id, project_id, session_id, name, path, kind, state, size,
                                        ref_count, origin, restorable, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?1, ?4, 'doc', ?5, 3, 1, 'session', 1, 1, 1)",
                    params![id, &project.id, &s.id, format!("/tmp/{id}.txt"), state],
                )
                .unwrap();
            }
        }

        let rows = store.list_sessions().unwrap();
        assert_eq!(rows.len(), 1, "列表不该因为读列越界而报错");
        assert_eq!(rows[0].asset_count, 1, "已删除的资产不计入");
        assert_eq!(rows[0].project_id.as_deref(), Some(project.id.as_str()));
        assert_eq!(
            store.list_sessions_in_project(&project.id).unwrap().len(),
            1
        );
    }
}
