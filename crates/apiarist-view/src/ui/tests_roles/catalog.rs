//! 角色目录：加载（T1）、新建成功 / 失败（T2 / T3）、复制（T6）、预览与不自动提交（T10）。

use gpui::TestAppContext;
use serde_json::{json, Value};

use super::{
    field_values, open_settings, role, role_rows, roles_scene, set_role_field, COPY, CREATE, LIST,
    UPDATE,
};
use crate::ui::tests_harness::Scene;

/// T1：进设置页按当前项目加载角色目录，四行可见且字段与回包一致。
#[gpui::test]
fn entering_settings_loads_project_roles(cx: &mut TestAppContext) {
    let scene = roles_scene(vec![
        role("r1", "评审", "builtin", 1, true),
        role("r2", "写作", "custom", 2, true),
        role("r3", "摘要", "copied", 1, false),
        role("r4", "校对", "custom", 3, true),
    ]);
    let mut h = open_settings(cx, scene);
    assert!(
        h.fake
            .saw_call_with(LIST, &json!({ "projectId": "default" })),
        "应带当前项目 id 拉角色目录，实收 {:?}",
        h.fake.rpc_methods()
    );
    for id in ["r1", "r2", "r3", "r4"] {
        assert!(
            h.bounds_of(&format!("role-row-{id}")).is_some(),
            "角色行 {id} 未渲染"
        );
    }
    let rows = role_rows(&mut h);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0]["source"], json!("builtin"));
    assert_eq!(rows[2]["source"], json!("copied"));
    assert_eq!(rows[3]["revision"], json!(3));
    assert_eq!(h.state_snapshot()["roles"], json!(4));
}

/// T2：新建角色 → `create` 入参完整 → 新行出现、编辑器关闭、状态提示已保存。
#[gpui::test]
fn creating_role_submits_create_and_closes_editor(cx: &mut TestAppContext) {
    let scene = roles_scene(vec![role("r1", "评审", "builtin", 1, true)]).reply(
        CREATE,
        json!({ "role": role("r9", "审稿", "custom", 1, true) }),
    );
    let mut h = open_settings(cx, scene);
    h.click("role-create");
    h.park();
    set_role_field(&mut h, "name", "审稿");
    set_role_field(&mut h, "model", "m1");
    set_role_field(&mut h, "prompt", "逐条审稿");
    h.click("role-editor-save");
    h.park();
    assert!(
        h.fake.saw_call_with(
            CREATE,
            &json!({
                "projectId": "default",
                "name": "审稿",
                "model": "m1",
                "prompt": "逐条审稿",
            })
        ),
        "create 入参不对，实收 {:?}",
        h.fake.rpc_methods()
    );
    assert!(
        h.bounds_of("role-editor").is_none(),
        "保存成功后编辑器应关闭"
    );
    assert!(
        h.bounds_of("role-row-r9").is_some(),
        "新角色行应出现在列表中"
    );
    assert_eq!(role_rows(&mut h).len(), 2);
    assert_eq!(
        h.state_snapshot()["status"],
        json!("已创建角色（已写审计）")
    );
}

/// T3：内核拒绝（角色名称不能为空）→ 编辑器不关、错误条可见、草稿保留、列表不新增。
#[gpui::test]
fn create_failure_keeps_draft_and_shows_error(cx: &mut TestAppContext) {
    let scene =
        roles_scene(vec![role("r1", "评审", "builtin", 1, true)]).fail(CREATE, "角色名称不能为空");
    let mut h = open_settings(cx, scene);
    h.click("role-create");
    h.park();
    set_role_field(&mut h, "prompt", "只写了指令");
    h.click("role-editor-save");
    h.park();
    assert!(h.bounds_of("role-editor").is_some(), "失败时编辑器不得关闭");
    assert!(
        h.bounds_of("role-editor-error").is_some(),
        "应渲染错误条 role-editor-error"
    );
    assert_eq!(h.state_snapshot()["role_error"], json!("角色名称不能为空"));
    assert_eq!(field_values(&mut h).2, "只写了指令", "失败后草稿必须保留");
    assert_eq!(role_rows(&mut h).len(), 1, "失败不得往列表插行");
}

