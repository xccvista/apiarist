//! 状态库测试：knowledge（第 1/1 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn requirement_tables_enforce_enums_and_cascade() {
        let dir = temp_dir();
        let _store = Store::open(&dir.join("apiarist.db")).unwrap();
        let conn = Connection::open(dir.join("apiarist.db")).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").ok();
        conn.execute(
            "INSERT INTO specs(id, project_id, name, status, created_at) VALUES ('sp','p','n','active',1)",
            [],
        )
        .unwrap();
        assert!(conn
            .execute(
                "INSERT INTO specs(id, project_id, name, status, created_at) VALUES ('sp2','p','n','bogus',1)",
                [],
            )
            .is_err());
        conn.execute(
            "INSERT INTO spec_revisions(id, spec_id, rev, content_hash, created_at) VALUES ('r1','sp',1,'h',1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO spec_requirements(id, spec_rev_id, key, title) VALUES ('q1','r1','REQ-01','t')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO requirement_links(req_id, kind, ref_id, segment, created_at) VALUES ('q1','session','s1','intent',1)",
            [],
        )
        .unwrap();
        assert!(conn
            .execute(
                "INSERT INTO requirement_links(req_id, kind, ref_id, segment, created_at) VALUES ('q1','bogus','s2','intent',1)",
                [],
            )
            .is_err());
        assert!(conn
            .execute(
                "INSERT INTO requirement_links(req_id, kind, ref_id, segment, created_at) VALUES ('q1','session','s3','bogus',1)",
                [],
            )
            .is_err());
        // 外键级联：删修订 → 需求条目 → 链路引用
        conn.execute("DELETE FROM spec_revisions WHERE id = 'r1'", [])
            .unwrap();
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM requirement_links", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    /// 快照的两个 claim 计数：`card_count` 数快照内全部知识卡，`confirmed_count` 只数
    /// `finalized`。原型「claim 已确认 / 总数」（`lnClaimStat`）直接吃这两个数，
    /// 且必须随裁定实时变化——所以它们是 `SNAPSHOT_COLUMNS` 里的子查询，不是落库常量。
    #[test]
    fn kn_snapshot_counts_confirmed_among_total_cards() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let conn = Connection::open(dir.join("apiarist.db")).unwrap();
        conn.execute(
            "INSERT INTO specs(id, project_id, name, status, created_at) VALUES ('sp','p','n','active',1)",
            [],
        )
        .unwrap();
        drop(conn);

        store
            .create_kn_source("p", "sp", "requirements.md", None, "# req\n")
            .unwrap();
        let snap = store
            .lock_knowledge_snapshot("p", "sp", "me", None, false)
            .unwrap();
        assert_eq!(snap.card_count, 0, "刚锁定时还没有知识卡");
        assert_eq!(snap.confirmed_count, 0);

        for status in ["finalized", "finalized", "draft"] {
            store.add_kn_card(&snap.id, "t", "b", status, None).unwrap();
        }

        let reloaded = store.get_kn_snapshot(&snap.id).unwrap().unwrap();
        assert_eq!(reloaded.card_count, 3, "card_count 数全部知识卡");
        assert_eq!(
            reloaded.confirmed_count, 2,
            "confirmed_count 只数 finalized"
        );

        // 列表与单条走同一套列，两个计数必须一致（否则视图换个入口就读到另一个数）。
        let listed = store.list_kn_snapshots("p", Some("sp")).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].card_count, 3);
        assert_eq!(listed[0].confirmed_count, 2);
    }
}
