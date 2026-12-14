//! 状态库测试：知识真值裁决（kn_verdicts，v29）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    /// fixture：需求 + 源 + 锁定快照 + 一张 finalized 卡 + 一个已冻结 hash 的 artifact 资产。
    /// dir 用 TempDir 守卫，Drop 自动清理，panic 路径也不泄漏。
    struct Fixture {
        dir: TempDir,
        store: Store,
        card_id: String,
        asset_id: String,
    }

    fn fixture() -> Fixture {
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
        let card = store
            .add_kn_card(&snap.id, "t", "b", "finalized", None)
            .unwrap();
        let asset = store
            .create_asset(AssetInput {
                project_id: "p",
                session_id: None,
                name: "exp.py",
                path: "/tmp/exp.py",
                kind: "code",
                purpose: Some("evidence"),
                state: "artifact",
                size: 10,
                content_hash: Some("sha256:abc"),
                origin: "manual",
            })
            .unwrap();
        Fixture {
            dir,
            store,
            card_id: card.id,
            asset_id: asset.id,
        }
    }

    /// 新建（from_status=None）的裁决入参。
    fn new_input<'a>(card_id: &'a str, status: &'a str) -> KnVerdictInput<'a> {
        KnVerdictInput {
            card_id,
            status,
            from_status: None,
            superseded_by: None,
            evidence_asset: None,
            decided_by: "user",
            note: None,
        }
    }

    fn confirmed_input<'a>(card_id: &'a str, asset_id: &'a str) -> KnVerdictInput<'a> {
        KnVerdictInput {
            card_id,
            status: "confirmed",
            from_status: None,
            superseded_by: None,
            evidence_asset: Some(asset_id),
            decided_by: "user",
            note: None,
        }
    }

    fn count_verdicts(store: &Store, card_id: &str) -> i64 {
        store
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM kn_verdicts WHERE card_id = ?1",
                rusqlite::params![card_id],
                |r| r.get(0),
            )
            .unwrap()
    }

    #[test]
    fn kn_verdict_status_check_rejects_stale() {
        // 直插 'stale' 必须被 DB CHECK 拒绝——stale 是读侧现算，不落库（16 号文 D-2）。
        let f = fixture();
        let conn = Connection::open(f.dir.join("apiarist.db")).unwrap();
        assert!(conn
            .execute(
                "INSERT INTO kn_verdicts(card_id, status, decided_by, decided_at) VALUES (?1, 'stale', 'user', 1)",
                rusqlite::params![f.card_id],
            )
            .is_err());
    }

    #[test]
    fn kn_verdict_requires_existing_card() {
        let f = fixture();
        let err = f
            .store
            .set_kn_verdict(new_input("no-such-card", "confirmed"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("知识卡不存在"), "{err}");
    }

    #[test]
    fn kn_verdict_one_live_row_per_card() {
        let f = fixture();
        let first = f
            .store
            .set_kn_verdict(confirmed_input(&f.card_id, &f.asset_id))
            .unwrap();
        assert_eq!(
            first.evidence_hash.as_deref(),
            Some("sha256:abc"),
            "hash 由冻结时的 assets 读出"
        );
        // 并发第二建者（同卡、同样带证据、同样 from_status=None）：
        // INSERT DO NOTHING → n==0 → 乐观并发报错；行数保持 1。
        let err = f
            .store
            .set_kn_verdict(confirmed_input(&f.card_id, &f.asset_id))
            .unwrap_err()
            .to_string();
        assert!(err.contains("已被其他操作修改"), "{err}");
        assert_eq!(count_verdicts(&f.store, &f.card_id), 1);
    }

    #[test]
    fn kn_verdict_stale_from_status_is_rejected() {
        let f = fixture();
        f.store
            .set_kn_verdict(confirmed_input(&f.card_id, &f.asset_id))
            .unwrap();
        // 外部先把 status 改掉（模拟并发写入），再用旧 from_status 更新 → n==0。
        let conn = f.store.conn();
        conn.execute(
            "UPDATE kn_verdicts SET status = 'rejected' WHERE card_id = ?1",
            rusqlite::params![f.card_id],
        )
        .unwrap();
        drop(conn);
        let err = f
            .store
            .set_kn_verdict(KnVerdictInput {
                card_id: &f.card_id,
                status: "confirmed",
                from_status: Some("confirmed"),
                superseded_by: None,
                evidence_asset: Some(&f.asset_id),
                decided_by: "user",
                note: None,
            })
            .unwrap_err()
            .to_string();
        assert!(err.contains("已被其他操作修改"), "{err}");
    }

    #[test]
    fn kn_verdict_removed_with_project_purge() {
        let f = fixture();
        f.store
            .set_kn_verdict(confirmed_input(&f.card_id, &f.asset_id))
            .unwrap();
        let mut conn = Connection::open(f.dir.join("apiarist.db")).unwrap();
        let tx = conn.transaction().unwrap();
        purge_project_rows(&tx, "p").unwrap();
        tx.commit().unwrap();
        drop(conn);
        assert!(f.store.get_kn_verdict(&f.card_id).unwrap().is_none());
    }

    #[test]
    fn kn_verdict_list_by_evidence_hits() {
        let f = fixture();
        f.store
            .set_kn_verdict(confirmed_input(&f.card_id, &f.asset_id))
            .unwrap();
        let hits = f.store.list_verdicts_by_evidence(&f.asset_id).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].card_id, f.card_id);
        assert!(f
            .store
            .list_verdicts_by_evidence("no-such-asset")
            .unwrap()
            .is_empty());
    }
}
