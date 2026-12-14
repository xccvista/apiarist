//! 交付链：需求添加与关联。

use crate::state::{SpecRequirementRow, Store};

use anyhow::{Context, Result};

/// 给当前修订追加一条需求条目；没有修订时先建 `rev = 1`。
///
/// # Errors
///
/// - `spec_id` 对应需求不存在（`ensure_spec_revision`）；
/// - 追加条目的落库失败。
pub fn add_requirement(
    store: &Store,
    spec_id: &str,
    key: &str,
    title: &str,
    acceptance: Option<&str>,
) -> Result<SpecRequirementRow> {
    let rev = store.ensure_spec_revision(spec_id)?;
    store.add_spec_requirement(&rev.id, key, title, acceptance)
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
