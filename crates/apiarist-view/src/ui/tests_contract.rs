//! 视图契约测试。

#![cfg(test)]

#[cfg(test)]
mod view_contract_tests {
    use crate::ui::helpers_view::views_for_slot;
    use apiarist_core::capability::ViewContribution;

    #[test]
    fn contract_frame_deserializes_and_filters_by_slot() {
        let frame = serde_json::json!([
            {
                "capability_id": "plug-a",
                "kind": "plugin",
                "slot": "inspector",
                "view": "a",
                "title": "A",
                "content": "正文",
                "items": ["一", "二"]
            },
            {
                "capability_id": "plug-b",
                "kind": "plugin",
                "slot": "session-sidebar",
                "view": "b",
                "title": "B",
                "items": []
            }
        ]);
        let views: Vec<ViewContribution> = serde_json::from_value(frame).unwrap();
        let inspector = views_for_slot(&views, "inspector");
        assert_eq!(inspector.len(), 1);
        assert_eq!(inspector[0].content.as_deref(), Some("正文"));
        assert_eq!(inspector[0].items, vec!["一", "二"]);
        assert_eq!(views_for_slot(&views, "session-sidebar")[0].items.len(), 0);
        // 未声明的插槽不渲染。
        assert!(views_for_slot(&views, "governance-drawer").is_empty());
    }

    #[test]
    fn older_frame_without_body_still_deserializes() {
        let old: Vec<ViewContribution> = serde_json::from_value(serde_json::json!([
            {
                "capability_id": "plug-c",
                "kind": "plugin",
                "slot": "asset-preview",
                "view": "c",
                "title": "C"
            }
        ]))
        .unwrap();
        assert!(old[0].content.is_none());
        assert!(old[0].items.is_empty());
    }
}
