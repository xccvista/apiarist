//! 状态库测试：capabilities（第 1/1 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn capability_defaults_disabled_and_progressive_loading() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let manifest = serde_json::json!({
            "name": "pdf-tools",
            "description": "PDF 处理",
            "body": "完整 SKILL.md 正文",
        });
        let cap = store
            .register_capability(CapabilityInput {
                kind: "skill",
                id: "pdf-tools",
                name: "PDF 工具",
                version: Some("1.0.0"),
                description: Some("PDF 处理"),
                scope: "user",
                project_id: None,
                path: Some("/skills/pdf"),
                manifest: &manifest,
                triggers: &["pdf".to_string(), "ocr".to_string()],
                source: "local",
            })
            .unwrap();
        assert!(!cap.enabled, "新能力默认停用");
        assert_eq!(cap.status, "valid");
        assert_eq!(cap.triggers, vec!["pdf", "ocr"]);

        // 发现阶段：默认只列已启用；停用时列表为空。
        assert!(store
            .list_capabilities(Some("skill"), None, false)
            .unwrap()
            .is_empty());
        assert_eq!(
            store
                .list_capabilities(Some("skill"), None, true)
                .unwrap()
                .len(),
            1
        );

        // 完整 manifest 只在激活时读取；未启用时激活计数不增长。
        assert!(store
            .capability_manifest("skill", "pdf-tools")
            .unwrap()
            .is_some());
        assert!(!store
            .touch_capability_activation("skill", "pdf-tools")
            .unwrap());
        assert!(store
            .set_capability_enabled("skill", "pdf-tools", true)
            .unwrap());
        assert!(store
            .touch_capability_activation("skill", "pdf-tools")
            .unwrap());
        let enabled = store.get_capability("skill", "pdf-tools").unwrap().unwrap();
        assert!(enabled.enabled);
        assert_eq!(enabled.activation_count, 1);
        assert!(enabled.last_activated_at.is_some());

        assert!(store
            .set_capability_enabled("skill", "pdf-tools", false)
            .unwrap());
        assert!(store
            .list_capabilities(Some("skill"), None, false)
            .unwrap()
            .is_empty());

        // 重复 id / 非法 kind 拒绝。
        let err = store
            .register_capability(CapabilityInput {
                kind: "skill",
                id: "pdf-tools",
                name: "x",
                version: None,
                description: None,
                scope: "user",
                project_id: None,
                path: None,
                manifest: &manifest,
                triggers: &[],
                source: "local",
            })
            .unwrap_err()
            .to_string();
        assert!(err.contains("能力已存在"), "实际错误：{err}");
        let err = store
            .register_capability(CapabilityInput {
                kind: "mcp",
                id: "x",
                name: "x",
                version: None,
                description: None,
                scope: "user",
                project_id: None,
                path: None,
                manifest: &manifest,
                triggers: &[],
                source: "local",
            })
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("能力类型必须是 plugin / skill"),
            "实际错误：{err}"
        );
    }
}
