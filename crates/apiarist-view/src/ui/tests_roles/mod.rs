//! V2-14 设置页「Agent 角色配置」视图行为测试（T1–T10）。
//!
//! 目录模块拆分：`catalog.rs` 覆盖加载 / 新建 / 复制 / 预览与不自动提交；
//! `editor.rs` 覆盖编辑并发、启停保护、未保存确认与项目隔离。

mod catalog;
mod editor;

use serde_json::{json, Value};

use crate::ui::tests_harness::{Scene, UiHarness};

pub(crate) const LIST: &str = "orchestration/roles/list";
pub(crate) const CREATE: &str = "orchestration/roles/create";
pub(crate) const COPY: &str = "orchestration/roles/copy";
pub(crate) const UPDATE: &str = "orchestration/roles/update";
pub(crate) const DISABLE: &str = "orchestration/roles/disable";
pub(crate) const ENABLE: &str = "orchestration/roles/enable";

/// 内核 `ProjectRole` 的 camelCase 形状（照 `project_roles/mod.rs` 抄，不自创字段）。
pub(crate) fn role(id: &str, name: &str, source: &str, revision: i64, enabled: bool) -> Value {
    json!({
        "id": id,
        "projectId": "default",
        "name": name,
        "model": "m-default",
        "prompt": format!("{name} 的指令"),
        "enabled": enabled,
        "revision": revision,
        "source": source,
        "builtinKey": Value::Null,
        "createdAt": "2026-12-20T00:00:00Z",
        "updatedAt": "2026-12-20T00:00:00Z",
    })
}

pub(crate) fn list_reply(roles: Vec<Value>) -> Value {
    json!({ "projectId": "default", "roles": roles })
}

pub(crate) fn roles_scene(roles: Vec<Value>) -> Scene {
    Scene::new().reply(LIST, list_reply(roles))
}

/// 建窗 → Ready → 进设置页（角色列表随 `set_view` 拉取）。
pub(crate) fn open_settings<'a>(cx: &'a mut gpui::TestAppContext, scene: Scene) -> UiHarness<'a> {
    let mut h = UiHarness::open(cx, scene);
    h.emit_ready();
    h.park();
    h.click("rail-settings");
    h.park();
    h
}

pub(crate) fn role_rows(h: &mut UiHarness<'_>) -> Vec<Value> {
    let view = h.view.clone();
    h.vcx
        .update(|_, cx| view.read(cx).settings.roles.roles.clone())
}

/// 精确置值（等同用户全选后键入）：光标落点不可控的 `simulate_input` 拼不出确定文本。
pub(crate) fn set_role_field(h: &mut UiHarness<'_>, field: &str, text: &str) {
    let view = h.view.clone();
    h.vcx.update(|window, cx| {
        let (name, model, prompt) = {
            let v = view.read(cx);
            (
                v.settings.roles.name_input.clone(),
                v.settings.roles.model_input.clone(),
                v.settings.roles.prompt_input.clone(),
            )
        };
        match field {
            "name" => name.update(cx, |st, cx| st.set_value(text, window, cx)),
            "model" => model.update(cx, |st, cx| st.set_value(text, window, cx)),
            _ => prompt.update(cx, |st, cx| st.set_value(text, window, cx)),
        }
    });
    h.park();
}

/// 编辑器三个输入框的当前文本（name, model, prompt）。
pub(crate) fn field_values(h: &mut UiHarness<'_>) -> (String, String, String) {
    let view = h.view.clone();
    h.vcx.update(|_, cx| {
        let v = view.read(cx);
        (
            v.settings.roles.name_input.read(cx).value().to_string(),
            v.settings.roles.model_input.read(cx).value().to_string(),
            v.settings.roles.prompt_input.read(cx).value().to_string(),
        )
    })
}
