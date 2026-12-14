//! 锚点 → 失效原因映射：五类 kind 的参与 / 不参与失效（16 号文 §3.3）。

use super::super::verdict::{anchor_stale_reason, StaleReason};
use super::anchor;
use crate::knowledge::projection::verdict::AnchorKind;

#[test]
fn anchor_mapping_source_and_snapshot_doc() {
    // 行不在 / 不活 / hash 不符 → SourceChanged（source）。
    assert_eq!(
        anchor_stale_reason(&anchor(AnchorKind::Source, false, true, None, None)),
        Some(StaleReason::SourceChanged)
    );
    assert_eq!(
        anchor_stale_reason(&anchor(
            AnchorKind::Source,
            true,
            true,
            Some("a"),
            Some("b")
        )),
        Some(StaleReason::SourceChanged)
    );
    assert_eq!(
        anchor_stale_reason(&anchor(
            AnchorKind::Source,
            true,
            true,
            Some("a"),
            Some("a")
        )),
        None
    );
    // snapshot_doc：撤销类 → SnapshotRevoked；内容漂移 → SourceChanged。
    assert_eq!(
        anchor_stale_reason(&anchor(
            AnchorKind::SnapshotDoc,
            true,
            false,
            Some("a"),
            Some("a")
        )),
        Some(StaleReason::SnapshotRevoked)
    );
    assert_eq!(
        anchor_stale_reason(&anchor(
            AnchorKind::SnapshotDoc,
            true,
            true,
            Some("a"),
            Some("b")
        )),
        Some(StaleReason::SourceChanged)
    );
}

#[test]
fn anchor_mapping_asset_and_excluded_kinds() {
    // asset：不活 → AssetGone；hash 不符 → AssetChanged。
    assert_eq!(
        anchor_stale_reason(&anchor(AnchorKind::Asset, true, false, None, None)),
        Some(StaleReason::AssetGone)
    );
    assert_eq!(
        anchor_stale_reason(&anchor(AnchorKind::Asset, true, true, Some("a"), Some("b"))),
        Some(StaleReason::AssetChanged)
    );
    // web / message 不参与失效链：怎么坏都不 stale。
    assert_eq!(
        anchor_stale_reason(&anchor(AnchorKind::Web, false, false, None, None)),
        None
    );
    assert_eq!(
        anchor_stale_reason(&anchor(AnchorKind::Message, false, false, None, None)),
        None
    );
}
