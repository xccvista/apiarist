//! 仅在同一读取事务内计算。先收集完整观察，再屏蔽争议并按依赖顺序收窄。
use super::*;
use Decision::{Adopted, Challenged};

fn dependencies(p: &Proposal, valid: &BTreeSet<String>) -> Option<BTreeSet<String>> {
    let mut selected = BTreeSet::new();
    for id in &p.required {
        if !valid.contains(id) {
            return None;
        }
        selected.insert(id.clone());
    }
    for group in &p.alternatives {
        selected.insert(group.iter().find(|id| valid.contains(*id))?.clone());
    }
    Some(selected)
}

impl Preview {
    pub(in crate::knowledge) fn resolve(&mut self, scope: &db::Scope<'_>) -> Result<()> {
        let mut entries: Vec<_> = self
            .candidates
            .iter()
            .filter(|(_, c)| {
                self.nodes.contains_key(&c.input.node) && matches!(c.decision, Adopted | Challenged)
            })
            .collect();
        entries.sort_by_key(|(_, c)| c.baseline);
        let mut eligible = BTreeSet::new();
        let mut accepted = BTreeSet::new();
        let mut slots: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for &(id, c) in &entries {
            let p = &c.input;
            if dependencies(p, &accepted).is_none() {
                continue;
            }
            match &p.kind {
                Kind::Goal => {
                    eligible.insert(id);
                }
                Kind::Observation {
                    card: Some(card),
                    environment,
                } => {
                    let node = self.nodes.get(&p.node).context("缺少观察所属问题")?;
                    if environment != &node.environment
                        || c.proof.is_none()
                        || scope.proof(card, &p.text)? != c.proof
                    {
                        continue;
                    }
                    eligible.insert(id);
                    if c.decision == Adopted {
                        accepted.insert(id.clone());
                    }
                    slots.entry((&p.node, &p.aspect)).or_default().push((id, c));
                }
                _ => {}
            }
        }
        for group in slots.values() {
            if let Some((_, first)) = group.iter().find(|(_, c)| c.decision == Adopted) {
                if group
                    .iter()
                    .any(|(_, c)| c.input.value != first.input.value)
                {
                    self.disputed
                        .extend(group.iter().map(|(id, _)| (*id).clone()));
                }
            }
        }
        for (id, c) in entries {
            if c.decision != Adopted {
                continue;
            }
            let p = &c.input;
            let Some(used) = dependencies(p, &self.facts)
                .filter(|_| eligible.contains(id) && !self.disputed.contains(id))
            else {
                self.gaps.insert(id.clone());
                continue;
            };
            if matches!(p.kind, Kind::Goal) {
                self.goals.insert(id.clone());
            } else {
                self.facts.insert(id.clone());
            }
            self.selected.insert(id.clone(), used);
            let mut next = Some(&p.node);
            let mut seen = BTreeSet::new();
            while let Some(node) = next {
                ensure!(seen.insert(node), "主父关系出现环");
                self.summaries
                    .entry(node.clone())
                    .or_default()
                    .insert(id.clone());
                next = self.nodes.get(node).context("问题不存在")?.parent.as_ref();
            }
        }
        let signature = |id: &String| {
            let p = &self.candidates[id].input;
            (&p.node, &p.aspect, &p.value, &p.limits)
        };
        let supported: BTreeSet<_> = self.facts.iter().map(signature).collect();
        self.unmet_goals.extend(
            self.goals
                .iter()
                .filter(|id| !supported.contains(&signature(id)))
                .cloned(),
        );
        Ok(())
    }
}
