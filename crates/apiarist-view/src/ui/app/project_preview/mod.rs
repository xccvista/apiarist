//! 已有项目只读预览（ADR 0030/0031）：原生端一次性分析与复核、保留历史与发布确认。
//!
//! 视图进程直接调用 `apiarist_core::project_preview` 做本地盘点；确认写入经内核 RPC
//! 按快照复核后执行。预览与授权只在本次操作内有效：跳过、再次分析、离开页面或
//! 切换项目后代号自增，在途回包到达时对不上代号即丢弃。

use gpui_kit::component::input::{InputState, TextareaState};

use crate::ui::*;

mod actions;
mod flow;
mod pending;
mod pending_render;
#[cfg(test)]
mod pending_tests;
mod render;
mod request;
mod status;
mod submit;
#[cfg(test)]
mod tests;

pub(crate) use flow::{PreviewFlow, PreviewPhase};
pub(crate) use pending::{PendingList, PendingPhase};
pub(crate) use request::{FileClaim, HistoryClaim, PreviewRequest};

/// 行业页只读预览的输入控件与一次性状态。
pub(crate) struct PreviewPanel {
    pub(crate) root: Entity<InputState>,
    pub(crate) files: Entity<TextareaState>,
    pub(crate) include_history: bool,
    pub(crate) flow: PreviewFlow,
    /// 已保留的待复核历史：独立查询与撤回，不随一次性预览作废。
    pub(crate) pending: PendingList,
}

impl PreviewPanel {
    pub(crate) fn new(root: Entity<InputState>, files: Entity<TextareaState>) -> Self {
        Self {
            root,
            files,
            include_history: false,
            flow: PreviewFlow::new(),
            pending: PendingList::new(),
        }
    }
}
