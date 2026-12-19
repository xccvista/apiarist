//! 输入控件初始化。

use gpui_kit::component::input::{InputState, TextareaState};

use crate::ui::*;

/// 启动时创建的全部输入控件。
pub(crate) struct Inputs {
    pub(crate) input_state: Entity<TextareaState>,
    pub(crate) search_state: Entity<InputState>,
    pub(crate) ind_field_pointer: Entity<InputState>,
    pub(crate) ind_field_value: Entity<InputState>,
    pub(crate) ind_project_name: Entity<InputState>,
    pub(crate) ind_rename_name: Entity<InputState>,
    pub(crate) ind_project_dir: Entity<InputState>,
    pub(crate) rename_name: Entity<InputState>,
    pub(crate) ns_name: Entity<InputState>,
    pub(crate) ns_dir: Entity<InputState>,
    pub(crate) rb_dir: Entity<InputState>,
    pub(crate) kn_edit_state: Entity<TextareaState>,
    pub(crate) asset_edit_state: Entity<TextareaState>,
    pub(crate) asset_query: Entity<InputState>,
    pub(crate) ind_import_state: Entity<TextareaState>,
    pub(crate) ind_preview_root: Entity<InputState>,
    pub(crate) ind_preview_files: Entity<TextareaState>,
    pub(crate) cap_manifest_state: Entity<TextareaState>,
    pub(crate) chaos_kind: Entity<InputState>,
    pub(crate) orch_edit_max_tasks: Entity<InputState>,
    pub(crate) orch_edit_concurrency: Entity<InputState>,
    pub(crate) orch_edit_budget_ms: Entity<InputState>,
}

pub(crate) fn init_inputs(window: &mut Window, cx: &mut Context<ApiaristView>) -> Inputs {
    // #42：会话输入框换成多行 `TextareaState`（对齐原型 2087 的 `<textarea rows=2>`）。
    // `submit_on_enter(true)` 是关键：gpui-base 默认让多行框的 Enter 与 Shift+Enter
    // 都插入换行（`input/base/state.rs:2364`），不开这个开关就等于把「Enter 发送」丢掉。
    // 开了之后 Enter 发送、Shift+Enter 换行，占位符才敢照抄原型（#38 一并闭合）。
    let input_state = cx.new(|cx| {
        TextareaState::new(window, cx)
            .placeholder("给 agent 下达任务…（Enter 发送，Shift+Enter 换行，/ 唤起技能与命令）")
            .rows(2)
            .submit_on_enter(true)
    });
    let search_state =
        cx.new(|cx| InputState::new(window, cx).placeholder("搜索会话 / 目录… (Ctrl+K)"));
    let ind_field_pointer =
        cx.new(|cx| InputState::new(window, cx).placeholder("/name（JSON Pointer；也支持 a.b）"));
    let ind_field_value =
        cx.new(|cx| InputState::new(window, cx).placeholder("JSON 值，例如 \"新名称\""));
    let ind_project_name = cx.new(|cx| InputState::new(window, cx).placeholder("项目名称（必填）"));
    let ind_rename_name = cx.new(|cx| InputState::new(window, cx).placeholder("新的项目名称"));
    let ind_project_dir = cx
        .new(|cx| InputState::new(window, cx).placeholder("工作目录：绝对路径（必填，全局唯一）"));
    let rename_name = cx.new(|cx| InputState::new(window, cx).placeholder("新的会话名称"));
    let ns_name =
        cx.new(|cx| InputState::new(window, cx).placeholder("会话名称（留空为「新会话」）"));
    let ns_dir = cx.new(|cx| {
        InputState::new(window, cx).placeholder("工作目录：绝对路径（留空＝内核自动分配）")
    });
    let rb_dir = cx.new(|cx| InputState::new(window, cx).placeholder("新工作目录：绝对路径"));
    let kn_edit_state = cx.new(|cx| {
        TextareaState::new(window, cx).placeholder("编辑源文档（保存只写工作副本，不改快照）")
    });
    let asset_edit_state =
        cx.new(|cx| TextareaState::new(window, cx).placeholder("编辑资产正文（保存走内核写意图）"));
    let asset_query =
        cx.new(|cx| InputState::new(window, cx).placeholder("搜索资产：名称 / 路径 / 用途"));
    let ind_import_state =
        cx.new(|cx| TextareaState::new(window, cx).placeholder("行业包 JSON（导入/注册共用）"));
    let ind_preview_root = cx.new(|cx| {
        InputState::new(window, cx).placeholder("已有项目根目录：绝对路径（只读，不登记）")
    });
    let ind_preview_files =
        cx.new(|cx| TextareaState::new(window, cx).placeholder("每行一个相对路径，如 README.md"));
    let cap_manifest_state = cx
        .new(|cx| TextareaState::new(window, cx).placeholder("编辑 manifest JSON（保存走写意图）"));
    let chaos_kind =
        cx.new(|cx| InputState::new(window, cx).placeholder("chaos kind（如 network / process）"));
    let orch_edit_max_tasks =
        cx.new(|cx| InputState::new(window, cx).placeholder("maxTasks（1–5，留空不改）"));
    let orch_edit_concurrency =
        cx.new(|cx| InputState::new(window, cx).placeholder("concurrency（1–5，留空不改）"));
    let orch_edit_budget_ms =
        cx.new(|cx| InputState::new(window, cx).placeholder("budgetMs（5000–60000，留空不改）"));
    Inputs {
        input_state,
        search_state,
        ind_field_pointer,
        ind_field_value,
        ind_project_name,
        ind_rename_name,
        ind_project_dir,
        rename_name,
        ns_name,
        ns_dir,
        rb_dir,
        kn_edit_state,
        asset_edit_state,
        asset_query,
        ind_import_state,
        ind_preview_root,
        ind_preview_files,
        cap_manifest_state,
        chaos_kind,
        orch_edit_max_tasks,
        orch_edit_concurrency,
        orch_edit_budget_ms,
    }
}
