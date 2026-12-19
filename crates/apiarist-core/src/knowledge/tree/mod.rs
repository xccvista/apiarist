//! 单 Spec 的人工整理预览。调用者在可信用户入口处理决定，模型只提交候选。
//! 不接收发布指针，预览不得直接用作会话上下文。
mod apply;
pub(crate) mod intake;
mod lineage;
mod resolve;
use crate::state::{knowledge_tree as db, Store};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    Goal,
    Observation {
        card: Option<String>,
        environment: String,
    },
    Question,
}

/// 同一问题和方面下取值互斥。value 是用户核对的取值，正文必须与整张事实卡相符。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Proposal {
    pub node: String,
    pub aspect: String,
    pub value: String,
    pub text: String,
    pub limits: String,
    pub kind: Kind,
    pub draft: bool,
    pub replaces: Option<String>,
    pub required: Vec<String>,
    pub alternatives: Vec<Vec<String>>,
    pub trace: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Change {
    Create {
        parent: Option<String>,
        title: String,
        environment: String,
    },
    Revise {
        node: String,
        parent: Option<String>,
        title: String,
        environment: String,
    },
    Reference {
        owner: String,
        node: String,
        enabled: bool,
    },
    Reshape {
        from: Vec<String>,
        to: Vec<String>,
    },
    Propose(Proposal),
    Adopt(String),
    Reject(String),
    Ignore(String),
    Restore(String),
    Withdraw(String),
    /// 仅登记已核对的相反观察，不使其成为正面事实。
    Challenge(String),
    CorrectEnvironment {
        candidate: String,
        environment: String,
    },
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Actor {
    User,
    Model,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Request {
    pub baseline: i64,
    pub actor: Actor,
    pub change: Change,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub revision: i64,
    pub id: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Node {
    pub title: String,
    pub parent: Option<String>,
    pub environment: String,
    pub revision: i64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Pending,
    Adopted,
    Challenged,
    Rejected,
    Ignored,
    Withdrawn,
    Replaced,
}
#[derive(Debug, Clone)]
pub struct Candidate {
    pub input: Proposal,
    pub actor: Actor,
    pub baseline: i64,
    pub decision: Decision,
    pub proof: Option<Proof>,
    pub origin: Option<intake::Origin>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    pub evidence: String,
    pub hash: String,
    pub generation: i64,
}
#[derive(Debug, Default)]
pub struct Preview {
    pub revision: i64,
    pub nodes: BTreeMap<String, Node>,
    pub redirects: BTreeMap<String, Vec<String>>,
    pub references: BTreeMap<String, String>,
    pub candidates: BTreeMap<String, Candidate>,
    /// 按节点聚合有效句 ID，包含后代，限制与证据须从同一份 candidates 解引用。
    pub summaries: BTreeMap<String, BTreeSet<String>>,
    pub goals: BTreeSet<String>,
    pub facts: BTreeSet<String>,
    pub disputed: BTreeSet<String>,
    pub gaps: BTreeSet<String>,
    /// 尚无相同取值、相同限制的适用观察支持的目标。保留目标本身。
    pub unmet_goals: BTreeSet<String>,
    pub selected: BTreeMap<String, BTreeSet<String>>,
}

/// 仅用于受信的内核调用。actor 由入口指定，不能从模型参数透传。
pub fn change(
    store: &Store,
    project: &str,
    spec: &str,
    key: &str,
    request: Request,
) -> Result<Receipt> {
    ensure!(!key.starts_with("intake:"), "操作标识保留");
    ensure!(!key.trim().is_empty(), "需要操作标识");
    ensure!(
        request.actor == Actor::User || matches!(request.change, Change::Propose(_)),
        "模型只能提案"
    );
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let scope = db::Scope {
        conn: &tx,
        project,
        spec,
    };
    scope.active()?;
    let mut tree = scope.load()?;
    intake::attach(&scope, &mut tree)?;
    if let Some(receipt) = scope.retry(key, &request)? {
        return Ok(receipt);
    }
    ensure!(
        request.baseline == tree.revision,
        "知识基线已变化，请保留草稿并重新比对"
    );
    let receipt = Receipt {
        revision: tree.revision + 1,
        id: uuid::Uuid::new_v4().to_string(),
    };
    let proof = tree.check(&scope, &request.change)?;
    tree.apply(&receipt, request.clone(), proof.clone())?;
    if matches!(request.change, Change::Adopt(_) | Change::Challenge(_)) {
        tree.resolve(&scope)?;
    }
    if let Change::Adopt(id) = &request.change {
        // 仅项目来源摘要允许作为缺口采纳；无卡且无来源的观察仍不可采纳。
        let sourced = tree.candidates.get(id).is_some_and(|c| {
            matches!(c.input.kind, Kind::Observation { card: None, .. })
                && c.origin
                    .as_ref()
                    .is_some_and(|origin| origin.project_source().is_some())
        });
        ensure!(
            tree.facts.contains(id)
                || tree.goals.contains(id)
                || (sourced && tree.gaps.contains(id)),
            "存在冲突、依据失效或适用环境不符"
        );
    } else if let Change::Challenge(id) = &request.change {
        ensure!(tree.disputed.contains(id), "没有同范围的相反有效观察");
    }
    scope.append(key, &receipt, &request, proof)?;
    tx.commit()?;
    Ok(receipt)
}

pub fn preview(store: &Store, project: &str, spec: &str) -> Result<Preview> {
    let mut guard = store.conn();
    let tx = guard.transaction()?;
    let scope = db::Scope {
        conn: &tx,
        project,
        spec,
    };
    scope.active()?;
    let mut tree = scope.load()?;
    intake::attach(&scope, &mut tree)?;
    tree.resolve(&scope)?;
    tx.commit()?;
    Ok(tree)
}
