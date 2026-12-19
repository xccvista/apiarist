//! K03：单 Spec 追加式操作记录。基线、回执、采纳依据与决定同事务保存。
use super::*;
use crate::knowledge::tree::{Preview, Proof, Receipt, Request};
use crate::knowledge::{effective_status, EffectiveVerdict, EvidenceFacts, StoredVerdict};
use anyhow::{ensure, Context};

pub(super) const MIGRATION_V34: &str = r#"
CREATE TABLE IF NOT EXISTS kn_tree_events (
 spec_id TEXT NOT NULL REFERENCES specs(id) ON DELETE CASCADE,
 project_id TEXT NOT NULL, revision INTEGER NOT NULL, op TEXT NOT NULL,
 id TEXT NOT NULL UNIQUE, request TEXT NOT NULL, proof TEXT, created_at INTEGER NOT NULL,
 PRIMARY KEY(spec_id,revision), UNIQUE(spec_id,op)
);
-- W1 同毫秒内撤回再确认也必须使旧采纳失效。旧记录从代数 0 开始。
CREATE TABLE IF NOT EXISTS kn_verdict_generations (
 card_id TEXT PRIMARY KEY REFERENCES kn_cards(id) ON DELETE CASCADE, generation INTEGER NOT NULL
);
CREATE TRIGGER IF NOT EXISTS kn_verdict_changed AFTER UPDATE ON kn_verdicts BEGIN
 INSERT INTO kn_verdict_generations VALUES(NEW.card_id,1)
 ON CONFLICT(card_id) DO UPDATE SET generation=generation+1;
END;
"#;

pub(super) const MIGRATION_V38: &str = r#"
CREATE TABLE IF NOT EXISTS kn_intake (
 spec_id TEXT NOT NULL REFERENCES specs(id) ON DELETE CASCADE,
 fingerprint TEXT NOT NULL, candidate TEXT NOT NULL UNIQUE REFERENCES kn_tree_events(id) ON DELETE CASCADE,
 origin TEXT NOT NULL, PRIMARY KEY(spec_id,fingerprint)
);
CREATE TABLE IF NOT EXISTS kn_watch (
 session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
 spec_id TEXT NOT NULL REFERENCES specs(id) ON DELETE CASCADE,
 project_id TEXT NOT NULL, target TEXT NOT NULL, node_revision INTEGER NOT NULL, after_id INTEGER NOT NULL
);
"#;

pub(crate) struct Scope<'a> {
    pub conn: &'a Connection,
    pub project: &'a str,
    pub spec: &'a str,
}
impl Scope<'_> {
    pub fn load(&self) -> Result<Preview> {
        self.conn
            .query_row(
                "SELECT 1 FROM specs WHERE id=?1 AND project_id=?2",
                [self.spec, self.project],
                |_| Ok(()),
            )
            .context("需求不属于此项目")?;
        let mut stmt = self.conn.prepare(
            "SELECT revision,id,request,proof FROM kn_tree_events
             WHERE spec_id=?1 AND project_id=?2 ORDER BY revision",
        )?;
        let mut rows = stmt.query([self.spec, self.project])?;
        let mut tree = Preview::default();
        while let Some(r) = rows.next()? {
            let receipt = Receipt {
                revision: r.get(0)?,
                id: r.get(1)?,
            };
            ensure!(receipt.revision == tree.revision + 1, "知识修订不连续");
            let req = serde_json::from_str(&r.get::<_, String>(2)?)?;
            let proof = r
                .get::<_, Option<String>>(3)?
                .map(|s| serde_json::from_str(&s))
                .transpose()?;
            tree.apply(&receipt, req, proof)?;
        }
        Ok(tree)
    }
    pub fn retry(&self, key: &str, request: &Request) -> Result<Option<Receipt>> {
        let row = self
            .conn
            .query_row(
                "SELECT revision,id,request FROM kn_tree_events
             WHERE spec_id=?1 AND project_id=?2 AND op=?3",
                [self.spec, self.project, key],
                |r| {
                    Ok((
                        Receipt {
                            revision: r.get(0)?,
                            id: r.get(1)?,
                        },
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?;
        if let Some((receipt, raw)) = row {
            ensure!(
                &serde_json::from_str::<Request>(&raw)? == request,
                "操作标识已用于不同请求"
            );
            return Ok(Some(receipt));
        }
        Ok(None)
    }
    pub fn append(
        &self,
        key: &str,
        r: &Receipt,
        req: &Request,
        proof: Option<Proof>,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO kn_tree_events(spec_id,project_id,revision,op,id,request,proof,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                self.spec,
                self.project,
                r.revision,
                key,
                r.id,
                serde_json::to_string(req)?,
                proof.map(|p| serde_json::to_string(&p)).transpose()?,
                now_ms()
            ],
        )?;
        Ok(())
    }

    pub fn owns(&self, card: &str, text: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM kn_cards c JOIN kn_snapshots s ON s.id=c.snapshot_id
             WHERE c.id=?1 AND s.project_id=?2 AND s.spec_id=?3 AND c.body=?4",
                params![card, self.project, self.spec, text],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// 只核对本次树引用的卡，复用 K02 逐字核验和 W1 判定，不重复获取 Store 锁。
    pub fn proof(&self, card: &str, text: &str) -> Result<Option<Proof>> {
        let row = self.conn.query_row(
            "SELECT a.id,v.evidence_hash,coalesce(g.generation,0),a.content_hash,a.state,a.path,p.root_dir
             FROM kn_cards c JOIN kn_snapshots s ON c.snapshot_id=s.id
             JOIN kn_verdicts v ON v.card_id=c.id
             JOIN assets a ON a.id=v.evidence_asset AND a.project_id=s.project_id
             JOIN projects p ON p.id=a.project_id JOIN kn_origin_checks o ON o.card_id=c.id
             LEFT JOIN kn_verdict_generations g ON g.card_id=c.id
             WHERE s.project_id=?1 AND s.spec_id=?2 AND c.id=?3 AND c.body=?4
             AND c.status='finalized' AND v.status='confirmed' AND v.evidence_hash IS NOT NULL
             AND o.outcome='verified' AND o.anchor_count>0",
            params![self.project,self.spec,card,text],
            |r| Ok((Proof{evidence:r.get(0)?,hash:r.get(1)?,generation:r.get(2)?},
                r.get(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,Option<String>>(6)?)),
        ).optional()?;
        let Some((proof, current_hash, state, path, root)) = row else {
            return Ok(None);
        };
        let evidence = EvidenceFacts {
            asset_found: true,
            recorded_hash: Some(proof.hash.clone()),
            current_hash,
            asset_live: matches!(state.as_str(), "artifact" | "archived"),
        };
        let anchors = Store::anchor_facts_on(self.conn, card)?;
        if effective_status(StoredVerdict::Confirmed, Some(&evidence), &anchors, true)
            != EffectiveVerdict::Stored(StoredVerdict::Confirmed)
        {
            return Ok(None);
        }
        let path = Path::new(&path);
        if !path.is_file()
            || path.canonicalize().ok().as_deref() != Some(path)
            || root.is_some_and(|root| {
                !Path::new(&root)
                    .canonicalize()
                    .is_ok_and(|p| path.starts_with(p))
            })
            || !crate::assets::hash_file(path).is_ok_and(|h| h == proof.hash)
        {
            return Ok(None);
        }
        Ok(Some(proof))
    }
}
