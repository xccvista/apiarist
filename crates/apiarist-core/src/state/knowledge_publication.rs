//! v35：发布历史、唯一项目指针与操作回执。除指针外仅追加。
use super::knowledge_tree::Scope;
use super::*;
use crate::knowledge::publication::{Manifest, Origin, Published};
use anyhow::ensure;
use uuid::Uuid;

pub(super) const MIGRATION_V35: &str = r#"
CREATE TABLE IF NOT EXISTS kn_releases(
 id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
 spec_id TEXT NOT NULL REFERENCES specs(id) ON DELETE CASCADE,
 manifest TEXT NOT NULL, digest TEXT NOT NULL, created_at INTEGER NOT NULL,
 UNIQUE(project_id,id)
);
CREATE TABLE IF NOT EXISTS kn_heads(
 project_id TEXT PRIMARY KEY, release_id TEXT NOT NULL,
 FOREIGN KEY(project_id,release_id) REFERENCES kn_releases(project_id,id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS kn_publish_receipts(
 project_id TEXT NOT NULL, operation TEXT NOT NULL, request_hash TEXT NOT NULL,
 release_id TEXT NOT NULL, changed INTEGER NOT NULL, PRIMARY KEY(project_id,operation),
 FOREIGN KEY(project_id,release_id) REFERENCES kn_releases(project_id,id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS kn_release_assets(
 release_id TEXT NOT NULL REFERENCES kn_releases(id) ON DELETE CASCADE,
 asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
 PRIMARY KEY(release_id,asset_id)
);
-- 恢复被撤销的资产不能偷偷恢复旧采纳。归档仍属可用态。
CREATE TRIGGER IF NOT EXISTS kn_asset_invalidated AFTER UPDATE OF state,content_hash ON assets
WHEN OLD.state IN ('artifact','archived') AND
 (NEW.state NOT IN ('artifact','archived') OR NEW.content_hash IS NOT OLD.content_hash)
BEGIN
 INSERT INTO kn_verdict_generations(card_id,generation)
 SELECT card_id,1 FROM kn_verdicts WHERE evidence_asset=OLD.id OR card_id IN (
 SELECT card_id FROM kn_provenance WHERE kind='asset' AND ref_id=OLD.id)
 ON CONFLICT(card_id) DO UPDATE SET generation=generation+1;
END;
"#;

pub(super) const MIGRATION_V39: &str = r#"
CREATE TABLE IF NOT EXISTS kn_spec_heads(
 spec_id TEXT PRIMARY KEY REFERENCES specs(id) ON DELETE CASCADE,
 project_id TEXT NOT NULL, release_id TEXT NOT NULL,
 FOREIGN KEY(project_id,release_id) REFERENCES kn_releases(project_id,id) ON DELETE CASCADE
);
INSERT OR IGNORE INTO kn_spec_heads(spec_id,project_id,release_id)
 SELECT r.spec_id,h.project_id,h.release_id FROM kn_heads h JOIN kn_releases r
 ON r.project_id=h.project_id AND r.id=h.release_id;
"#;

impl Scope<'_> {
    pub(crate) fn active(&self) -> Result<()> {
        let exists = self
            .conn
            .query_row(
                "SELECT 1 FROM projects p JOIN specs s ON s.project_id=p.id
 WHERE p.id=?1 AND s.id=?2 AND p.status='active'",
                [self.project, self.spec],
                |_| Ok(()),
            )
            .optional()?;
        ensure!(exists.is_some(), "知识不可用");
        Ok(())
    }
    pub(crate) fn head(&self) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT release_id FROM kn_spec_heads WHERE project_id=?1 AND spec_id=?2",
                [self.project, self.spec],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub(crate) fn release(&self, id: &str) -> Result<Manifest> {
        let (raw,digest):(String,String)=self.conn.query_row(
 "SELECT manifest,digest FROM kn_releases WHERE project_id=?1 AND spec_id=?2 AND id=?3",
 [self.project,self.spec,id],|r|Ok((r.get(0)?,r.get(1)?))).context("知识不可用")?;
        ensure!(
            sha256_hex(raw.as_bytes()) == digest,
            "知识清单损坏，请从备份修复"
        );
        let m: Manifest = serde_json::from_str(&raw).context("无法解析知识清单")?;
        ensure!(
            m.id == id && m.project == self.project && m.spec == self.spec && m.rules == 1,
            "知识清单不匹配"
        );
        Ok(m)
    }
    pub(crate) fn origins(&self, card: &str) -> Result<Vec<Origin>> {
        let mut stmt=self.conn.prepare("SELECT c.snapshot_id,k.id,k.kind,k.ref_id,k.doc_hash,k.quote_offset,length(CAST(k.quote_text AS BLOB))
 FROM kn_provenance k JOIN kn_cards c ON c.id=k.card_id JOIN kn_snapshots s ON s.id=c.snapshot_id
 WHERE s.project_id=?1 AND s.spec_id=?2 AND c.id=?3 AND k.verify_mode='exact'
 AND k.kind IN ('asset','snapshot_doc','source') ORDER BY k.id")?;
        let rows = stmt.query_map([self.project, self.spec, card], |r| {
            Ok(Origin {
                snapshot: r.get(0)?,
                row: r.get(1)?,
                kind: r.get(2)?,
                reference: r.get(3)?,
                hash: r.get(4)?,
                start: r.get(5)?,
                len: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub(crate) fn receipt(&self, key: &str, hash: &str) -> Result<Option<Published>> {
        let row=self.conn.query_row("SELECT request_hash,release_id,changed FROM kn_publish_receipts WHERE project_id=?1 AND operation=?2",
 [self.project,key],|r|Ok((r.get::<_,String>(0)?,Published{id:r.get(1)?,changed:r.get(2)?}))).optional()?;
        if let Some((bound, result)) = row {
            ensure!(hash == bound, "操作标识已绑定其他请求");
            return Ok(Some(result));
        }
        Ok(None)
    }
    pub(crate) fn record_receipt(&self, key: &str, hash: &str, result: &Published) -> Result<()> {
        self.conn.execute("INSERT INTO kn_publish_receipts(project_id,operation,request_hash,release_id,changed) VALUES(?1,?2,?3,?4,?5)",
 params![self.project,key,hash,result.id,result.changed])?;
        Ok(())
    }
    pub(crate) fn install(&self, m: &Manifest, subject: &str) -> Result<()> {
        let raw = serde_json::to_string(m)?;
        let digest = sha256_hex(raw.as_bytes());
        let now = now_ms();
        self.conn.execute("INSERT INTO kn_releases(id,project_id,spec_id,manifest,digest,created_at) VALUES(?1,?2,?3,?4,?5,?6)",
 params![m.id,self.project,self.spec,raw,digest,now])?;
        for asset in m.catalog.assets() {
            self.conn.execute(
                "INSERT INTO kn_release_assets(release_id,asset_id) VALUES(?1,?2)",
                [m.id.as_str(), asset],
            )?;
            // 资产账本按真实 Spec 去重，每一版的保留关系由 kn_release_assets 独立记录。
            let inserted = self.conn.execute(
                "INSERT INTO asset_refs(id,asset_id,kind,ref_id,note,at)
 VALUES(?1,?2,'spec',?3,'知识发布',?4) ON CONFLICT(asset_id,kind,ref_id) DO NOTHING",
                params![Uuid::new_v4().to_string(), asset, self.spec, now],
            )?;
            if inserted == 1 {
                ensure!(
                    self.conn.execute(
                        "UPDATE assets SET ref_count=ref_count+1,updated_at=?1
 WHERE id=?2 AND project_id=?3 AND state IN ('artifact','archived')",
                        params![now, asset, self.project]
                    )? == 1,
                    "证据不可用"
                );
            }
        }
        let detail = serde_json::json!({"release":m.id,"previous":m.previous,"subject":subject,"revision":m.revision});
        self.conn.execute(
            "INSERT INTO audit_events(id,at,action,hash_after,detail_json,project_id)
 VALUES(?1,?2,'knowledge.publish',?3,?4,?5)",
            params![
                Uuid::new_v4().to_string(),
                now,
                digest,
                detail.to_string(),
                self.project
            ],
        )?;
        self.conn.execute(
            "INSERT INTO kn_spec_heads(spec_id,project_id,release_id) VALUES(?1,?2,?3)
 ON CONFLICT(spec_id) DO UPDATE SET release_id=excluded.release_id",
            [self.spec, self.project, &m.id],
        )?;
        self.conn.execute(
            "INSERT INTO kn_heads(project_id,release_id) VALUES(?1,?2)
 ON CONFLICT(project_id) DO UPDATE SET release_id=excluded.release_id",
            [self.project, &m.id],
        )?;
        Ok(())
    }
}
