//! 写入前检查引用和状态。依赖只能指向更早登记的句子，天然有序且无环。
use super::*;
use Change::*;
use Decision::*;

impl Proposal {
    pub(super) fn slot(&self, other: &Self) -> bool {
        self.node == other.node
            && self.aspect == other.aspect
            && matches!(
                (&self.kind, &other.kind),
                (Kind::Goal, Kind::Goal) | (Kind::Observation { .. }, Kind::Observation { .. })
            )
    }
    pub(super) fn environment(&self) -> Option<&str> {
        match &self.kind {
            Kind::Observation { environment, .. } => Some(environment),
            _ => None,
        }
    }
}
impl Preview {
    pub(super) fn candidate(&self, id: &str) -> Result<&Candidate> {
        self.candidates.get(id).context("候选不在本需求中")
    }
    fn validate_input(&self, scope: &db::Scope<'_>, p: &Proposal) -> Result<()> {
        ensure!(self.nodes.contains_key(&p.node), "问题不存在");
        ensure!(
            !p.text.trim().is_empty()
                && !p.aspect.trim().is_empty()
                && (p.draft || !p.value.trim().is_empty()),
            "需要原文、方面和取值"
        );
        if let Kind::Observation { card: Some(id), .. } = &p.kind {
            ensure!(scope.owns(id, &p.text)?, "卡片不属于本需求或原句不符");
        }
        if let Some(id) = &p.replaces {
            let old = &self.candidate(id)?.input;
            ensure!(p.slot(old), "取代对象须为同一方面");
            if let (
                Kind::Observation { card: Some(a), .. },
                Kind::Observation { card: Some(b), .. },
            ) = (&old.kind, &p.kind)
            {
                ensure!(a != b, "改写须使用新卡");
            }
        }
        for id in &p.trace {
            self.candidate(id)?;
        }
        for id in p.required.iter().chain(p.alternatives.iter().flatten()) {
            ensure!(
                matches!(self.candidate(id)?.input.kind, Kind::Observation { .. }),
                "只有观察能作为依据"
            );
        }
        for group in &p.alternatives {
            let first = &self
                .candidate(group.first().context("替代组不能为空")?)?
                .input;
            for id in group {
                let other = &self.candidate(id)?.input;
                ensure!(
                    other.slot(first)
                        && other.environment() == first.environment()
                        && other.value == first.value
                        && other.limits == first.limits,
                    "替代依据的范围、取值、限制和环境必须相同"
                );
            }
        }
        Ok(())
    }
    pub(super) fn check(&self, scope: &db::Scope<'_>, change: &Change) -> Result<Option<Proof>> {
        match change {
            Reference {
                owner,
                node,
                enabled,
            } => self.check_reference(scope, owner, node, *enabled)?,
            Reshape { from, to } => self.check_shape(from, to)?,
            Create {
                parent,
                title,
                environment,
            }
            | Revise {
                parent,
                title,
                environment,
                ..
            } => {
                ensure!(
                    !title.trim().is_empty() && !environment.trim().is_empty(),
                    "标题和环境不能为空"
                );
                let editing = if let Revise { node, .. } = change {
                    let old = self.nodes.get(node).context("节点不存在")?;
                    ensure!(old.parent.is_none() == parent.is_none(), "根节点不可变更");
                    Some(node)
                } else {
                    ensure!(
                        self.nodes.is_empty() == parent.is_none(),
                        "只允许一个根节点"
                    );
                    None
                };
                let mut cursor = parent.as_ref();
                while let Some(id) = cursor {
                    ensure!(Some(id) != editing, "主父关系不能成环");
                    cursor = self
                        .nodes
                        .get(id)
                        .context("父节点不在本需求")?
                        .parent
                        .as_ref();
                }
            }
            Propose(p) => self.validate_input(scope, p)?,
            Ignore(id) => ensure!(self.candidate(id)?.decision == Pending, "只能忽略待审候选"),
            Restore(id) => ensure!(self.candidate(id)?.decision == Ignored, "只能恢复已忽略项"),
            Reject(id) => ensure!(self.candidate(id)?.decision == Pending, "只能拒绝待审候选"),
            Withdraw(id) => ensure!(
                matches!(self.candidate(id)?.decision, Adopted | Challenged),
                "只能撤回已采纳项或争议依据"
            ),
            CorrectEnvironment {
                candidate,
                environment,
            } => {
                let c = self.candidate(candidate)?;
                ensure!(
                    c.decision == Challenged
                        && !environment.trim().is_empty()
                        && c.input.environment() != Some(environment),
                    "仅能更正争议证据的误标环境"
                );
            }
            Adopt(id) | Challenge(id) => {
                let c = self.candidate(id)?;
                let p = &c.input;
                ensure!(
                    c.decision == Pending && !p.draft,
                    "仅完整待审候选可采纳或质疑"
                );
                ensure!(self.nodes.contains_key(&p.node), "问题已拆并，请重读");
                intake::recheck(scope, self, id)?;
                if matches!(change, Adopt(_)) {
                    if let Some(old) = &p.replaces {
                        ensure!(
                            self.candidate(old)?.decision == Adopted,
                            "前序已变更，请重新比对"
                        );
                    }
                    for (other, item) in &self.candidates {
                        if item.decision == Adopted
                            && item.input.slot(p)
                            && item.input.environment() == p.environment()
                            && item.input.value != p.value
                        {
                            ensure!(
                                p.replaces.as_ref() == Some(other),
                                "互斥取值需显式取代或核对争议"
                            );
                        }
                    }
                }
                match &p.kind {
                    Kind::Goal if matches!(change, Adopt(_)) => {}
                    Kind::Observation {
                        card: Some(card),
                        environment,
                    } => {
                        ensure!(
                            environment
                                == &self.nodes.get(&p.node).context("缺少节点")?.environment,
                            "环境不匹配"
                        );
                        return Ok(Some(
                            scope
                                .proof(card, &p.text)?
                                .context("观察须定稿、有效确证且有可核验出处")?,
                        ));
                    }
                    Kind::Observation { card: None, .. }
                        if matches!(change, Adopt(_))
                            && c.origin
                                .as_ref()
                                .is_some_and(|origin| origin.project_source().is_some()) => {}
                    _ => anyhow::bail!("质疑、无卡观察不能作为事实，目标不能作为反证"),
                }
            }
        }
        Ok(None)
    }

