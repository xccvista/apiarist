//! 当前读只收窄已发布集合。历史明确返回当时集合与今日仍适用的子集。
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub version: String,
    pub effective_hash: String,
}
#[derive(Debug)]
pub struct Current {
    pub previous: Option<String>,
    pub stamp: Stamp,
    pub catalog: Catalog,
}
#[derive(Debug)]
pub struct History {
    pub version: String,
    pub previous: Option<String>,
    pub then: Catalog,
    pub still_valid: BTreeSet<String>,
}

impl Catalog {
    fn restrict(&mut self, live: &Self) {
        // 不能从未发布的采纳中补句。保留原来选中的依据，失效时只可切到同版仍有效的替代项。
        // 拆并立即收窄目录。旧版下曾挂在退出节点的后代也不能成为孤立入口。
        self.nodes.retain(|id, _| live.nodes.contains_key(id));
        loop {
            let before = self.nodes.len();
            let ids: BTreeSet<_> = self.nodes.keys().cloned().collect();
            self.nodes
                .retain(|_, n| n.parent.as_ref().is_none_or(|id| ids.contains(id)));
            if before == self.nodes.len() {
                break;
            }
        }
        self.sentences.retain(|id, s| {
            if !self.nodes.contains_key(&s.node) {
                return false;
            }
            let Some(now) = live.sentences.get(id) else {
                self.gaps.insert(s.node.clone());
                return false;
            };
            let mut expected = s.clone();
            expected.selected.clone_from(&now.selected);
            if expected != *now {
                self.gaps.insert(s.node.clone());
                return false;
            }
            s.selected.clone_from(&now.selected);
            true
        });
        loop {
            let ids: BTreeSet<_> = self.sentences.keys().cloned().collect();
            self.sentences.retain(|_, s| {
                if s.selected.is_subset(&ids) {
                    true
                } else {
                    self.gaps.insert(s.node.clone());
                    false
                }
            });
            if ids.len() == self.sentences.len() {
                break;
            }
        }
        self.gaps.retain(|id| self.nodes.contains_key(id));
        self.materials.retain(|id, _| self.nodes.contains_key(id));
    }
}
fn material_live(scope: &Scope<'_>, item: &Material) -> Result<bool> {
    let Some(row) = crate::state::source_on(scope.conn, scope.project, scope.spec, &item.id)?
    else {
        return Ok(false);
    };
    if row.path != item.path || row.digest != item.digest {
        return Ok(false);
    }
    if usize::try_from(row.bytes).ok() != Some(item.bytes)
        || usize::try_from(row.lines).ok() != Some(item.lines)
    {
        return Ok(false);
    }
    // 文件缺失、越界或改写都视作来源失效；目录仍保留，并补记缺口。
    Ok(crate::project_preview::verify_published(&row.root, &row.path, &row.digest).is_ok())
}
impl Publications<'_> {
    fn effective(&self, scope: &Scope<'_>, m: &Manifest) -> Result<Catalog> {
        self.authorize(&m.catalog)?;
        self.verify(m)?;
        let (_, live) = Catalog::capture(scope)?;
        let mut catalog = m.catalog.clone();
        catalog.restrict(&live);
        let mut stale = BTreeSet::new();
        for (node, items) in &mut catalog.materials {
            let before = items.len();
            let mut kept = Vec::new();
            for item in items.drain(..) {
                if material_live(scope, &item)? {
                    kept.push(item);
                }
            }
            if kept.len() != before || kept.is_empty() {
                stale.insert(node.clone());
            }
            *items = kept;
        }
        catalog.materials.retain(|_, items| !items.is_empty());
        catalog.gaps.extend(stale);
        self.authorize(&catalog)?;
        Ok(catalog)
    }
    pub(in crate::knowledge) fn current_on(
        &self,
        scope: &Scope<'_>,
        expected: Option<&Stamp>,
    ) -> Result<Option<Current>> {
        let Some(id) = scope.head()? else {
            ensure!(expected.is_none(), "当前版本已变化");
            return Ok(None);
        };
        let m = scope.release(&id)?;
        let catalog = self.effective(scope, &m)?;
        let stamp = Stamp {
            version: id,
            effective_hash: hash(&catalog)?,
        };
        ensure!(
            expected.is_none_or(|e| e == &stamp),
            "版本或依据已变化，请重新读取"
        );
        Ok(Some(Current {
            stamp,
            catalog,
            previous: m.previous,
        }))
    }
    /// 目录、详情、依据索引同次返回。分次查询传回 stamp，任一变化都要求整次重读。
    pub fn current(&self, expected: Option<&Stamp>) -> Result<Option<Current>> {
        let mut guard = self.store.conn();
        let tx = guard.transaction()?;
        let scope = self.scope(&tx, Right::Read)?;
        let current = self.current_on(&scope, expected)?;
        tx.commit()?;
        Ok(current)
    }
    /// 仅按已发布且今天仍有效的句子和锚点回查原文，不接受文件路径。
    pub fn excerpt(&self, expected: &Stamp, sentence: &str, row: i64) -> Result<String> {
        let mut guard = self.store.conn();
        let tx = guard.transaction()?;
        let scope = self.scope(&tx, Right::Read)?;
        let current = self
            .current_on(&scope, Some(expected))?
            .context("知识不可用")?;
        let line = current
            .catalog
            .sentences
            .get(sentence)
            .context("知识不可用")?;
        ensure!(line.origins.iter().any(|o| o.row == row), "知识不可用");
        let Kind::Observation {
            card: Some(card), ..
        } = &line.kind
        else {
            anyhow::bail!("知识不可用")
        };
        let quote=tx.query_row("SELECT quote_text FROM kn_provenance WHERE id=?1 AND card_id=?2 AND verify_mode='exact'",
            rusqlite::params![row,card],|r|r.get(0)).context("知识不可用")?;
        tx.commit()?;
        Ok(quote)
    }
    pub fn history(&self, id: &str) -> Result<History> {
        let mut guard = self.store.conn();
        let tx = guard.transaction()?;
        let scope = self.scope(&tx, Right::History)?;
        self.check(Right::Read)?;
        let m = scope.release(id)?;
        let current = self.effective(&scope, &m)?;
        tx.commit()?;
        Ok(History {
            version: m.id,
            previous: m.previous,
            then: m.catalog,
            still_valid: current.sentences.into_keys().collect(),
        })
    }
}
