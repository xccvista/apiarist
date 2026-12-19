//! shell 测试。

#![cfg(test)]

/// 无头 UI 测试：真实渲染 rail / 占位页，按 debug selector 点击并断言状态，不截图。
#[cfg(test)]
mod headless_ui_tests {
    use crate::shell::{self, View};
    use gpui::{point, px, Modifiers, MouseButton, TestAppContext};
    use gpui_kit::{div, prelude::*, Context, Render, Window};

    struct Harness {
        view: View,
        needs_input: usize,
        orch_running: usize,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let entity = cx.entity();
            div()
                .flex()
                .size_full()
                .child(shell::rail(
                    self.view,
                    true,
                    shell::RailBadges {
                        needs_input: self.needs_input,
                        inbox_pending: 0,
                        orch_running: self.orch_running,
                    },
                    move |next, _, cx| {
                        entity.update(cx, |this, cx| {
                            this.view = next;
                            cx.notify();
                        });
                    },
                ))
                .child(shell::placeholder(self.view))
        }
    }

    fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
        let bounds = cx.debug_bounds(selector).expect("元素已渲染");
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
    }

    #[gpui::test]
    fn rail_click_switches_view_and_placeholder_matches(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (harness, vcx) = cx.add_window_view(|_, _| Harness {
            view: View::Sessions,
            needs_input: 0,
            orch_running: 0,
        });

        vcx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        assert!(vcx.debug_bounds("rail-industry").is_some());
        assert!(vcx.debug_bounds("view-chat").is_some());

        click(vcx, "rail-industry");
        vcx.update(|_, cx| assert_eq!(harness.read(cx).view, View::Industry));
        assert!(vcx.debug_bounds("view-industry").is_some());

        click(vcx, "rail-chat");
        vcx.update(|_, cx| assert_eq!(harness.read(cx).view, View::Sessions));
        assert!(vcx.debug_bounds("view-chat").is_some());
    }

    #[gpui::test]
    fn every_rail_entry_renders_and_settings_sits_at_bottom(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (_harness, vcx) = cx.add_window_view(|_, _| Harness {
            view: View::Sessions,
            needs_input: 0,
            orch_running: 0,
        });
        vcx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });

        let mut models_bottom = None;
        for v in shell::ALL {
            let selector: &'static str = match v {
                View::Sessions => "rail-chat",
                View::Industry => "rail-industry",
                View::Knowledge => "rail-knowledge",
                View::Orchestration => "rail-orchestration",
                View::Assets => "rail-assets",
                View::Inbox => "rail-inbox",
                View::Archive => "rail-archive",
                View::Audit => "rail-audit",
                View::Capabilities => "rail-capabilities",
                View::Models => "rail-models",
                View::Settings => "rail-settings",
            };
            let bounds = vcx.debug_bounds(selector).expect("rail 入口已渲染");
            if v == View::Models {
                models_bottom = Some(bounds.bottom());
            }
        }
        let settings = vcx.debug_bounds("rail-settings").expect("设置已渲染");
        assert!(settings.bottom() > models_bottom.expect("模型入口已渲染"));
        assert!(settings.bottom() > settings.top());
    }

    #[gpui::test]
    fn rail_badge_only_shows_for_pending_sessions(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (harness, vcx) = cx.add_window_view(|_, _| Harness {
            view: View::Sessions,
            needs_input: 3,
            orch_running: 0,
        });
        vcx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        assert!(vcx.debug_bounds("rail-badge-chat").is_some());

        vcx.update(|_, cx| {
            harness.update(cx, |this, cx| {
                this.needs_input = 0;
                cx.notify();
            });
        });
        vcx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        assert!(vcx.debug_bounds("rail-badge-chat").is_none());
    }

    /// rail「编排」徽标跟着未终态任务数走：0 不挂徽标，大于 0 才挂。
    #[gpui::test]
    fn rail_orchestration_badge_tracks_open_tasks(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (harness, vcx) = cx.add_window_view(|_, _| Harness {
            view: View::Sessions,
            needs_input: 0,
            orch_running: 2,
        });
        vcx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        assert!(vcx.debug_bounds("rail-badge-orchestration").is_some());

        vcx.update(|_, cx| {
            harness.update(cx, |this, cx| {
                this.orch_running = 0;
                cx.notify();
            });
        });
        vcx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        assert!(vcx.debug_bounds("rail-badge-orchestration").is_none());
    }

    /// 只渲染标题栏的宿主：拖动待命标志由**实体**持有（跨帧），不是渲染期临时值。
    struct TitlebarHarness {
        drag: shell::DragArmed,
    }

    impl Render for TitlebarHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(shell::titlebar(
                true,
                shell::TitleStatus {
                    text: "已连接内核",
                    notice: None,
                    compact: false,
                },
                None,
                false,
                &self.drag,
                |_, _| {},
            ))
        }
    }

    /// 回归：窗口拖不动，是因为待命标志每次渲染都新建，
    /// 内核事件一 `notify` 重绘就丢了「已按下」，移动时永远读到 false。
    #[gpui::test]
    fn titlebar_drag_arms_on_press_and_survives_rerender(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let armed = shell::new_drag_armed();
        let (harness, vcx) = cx.add_window_view(|_, _| TitlebarHarness {
            drag: armed.clone(),
        });
        vcx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });

        let bar = vcx.debug_bounds("titlebar").expect("标题栏已渲染");
        let start = bar.center();
        // 先移到标题栏上：按下时的 hover 判定用的是上一次命中测试的结果
        vcx.simulate_mouse_move(start, None, Modifiers::default());
        vcx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        assert!(armed.get(), "按下标题栏后应进入拖动待命");

        // 中间插一次重绘：真机上内核事件一直在 notify，这就是原来丢状态的那一帧
        vcx.update(|_, cx| {
            harness.update(cx, |_, cx| cx.notify());
        });
        vcx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        assert!(armed.get(), "重绘不应丢掉待命状态");

        // 按住左键移动：待命被消费（真机上此处即 start_window_move）
        vcx.simulate_mouse_move(
            start + point(px(6.), px(6.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        assert!(!armed.get(), "按住移动后待命应被消费");

        // 松手后空手划过标题栏，不能把窗口拽走
        vcx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
        vcx.simulate_mouse_move(start + point(px(12.), px(2.)), None, Modifiers::default());
        assert!(!armed.get(), "未按下时移动不应触发窗口移动");
    }
}
