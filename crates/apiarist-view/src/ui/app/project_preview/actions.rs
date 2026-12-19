//! 原生预览的动作：后台分析、勾选复核、跳过与迟到隔离。

use apiarist_core::logging::LogErr;
use apiarist_core::project_preview::{Preview, Source};

use crate::ui::*;

impl ApiaristView {
    /// 读取根目录与文件清单，交给后台做只读分析；旧预览立即作废。
    pub(crate) fn start_project_preview(&mut self, cx: &mut Context<Self>) {
        let root_text = self.preview.root.read(cx).value().trim().to_string();
        let files: Vec<String> = self
            .preview
            .files
            .read(cx)
            .value()
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        if root_text.is_empty() {
            self.preview.flow.fail("请先填写项目根目录的绝对路径");
            cx.notify();
            return;
        }
        if files.is_empty() && !self.preview.include_history {
            self.preview
                .flow
                .fail("请至少列出一个要读取的文件（每行一个相对路径）");
            cx.notify();
            return;
        }
        self.preview.flow.begin();
        let ticket = self.preview.flow.ticket();
        let root = std::path::PathBuf::from(root_text);
        let include_history = self.preview.include_history;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    Preview::analyze_scope(&root, &files, include_history)
                        .map_err(|e| e.to_string())
                })
                .await;
            this.update(cx, |this, cx| {
                this.apply_preview_analyzed(ticket, result, cx)
            })
            .ignore_with_log("预览分析返回时窗口已关闭");
        })
        .detach();
        cx.notify();
    }

    /// 应用一次分析结果；代号已过期（跳过、切项目、重新分析）则忽略。
    pub(crate) fn apply_preview_analyzed(
        &mut self,
        ticket: u64,
        result: Result<Preview, String>,
        cx: &mut Context<Self>,
    ) {
        if self.preview.flow.apply_analyzed(ticket, result) {
            cx.notify();
        }
    }

    pub(crate) fn toggle_preview_item(&mut self, index: usize, cx: &mut Context<Self>) {
        self.preview.flow.toggle(index);
        cx.notify();
    }

    /// 切换“包含 Git 历史”范围；范围变化使旧预览失效，避免拿旧快照做新范围操作。
    pub(crate) fn toggle_preview_history(&mut self, cx: &mut Context<Self>) {
        self.preview.include_history = !self.preview.include_history;
        self.preview.flow.reset();
        cx.notify();
    }

    pub(crate) fn toggle_preview_history_item(&mut self, index: usize, cx: &mut Context<Self>) {
        self.preview.flow.toggle_history(index);
        cx.notify();
    }

    /// 以勾选项为本次授权的全部范围，交给后台复核；没有勾选项时留在原阶段。
    pub(crate) fn recheck_preview_selected(&mut self, cx: &mut Context<Self>) {
        if self.preview.flow.selection_empty() {
            self.preview.flow.hint = "请至少勾选一项，或点「跳过」".into();
            cx.notify();
            return;
        }
        let Some((ticket, preview, ids)) = self.preview.flow.take_for_recheck() else {
            cx.notify();
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    // 当前授权就是用户刚勾选的清单；接入项目级来源权限后再收紧。
                    preview
                        .recheck(&ids, |_, _| true)
                        .map_err(|e| e.to_string())
                })
                .await;
            this.update(cx, |this, cx| {
                this.apply_preview_rechecked(ticket, result, cx)
            })
            .ignore_with_log("预览复核返回时窗口已关闭");
        })
        .detach();
        cx.notify();
    }

    /// 应用一次复核结果；代号已过期则忽略。
    pub(crate) fn apply_preview_rechecked(
        &mut self,
        ticket: u64,
        result: Result<Vec<Source>, String>,
        cx: &mut Context<Self>,
    ) {
        if self.preview.flow.apply_rechecked(ticket, result) {
            cx.notify();
        }
    }

    /// 跳过或取消当前预览；在途分析/复核回包作废。
    pub(crate) fn skip_project_preview(&mut self, cx: &mut Context<Self>) {
        self.preview.flow.skip();
        cx.notify();
    }

    /// 从行业页切到别的视图时丢弃预览；不在行业页时调用无副作用。
    pub(crate) fn leave_preview_for(&mut self, next: shell::View) {
        if self.view == shell::View::Industry && next != shell::View::Industry {
            self.preview.flow.reset();
            self.preview.pending.reset();
        }
    }
}
