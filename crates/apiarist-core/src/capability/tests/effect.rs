//! capability 测试：命令效果声明。

use super::super::*;
use super::common::*;
use serde_json::{json, Value};

#[test]
fn effect_declarations_are_validated_at_registration() {
    // 未知 effect。
    assert!(validate_manifest(
        "plugin",
        &json!({"commands": [{"slug": "x", "title": "X", "effect": "launch"}]})
    )
    .is_err());
    // write-intent 缺 write。
    assert!(validate_manifest(
        "plugin",
        &json!({"commands": [{"slug": "x", "title": "X", "effect": "write-intent"}]})
    )
    .is_err());
    // 绝对路径 / 越界 / 盘符一律拒绝。
    for path in [
        "/etc/passwd",
        "../escape.md",
        "a/../../b.md",
        "C:\\tmp\\x.md",
    ] {
        assert!(
            validate_manifest(
                "plugin",
                &json!({"commands": [{"slug": "x", "title": "X", "effect": "write-intent",
                    "write": {"path": path}}]})
            )
            .is_err(),
            "应拒绝路径 {path}"
        );
    }
    // workflow-action 缺 title / maxTasks 越界。
    assert!(validate_manifest(
        "plugin",
        &json!({"commands": [{"slug": "x", "title": "X", "effect": "workflow-action"}]})
    )
    .is_err());
    assert!(validate_manifest(
        "plugin",
        &json!({"commands": [{"slug": "x", "title": "X", "effect": "workflow-action",
            "workflow": {"title": "并行", "maxTasks": 9}}]})
    )
    .is_err());
    // none 不得夹带 write / workflow。
    assert!(validate_manifest(
        "plugin",
        &json!({"commands": [{"slug": "x", "title": "X", "write": {"path": "a.md"}}]})
    )
    .is_err());
    // 合法声明。
    validate_manifest(
        "plugin",
        &json!({"commands": [{"slug": "x", "title": "X", "effect": "write-intent",
            "write": {"path": "reports/a.md", "purpose": "生成报告"}}]}),
    )
    .unwrap();
    validate_manifest(
        "plugin",
        &json!({"commands": [{"slug": "y", "title": "Y", "effect": "workflow-action",
            "workflow": {"title": "并行分析", "mode": "pipeline", "maxTasks": 2}}]}),
    )
    .unwrap();
}

#[test]
fn effect_is_carried_into_assembly_and_disappears_when_disabled() {
    let (store, _dir) = setup();
    register(
        &store,
        "plugin",
        "writer",
        json!({"commands": [{"slug": "write-report", "title": "写报告",
            "effect": "write-intent",
            "write": {"path": "reports/q.md", "purpose": "季度报告"}}]}),
    );
    store
        .set_capability_enabled("plugin", "writer", true)
        .unwrap();
    let a = assemble(&store, None).unwrap();
    assert_eq!(a.commands.len(), 1);
    assert_eq!(a.commands[0].effect, "write-intent");
    let w = a.commands[0].write.as_ref().unwrap();
    assert_eq!(w.path, "reports/q.md");
    assert_eq!(w.purpose.as_deref(), Some("季度报告"));

    // 停用即失效：命令与效果声明一并消失。
    store
        .set_capability_enabled("plugin", "writer", false)
        .unwrap();
    let a = assemble(&store, None).unwrap();
    assert!(a.commands.is_empty());
    assert!(resolve_command(&store, None, "write-report")
        .unwrap()
        .is_none());
}

#[test]
fn write_intent_effect_claims_path_and_queues_other_session() {
    let (store, dir) = setup();
    let wd = dir.join("workspace");
    std::fs::create_dir_all(&wd).unwrap();
    register(
        &store,
        "plugin",
        "writer",
        json!({"commands": [{"slug": "write-report", "title": "写报告",
            "effect": "write-intent", "write": {"path": "reports/q.md"}}]}),
    );
    store
        .set_capability_enabled("plugin", "writer", true)
        .unwrap();
    let resolved = resolve_command(&store, None, "write-report")
        .unwrap()
        .unwrap();

    let out = apply_effect(&store, "s1", None, Some(&wd), &resolved).unwrap();
    assert_eq!(out.effect, "write-intent");
    let intent_id = out
        .detail
        .get("writeIntentId")
        .and_then(Value::as_str)
        .unwrap()
        .to_string();
    let target = wd.join("reports/q.md").to_string_lossy().to_string();
    let rows = store
        .list_write_intents(Some(&target), Some("pending"), 10)
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, intent_id);
    assert_eq!(rows[0].session_id, "s1");

    // 另一会话冲突并排队，本次执行被拒绝。
    let err = apply_effect(&store, "s2", None, Some(&wd), &resolved).unwrap_err();
    assert!(err.to_string().contains("写意图冲突"));
    assert!(err.to_string().contains("排队"));
    let queued = store
        .list_write_intents(Some(&target), Some("queued"), 10)
        .unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].session_id, "s2");

    // 同会话重试幂等续期，不重复占位。
    let again = apply_effect(&store, "s1", None, Some(&wd), &resolved).unwrap();
    assert_eq!(
        again.detail.get("writeIntentId").and_then(Value::as_str),
        Some(intent_id.as_str())
    );
}

#[test]
fn workflow_effect_creates_scope_in_session_project() {
    let (store, _dir) = setup();
    let project = store.ensure_default_project().unwrap();
    register(
        &store,
        "plugin",
        "fanout",
        json!({"commands": [{"slug": "fanout", "title": "并行分析",
            "effect": "workflow-action",
            "workflow": {"title": "并行分析", "mode": "pipeline", "maxTasks": 2}}]}),
    );
    store
        .set_capability_enabled("plugin", "fanout", true)
        .unwrap();
    let resolved = resolve_command(&store, None, "fanout").unwrap().unwrap();

    // 会话未绑定项目：拒绝，且不产生编排。
    let err = apply_effect(&store, "s1", None, None, &resolved).unwrap_err();
    assert!(err.to_string().contains("未绑定项目"));
    assert!(store.list_scopes(&project.id, false).unwrap().is_empty());

    let out = apply_effect(&store, "s1", Some(&project.id), None, &resolved).unwrap();
    assert_eq!(out.effect, "workflow-action");
    let scope_id = out.detail.get("scopeId").and_then(Value::as_str).unwrap();
    let scopes = store.list_scopes(&project.id, false).unwrap();
    assert_eq!(scopes.len(), 1);
    assert_eq!(scopes[0].id, scope_id);
    assert_eq!(scopes[0].project_id, project.id);
    assert_eq!(scopes[0].mode, "pipeline");
    let tasks = store.list_tasks(&project.id, Some(scope_id)).unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "并行分析");
    assert_eq!(tasks[0].parent_session_id.as_deref(), Some("s1"));
}