    pub(crate) fn apply(&mut self, r: &Receipt, req: Request, proof: Option<Proof>) -> Result<()> {
        ensure!(req.baseline == self.revision, "知识记录基线错误");
        self.revision = r.revision;
        match req.change {
            Reference {
                owner,
                node,
                enabled,
            } => {
                if enabled {
                    self.references.insert(node, owner);
                } else {
                    self.references.remove(&node);
                }
            }
            Reshape { from, to } => {
                for id in from {
                    self.nodes.remove(&id).context("拆并来源缺失")?;
                    self.redirects.insert(id, to.clone());
                }
            }
            Create {
                parent,
                title,
                environment,
            } => {
                self.nodes.insert(
                    r.id.clone(),
                    Node {
                        parent,
                        title,
                        environment,
                        revision: 1,
                    },
                );
            }
            Revise {
                node,
                parent,
                title,
                environment,
            } => {
                let old = self.nodes.get_mut(&node).context("缺少原节点")?;
                *old = Node {
                    parent,
                    title,
                    environment,
                    revision: old.revision + 1,
                };
            }
            Propose(input) => {
                self.candidates.insert(
                    r.id.clone(),
                    Candidate {
                        input,
                        actor: req.actor,
                        baseline: req.baseline,
                        decision: Pending,
                        proof: None,
                        origin: None,
                    },
                );
            }
            CorrectEnvironment {
                candidate,
                environment,
            } => {
                let c = self.candidates.get_mut(&candidate).context("缺少争议项")?;
                if let Kind::Observation {
                    environment: old, ..
                } = &mut c.input.kind
                {
                    *old = environment;
                }
            }
            action => {
                let (id, decision) = match action {
                    Adopt(id) => (id, Adopted),
                    Challenge(id) => (id, Challenged),
                    Ignore(id) => (id, Ignored),
                    Restore(id) => (id, Pending),
                    Reject(id) => (id, Rejected),
                    Withdraw(id) => (id, Withdrawn),
                    _ => anyhow::bail!("未知知识动作"),
                };
                if decision == Adopted {
                    if let Some(old) = self.candidate(&id)?.input.replaces.clone() {
                        self.candidates.get_mut(&old).context("缺少前序")?.decision = Replaced;
                    }
                }
                let c = self.candidates.get_mut(&id).context("缺少候选")?;
                c.decision = decision;
                if proof.is_some() {
                    c.proof = proof;
                }
            }
        }
        Ok(())
    }
}
