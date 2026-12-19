//! 单 Spec 本地发布。仅供可信内核适配层，不能将调用参数直接反序列化为授权。
mod export;
mod files;
pub(crate) use export::ExportPlan;
mod publish;
mod read;
use super::tree::{Actor, Kind, Node, Proof};
use crate::state::{knowledge_tree::Scope, sha256_hex, Store};
use anyhow::{ensure, Context, Result};
pub(crate) use publish::Phase;
pub use read::{Current, History, Stamp};
use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Right<'a> {
    Read,
    History,
    Publish,
    Repair,
    Node(&'a str),
    Source(&'a str),
    Asset(&'a str),
}
/// 内核按当前主体解析权限。回调在事务内调用，不能重新获取 Store 锁。
pub trait Authority {
    fn subject(&self) -> &str;
    fn actor(&self) -> Actor;
    fn allows(&self, project: &str, spec: &str, right: Right<'_>) -> bool;
}
pub struct Publications<'a> {
    pub store: &'a Store,
    pub project: &'a str,
    pub spec: &'a str,
    pub authority: &'a dyn Authority,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Origin {
    pub snapshot: String,
    pub row: i64,
    pub kind: String,
    pub reference: String,
    pub hash: String,
    pub start: i64,
    pub len: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Sentence {
    pub node: String,
    pub aspect: String,
    pub value: String,
    pub text: String,
    pub limits: String,
    pub kind: Kind,
    pub proof: Option<Proof>,
    pub origins: Vec<Origin>,
    pub selected: BTreeSet<String>,
    pub replaces: Option<String>,
}
/// 当前来源摘要：只记录路径与内容指纹，不包含正文，也不自动进入模型请求。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Material {
    pub id: String,
    pub path: String,
    pub digest: String,
    pub bytes: usize,
    pub lines: usize,
}
/// 仅包含通过判定的句子。按节点保存无正文的缺口，不向接收方复制未采纳候选。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Catalog {
    pub nodes: BTreeMap<String, Node>,
    pub sentences: BTreeMap<String, Sentence>,
    pub gaps: BTreeSet<String>,
    #[serde(default)]
    pub materials: BTreeMap<String, Vec<Material>>,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Manifest {
    pub id: String,
    pub project: String,
    pub spec: String,
    pub previous: Option<String>,
    pub revision: i64,
    pub rules: u32,
    pub catalog: Catalog,
    pub files: BTreeMap<String, String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub project: String,
    pub spec: String,
    pub previous: Option<String>,
    pub revision: i64,
    pub fingerprint: String,
    pub catalog: Catalog,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub id: String,
    pub changed: bool,
}

fn hash(value: &impl Serialize) -> Result<String> {
    Ok(sha256_hex(&serde_json::to_vec(value)?))
}
impl Catalog {
    pub(crate) fn assets(&self) -> BTreeSet<&str> {
        let mut assets = BTreeSet::new();
        for line in self.sentences.values() {
            if let Some(proof) = &line.proof {
                assets.insert(proof.evidence.as_str());
            }
            for o in &line.origins {
                if o.kind == "asset" {
                    assets.insert(o.reference.as_str());
                }
            }
        }
        assets
    }
    fn capture(scope: &Scope<'_>) -> Result<(i64, Self)> {
        let mut tree = scope.load()?;
        crate::knowledge::tree::intake::attach(scope, &mut tree)?;
        tree.resolve(scope)?;
        let mut sentences = BTreeMap::new();
        let mut gaps = BTreeSet::new();
        for id in tree.gaps.iter().chain(&tree.unmet_goals) {
            gaps.insert(
                tree.candidates
                    .get(id)
                    .context("缺口没有归属")?
                    .input
                    .node
                    .clone(),
            );
        }
        let mut materials: BTreeMap<String, Vec<Material>> = BTreeMap::new();
        for id in &tree.gaps {
            let Some(candidate) = tree.candidates.get(id) else {
                continue;
            };
            let Some(source_id) = candidate
                .origin
                .as_ref()
                .and_then(|origin| origin.project_source())
            else {
                continue;
            };
            let Some(row) =
                crate::state::source_on(scope.conn, scope.project, scope.spec, source_id)?
            else {
                continue;
            };
            let item = Material {
                id: row.id,
                path: row.path,
                digest: row.digest,
                bytes: usize::try_from(row.bytes).context("来源字节数异常")?,
                lines: usize::try_from(row.lines).context("来源行数异常")?,
            };
            let list = materials.entry(candidate.input.node.clone()).or_default();
            if !list.iter().any(|existing| existing.id == item.id) {
                list.push(item);
            }
        }
        for list in materials.values_mut() {
            list.sort_by(|a, b| (&a.path, &a.digest, &a.id).cmp(&(&b.path, &b.digest, &b.id)));
        }
        for id in tree.goals.iter().chain(&tree.facts) {
            let c = tree.candidates.get(id).context("采纳记录缺失")?;
            let p = &c.input;
            let origins = match &p.kind {
                Kind::Goal => vec![],
                Kind::Observation {
                    card: Some(card), ..
                } => {
                    let refs = scope.origins(card)?;
                    ensure!(!refs.is_empty() && c.proof.is_some(), "缺少确证依据");
                    refs
                }
                _ => anyhow::bail!("无效的采纳记录"),
            };
            sentences.insert(
                id.clone(),
                Sentence {
                    node: p.node.clone(),
                    aspect: p.aspect.clone(),
                    value: p.value.clone(),
                    text: p.text.clone(),
                    limits: p.limits.clone(),
                    kind: p.kind.clone(),
                    proof: c.proof.clone(),
                    origins,
                    selected: tree.selected.remove(id).context("缺少依据选择记录")?,
                    replaces: p.replaces.clone(),
                },
            );
        }
        Ok((
            tree.revision,
            Self {
                nodes: tree.nodes,
                sentences,
                gaps,
                materials,
            },
        ))
    }
}
impl Publications<'_> {
    fn scope<'a>(&'a self, conn: &'a rusqlite::Connection, right: Right<'_>) -> Result<Scope<'a>> {
        self.check(right)?;
        let scope = Scope {
            conn,
            project: self.project,
            spec: self.spec,
        };
        scope.active()?;
        Ok(scope)
    }
    fn check(&self, right: Right<'_>) -> Result<()> {
        ensure!(
            !self.authority.subject().trim().is_empty()
                && self.authority.actor() == Actor::User
                && self.authority.allows(self.project, self.spec, right),
            "知识不可用"
        );
        Ok(())
    }
    fn authorize(&self, catalog: &Catalog) -> Result<()> {
        for node in catalog.nodes.keys() {
            self.check(Right::Node(node))?;
        }
        for asset in catalog.assets() {
            self.check(Right::Asset(asset))?;
        }
        for o in catalog.sentences.values().flat_map(|line| &line.origins) {
            if o.kind != "asset" {
                self.check(Right::Source(&o.reference))?;
            }
        }
        for material in catalog.materials.values().flatten() {
            self.check(Right::Source(&material.id))?;
        }
        Ok(())
    }
}
