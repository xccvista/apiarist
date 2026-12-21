//! project_roles 测试：复制、更新并发、停用、审计、旧绑定兼容与 RPC 适配。

use super::{audit_actions, project, setup};
use crate::project_roles::*;
use serde_json::json;

#[test]
fn copy_takes_snapshot_and_rejects_duplicate_name() {
    let (_dir, store) = setup();
    let pid = project(&store, "A");
    let source = list(&store, &pid).unwrap().remove(0);
    let copied = copy(&store, &pid, &source.id, "调研副本").unwrap();
    assert_ne!(copied.id, source.id);
    assert_eq!(copied.source, "copied");
    assert_eq!(copied.builtin_key, None);
    assert_eq!(copied.prompt, source.prompt);
    assert_eq!(copied.model, source.model);
    assert_eq!(copied.revision, 1);

    let updated = update(&store, &pid, &source.id, &source.name, "", "改过的指令", 1).unwrap();
    assert_eq!(updated.revision, 2);
    let after = list(&store, &pid)
        .unwrap()
        .into_iter()
        .find(|r| r.id == copied.id)
        .unwrap();
    assert_eq!(after.prompt, source.prompt, "改源角色不影响副本");
    let err = copy(&store, &pid, &source.id, "调研副本").unwrap_err();
    assert!(err.to_string().contains("已存在"), "{err}");
    let err = copy(&store, &pid, "no-such", "新名").unwrap_err();
    assert!(err.to_string().contains("角色不存在"), "{err}");
}

#[test]
fn update_checks_expected_revision_and_bumps_revision() {
    let (_dir, store) = setup();
    let pid = project(&store, "A");
    let role = list(&store, &pid).unwrap().remove(0);
    let err = update(&store, &pid, &role.id, "新名", "m", "新指令", 99).unwrap_err();
    assert!(err.to_string().contains("当前修订 1"), "{err}");
    let unchanged = list(&store, &pid).unwrap().remove(0);
    assert_eq!(unchanged.prompt, role.prompt);
    assert_eq!(unchanged.revision, 1);

    let updated = update(&store, &pid, &role.id, "新名", "m", "新指令", 1).unwrap();
    assert_eq!(updated.revision, 2);
    assert_eq!(updated.name, "新名");
    assert_eq!(updated.model, "m");
    assert_eq!(updated.prompt, "新指令");
    assert!(updated.updated_at >= updated.created_at);

    let err = update(&store, &pid, &role.id, "实现", "m", "x", 2).unwrap_err();
    assert!(err.to_string().contains("已存在"), "{err}");
    let err = update(&store, &pid, &role.id, "新名", "m", "x", 1).unwrap_err();
    assert!(err.to_string().contains("当前修订 2"), "{err}");
}

#[test]
fn disable_keeps_record_and_rejects_last_enabled_role() {
    let (_dir, store) = setup();
    let pid = project(&store, "A");
    let roles = list(&store, &pid).unwrap();
    let first = disable(&store, &pid, &roles[0].id).unwrap();
    assert!(!first.enabled);
    assert_eq!(first.revision, 1, "停用不改修订");
    assert_eq!(list(&store, &pid).unwrap().len(), 4, "停用不物理删除");
    let again = disable(&store, &pid, &roles[0].id).unwrap();
    assert!(!again.enabled);

    disable(&store, &pid, &roles[1].id).unwrap();
    disable(&store, &pid, &roles[2].id).unwrap();
    let err = disable(&store, &pid, &roles[3].id).unwrap_err();
    assert!(err.to_string().contains("至少保留一个可用角色"), "{err}");
    assert!(list(&store, &pid)
        .unwrap()
        .iter()
        .any(|r| r.id == roles[3].id && r.enabled));

    let enabled = enable(&store, &pid, &roles[0].id).unwrap();
    assert!(enabled.enabled);
    let noop = enable(&store, &pid, &roles[0].id).unwrap();
    assert!(noop.enabled);
    assert_eq!(
        audit_actions(&store, "orch.role.disable").len(),
        3,
        "重复停用不重复写审计"
    );
    assert_eq!(audit_actions(&store, "orch.role.enable").len(), 1);
}

