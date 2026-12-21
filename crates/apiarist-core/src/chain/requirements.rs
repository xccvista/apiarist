//! 交付链：需求添加与关联。

use crate::state::{SpecRequirementRow, Store};

use anyhow::{Context, Result};

/// 给当前修订追加一条需求条目，并在同一事务内建对应需求聚合（ADR 0037 旧入口桥接）。
///
/// # Errors
///
/// - `spec_id` 对应 Spec 不存在；
/// - key / title 为空；
/// - 追加条目或需求聚合的落库失败。
pub fn add_requirement(
    store: &Store,
    spec_id: &str,
    key: &str,
    title: &str,
    acceptance: Option<&str>,
) -> Result<SpecRequirementRow> {
    super::requirement::add_from_spec(store, spec_id, key, title, acceptance)
        .map(|outcome| outcome.spec_requirement)
}

/// 追加链路引用；需求条目必须属于该 Spec 的当前修订。
pub fn link(
    store: &Store,
    spec_id: &str,
    req_id: &str,
    kind: &str,
    ref_id: &str,
    segment: &str,
) -> Result<bool> {
    let rev = store
        .latest_spec_revision(spec_id)?
        .context("该需求还没有修订，请先添加需求条目")?;
    let reqs = store.list_spec_requirements(&rev.id)?;
    anyhow::ensure!(
        reqs.iter().any(|r| r.id == req_id),
        "需求条目不属于当前修订: {req_id}"
    );
    store.add_requirement_link(req_id, kind, ref_id, segment)
}
