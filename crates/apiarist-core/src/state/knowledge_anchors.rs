//! 在卡片所属快照中解析出处。冻结文本与工作副本分开核对。
use super::*;
use crate::knowledge::{AnchorFacts, AnchorKind};
use std::io::Read;

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Citation {
    pub kind: String,
    #[serde(alias = "ref_id")]
    pub ref_id: String,
    #[serde(alias = "doc_hash")]
    pub doc_hash: String,
    #[serde(alias = "quote_text")]
    pub quote_text: String,
    #[serde(alias = "quote_offset")]
    pub quote_offset: i64,
}

impl Citation {
    fn matches(&self, body: &str, hash: &str) -> bool {
        let Ok(start) = usize::try_from(self.quote_offset) else {
            return false;
        };
        let Some(end) = start.checked_add(self.quote_text.len()) else {
            return false;
        };
        !self.quote_text.is_empty()
            && hash == self.doc_hash
            && body.get(start..end) == Some(&self.quote_text)
            && sha256_hex(body.as_bytes()) == hash
    }

    pub(super) fn facts(
        &self,
        conn: &Connection,
        card: &str,
        historical: bool,
    ) -> Result<AnchorFacts> {
        let mut facts = AnchorFacts {
            kind: AnchorKind::Source,
            found: false,
            anchor_live: false,
            recorded_hash: Some(self.doc_hash.clone()),
            current_hash: None,
        };
        if self.kind == "asset" {
            facts.kind = AnchorKind::Asset;
            let asset = conn
                .query_row(
                    "SELECT a.path,a.content_hash,a.state,p.root_dir FROM assets a
                 JOIN projects p ON p.id=a.project_id JOIN kn_snapshots s ON s.project_id=p.id
                 JOIN kn_cards c ON c.snapshot_id=s.id WHERE c.id=?1 AND a.id=?2",
                    params![card, self.ref_id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, Option<String>>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, Option<String>>(3)?,
                        ))
                    },
                )
                .optional()?;
            if let Some((path, Some(hash), state, root)) = asset {
                facts.found = true;
                facts.anchor_live = matches!(state.as_str(), "artifact" | "archived");
                if facts.anchor_live
                    && hash == self.doc_hash
                    && asset_text(&path, root.as_deref())
                        .is_some_and(|body| self.matches(&body, &hash))
                {
                    facts.current_hash = Some(hash);
                }
            }
            return Ok(facts);
        }
        if self.kind == "snapshot_doc" {
            facts.kind = AnchorKind::SnapshotDoc;
        } else if self.kind != "source" {
            return Ok(facts);
        }
        let doc = conn.query_row(
            "SELECT d.body,d.content_hash,s.status FROM kn_cards c JOIN kn_snapshots s ON s.id=c.snapshot_id
             JOIN specs sp ON sp.id=s.spec_id AND sp.project_id=s.project_id
             JOIN kn_snapshot_docs d ON d.snapshot_id=s.id WHERE c.id=?1 AND d.source_id=?2",
            params![card,self.ref_id],|r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).optional()?;
        if let Some((body, hash, status)) = doc {
            facts.found = true;
            facts.anchor_live = self.kind == "source" || status != "revoked";
            if self.matches(&body, &hash) {
                if self.kind == "snapshot_doc" || historical {
                    facts.current_hash = Some(hash);
                } else {
                    let live = conn.query_row(
                        "SELECT k.content_hash,k.body FROM kn_sources k JOIN kn_snapshots s
                         ON k.spec_id=s.spec_id AND k.project_id=s.project_id JOIN kn_cards c ON c.snapshot_id=s.id
                         WHERE c.id=?1 AND k.id=?2",params![card,self.ref_id],
                        |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional()?;
                    if let Some((digest, text)) = live {
                        if self.matches(&text, &digest) {
                            facts.current_hash = Some(digest);
                        }
                    }
                }
            }
        }
        Ok(facts)
    }
}

// 只核对已登记、未改向的项目文本，不根据调用方传入的路径读盘。
fn asset_text(path: &str, root: Option<&str>) -> Option<String> {
    let path = Path::new(path);
    let canonical = path.canonicalize().ok()?;
    if canonical != path || !canonical.is_file() {
        return None;
    }
    if let Some(root) = root {
        if !canonical.starts_with(Path::new(root).canonicalize().ok()?) {
            return None;
        }
    }
    let limit = crate::assets::MAX_INLINE_EDIT_BYTES as u64;
    let mut text = String::new();
    std::fs::File::open(canonical)
        .ok()?
        .take(limit + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= limit).then_some(text)
}

impl Store {
    pub(crate) fn kn_anchor_facts(&self, card: &str) -> Result<Vec<AnchorFacts>> {
        Self::anchor_facts_on(&self.conn(), card)
    }

    pub(super) fn anchor_facts_on(conn: &Connection, card: &str) -> Result<Vec<AnchorFacts>> {
        let (outcome, count): (String, i64) = conn.query_row(
            "SELECT outcome,anchor_count FROM kn_origin_checks WHERE card_id=?1",
            [card],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut facts = Vec::new();
        let mut stmt = conn.prepare(
            "SELECT kind,ref_id,doc_hash,quote_text,quote_offset FROM kn_provenance
            WHERE card_id=?1 AND kind IN ('source','snapshot_doc','asset') ORDER BY id",
        )?;
        let rows = stmt.query_map([card], |r| {
            Ok(Citation {
                kind: r.get(0)?,
                ref_id: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                doc_hash: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                quote_text: r.get(3)?,
                quote_offset: r.get::<_, Option<i64>>(4)?.unwrap_or(-1),
            })
        })?;
        for row in rows {
            facts.push(row?.facts(conn, card, false)?);
        }
        // 无结构出处的旧卡保持 W1 语义。已声明却无法核验的出处不能按空列表放行。
        if outcome == "invalid" || (facts.len() as i64) < count {
            facts.push(AnchorFacts {
                kind: AnchorKind::Source,
                found: false,
                anchor_live: false,
                recorded_hash: None,
                current_hash: None,
            });
        }
        Ok(facts)
    }
}