#[test]
fn mutations_write_audit_with_default_actor() {
    let (_dir, store) = setup();
    let pid = project(&store, "A");
    let role = create(&store, &pid, "角色甲", None, "指令甲").unwrap();
    copy(&store, &pid, &role.id, "角色乙").unwrap();
    update(&store, &pid, &role.id, "角色甲", "m", "指令甲2", 1).unwrap();
    disable(&store, &pid, &role.id).unwrap();
    enable(&store, &pid, &role.id).unwrap();
    for action in [
        "orch.role.create",
        "orch.role.copy",
        "orch.role.update",
        "orch.role.disable",
        "orch.role.enable",
    ] {
        let rows = audit_actions(&store, action);
        assert_eq!(rows.len(), 1, "{action} 应写一条审计");
        assert_eq!(rows[0]["actor"], "user");
        assert_eq!(rows[0]["actor_source"], "default");
        assert_eq!(rows[0]["projectId"], pid);
    }
}

#[test]
fn legacy_role_bindings_remain_untouched() {
    let (_dir, store) = setup();
    let pid = project(&store, "A");
    let legacy_before = crate::settings_roles::get(&store).unwrap();
    let _ = create(&store, &pid, "角色", None, "指令").unwrap();
    assert_eq!(crate::settings_roles::get(&store).unwrap(), legacy_before);
    let v = json!({
        "version": 1,
        "roles": [{"role": "a", "model": "m", "prompt": "p", "source": "imported"}]
    });
    crate::settings_roles::set(&store, &v, "tester", "client").unwrap();
    assert_eq!(crate::settings_roles::get(&store).unwrap(), v);
    assert_eq!(list(&store, &pid).unwrap().len(), 5, "旧写入不污染项目目录");
}

#[test]
fn rpc_call_covers_crud_and_rejects_bad_params() {
    let (_dir, store) = setup();
    let pid = project(&store, "A");
    let listed = call(
        &store,
        "orchestration/roles/list",
        &json!({"projectId": pid}),
    )
    .unwrap();
    assert_eq!(listed["roles"].as_array().unwrap().len(), 4);

    let created = call(
        &store,
        "orchestration/roles/create",
        &json!({"projectId": pid, "name": "R", "prompt": "P", "model": "M"}),
    )
    .unwrap();
    let role_id = created["role"]["id"].as_str().unwrap().to_string();

    let copied = call(
        &store,
        "orchestration/roles/copy",
        &json!({"projectId": pid, "roleId": role_id, "name": "R2"}),
    )
    .unwrap();
    assert_eq!(copied["role"]["source"], "copied");

    let updated = call(
        &store,
        "orchestration/roles/update",
        &json!({"projectId": pid, "roleId": role_id, "name": "R", "model": "M2",
                "prompt": "P2", "expectedRevision": 1}),
    )
    .unwrap();
    assert_eq!(updated["role"]["revision"], 2);

    let disabled = call(
        &store,
        "orchestration/roles/disable",
        &json!({"projectId": pid, "roleId": role_id}),
    )
    .unwrap();
    assert_eq!(disabled["role"]["enabled"], false);
    let enabled = call(
        &store,
        "orchestration/roles/enable",
        &json!({"projectId": pid, "roleId": role_id}),
    )
    .unwrap();
    assert_eq!(enabled["role"]["enabled"], true);

    let err = call(&store, "orchestration/roles/list", &json!({})).unwrap_err();
    assert!(err.to_string().contains("缺少参数 projectId"), "{err}");
    let err = call(
        &store,
        "orchestration/roles/create",
        &json!({"projectId": pid, "name": 1, "prompt": "p"}),
    )
    .unwrap_err();
    assert!(err.to_string().contains("必须是字符串"), "{err}");
    let err = call(&store, "orchestration/roles/unknown", &json!({})).unwrap_err();
    assert!(err.to_string().contains("未知角色方法"), "{err}");
}
