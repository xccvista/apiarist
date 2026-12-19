//! shell 测试。

#![cfg(test)]

#[cfg(test)]
mod shell_tests {
    // 注意：不要 `use super::*`——gpui-kit 的 glob 会带入它自己的 `test` 宏，
    // 把内置的 `#[test]` 顶掉（cargo test 直接展开失败）。
    use crate::shell::{inspector_visible_at, short_id, View, ALL, GROUPS};

    /// 图标路径必须真能在打包资产里取到：写错文件名只会画出一块空白，
    /// 编译期与肉眼都发现不了，只能靠这条断言拦住。
    #[test]
    fn rail_icon_paths_resolve_in_asset_bundle() {
        use gpui_kit::assets::AllAssets;
        use gpui_kit::AssetSource;

        let assets = AllAssets;
        for v in ALL {
            assert!(
                assets.load(v.icon_path()).is_ok(),
                "rail 图标资源缺失：{} → {}",
                v.label(),
                v.icon_path()
            );
        }
    }

    #[test]
    fn rail_groups_follow_work_governance_capability_order() {
        let flat: Vec<View> = GROUPS
            .iter()
            .flat_map(|(_, views)| views.iter().copied())
            .collect();
        assert_eq!(
            flat,
            vec![
                View::Sessions,
                View::Industry,
                View::Knowledge,
                View::Orchestration,
                View::Assets,
                View::Inbox,
                View::Archive,
                View::Audit,
                View::Capabilities,
                View::Models,
            ]
        );
        assert_eq!(GROUPS.map(|(name, _)| name), ["工作", "治理", "能力"]);
        // 设置固定在 rail 底部，不属于三组主入口
        assert!(!flat.contains(&View::Settings));
    }

    #[test]
    fn every_view_has_label_glyph_and_key() {
        for v in [
            View::Sessions,
            View::Industry,
            View::Knowledge,
            View::Orchestration,
            View::Assets,
            View::Inbox,
            View::Archive,
            View::Audit,
            View::Capabilities,
            View::Models,
            View::Settings,
        ] {
            assert!(!v.label().is_empty());
            assert!(!v.key().is_empty());
            // rail 图标必须是真实 SVG 资源路径（不是文字缩写），且每个视图各不相同
            assert!(
                v.icon_path().starts_with("icons/") && v.icon_path().ends_with(".svg"),
                "{} 的图标不是资源路径：{}",
                v.label(),
                v.icon_path()
            );
        }
        let mut paths: Vec<&str> = crate::shell::ALL.iter().map(|v| v.icon_path()).collect();
        paths.sort_unstable();
        let before = paths.len();
        paths.dedup();
        assert_eq!(paths.len(), before, "rail 图标有重复");
    }

    #[test]
    fn inspector_hidden_below_1180px() {
        assert!(!inspector_visible_at(1179.0));
        assert!(!inspector_visible_at(1100.0));
        assert!(inspector_visible_at(1180.0));
    }

    #[test]
    fn short_id_is_bounded() {
        assert_eq!(short_id("0123456789abcdef"), "01234567");
        assert_eq!(short_id("abc"), "abc");
        assert_eq!(short_id(""), "");
    }

    #[test]
    fn view_key_roundtrip_and_unknown_falls_back() {
        for v in crate::shell::ALL {
            assert_eq!(crate::shell::View::from_key(v.key()), Some(v));
        }
        assert_eq!(crate::shell::View::from_key("nope"), None);
        assert_eq!(crate::shell::View::from_key(""), None);
    }
}