/// T6：复制预填「{原名} 副本」与原模型 / 指令；保存发 `copy`，原行不变、新行 source=copied。
#[gpui::test]
fn copy_prefills_source_and_creates_new_role(cx: &mut TestAppContext) {
    let source = role("r1", "评审", "builtin", 2, true);
    let copied = role("r2", "评审 副本", "copied", 1, true);
    let scene = roles_scene(vec![source]).reply(COPY, json!({ "role": copied }));
    let mut h = open_settings(cx, scene);
    h.click("role-copy-r1");
    h.park();
    assert_eq!(
        field_values(&mut h),
        (
            "评审 副本".to_string(),
            "m-default".to_string(),
            "评审 的指令".to_string(),
        ),
        "复制应预填名称 / 模型 / 指令"
    );
    h.click("role-editor-save");
    h.park();
    assert!(
        h.fake.saw_call_with(
            COPY,
            &json!({
                "projectId": "default",
                "roleId": "r1",
                "name": "评审 副本",
            })
        ),
        "copy 入参不对，实收 {:?}",
        h.fake.rpc_methods()
    );
    let rows = role_rows(&mut h);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["name"], json!("评审"), "原角色不应被改写");
    assert_eq!(rows[0]["revision"], json!(2));
    assert_eq!(rows[1]["source"], json!("copied"));
    assert_eq!(rows[1]["revision"], json!(1));
}

/// T10：提示词预览展开 / 收起不产生写入 RPC；编辑未保存时切换一级视图不自动提交。
#[gpui::test]
fn preview_toggle_and_view_switch_do_not_submit_draft(cx: &mut TestAppContext) {
    let scene = roles_scene(vec![role("r1", "评审", "builtin", 1, true)]);
    let mut h = open_settings(cx, scene);
    h.click("role-preview-r1");
    h.park();
    assert!(
        h.bounds_of("role-prompt-preview-r1").is_some(),
        "点预览应展开提示词"
    );
    h.click("role-preview-r1");
    h.park();
    assert!(
        h.bounds_of("role-prompt-preview-r1").is_none(),
        "再点一次应收起提示词"
    );
    assert_eq!(h.state_snapshot()["role_preview"], Value::Null);
    assert!(
        !h.fake.saw_call(UPDATE),
        "预览切换不得产生写入 RPC，实收 {:?}",
        h.fake.rpc_methods()
    );

    h.click("role-edit-r1");
    h.park();
    set_role_field(&mut h, "name", "未保存草稿");
    h.click("rail-chat");
    h.park();
    assert!(
        !h.fake.saw_call(UPDATE),
        "切换一级视图不得自动提交编辑器内容，实收 {:?}",
        h.fake.rpc_methods()
    );
    h.click("rail-settings");
    h.park();
    assert_eq!(
        h.state_snapshot()["role_editor_open"],
        json!(true),
        "返回设置页编辑器仍在"
    );
    assert_eq!(
        field_values(&mut h).0,
        "未保存草稿",
        "未保存草稿应保留而不是被刷新覆盖"
    );
    assert!(!h.fake.saw_call(UPDATE));
}

/// 列表回包 `projectId` 不匹配时不得写入当前角色列表（迟到 / 错项目回包防护）。
#[gpui::test]
fn list_reply_with_foreign_project_id_is_ignored(cx: &mut TestAppContext) {
    let scene = Scene::new().reply(
        LIST,
        json!({ "projectId": "other", "roles": [role("r1", "评审", "builtin", 1, true)] }),
    );
    let mut h = open_settings(cx, scene);
    assert_eq!(role_rows(&mut h).len(), 0, "异项目回包不得写入列表");
    assert_eq!(h.state_snapshot()["role_project"], json!("default"));
}
