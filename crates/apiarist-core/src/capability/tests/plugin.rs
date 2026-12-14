//! capability 测试：命令与视图贡献点。

use super::super::*;
use super::common::*;
use crate::state::CapabilityInput;
use serde_json::json;

#[test]
fn plugin_contributes_commands_and_views_only_when_enabled() {
    let (store, _dir) = setup();
    register(
        &store,
        "plugin",
        "biz-quant",
        json!({
            "commands": [{"slug": "quant-report", "title": "生成量化报告", "risk": "low"}],
            "views": [{"slot": "governance-drawer", "view": "quant-board", "title": "量化看板"}]
        }),
    );
    // 默认停用 → 不装配。
    let a = assemble(&store, None).unwrap();
    assert!(a.commands.is_empty() && a.views.is_empty());

    store
        .set_capability_enabled("plugin", "biz-quant", true)
        .unwrap();
    let a = assemble(&store, None).unwrap();
    assert_eq!(a.commands.len(), 1);
    assert_eq!(a.commands[0].slug, "quant-report");
    assert_eq!(a.commands[0].risk, "low");
    assert_eq!(a.views.len(), 1);
    assert_eq!(a.views[0].slot, "governance-drawer");

    // 停用后立即消失（FR-CAP-03）。
    store
        .set_capability_enabled("plugin", "biz-quant", false)
        .unwrap();
    let a = assemble(&store, None).unwrap();
    assert!(a.commands.is_empty() && a.views.is_empty());
}

#[test]
fn skill_makes_slash_command_with_triggers() {
    let (store, _dir) = setup();
    register(&store, "skill", "pdf-tools", json!({"steps": ["read"]}));
    store
        .set_capability_enabled("skill", "pdf-tools", true)
        .unwrap();
    let a = assemble(&store, None).unwrap();
    assert_eq!(a.commands.len(), 1);
    assert_eq!(a.commands[0].slug, "pdf-tools");
    assert_eq!(a.commands[0].triggers, vec!["报告".to_string()]);
    assert!(a.views.is_empty());
}

#[test]
fn invalid_view_slot_is_rejected_at_registration() {
    let err = validate_manifest(
        "plugin",
        &json!({"views": [{"slot": "top-nav", "view": "x"}]}),
    )
    .unwrap_err();
    assert!(err.to_string().contains("稳定插槽"));
    validate_manifest(
        "plugin",
        &json!({"views": [{"slot": "inspector", "view": "x"}]}),
    )
    .unwrap();
}

#[test]
fn view_body_is_declarative_and_carried_into_assembly() {
    let (store, _dir) = setup();
    register(
        &store,
        "plugin",
        "board",
        json!({
            "views": [{
                "slot": "inspector",
                "view": "board",
                "title": "看板",
                "content": "只读摘要",
                "items": ["指标 A", "指标 B"]
            }]
        }),
    );
    store
        .set_capability_enabled("plugin", "board", true)
        .unwrap();
    let a = assemble(&store, None).unwrap();
    assert_eq!(a.views.len(), 1);
    assert_eq!(a.views[0].content.as_deref(), Some("只读摘要"));
    assert_eq!(a.views[0].items, vec!["指标 A", "指标 B"]);
}

#[test]
fn view_body_rejects_oversize_and_non_text() {
    let long = "x".repeat(VIEW_CONTENT_MAX + 1);
    assert!(validate_manifest(
        "plugin",
        &json!({"views": [{"slot": "inspector", "view": "x", "content": long}]})
    )
    .is_err());

    let many: Vec<String> = (0..=VIEW_ITEMS_MAX).map(|i| format!("项{i}")).collect();
    assert!(validate_manifest(
        "plugin",
        &json!({"views": [{"slot": "inspector", "view": "x", "items": many}]})
    )
    .is_err());
    assert!(validate_manifest(
        "plugin",
        &json!({"views": [{"slot": "inspector", "view": "x", "items": [1]}]})
    )
    .is_err());
    // 空正文 / 空条目是合法的。
    validate_manifest(
        "plugin",
        &json!({"views": [{"slot": "inspector", "view": "x", "content": "", "items": []}]}),
    )
    .unwrap();
}

#[test]
fn duplicate_command_slug_is_reported_and_skipped() {
    let (store, _dir) = setup();
    for id in ["plug-a", "plug-b"] {
        register(
            &store,
            "plugin",
            id,
            json!({"commands": [{"slug": "same", "title": "同名"}]}),
        );
        store.set_capability_enabled("plugin", id, true).unwrap();
    }
    let a = assemble(&store, None).unwrap();
    assert_eq!(a.commands.len(), 1);
    assert!(a.problems.iter().any(|p| p.contains("slug 冲突")));
}

