//! 键盘拦截、窗口几何与输入框事件订阅。

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};

use crate::ui::*;
use crate::{palette, rect_from_bounds, should_ignore_key};

pub(crate) fn init_subscriptions(
    cx: &mut Context<ApiaristView>,
    window: &mut Window,
    input_state: &Entity<TextareaState>,
    search_state: &Entity<InputState>,
    rename_name: &Entity<InputState>,
) -> Vec<Subscription> {
    // 选区复制：拦在 action 分发**之前**，焦点在输入框时也能复制消息里选中的文字。
    //
    // 为什么必须自己拦一层：gpui-base 的 Root 在 "Root" 上下文绑了 ctrl-c → Copy，
    // 但输入框在 "Input" 上下文绑了同一个 action，而 `InputBaseState::copy` 在空选区时
    // 直接 return 且**不传播**，Root 的复制逻辑永远轮不到。`intercept_keystrokes` 在
    // action 分发之前触发，这里先把选区写进剪贴板再 `stop_propagation` 掐断后续分发：
    // 既不用抢输入框的焦点，也不依赖焦点落在哪。
    let weak_view_palette = cx.weak_entity();
    let palette_interceptor = cx.intercept_keystrokes(move |event, window, cx| {
        if should_ignore_key(event) {
            return;
        }
        let ks = &event.keystroke;
        let is_ctrl_k = ks.key.eq_ignore_ascii_case("k")
            && !ks.modifiers.alt
            && !ks.modifiers.shift
            && if cfg!(target_os = "macos") {
                ks.modifiers.platform
            } else {
                ks.modifiers.control
            };
        if is_ctrl_k {
            let _ = weak_view_palette.update(cx, |this, cx| {
                this.palette.open = !this.palette.open;
                this.palette.query.clear();
                this.palette.selected = 0;
                cx.notify();
            });
            cx.stop_propagation();
            return;
        }
        let is_ctrl_n = ks.key.eq_ignore_ascii_case("n")
            && !ks.modifiers.alt
            && !ks.modifiers.shift
            && if cfg!(target_os = "macos") {
                ks.modifiers.platform
            } else {
                ks.modifiers.control
            };
        if is_ctrl_n {
            let _ = weak_view_palette.update(cx, |this, cx| {
                this.open_new_session_modal(cx);
            });
            cx.stop_propagation();
            return;
        }
        if weak_view_palette
            .update(cx, |this, cx| this.page_handle_save_event(event, cx))
            .unwrap_or(false)
        {
            cx.stop_propagation();
            return;
        }
        // Esc 逐层关闭（#106）：原型 5726–5732 的顺序是 **斜杠 > 面板 > modal**。
        // 三层判定收在这一个拦截器里做——多个拦截器之间的触发顺序不是可依赖的语义，
        // 分散处理会退化成「谁先注册谁吃键」。
        if ks.key.eq_ignore_ascii_case("escape") {
            let layer = weak_view_palette
                .read_with(cx, |v, _| {
                    esc_layer(v.slash_open, v.palette.open, v.modal.is_some())
                })
                .unwrap_or(None);
            let Some(layer) = layer else {
                // 没有可关的浮层：放行给 gpui 的下层处理
                return;
            };
            let _ = weak_view_palette.update(cx, |this, cx| match layer {
                EscLayer::Slash => {
                    this.slash_open = false;
                    cx.notify();
                }
                EscLayer::Palette => {
                    this.palette.open = false;
                    cx.notify();
                }
                EscLayer::Modal => this.close_modal(cx),
            });
            cx.stop_propagation();
            return;
        }
        let open = weak_view_palette
            .read_with(cx, |v, _| v.palette.open)
            .unwrap_or(false);
        if !open {
            return;
        }
        let key = ks.key.as_str();
        let is_backspace = key.eq_ignore_ascii_case("backspace");
        let is_arrow_down = key.eq_ignore_ascii_case("down");
        let is_arrow_up = key.eq_ignore_ascii_case("up");
        let is_enter = key.eq_ignore_ascii_case("enter");
        let is_printable = !ks.modifiers.control
            && !ks.modifiers.alt
            && !ks.modifiers.shift
            && key.chars().count() == 1
            && key.chars().next().map(|c| !c.is_control()).unwrap_or(false);
        if !is_backspace && !is_arrow_down && !is_arrow_up && !is_enter && !is_printable {
            return;
        }
        let _ = weak_view_palette.update(cx, |this, cx| {
            if is_enter {
                let all = this.palette_items();
                let items = palette::filter_items(&this.palette.query, &all);
                if let Some(item) = items.get(this.palette.selected) {
                    let action = item.action.clone();
                    let done = this.run_palette_action(action, window, cx);
                    if done {
                        this.palette.open = false;
                    }
                }
            } else if is_arrow_down {
                let all = this.palette_items();
                let n = palette::filter_items(&this.palette.query, &all).len();
                if n > 0 {
                    this.palette.selected = (this.palette.selected + 1) % n;
                }
            } else if is_arrow_up {
                let all = this.palette_items();
                let n = palette::filter_items(&this.palette.query, &all).len();
                if n > 0 {
                    this.palette.selected = (this.palette.selected + n - 1) % n;
                }
            } else if is_backspace {
                this.palette.query.pop();
                this.palette.selected = 0;
            } else {
                this.palette.query.push_str(key);
                this.palette.selected = 0;
            }
            cx.notify();
        });
        cx.stop_propagation();
    });

    let weak_view = cx.weak_entity();
    let copy_interceptor = cx.intercept_keystrokes(move |event, window, cx| {
        if should_ignore_key(event) {
            return;
        }
        let ks = &event.keystroke;
        let is_copy = ks.key.eq_ignore_ascii_case("c")
            && !ks.modifiers.alt
            && !ks.modifiers.shift
            && if cfg!(target_os = "macos") {
                ks.modifiers.platform
            } else {
                ks.modifiers.control
            };
        if !is_copy {
            return;
        }
        let live = base::TextSelection::selected_text(window, cx);
        let live = live.trim().to_string();
        // 投影刚好被快照变更清空时 live 会是空的（fallback 留空，见 selectable()）。
        // 这时退回探针在上一帧 paint 记下的那份：那正是屏幕上高亮着的内容，
        // 复制它才符合用户看到的画面。
        let text = if live.is_empty() {
            weak_view
                .read_with(cx, |v, _| v.selection.borrow().text.trim().to_string())
                .unwrap_or_default()
        } else {
            live
        };
        if text.is_empty() {
            // 没有窗口级选区：放行，交给输入框自己处理（复制输入框里选中的文字）。
            return;
        }
        let _ = weak_view.update(cx, |this, cx| {
            this.copy_to_clipboard(text, cx);
        });
        cx.stop_propagation();
    });

    // 窗口移动 / 缩放：同步主窗口几何并落盘（R9/R12 共用同一份视图态）
    let bounds_subscription = cx.observe_window_bounds(window, |this, window, cx| {
        let bounds = window.bounds();
        let width = f32::from(bounds.size.width);
        this.resize_navigation(width, cx);
        let rect = rect_from_bounds(bounds);
        if rect.is_some() && rect != this.window_rect {
            this.window_rect = rect;
            this.persist_view_state();
        }
    });
    // 退出前（关窗释放视图）再落一次盘，补上最后一次未触发的几何/切换
    let release_subscription = cx.on_release(|this, _cx| this.persist_view_state());

    let weak_view_slash_menu = cx.weak_entity();
    let slash_interceptor = cx.intercept_keystrokes(move |event, window, cx| {
        if should_ignore_key(event) {
            return;
        }
        // 面板或 modal 在上时，方向键与 Tab 归它们，斜杠菜单不能抢键（#106 同组判定）。
        let owned = weak_view_slash_menu
            .read_with(cx, |v, _| {
                slash_keys_owned(v.slash_open, v.palette.open, v.modal.is_some())
            })
            .unwrap_or(false);
        if !owned {
            return;
        }
        let ks = &event.keystroke;
        // Esc 不在这里处理：统一交给上面的分层判定，避免两层重复吃键。
        let step = if ks.key.eq_ignore_ascii_case("up") {
            Some(-1)
        } else if ks.key.eq_ignore_ascii_case("down") {
            Some(1)
        } else {
            None
        };
        if let Some(step) = step {
            let _ = weak_view_slash_menu.update(cx, |this, cx| {
                this.slash_move(step);
                cx.notify();
            });
            cx.stop_propagation();
            return;
        }
        // Tab 确认（#108）：与 Enter 共用 `pick_slash`。
        if ks.key.eq_ignore_ascii_case("tab") {
            let _ = weak_view_slash_menu.update(cx, |this, cx| {
                this.pick_slash(window, cx);
            });
            cx.stop_propagation();
        }
    });

    // 订阅输入框事件：Enter 直接发送
    let _subscriptions = vec![
        palette_interceptor,
        slash_interceptor,
        copy_interceptor,
        bounds_subscription,
        release_subscription,
        cx.subscribe_in(
            input_state,
            window,
            move |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { secondary, shift } => {
                    if !*secondary && !*shift {
                        // 合成期 Enter 归输入法，判据见 `composer_ime` 模块文档。
                        if ime_composing(&this.input_state, window, cx) {
                            return;
                        }
                        if this.slash_open {
                            // Enter 确认（#107）：与原型 `pickSlash`（5022–5028）一致——
                            // 只把 `/slug ` 写回输入框，不代发「发送」。
                            this.pick_slash(window, cx);
                            return;
                        }
                        let text = this.input_state.read(cx).value().to_string();
                        if text.trim().is_empty() {
                            return;
                        }
                        let Some(session_id) = this.selected.clone() else {
                            return;
                        };
                        this.do_send(session_id, text, window, cx);
                    }
                }
                InputEvent::Change => {
                    let text = this.input_state.read(cx).value().to_string();
                    this.refresh_slash_menu(&text, cx);
                }
                _ => {}
            },
        ),
        // 搜索框只影响会话列的渲染，输入即重绘
        cx.subscribe_in(search_state, window, |_, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }),
        cx.subscribe_in(rename_name, window, |this, _, ev: &InputEvent, _, cx| {
            if let InputEvent::PressEnter { secondary, shift } = ev {
                if !*secondary && !*shift {
                    this.submit_rename_session(cx);
                }
            }
        }),
    ];

    _subscriptions
}
