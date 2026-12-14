//! 纯函数层表驱动测试：共享 fixture 构造器 + 分文件用例。

mod provenance;
mod verdict;

use super::verdict::{AnchorFacts, AnchorKind, EvidenceFacts};

/// 证据链 fixture 构造器。
pub(super) fn evidence(
    found: bool,
    live: bool,
    rec: Option<&str>,
    cur: Option<&str>,
) -> EvidenceFacts {
    EvidenceFacts {
        asset_found: found,
        recorded_hash: rec.map(str::to_owned),
        current_hash: cur.map(str::to_owned),
        asset_live: live,
    }
}

/// 锚点 fixture 构造器。
pub(super) fn anchor(
    kind: AnchorKind,
    found: bool,
    live: bool,
    rec: Option<&str>,
    cur: Option<&str>,
) -> AnchorFacts {
    AnchorFacts {
        kind,
        found,
        recorded_hash: rec.map(str::to_owned),
        current_hash: cur.map(str::to_owned),
        anchor_live: live,
    }
}
