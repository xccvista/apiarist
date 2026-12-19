//! 内核生命周期：重启 / 关闭内核与内核浮层。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::json;

use crate::ui::*;

impl ApiaristView {
    /// 重新启动内核：在 spawn 中调用 ensure_kernel()，提示结果。
    /// 遮罩消失由事件循环的 Ready/Reconnected 事件驱动（connected=true）。
    pub(crate) fn restart_kernel(&mut self, cx: &mut Context<Self>) {
        // 重启期间按钮改「连接中…」，重复点击不重复拉起内核。
        if self.overlay.kernel_restarting {
            return;
        }
        self.overlay.kernel_restarting = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let r = apiarist_core::client::ensure_kernel();
            this.update(cx, |this, cx| {
                this.overlay.kernel_restarting = false;
                match r {
                    Ok(_) => this.notice = Some("内核已启动".into()),
                    Err(e) => this.notice = Some(format!("启动失败：{e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // -- 文档 tab ------------------------------------------------------------

    /// 内核浮层「优雅停机」：kernel/shutdown 先落盘再退出（FR-SHELL-05）。
    pub(crate) fn shutdown_kernel(&mut self, cx: &mut Context<Self>) {
        if !self.kernel_shutdown_confirm {
            self.kernel_shutdown_confirm = true;
            self.status = "再点一次「确认停机」：内核会先落盘未提交事件，再停止调度".to_string();
            cx.notify();
            return;
        }
        self.kernel_shutdown_confirm = false;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call("kernel/shutdown", json!({})).await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.intake.reset();
                    this.connected = false;
                    this.status = "已请求内核优雅停机".to_string();
                    cx.notify();
                }
                Err(e) => {
                    this.status = format!("停机请求失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 渲染内核状态浮层（纯视图；点击 titlebar 内核状态点打开，关闭后不持久化）。
    pub(crate) fn render_kernel_overlay(&mut self, view: &Entity<Self>) -> AnyElement {
        if !self.kernel_info_open {
            return div().into_any();
        }
        let endpoint = if self.current_endpoint.is_empty() {
            "未知".to_string()
        } else {
            self.current_endpoint.clone()
        };
        let secs = self.started_at.elapsed().as_secs();
        let runtime = format!("{} 分 {} 秒", secs / 60, secs % 60);
        // 直接取 paths 单点（ADR 0023）：便携模式没有 APIARIST_DATA_DIR 环境变量，
        // 旧的环境变量读法在便携模式下会显示「未知」与拼错的路径。
        let data_dir = apiarist_core::paths::data_dir();
        let db_path = apiarist_core::paths::db_path();
        let v = view.clone();
        let shutdown_view = view.clone();
        let shutdown_confirm = self.kernel_shutdown_confirm;
        div()
            .id("kernel-info-overlay")
            .debug_selector(|| "kernel-info-overlay".to_string())
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().text_color(rgb(TEXT)).child("内核状态"))
                    .child(
                        div()
                            .id("kernel-info-close")
                            .debug_selector(|| "kernel-info-close".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .cursor_pointer()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &v, |this, cx| {
                                    this.kernel_info_open = false;
                                    cx.notify();
                                });
                            })
                            .child("关闭"),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .child(format!("端点地址：{endpoint}")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .child(format!("运行时长：{runtime}")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .child(format!("数据目录：{}", data_dir.display())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .child(format!("状态库路径：{}", db_path.display())),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("kernel-shutdown")
                            .debug_selector(|| "kernel-shutdown".to_string())
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(if shutdown_confirm { ACCENT } else { BORDER }))
                            .text_xs()
                            .text_color(rgb(if shutdown_confirm { ACCENT } else { MUTED }))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &shutdown_view, |this, cx| {
                                    this.shutdown_kernel(cx);
                                });
                            })
                            .child(SharedString::from(if shutdown_confirm {
                                "确认停机"
                            } else {
                                "优雅停机"
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from("先落盘未提交事件，再停止调度")),
                    ),
            )
            .into_any()
    }
}