#[test]
fn skill_document_reads_md_and_lists_support_files() {
    let dir = std::env::temp_dir().join(format!("apiarist-skill-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("references")).unwrap();
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::write(dir.join("SKILL.md"), "# 步骤\n1. 读取输入").unwrap();
    std::fs::write(dir.join("references/a.md"), "ref").unwrap();
    std::fs::write(dir.join("scripts/run.sh"), "echo").unwrap();

    let doc = read_skill_document(&dir).unwrap();
    assert!(doc.content.contains("读取输入"));
    assert_eq!(doc.files, vec!["references/a.md", "scripts/run.sh"]);
}

#[test]
fn plugin_command_prompt_is_validated_and_carried() {
    let (store, _dir) = setup();
    register(
        &store,
        "plugin",
        "biz-quant",
        json!({
            "commands": [{
                "slug": "quant-report",
                "title": "生成量化报告",
                "prompt": "先读取 data.csv，再汇总指标。"
            }]
        }),
    );
    store
        .set_capability_enabled("plugin", "biz-quant", true)
        .unwrap();
    let a = assemble(&store, None).unwrap();
    assert_eq!(
        a.commands[0].prompt.as_deref(),
        Some("先读取 data.csv，再汇总指标。")
    );

    let long = "x".repeat(COMMAND_PROMPT_MAX + 1);
    assert!(validate_manifest(
        "plugin",
        &json!({"commands": [{"slug": "x", "title": "X", "prompt": long}]})
    )
    .is_err());
    assert!(validate_manifest(
        "plugin",
        &json!({"commands": [{"slug": "x", "title": "X", "prompt": 1}]})
    )
    .is_err());
}

#[test]
fn resolve_plugin_command_builds_model_instruction_only_with_prompt() {
    let (store, _dir) = setup();
    register(
        &store,
        "plugin",
        "biz-quant",
        json!({
            "commands": [{
                "slug": "quant-report",
                "title": "生成量化报告",
                "prompt": "先读取 data.csv，再汇总指标。"
            }]
        }),
    );
    register(
        &store,
        "plugin",
        "no-body",
        json!({"commands": [{"slug": "empty-cmd", "title": "无执行体"}]}),
    );
    store
        .set_capability_enabled("plugin", "biz-quant", true)
        .unwrap();
    store
        .set_capability_enabled("plugin", "no-body", true)
        .unwrap();

    let resolved = resolve_command(&store, None, "/quant-report")
        .unwrap()
        .unwrap();
    let instruction = command_instruction(&resolved, "本周").unwrap();
    assert!(instruction.contains("data.csv"));
    assert!(instruction.contains("本周"));

    // 已装配但没有 prompt：可解析，但不产生模型指令。
    let bodyless = resolve_command(&store, None, "empty-cmd").unwrap().unwrap();
    assert!(command_instruction(&bodyless, "").is_none());
}

#[test]
fn resolve_skill_command_reads_document_and_disappears_when_disabled() {
    let (store, dir) = setup();
    let skill_dir = dir.join("skills/pdf-tools");
    std::fs::create_dir_all(&skill_dir).unwrap();
    std::fs::write(skill_dir.join("SKILL.md"), "# 步骤\n读取输入并生成报告").unwrap();
    store
        .register_capability(CapabilityInput {
            kind: "skill",
            id: "pdf-tools",
            name: "PDF 工具",
            version: Some("0.1.0"),
            description: Some("desc"),
            scope: "user",
            project_id: None,
            path: Some(skill_dir.to_str().unwrap()),
            manifest: &json!({"steps": ["read"]}),
            triggers: &[],
            source: "local",
        })
        .unwrap();
    store
        .set_capability_enabled("skill", "pdf-tools", true)
        .unwrap();

    let resolved = resolve_command(&store, None, "/pdf-tools")
        .unwrap()
        .unwrap();
    assert!(resolved
        .skill_content
        .as_deref()
        .unwrap()
        .contains("读取输入"));
    let instruction = command_instruction(&resolved, "生成季度报告").unwrap();
    assert!(instruction.contains("读取输入"));
    assert!(instruction.contains("生成季度报告"));

    // 停用后下一次解析立即消失（FR-CAP-03）。
    store
        .set_capability_enabled("skill", "pdf-tools", false)
        .unwrap();
    assert!(resolve_command(&store, None, "pdf-tools")
        .unwrap()
        .is_none());
}
