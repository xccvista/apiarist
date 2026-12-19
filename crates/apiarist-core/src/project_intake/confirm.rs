use super::{Confirm, Published};
use crate::knowledge::publication::{Authority, Phase, Publications, Right};
use crate::knowledge::tree::{
    self, intake, Actor, Change, Decision, Kind, Preview as TreePreview, Request,
};
use crate::project_preview::{Preview, Source};
use crate::state::{ProjectSourceRow, SourceInput, Store};
use anyhow::{bail, ensure, Context, Result};
use std::path::Path;

const ENV: &str = "project";
const ROOT_TITLE: &str = "项目现状";
const ASPECT: &str = "现状来源";
const LIMITS: &str = "仅有来源摘要，缺确证依据";

struct Owner<'a> {
    project: &'a str,
    spec: &'a str,
}
impl Authority for Owner<'_> {
    fn subject(&self) -> &str {
        "local-owner"
    }
    fn actor(&self) -> Actor {
        Actor::User
    }
    fn allows(&self, project: &str, spec: &str, right: Right<'_>) -> bool {
        project == self.project && spec == self.spec && right != Right::Repair
    }
}

pub(super) fn run(
    store: &Store,
    project: &str,
    preview: &Preview,
    choice: Confirm<'_>,
    allowed: impl Fn(&Path, &str) -> bool,
) -> Result<Published> {
    run_inner(store, project, preview, choice, &allowed, |_| Ok(()))
}

#[cfg(test)]
pub(super) fn run_with(
    store: &Store,
    project: &str,
    preview: &Preview,
    choice: Confirm<'_>,
    allowed: impl Fn(&Path, &str) -> bool,
    checkpoint: impl FnMut(Phase) -> Result<()>,
) -> Result<Published> {
    run_inner(store, project, preview, choice, &allowed, checkpoint)
}

fn run_inner<F, C>(
    store: &Store,
    project: &str,
    preview: &Preview,
    choice: Confirm<'_>,
    allowed: &F,
    mut checkpoint: C,
) -> Result<Published>
where
    F: Fn(&Path, &str) -> bool,
    C: FnMut(Phase) -> Result<()>,
{
    ensure!(!choice.key.trim().is_empty(), "需要操作标识");
    ensure!(!choice.files.is_empty(), "请选择要保存的当前资料");
    let current = preview.verify(choice.files, allowed)?;
    let history = if choice.history.is_empty() {
        Vec::new()
    } else {
        preview.verify_history(choice.history, allowed)?
    };
    let spec = store.ensure_project_intake_spec(project)?;
    let mut ordered: Vec<Source> = current;
    ordered.sort_by_key(|a| a.path.to_lowercase());
    let root_dir = preview.root().to_str().context("项目路径不是有效 UTF-8")?;
    let ctx = Ctx {
        store,
        project,
        spec: &spec,
        root_dir,
    };
    let tree = ctx.view()?;
    let root = ctx.ensure_root(&tree)?;
    for source in &ordered {
        ctx.sync_source(&root, source)?;
    }
    let owner = Owner {
        project,
        spec: &spec,
    };
    let api = Publications {
        store,
        project,
        spec: &spec,
        authority: &owner,
    };
    let plan = api.prepare()?;
    let guard = || -> Result<()> {
        preview.verify(choice.files, allowed)?;
        if !choice.history.is_empty() {
            preview.verify_history(choice.history, allowed)?;
        }
        Ok(())
    };
    let result = api.publish_guarded_with(choice.key, &plan, guard, &mut checkpoint)?;
    if !history.is_empty() {
        let items: Vec<_> = history
            .into_iter()
            .map(|item| (item.commit, item.subject))
            .collect();
        store.retain_project_history(project, &items)?;
    }
    Ok(Published {
        release: result.id,
        spec,
        changed: result.changed,
        previous: plan.previous,
    })
}

struct Ctx<'a> {
    store: &'a Store,
    project: &'a str,
    spec: &'a str,
    root_dir: &'a str,
}

impl Ctx<'_> {
    fn view(&self) -> Result<TreePreview> {
        tree::preview(self.store, self.project, self.spec)
    }
    fn change(&self, baseline: i64, change: Change) -> Result<tree::Receipt> {
        let key = format!("project-intake:{}", uuid::Uuid::new_v4());
        tree::change(
            self.store,
            self.project,
            self.spec,
            &key,
            Request {
                baseline,
                actor: Actor::User,
                change,
            },
        )
    }
    fn ensure_root(&self, tree: &TreePreview) -> Result<String> {
        if let Some((id, _)) = tree.nodes.iter().find(|(_, node)| node.parent.is_none()) {
            return Ok(id.clone());
        }
        let receipt = self.change(
            tree.revision,
            Change::Create {
                parent: None,
                title: ROOT_TITLE.into(),
                environment: ENV.into(),
            },
        )?;
        Ok(receipt.id)
    }
    fn ensure_node(&self, tree: &TreePreview, root: &str, path: &str) -> Result<String> {
        if let Some((id, _)) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.parent.as_deref() == Some(root) && node.title == path)
        {
            return Ok(id.clone());
        }
        Ok(self
            .change(
                tree.revision,
                Change::Create {
                    parent: Some(root.into()),
                    title: path.into(),
                    environment: ENV.into(),
                },
            )?
            .id)
    }
    fn sync_source(&self, root: &str, source: &Source) -> Result<()> {
        let tree = self.view()?;
        let node = self.ensure_node(&tree, root, &source.path)?;
        let row: ProjectSourceRow = self.store.ensure_project_source(SourceInput {
            project: self.project,
            spec: self.spec,
            root: self.root_dir,
            path: &source.path,
            digest: source.digest(),
            bytes: i64::try_from(source.bytes).context("来源大小异常")?,
            lines: i64::try_from(source.lines).context("来源行数异常")?,
        })?;
        let tree = self.view()?;
        let stale: Vec<String> = tree
            .candidates
            .iter()
            .filter(|(_, candidate)| {
                candidate.input.node == node
                    && candidate.decision == Decision::Adopted
                    && matches!(candidate.input.kind, Kind::Observation { card: None, .. })
                    && candidate
                        .origin
                        .as_ref()
                        .and_then(|origin| origin.project_source())
                        != Some(row.id.as_str())
            })
            .map(|(id, _)| id.clone())
            .collect();
        let mut baseline = tree.revision;
        for id in stale {
            baseline = self.change(baseline, Change::Withdraw(id))?.revision;
        }
        let tree = self.view()?;
        let receipt = intake::submit(
            self.store,
            self.project,
            self.spec,
            tree.revision,
            intake::Selection {
                target: intake::Target {
                    node: node.clone(),
                    aspect: ASPECT.into(),
                    limits: LIMITS.into(),
                },
                source: intake::Source::ProjectFile { id: row.id.clone() },
                hash: row.digest.clone(),
                truncated: false,
            },
        )?;
        let tree = self.view()?;
        let decision = tree
            .candidates
            .get(&receipt.id)
            .context("项目来源候选缺失")?
            .decision;
        if decision == Decision::Pending {
            self.change(tree.revision, Change::Adopt(receipt.id))?;
        } else if decision != Decision::Adopted {
            bail!("该来源已有其他决定，请重新分析");
        }
        ensure!(!row.digest.trim().is_empty(), "来源摘要缺失");
        Ok(())
    }
}
