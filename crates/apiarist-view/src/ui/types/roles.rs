//! 设置页「Agent 角色配置」面板状态（V2-14 / FR-MODEL-06）。

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::Entity;
use serde_json::Value;

/// 打开角色编辑器的意图（未保存时先确认，确认放弃后再执行）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RoleOpenIntent {
    Create,
    Edit(String),
    Copy(String),
}

/// 角色编辑器状态。`baseline` 是打开 / 回读时的已保存内容，用于判断未保存修改。
#[derive(Clone, Debug)]
pub(crate) struct RoleEditor {
    /// `None` = 新建或复制；`Some` = 编辑已有角色。
    pub(crate) role_id: Option<String>,
    /// `Some(roleId)` = 复制模式（从该角色读取已保存内容）。
    pub(crate) copy_from: Option<String>,
    pub(crate) expected_revision: Option<i64>,
    pub(crate) baseline: (String, String, String),
    pub(crate) error: Option<String>,
    /// 并发冲突标记：`Some(n)` 表示内核返回了「已被修改 / 回读」错误（n 为解析出的当前修订，0 表示未解析出）。
    pub(crate) conflict_revision: Option<i64>,
    pub(crate) saving: bool,
}

impl RoleEditor {
    pub(crate) fn new(
        role_id: Option<String>,
        copy_from: Option<String>,
        expected_revision: Option<i64>,
        baseline: (String, String, String),
    ) -> Self {
        RoleEditor {
            role_id,
            copy_from,
            expected_revision,
            baseline,
            error: None,
            conflict_revision: None,
            saving: false,
        }
    }
}

/// 角色配置面板：角色目录缓存 + 编辑器 + 未保存确认 + 三个输入控件。
pub(crate) struct RolesPanel {
    pub(crate) project_id: String,
    pub(crate) roles: Vec<Value>,
    pub(crate) loaded: bool,
    /// 列表请求代号：切项目 / 重置后旧回包按代号丢弃。
    pub(crate) request_seq: u64,
    pub(crate) editor: Option<RoleEditor>,
    pub(crate) preview_open: Option<String>,
    pub(crate) confirm_discard: bool,
    pub(crate) pending_open: Option<RoleOpenIntent>,
    /// 未保存确认后待执行的切项目动作（确认放弃时执行）。
    pub(crate) pending_project: Option<String>,
    /// 下一次渲染前把 `editor.baseline` 写回输入控件（打开 / 复制 / 回读后）。
    pub(crate) inputs_stale: bool,
    pub(crate) name_input: Entity<InputState>,
    pub(crate) model_input: Entity<InputState>,
    pub(crate) prompt_input: Entity<TextareaState>,
}

impl RolesPanel {
    pub(crate) fn new(
        name_input: Entity<InputState>,
        model_input: Entity<InputState>,
        prompt_input: Entity<TextareaState>,
    ) -> Self {
        RolesPanel {
            project_id: String::new(),
            roles: Vec::new(),
            loaded: false,
            request_seq: 0,
            editor: None,
            preview_open: None,
            confirm_discard: false,
            pending_open: None,
            pending_project: None,
            inputs_stale: false,
            name_input,
            model_input,
            prompt_input,
        }
    }

    /// 项目切换 / 失效时清空缓存并让在途列表回包作废。
    pub(crate) fn reset(&mut self) {
        self.project_id.clear();
        self.roles.clear();
        self.loaded = false;
        self.request_seq = self.request_seq.wrapping_add(1);
        self.editor = None;
        self.preview_open = None;
        self.confirm_discard = false;
        self.pending_open = None;
        self.pending_project = None;
        self.inputs_stale = false;
    }
}
