//! 编排页「新建编排」面板的草稿状态（C5a：从 `ApiaristView` 收编的
//! `orch_create_*` 字段，形态照 `inspector_data::InspectorData`）。

use gpui_kit::component::input::InputState;

use crate::ui::*;

use super::orch_create_tasks::OrchTaskRow;

/// 「新建编排」内联面板字段（仅内存态，不持久化）：是否展开 / 标题 /
/// mode / joinSemantics / maxTasks / concurrency / 子任务行 / 字段错误。
/// 渲染在 `create_panel`（子任务区在 `orch_create_tasks`），提交在
/// `orchestration_setup`，都经 `orch_create_draft.*` 读写。
pub(crate) struct OrchCreateDraft {
    /// 面板是否展开（false = 只露「新建编排」入口）。
    pub(crate) open: bool,
    /// 标题输入（可选；留空由内核命名）。
    pub(crate) name: Entity<InputState>,
    /// mode 选择（fanout / pipeline / copilot / custom；默认 fanout）。
    pub(crate) mode: String,
    /// joinSemantics 选择（all / any / quorum；默认 all）。
    pub(crate) join: String,
    /// maxTasks 输入（留空用内核默认）。
    pub(crate) max_tasks: Entity<InputState>,
    /// concurrency 输入（留空用内核默认）。
    pub(crate) concurrency: Entity<InputState>,
    /// 子任务行（台账 C5b）：提交时序列化为 `tasks[]`，内核 `parse_task_specs` 校验。
    pub(crate) tasks: Vec<OrchTaskRow>,
    /// 提交错误（中文文案；展开面板或创建成功时清空）。
    pub(crate) error: Option<String>,
}

impl OrchCreateDraft {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<ApiaristView>) -> Self {
        Self {
            open: false,
            name: cx.new(|cx| InputState::new(window, cx).placeholder("标题（可选）")),
            mode: "fanout".to_string(),
            join: "all".to_string(),
            max_tasks: cx
                .new(|cx| InputState::new(window, cx).placeholder("maxTasks（可留空用内核默认）")),
            concurrency: cx.new(|cx| {
                InputState::new(window, cx).placeholder("concurrency（可留空用内核默认）")
            }),
            tasks: Vec::new(),
            error: None,
        }
    }
}
