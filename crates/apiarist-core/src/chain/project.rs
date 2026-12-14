//! 交付链：项目级链路投影。

use crate::state::{SpecRequirementRow, Store};

use anyhow::{Context, Result};

use std::collections::HashMap;

use super::*;

/// 投影一个 Spec 的 8 段链路。
pub fn project(store: &Store, spec_id: &str) -> Result<ChainProjection> {
    let spec = store
        .get_spec(spec_id)?
        .with_context(|| format!("需求不存在: {spec_id}"))?;
    let revision = store.latest_spec_revision(spec_id)?;
    let (requirements, links) = match &revision {
        Some(rev) => (
            store.list_spec_requirements(&rev.id)?,
            store.list_requirement_links_for_rev(&rev.id)?,
        ),
        None => (Vec::new(), Vec::new()),
    };
    let index: HashMap<&str, &SpecRequirementRow> =
        requirements.iter().map(|r| (r.id.as_str(), r)).collect();

    let mut by_segment: HashMap<&str, Vec<ChainItem>> = HashMap::new();
    for (id, _) in SEGMENTS {
        by_segment.insert(id, Vec::new());
    }
    // 意图段直接来自需求条目本身，不需要引用。
    for req in &requirements {
        by_segment.entry("intent").or_default().push(ChainItem {
            requirement_id: req.id.clone(),
            requirement_key: req.key.clone(),
            kind: "spec".into(),
            ref_id: req.id.clone(),
            label: match &req.acceptance {
                Some(a) if !a.trim().is_empty() => format!("{} · 验收：{}", req.title, a),
                _ => req.title.clone(),
            },
            status: "defined".into(),
        });
    }
    for link in &links {
        let Some(req) = index.get(link.req_id.as_str()) else {
            continue;
        };
        let (label, status) = resolve(store, &link.kind, &link.ref_id);
        by_segment
            .entry(segment_key(&link.segment))
            .or_default()
            .push(build_item(req, link, label, status));
    }

    let mut segments = Vec::with_capacity(SEGMENTS.len());
    let mut pending = 0;
    for (id, name) in SEGMENTS {
        let mut items = by_segment.remove(id).unwrap_or_default();
        items.sort_by(|a, b| {
            (
                a.requirement_key.as_str(),
                a.kind.as_str(),
                a.ref_id.as_str(),
            )
                .cmp(&(
                    b.requirement_key.as_str(),
                    b.kind.as_str(),
                    b.ref_id.as_str(),
                ))
        });
        if *id == "govern" {
            pending = items
                .iter()
                .filter(|i| matches!(i.status.as_str(), "pending" | "deferred"))
                .count() as i64;
        }
        let (status, summary) = segment_state(id, &items);
        segments.push(ChainSegment {
            id: (*id).to_string(),
            name: (*name).to_string(),
            status: status.to_string(),
            summary,
            items,
        });
    }

    let knowledge_pending = store.count_pending_kn_cards(&spec.project_id, Some(&spec.id))?;
    Ok(ChainProjection {
        spec,
        revision,
        requirements,
        segments,
        pending,
        knowledge_pending,
    })
}
