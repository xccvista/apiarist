//! 动作方法：modal（第 1/1 片）。

use crate::ui::*;

impl ApiaristView {
    /// 从资产详情「在新 tab 打开」：把资产 id 加入文档 tab 并激活。
    pub(crate) fn open_doc_tab(&mut self, asset_id: String, cx: &mut Context<Self>) {
        self.doc.tabs.retain(|t| t != &asset_id);
        self.doc.tabs.insert(0, asset_id.clone());
        self.activate_doc_tab(&asset_id, cx);
    }

    /// 关闭文档 tab；若关的是激活项则激活下一个。
    pub(crate) fn close_doc_tab(&mut self, asset_id: &str, cx: &mut Context<Self>) {
        self.doc.tabs.retain(|t| t != asset_id);
        if self.doc.active.as_deref() == Some(asset_id) {
            self.activate_doc_tab(
                self.doc.tabs.first().cloned().unwrap_or_default().as_str(),
                cx,
            );
        }
        cx.notify();
    }

    /// 只开弹窗（命令面板等没有 `Window` 的入口用它）。
    pub(crate) fn open_new_session_modal(&mut self, cx: &mut Context<Self>) {
        // 每次打开都回到「当前项目 + 当前端点」；端点清单没加载过就补拉一次。
        self.overlay.ns_project = None;
        self.overlay.ns_endpoint = None;
        if self.endpoints.is_empty() {
            self.refresh_models(cx);
        }
        self.modal = Some(ModalKind::NewSession);
        cx.notify();
    }

    /// 统一关弹窗：结束会话弹窗被取消时，一并清掉它的目标与临时统计。
    ///
    /// 遮罩点击和 Esc 都走这里，避免「弹窗关了、confirm_end 还留着」导致下次
    /// 从命令面板结束会话被误判成二次确认。
    pub(crate) fn close_modal(&mut self, cx: &mut Context<Self>) {
        if matches!(self.modal, Some(ModalKind::EndSession)) {
            self.confirm_end = None;
            self.end_scratch_count = None;
        }
        if matches!(self.modal, Some(ModalKind::ChangesPreview)) {
            self.overlay.preview_dir = None;
        }
        if matches!(self.modal, Some(ModalKind::KnSnapshotAction)) {
            self.overlay.kn_confirm = None;
        }
        self.modal = None;
        cx.notify();
    }
}
