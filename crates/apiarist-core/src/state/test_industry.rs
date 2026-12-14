//! 状态库测试：industry（第 1/1 片）。
#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn industry_pack_revisions_are_immutable_and_drafts_isolated() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let pack = store
            .insert_industry_pack(&sample_pack("software"), "d1", "tester", Some("初始"))
            .unwrap();
        assert_eq!(pack.rev, 1);
        assert_eq!(pack.draft_rev, None);
        assert_eq!(pack.project_count, 0);
        assert!(
            store
                .insert_industry_pack(&sample_pack("software"), "d9", "tester", None)
                .is_err(),
            "重复 id 必须拒绝"
        );

        // 草稿：正式 rev / digest 不变。
        let mut changed = sample_pack("software");
        changed["name"] = serde_json::json!("软件交付 2");
        let draft = store
            .upsert_pack_draft(
                "software",
                &changed,
                "d2",
                &serde_json::json!({"name": {}}),
                "tester",
                Some("改名"),
            )
            .unwrap();
        assert_eq!(draft.base_rev, 1);
        assert_eq!(draft.rev, 2);
        let still = store.get_industry_pack("software").unwrap().unwrap();
        assert_eq!(still.rev, 1);
        assert_eq!(still.digest, "d1");
        assert_eq!(still.draft_rev, Some(2));

        // 已发布修订不可原地修改。
        drop(store);
        let conn = Connection::open(dir.join("apiarist.db")).unwrap();
        assert!(
            conn.execute(
                "UPDATE pack_revisions SET digest = 'x' WHERE pack_id = 'software'",
                []
            )
            .is_err(),
            "published revisions are immutable"
        );
        drop(conn);
        let store = Store::open(&dir.join("apiarist.db")).unwrap();

        let published = store.publish_pack_draft("software", None, None).unwrap();
        assert_eq!(published.rev, 2);
        assert_eq!(published.data["name"], "软件交付 2");
        let after = store.get_industry_pack("software").unwrap().unwrap();
        assert_eq!(after.rev, 2);
        assert_eq!(after.name, "软件交付 2");
        assert_eq!(after.digest, "d2");
        assert_eq!(after.draft_rev, None);
        let history = store.list_pack_revisions("software", 10).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[1].data["name"], "软件交付");
        assert_eq!(history[1].digest, "d1", "旧修订内容与 digest 不变");

        // 放弃草稿不影响正式修订。
        store
            .upsert_pack_draft(
                "software",
                &changed,
                "d3",
                &serde_json::json!({}),
                "tester",
                None,
            )
            .unwrap();
        assert!(store.discard_pack_draft("software").unwrap());
        assert_eq!(store.get_industry_pack("software").unwrap().unwrap().rev, 2);
        assert!(store.get_pack_draft("software").unwrap().is_none());
    }

    #[test]
    fn industry_binding_blocks_delete_and_sessions_pin_rev() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let project = store.ensure_default_project().unwrap();
        store
            .insert_industry_pack(&sample_pack("software"), "d1", "tester", None)
            .unwrap();
        store
            .bind_project_industry(&project.id, "software")
            .unwrap();
        let bound = store.get_project(&project.id).unwrap().unwrap();
        assert_eq!(bound.industry.as_deref(), Some("software"));
        assert_eq!(bound.industry_rev, Some(1));
        assert_eq!(
            store
                .get_industry_pack("software")
                .unwrap()
                .unwrap()
                .project_count,
            1
        );

        // 绑定中的包禁止删除；解绑后允许。
        assert!(store.set_industry_pack_deleted("software", true).is_err());
        let session = store
            .create_session("会话", None, None, None, Some(&project.id), "main")
            .unwrap();
        assert_eq!(session.industry_rev, Some(1), "会话创建时固定项目修订");

        store.unbind_project_industry(&project.id).unwrap();
        assert!(store
            .get_project(&project.id)
            .unwrap()
            .unwrap()
            .industry
            .is_none());
        store.set_industry_pack_deleted("software", true).unwrap();
        let listed = store.list_industry_packs(false).unwrap();
        assert!(listed.is_empty(), "软删除后不出现在活跃列表");
        assert_eq!(store.list_industry_packs(true).unwrap().len(), 1);
        assert!(
            store
                .bind_project_industry(&project.id, "software")
                .is_err(),
            "已删除不能绑定"
        );
        store.set_industry_pack_deleted("software", false).unwrap();
        assert_eq!(store.list_industry_packs(false).unwrap().len(), 1);
    }

    #[test]
    fn v15_session_override_and_draft_roundtrip_and_cascade() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let s = store
            .create_session("s", None, None, None, None, "main")
            .unwrap();
        // 默认无覆盖
        let empty = store.session_override_get(&s.id).unwrap();
        assert!(empty["temperature"].is_null());
        // 写入并回读
        store
            .session_override_set(&s.id, Some(0.7), Some("high"))
            .unwrap();
        let ov = store.session_override_get(&s.id).unwrap();
        assert_eq!(ov["temperature"], 0.7);
        assert_eq!(ov["reasoningEffort"], "high");
        // 草稿写入 / 清空
        store.session_draft_set(&s.id, "未发送的内容").unwrap();
        assert_eq!(store.session_draft_get(&s.id).unwrap(), "未发送的内容");
        assert_eq!(store.session_drafts_all().unwrap().len(), 1);
        store.session_draft_set(&s.id, "  ").unwrap();
        assert!(store.session_draft_get(&s.id).unwrap().is_empty());
        // 跨重启：重开同一路径仍可回读
        drop(store);
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        assert_eq!(
            store.session_override_get(&s.id).unwrap()["temperature"],
            0.7
        );
        // 会话删除级联清理参数与草稿
        assert!(store.delete_session(&s.id).unwrap());
        assert!(store.session_override_get(&s.id).unwrap()["temperature"].is_null());
        assert!(store.session_drafts_all().unwrap().is_empty());
    }
}
