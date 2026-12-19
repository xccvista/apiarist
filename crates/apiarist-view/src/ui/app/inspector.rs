//! 动作方法：inspector（第 1/1 片）。

use crate::ui::*;

impl ApiaristView {
    /// 治理面板（检查器）显隐开关（#29）。只翻转**用户意图**位并落盘（#119），
    /// 窄屏自动收起仍由 [`Self::inspector_visible`] 判定，两者互不覆盖。
    pub(crate) fn toggle_inspector_panel(&mut self, cx: &mut Context<Self>) {
        self.overlay.insp_collapsed = !self.overlay.insp_collapsed;
        self.status = if self.overlay.insp_collapsed {
            "检查器已隐藏，点右侧窄条上的「«」可恢复".into()
        } else {
            "检查器已显示".into()
        };
        self.persist_view_state();
        cx.notify();
    }

    /// 会话列显隐开关（#12，原型 2870 头部 `#hamburger` 的 `toggle-sesscol`）。
    /// 折叠后由一条窄条上的展开按钮恢复，保证不会把自己锁死在「看不见会话列表」的状态。
    pub(crate) fn toggle_session_column(&mut self, cx: &mut Context<Self>) {
        if crate::shell::auto_fold_sessions(self.viewport_w) {
            self.overlay.narrow_sessions_open = !self.overlay.narrow_sessions_open;
            cx.notify();
            return;
        }
        self.overlay.sess_col_collapsed = !self.overlay.sess_col_collapsed;
        self.status = if self.overlay.sess_col_collapsed {
            "会话列表已隐藏，点左侧窄条上的「»」可恢复".into()
        } else {
            "会话列表已显示".into()
        };
        self.persist_view_state();
        cx.notify();
    }

    /// 记录一次 tab 激活：移到最前（最近激活优先），并落盘。
    pub(crate) fn touch_tab(&mut self, id: &str) {
        self.tabs.retain(|t| t != id);
        self.tabs.insert(0, id.to_string());
        self.persist_view_state();
    }

    // -- 会话 ---------------------------------------------------------------

    /// 可选中文本：句柄按**稳定 key** 复用。
    ///
    /// key 变了就是另一条消息，句柄必须跟着换——按下标复用会让选区落到别的消息上。
    /// 这里不再抢焦点：Ctrl+C 由全局拦截器接管，抢焦点反而会把输入框的焦点弄丢。
    ///
    /// fallback（`TextSelectionHandle::new` 的第一个参数）**故意留空**：
    /// 它是「投影还不可用时复制的内容」，填成全文会让 render 阶段读到
    /// 整条消息（提示条显示 277 字、实际只选 31 字），填成空串最安全——
    /// 宁可不复制，也不能复制错的东西。
    ///
    /// `order` 是这条内容在**文档流**里的位置：gpui-base 复制跨消息选区时，
    /// 各段按 `document_order` 排序后用 `\n` 拼接。不给 order 的话所有段都是
    /// 默认的 0，排序键全同 → 稳定排序退化成 HashMap 迭代序 → **拼接顺序
    /// 每进程都不一样**（实测 6 次启动里 3 次「用户在前」、3 次「助手在前」）。
    /// 按消息在列表中的位置编号，顺序才是稳定的「先上后下」。
    pub(crate) fn selectable(
        &mut self,
        id: String,
        text: String,
        order: u64,
        cx: &mut Context<Self>,
    ) -> base::SelectableText {
        self.live_text_keys.push(id.clone());
        let handle = self
            .text_handles
            .entry(id.clone())
            .or_insert_with(|| base::TextSelectionHandle::new(String::new(), cx))
            .clone();
        base::SelectableText::with_handle(id, handle, text).document_order(order)
    }
}
