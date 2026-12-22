//! 主视图的 Render 实现：组装各面板。

use crate::shell;
use crate::ui::*;
use crate::*;

use crate::ui::status::{classify_status, UiState};

impl Render for ApiaristView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.sess_list.sync_draft) {
            self.restore_draft(&self.selected.clone().unwrap_or_default(), window, cx);
        }
        // 彩色状态条：按关键字分类，Offline/Quota/Conflict 给出可操作提示
        let ui_state = classify_status(&self.status);
        let (bar_color, hint) = match ui_state {
            UiState::Offline => (DANGER, "连接断开，请重连"),
            UiState::Quota => (WARN, "配额不足，请切换模型"),
            UiState::Conflict => (WARN, "存在冲突，请去收件箱处理"),
            UiState::Error => (DANGER, "出错了，请查看详情"),
            UiState::Loading => (ACCENT, "加载中…"),
            UiState::Pending => (WARN, "等待中…"),
            UiState::Closed => (MUTED, "已关闭"),
            UiState::Empty => (MUTED, "暂无内容"),
            UiState::Info => (MUTED, ""),
        };
        let bar_text = if hint.is_empty() {
            self.status.clone()
        } else {
            format!("{} · {}", self.status, hint)
        };
        // 渲染期拿到自身实体句柄，供 rail / 按钮回调用（GPUI 的 on_click 只给 &mut App）
        let view = cx.entity().clone();
        let mut status_bar = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .h(px(26.))
            .flex_shrink_0()
            .overflow_x_hidden()
            .px_3()
            .py_1()
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(BORDER))
            .text_xs()
            .text_color(rgb(bar_color))
            .child(SharedString::from(bar_text));
        if !self.connected {
            let v = view.clone();
            status_bar = status_bar.child(
                div()
                    .id("status-reconnect")
                    .debug_selector(|| "status-reconnect".to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(DANGER))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(DANGER))
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &v, |this, cx| {
                            this.notice = Some("正在重新连接…".into());
                            this.catch_up_events(cx);
                            cx.notify();
                        });
                    })
                    .child("重新连接"),
            );
        }
        if ui_state == UiState::Quota {
            let v = view.clone();
            status_bar = status_bar.child(
                div()
                    .id("status-switch-model")
                    .debug_selector(|| "status-switch-model".to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(WARN))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(WARN))
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &v, |this, cx| {
                            this.cycle_model(cx);
                            this.notice = Some("已切换模型".into());
                            cx.notify();
                        });
                    })
                    .child("切换模型"),
            );
        }
        // 「内核状态」入口收进状态条右侧，作为条内元素。
        //
        // 此前它是状态条的**兄弟节点**：状态条底色只铺到文字宽度，右侧露出根背景的纯白，
        // 视觉上像一块白板压在页头/弹窗遮罩上；同时状态文案在标题栏里又重复了一遍。
        if self.connected {
            let v = view.clone();
            status_bar = status_bar.child(div().flex_1().min_w(px(0.))).child(
                div()
                    .id("kernel-info-open")
                    .debug_selector(|| "kernel-info-open".to_string())
                    .flex_shrink_0()
                    .px_2()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &v, |this, cx| {
                            this.kernel_info_open = true;
                            cx.notify();
                        });
                    })
                    .child("内核状态"),
            );
        }
        let project = self
            .projects
            .iter()
            .find(|p| p.id == self.active_project)
            .map(|p| shell::ProjectCapsule {
                industry: p.industry.as_deref(),
                name: p.name.as_str(),
                industry_rev: p.industry_rev,
            });
        // B2：项目胶囊是「切换项目」的唯一常驻入口（原型把资产库也收在它后面）。
        let pill_view = view.clone();
        let titlebar = shell::titlebar(
            self.connected,
            shell::TitleStatus {
                text: &self.status,
                notice: self.notice.as_deref(),
                compact: shell::bottom_nav_at(self.viewport_w),
            },
            project,
            window.is_maximized(),
            &self.titlebar_drag,
            move |_, cx| {
                AppContext::update_entity(cx, &pill_view, |this, cx| {
                    this.overlay.nav_more_open = false;
                    this.modal = Some(ModalKind::ProjectSwitch);
                    cx.notify();
                });
            },
        );
        // 内核停机遮罩：connected=false 时全屏面板（原型 2201–2206），提供「重新启动内核」。
        // 说明两句照原型：父子绑定（Job Object）与「数据已落库、可无损续接」——不写死 schema 版本。
        let kernel_overlay =
            if !self.connected {
                let v = view.clone();
                let restarting = self.overlay.kernel_restarting;
                Some(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .bg(rgb(PANEL))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .child(div().text_lg().text_color(rgb(TEXT)).child(if restarting {
                            "正在启动内核…"
                        } else {
                            "内核已停机"
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_1()
                                .child(div().text_xs().text_color(rgb(MUTED)).child(
                                    "视图与内核父子绑定（Job Object）：关闭视图即结束内核。",
                                ))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(MUTED))
                                        .child("数据已落库，重新启动后可无损续接。"),
                                ),
                        )
                        .child(
                            div()
                                .id("restart-kernel")
                                .debug_selector(|| "restart-kernel".to_string())
                                .px_4()
                                .py_2()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(ACCENT))
                                .cursor_pointer()
                                .text_sm()
                                .text_color(rgb(if restarting { MUTED } else { ACCENT }))
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &v, |this, cx| {
                                        this.restart_kernel(cx);
                                    });
                                })
                                .child(if restarting {
                                    "连接中…"
                                } else {
                                    "重新启动内核"
                                }),
                        )
                        .into_any(),
                )
            } else {
                None
            };
        let compact = shell::bottom_nav_at(self.viewport_w);
        let rail = self.render_navigation(&view, compact);
        // 授权面板固定在窗口级：不放进任何 tab 内容区 / 滚动容器
        let permission_layer = permission_panel::render(&view, &self.permissions);
        let body = if self.pages.active_file_asset(&self.active_project).is_some() {
            self.render_page_file_body(&view)
        } else if self.view == shell::View::Sessions {
            self.render_sessions(&view, cx)
        } else if self.view == shell::View::Orchestration {
            self.render_orchestration(&view, cx)
        } else if self.view == shell::View::Assets {
            self.render_assets(&view, cx)
        } else if self.view == shell::View::Knowledge {
            self.render_knowledge(&view, cx)
        } else if self.view == shell::View::Industry {
            self.render_industry(&view, cx)
        } else if self.view == shell::View::Inbox {
            self.render_inbox(&view, cx)
        } else if self.view == shell::View::Audit {
            self.render_audit(&view, cx)
        } else if self.view == shell::View::Capabilities {
            self.render_capabilities(&view, cx)
        } else if self.view == shell::View::Settings {
            self.render_settings(window, &view, cx)
        } else if self.view == shell::View::Models {
            self.render_models(&view, cx)
        } else if self.view == shell::View::Archive {
            self.render_archive(&view, cx)
        } else {
            shell::placeholder(self.view)
        };
        // 视图根容器统一挂 `view-{key}` selector：无头测试靠它判定「点了 rail-X，出现的是不是 X」。
        // 外层 flex 属性与它原本的父容器（rail 所在那一行）逐字一致，几何不变，只为寻址多包一层。
        let view_key = self.view.key().to_string();
        let body = div()
            .id(format!("view-{view_key}"))
            .debug_selector(move || format!("view-{}", view_key.as_str()))
            .flex()
            .flex_row()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .overflow_hidden()
            .child(body);

        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .child(titlebar)
            .child(self.render_page_bar(&view))
            .child(status_bar)
            .child(permission_layer)
            .child({
                let area = div().flex().flex_1().min_h(px(0.)).overflow_hidden();
                if compact {
                    area.flex_col().child(body).child(rail)
                } else {
                    area.flex_row().child(rail).child(body)
                }
            });
        root = root.child(self.render_palette(&view));
        root = root.child(self.render_modal(&view));
        if let Some(overlay) = kernel_overlay {
            root = root.child(overlay);
        }
        root = root.child(self.render_kernel_overlay(&view));
        root
    }
}
