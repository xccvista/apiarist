//! 观测面：把「当前可见状态 + selector 位置」落成 JSON——模型的眼睛。
//!
//! 输出两处：返回值（用例内断言用）与 `target/ui-observations/{label}.json`
//! （脚本 / 模型直接读文件，可与设计稿逐项比对）。

use std::path::PathBuf;

use serde_json::{json, Map, Value};

use super::window::UiHarness;
use crate::ui::test_selectors as sel;

/// 默认观测 selector 集：会话主流程的关键元素。
pub(crate) const DEFAULT_SELECTORS: &[&str] = &[
    sel::TITLEBAR,
    sel::RAIL_CHAT,
    sel::NEW_SESSION,
    sel::COMPOSER_INPUT,
    sel::COMPOSER_SEND,
];

impl<'a> UiHarness<'a> {
    /// 实体状态快照（模型可读的字段集）。
    pub fn state_snapshot(&mut self) -> Value {
        let view = self.view.clone();
        self.vcx.update(|window, cx| {
            let v = view.read(cx);
            let mut state = json!({
                "window": {"w": f32::from(window.bounds().size.width), "h": f32::from(window.bounds().size.height)},
                "view": v.view.key(),
                "connected": v.connected,
                "busy": v.busy,
                "status": v.status,
                "selected": v.selected,
                "sessions": v.sessions.len(),
                "messages": v.messages.len(),
                "streaming_chars": v.streaming.as_ref().map(|s| s.chars().count()),
                "permissions": v.permissions.len(),
                "modal_open": v.modal.is_some(),
                "current_model": v.current_model,
                "current_endpoint": v.current_endpoint,
                "model_online": v.current_endpoint_online(),
                "notice": v.notice,
                "composer_value": v.input_state.read(cx).value().to_string(),
                // 页签 / 选择集等「点了就变」的内存态：场景用例靠它们判定交互是否穿透，
                // 只看界面有没有画出来会把「状态变了但没渲染」的 bug 放过去。
                "inspector_tab": v.inspector_tab,
                "asset_filter": v.asset_filter,
                "asset_selected": v.asset_selected.len(),
                "asset_page": v.asset_page,
                "run_sessions": v.run_sessions.len(),
                "active_project": v.active_project,
                "orch_selected_scope": v.orch_selected_scope,
                "orch_event_category": v.orch_event_category,
                "orch_scope_delete": v.orch_scope_delete,
                "kn_selected_spec": v.kn_selected_spec,
                "permissions_pending": v.permissions.len(),
                "kn_tab": v.kn_tab,
                "ind_tab": v.ind_tab,
                "inbox_filter": v.inbox_filter,
                "audit_action": v.audit_action,
                "session_tab": v.session_tab,
                "cap_filter": v.cap_filter,
                "cap_detail_open": v.cap_detail.is_some(),
                "orch_evidence_open": v.orch_rows.evidence_open.len(),
                "orch_ask_open": v.orch_rows.ask_open,
                "orch_ask_selected": v.orch_rows.ask_selected,
                "orch_create_tasks": v.orch_create_draft.tasks.len(),
            });
            // 角色区块状态单独插入：`json!` 的键数已逼近宏递归上限，不再往对象字面量里堆。
            if let Some(obj) = state.as_object_mut() {
                obj.insert("roles".into(), json!(v.settings.roles.roles.len()));
                obj.insert("role_project".into(), json!(v.settings.roles.project_id));
                obj.insert(
                    "role_editor_open".into(),
                    json!(v.settings.roles.editor.is_some()),
                );
                obj.insert(
                    "role_confirm".into(),
                    json!(v.settings.roles.confirm_discard),
                );
                obj.insert(
                    "role_preview".into(),
                    json!(v.settings.roles.preview_open),
                );
                obj.insert(
                    "role_error".into(),
                    json!(v
                        .settings
                        .roles
                        .editor
                        .as_ref()
                        .and_then(|ed| ed.error.clone())),
                );
            }
            state
        })
    }

    /// 快照当前实体状态与指定 selector 的渲染位置。
    pub fn dump(&mut self, label: &str, selectors: &[&str]) -> Value {
        let state = self.state_snapshot();
        let mut boxes = Map::new();
        for s in selectors {
            boxes.insert(
                (*s).to_string(),
                self.bounds_of(s)
                    .map(|b| {
                        json!({
                            "x": f32::from(b.origin.x), "y": f32::from(b.origin.y),
                            "w": f32::from(b.size.width), "h": f32::from(b.size.height),
                        })
                    })
                    .unwrap_or(Value::Null),
            );
        }
        let obs = json!({ "label": label, "state": state, "selectors": boxes });
        write_observation(label, &obs);
        obs
    }
}

/// 观测落盘：`<workspace>/target/ui-observations/{label}.json`（测试代码，`expect` 允许）。
fn write_observation(label: &str, obs: &Value) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-observations");
    std::fs::create_dir_all(&dir).expect("观测输出目录必须可创建");
    let text = serde_json::to_string_pretty(obs).expect("观测 JSON 必须可序列化");
    std::fs::write(dir.join(format!("{label}.json")), text).expect("观测文件必须可写");
}
