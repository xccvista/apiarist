//! 角色编辑器：编辑并发（T4 / T5）、启停与最后可用保护（T7）、
//! 未保存确认（T8）、项目隔离与迟到回包（T9）。

use gpui::TestAppContext;
use serde_json::{json, Value};

use super::{
    field_values, list_reply, open_settings, role, role_rows, roles_scene, set_role_field, COPY,
    CREATE, DISABLE, ENABLE, LIST, UPDATE,
};
use crate::ui::tests_harness::{Scene, UiHarness};

fn project_list(active: &str) -> Value {
    json!({
        "activeProjectId": active,
        "projects": [
            { "id": "default", "name": "默认项目" },
            { "id": "p2", "name": "项目二" }
        ]
    })
}

fn editor_expected_revision(h: &mut UiHarness<'_>) -> Option<i64> {
    let view = h.view.clone();
    h.vcx.update(|_, cx| {
        view.read(cx)
            .settings
            .roles
            .editor
            .as_ref()
            .and_then(|ed| ed.expected_revision)
    })
}

/// T4：编辑保存带 `expectedRevision`，成功后以返回的新修订行替换原行。
#[gpui::test]
fn editing_role_sends_expected_revision_and_replaces_row(cx: &mut TestAppContext) {
    let scene = roles_scene(vec![role("r1", "评审", "builtin", 2, true)]).reply(
        UPDATE,
        json!({ "role": role("r1", "资深评审", "builtin", 3, true) }),
    );
    let mut h = open_settings(cx, scene);
    h.click("role-edit-r1");
    h.park();
    assert_eq!(editor_expected_revision(&mut h), Some(2));
    set_role_field(&mut h, "name", "资深评审");
    h.click("role-editor-save");
    h.park();
    assert!(
        h.fake.saw_call_with(
            UPDATE,
            &json!({
                "projectId": "default",
                "roleId": "r1",
                "name": "资深评审",
                "model": "m-default",
                "prompt": "评审 的指令",
                "expectedRevision": 2,
            })
        ),
        "update 入参不对，实收 {:?}",
        h.fake.rpc_methods()
    );
    let rows = role_rows(&mut h);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], json!("资深评审"));
    assert_eq!(rows[0]["revision"], json!(3));
    assert!(
        h.bounds_of("role-editor").is_none(),
        "保存成功后应关闭编辑器"
    );
}

/// T5：并发冲突 → 冲突条可见、草稿不丢；点「回读最新」重新 `list` 并以最新值覆盖表单。
#[gpui::test]
fn update_conflict_keeps_draft_and_reload_applies_latest(cx: &mut TestAppContext) {
    let scene = roles_scene(vec![role("r1", "评审", "builtin", 2, true)])
        .fail(UPDATE, "角色已被修改（当前修订 3，请回读后重试）");
    let mut h = open_settings(cx, scene);
    h.click("role-edit-r1");
    h.park();
    set_role_field(&mut h, "name", "我的草稿");
    h.click("role-editor-save");
    h.park();
    assert!(
        h.bounds_of("role-editor-conflict").is_some(),
        "并发冲突应渲染 role-editor-conflict"
    );
    assert_eq!(field_values(&mut h).0, "我的草稿", "冲突时草稿不得丢失");
    assert_eq!(editor_expected_revision(&mut h), Some(2));

    h.fake.set_reply(
        LIST,
        list_reply(vec![role("r1", "评审v3", "builtin", 3, true)]),
    );
    h.click("role-editor-reload");
    h.park();
    assert_eq!(h.state_snapshot()["status"], json!("已回读最新角色"));
    assert_eq!(field_values(&mut h).0, "评审v3", "回读后表单为最新值");
    assert!(
        h.bounds_of("role-editor-conflict").is_none(),
        "回读后冲突条应消失"
    );
    assert_eq!(h.state_snapshot()["role_error"], Value::Null);
    assert_eq!(editor_expected_revision(&mut h), Some(3));
    assert_eq!(role_rows(&mut h)[0]["revision"], json!(3));
}

/// T7a：停用 / 启用分别发 `disable` / `enable`，成功以返回角色更新行并切换按钮。
#[gpui::test]
fn toggling_role_enabled_updates_row(cx: &mut TestAppContext) {
    let r1 = role("r1", "评审", "builtin", 1, true);
    let r2 = role("r2", "写作", "custom", 1, false);
    let mut r1_off = r1.clone();
    r1_off["enabled"] = json!(false);
    let mut r2_on = r2.clone();
    r2_on["enabled"] = json!(true);
    let scene = roles_scene(vec![r1, r2])
        .reply(DISABLE, json!({ "role": r1_off }))
        .reply(ENABLE, json!({ "role": r2_on }));
    let mut h = open_settings(cx, scene);
    h.click("role-disable-r1");
    h.park();
    assert!(h
        .fake
        .saw_call_with(DISABLE, &json!({ "projectId": "default", "roleId": "r1" })));
    assert_eq!(role_rows(&mut h)[0]["enabled"], json!(false));
    assert!(
        h.bounds_of("role-enable-r1").is_some(),
        "停用后行内按钮应变为启用"
    );
    h.click("role-enable-r2");
    h.park();
    assert!(h
        .fake
        .saw_call_with(ENABLE, &json!({ "projectId": "default", "roleId": "r2" })));
    assert_eq!(role_rows(&mut h)[1]["enabled"], json!(true));
    assert!(h.bounds_of("role-disable-r2").is_some());
}

