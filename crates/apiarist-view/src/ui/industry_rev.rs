//! 行业包修订徽标（#129）：把会话固定的 `industry_rev` 与项目当前修订比成一句人话。

/// 把会话固定的修订号与项目当前修订比成徽标文案，返回 `(文案, 是否可升级)`。
/// 会话未固定修订时返回 `None`；项目修订未知时不宣称可升级。
pub(crate) fn pack_rev_badge(
    pinned: Option<i64>,
    project_rev: Option<i64>,
) -> Option<(String, bool)> {
    let pinned = pinned?;
    let behind = match project_rev {
        Some(project_rev) => project_rev > pinned,
        None => false,
    };

    let mut text = format!("固定 rev {}", pinned);
    if let Some(project_rev) = project_rev {
        if behind {
            text.push_str(&format!("· 项目已 rev {}，可升级", project_rev));
        } else {
            text.push_str("· 已是最新");
        }
    }

    Some((text, behind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_pinned_rev_shows_nothing() {
        assert!(pack_rev_badge(None, Some(3)).is_none());
    }

    #[test]
    fn behind_when_project_newer() {
        let result = pack_rev_badge(Some(1), Some(2));
        assert!(result.is_some());
        if let Some((text, behind)) = result {
            assert!(behind);
            assert!(text.contains("rev 1"));
            assert!(text.contains("rev 2"));
        }
    }

    #[test]
    fn up_to_date_when_equal() {
        let result = pack_rev_badge(Some(2), Some(2));
        assert!(result.is_some());
        if let Some((text, behind)) = result {
            assert!(!behind);
            assert!(!text.contains("可升级"));
        }
    }

    #[test]
    fn unknown_project_rev_never_claims_upgrade() {
        let result = pack_rev_badge(Some(2), None);
        assert!(result.is_some());
        if let Some((text, behind)) = result {
            assert!(!behind);
            assert!(text.contains("固定 rev 2"));
            assert!(!text.contains("已是最新"));
        }
    }
}
