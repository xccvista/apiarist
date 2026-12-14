//! 状态库测试：结构化出处（kn_provenance，v29）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    /// fixture：需求 + 源 + 锁定快照 + 一张 finalized 卡。
    /// dir 用 TempDir 守卫，Drop 自动清理，panic 路径也不泄漏。
    struct Fixture {
        dir: TempDir,
        store: Store,
        card_id: String,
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
        Fixture {
            dir,
            store,
            card_id: card.id,
        }
    }

    fn prov_input<'a>(
        card_id: &'a str,
        kind: &'a str,
        ref_id: Option<&'a str>,
    ) -> KnProvenanceInput<'a> {
        KnProvenanceInput {
            card_id,
            kind,
            ref_id,
            doc_hash: Some("sha256:abc"),
            quote_text: "引用原文",
            quote_offset: Some(3),
            verified_at: None,
        }
    }

    #[test]
    fn kn_provenance_kind_guard_rejects_bogus() {
        let f = fixture();
        let err = f
            .store
            .add_kn_provenance(prov_input(&f.card_id, "bogus", None))
            .unwrap_err()
            .to_string();
        assert!(err.contains("出处类型取值"), "{err}");
    }

    #[test]
    fn kn_provenance_verify_mode_defaults_to_pending() {
        let f = fixture();
        let row = f
            .store
            .add_kn_provenance(prov_input(&f.card_id, "source", Some("src-1")))
            .unwrap();
        assert_eq!(
            row.verify_mode, "pending",
            "INSERT 不传该列，DB DEFAULT 生效"
        );
        assert_eq!(row.verified_at, None);
    }

    #[test]
    fn kn_provenance_by_ref_and_card_hits() {
        let f = fixture();
        f.store
            .add_kn_provenance(prov_input(&f.card_id, "source", Some("src-1")))
            .unwrap();
        f.store
            .add_kn_provenance(prov_input(&f.card_id, "asset", Some("a-1")))
            .unwrap();
        let hits = f
            .store
            .list_kn_provenance_by_ref("source", "src-1")
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].card_id, f.card_id);
        assert_eq!(f.store.list_kn_provenance(&f.card_id).unwrap().len(), 2);
    }

    #[test]
    fn kn_provenance_removed_with_project_purge() {
        let f = fixture();
        f.store
            .add_kn_provenance(prov_input(&f.card_id, "source", Some("src-1")))
            .unwrap();
        let mut conn = Connection::open(f.dir.join("apiarist.db")).unwrap();
        let tx = conn.transaction().unwrap();
        purge_project_rows(&tx, "p").unwrap();
        tx.commit().unwrap();
        drop(conn);
        assert!(f.store.list_kn_provenance(&f.card_id).unwrap().is_empty());
    }
}