/// T7b：停用最后一个可用角色被内核拒绝 → 状态显示错误且本地行状态不变。
#[gpui::test]
fn disabling_last_enabled_role_failure_keeps_row(cx: &mut TestAppContext) {
    let scene = roles_scene(vec![role("r1", "评审", "builtin", 1, true)])
        .fail(DISABLE, "至少保留一个可用角色，不能停用最后一个");
    let mut h = open_settings(cx, scene);
    h.click("role-disable-r1");
    h.park();
    assert_eq!(
        role_rows(&mut h)[0]["enabled"],
        json!(true),
        "失败不得改写本地行"
    );
    assert_eq!(
        h.state_snapshot()["status"],
        json!("停用角色失败：至少保留一个可用角色，不能停用最后一个")
    );
}

/// T8a：未修改点取消直接关闭；修改后取消弹确认条，继续编辑保留草稿，放弃修改关闭编辑器。
#[gpui::test]
fn unsaved_role_draft_asks_before_discard(cx: &mut TestAppContext) {
    let scene = roles_scene(vec![role("r1", "评审", "builtin", 1, true)]);
    let mut h = open_settings(cx, scene);
    h.click("role-edit-r1");
    h.park();
    h.click("role-editor-cancel");
    h.park();
    assert!(
        h.bounds_of("role-editor").is_none(),
        "未修改时取消应直接关闭编辑器"
    );

    h.click("role-edit-r1");
    h.park();
    set_role_field(&mut h, "name", "改了一半");
    h.click("role-editor-cancel");
    h.park();
    assert!(
        h.bounds_of("role-editor-confirm").is_some(),
        "未保存修改应显示确认条"
    );
    h.click("role-editor-confirm-keep");
    h.park();
    assert!(h.bounds_of("role-editor-confirm").is_none());
    assert_eq!(field_values(&mut h).0, "改了一半", "继续编辑应保留草稿");
    h.click("role-editor-cancel");
    h.park();
    h.click("role-editor-confirm-discard");
    h.park();
    assert!(h.bounds_of("role-editor").is_none(), "放弃修改应关闭编辑器");
    assert_eq!(h.state_snapshot()["role_editor_open"], json!(false));
}

/// T8b：未保存草稿时切项目先弹确认；放弃修改后才发 `project/select` 并加载新项目角色。
#[gpui::test]
fn unsaved_role_draft_blocks_project_switch_until_discard(cx: &mut TestAppContext) {
    let scene = roles_scene(vec![role("r1", "评审", "builtin", 1, true)])
        .reply("project/list", project_list("default"))
        .reply("project/select", json!({}));
    let mut h = open_settings(cx, scene);
    h.click("role-edit-r1");
    h.park();
    set_role_field(&mut h, "name", "改了一半");
    h.click("project-pill");
    h.park();
    h.fake.set_reply("project/list", project_list("p2"));
    h.fake
        .set_reply(LIST, json!({ "projectId": "p2", "roles": [] }));
    h.click("switch-proj-p2");
    h.park();
    assert!(
        !h.fake.saw_call("project/select"),
        "有未保存修改时不得先切项目"
    );
    assert!(
        h.bounds_of("role-editor-confirm").is_some(),
        "设置页应出现确认条"
    );
    h.click("role-editor-confirm-discard");
    h.park();
    assert!(h
        .fake
        .saw_call_with("project/select", &json!({ "projectId": "p2" })));
    assert_eq!(h.state_snapshot()["role_project"], json!("p2"));
    assert_eq!(role_rows(&mut h).len(), 0, "新项目角色应重新加载");
}

/// T9：切项目按新 `projectId` 重新 `list`；旧项目迟到回包不写入当前列表；切换过程零写入 RPC。
#[gpui::test]
fn switching_project_ignores_late_reply_from_previous_project(cx: &mut TestAppContext) {
    let scene = Scene::new()
        .reply("project/list", project_list("default"))
        .reply("project/select", json!({}))
        .reply_when(
            LIST,
            json!({ "projectId": "default" }),
            list_reply(vec![role("r1", "评审", "builtin", 1, true)]),
        )
        .reply_when(
            LIST,
            json!({ "projectId": "p2" }),
            json!({
                "projectId": "p2",
                "roles": [role("r2", "写作", "custom", 1, true)]
            }),
        );
    let mut h = UiHarness::open(cx, scene);
    h.fake.begin_hold(LIST);
    h.emit_ready();
    h.park();
    h.click("rail-settings");
    h.park();
    assert!(h
        .fake
        .saw_call_with(LIST, &json!({ "projectId": "default" })));
    assert_eq!(role_rows(&mut h).len(), 0, "旧项目回包未到，列表为空");
    h.click("project-pill");
    h.park();
    h.fake.set_reply("project/list", project_list("p2"));
    h.click("switch-proj-p2");
    h.park();
    assert!(h.fake.saw_call_with(LIST, &json!({ "projectId": "p2" })));
    let rows = role_rows(&mut h);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], json!("r2"));

    h.fake.release(LIST);
    h.park();
    let rows = role_rows(&mut h);
    assert_eq!(rows.len(), 1, "旧项目迟到回包不得覆盖当前列表");
    assert_eq!(rows[0]["id"], json!("r2"));
    assert_eq!(h.state_snapshot()["role_project"], json!("p2"));
    for method in [CREATE, COPY, UPDATE, DISABLE, ENABLE] {
        assert!(!h.fake.saw_call(method), "切项目不应触发写入 RPC：{method}");
    }
}
