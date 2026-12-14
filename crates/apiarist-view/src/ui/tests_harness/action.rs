//! 交互动作：点击 / 打字 / 按键 / 事件注入。
//!
//! 动作语义只在这里实现一处：将来定位技术换成语义快照或 AT-SPI，用例文本不用改。

use apiarist_core::client::KernelEvent;
use gpui::{point, Bounds, Modifiers, Pixels, Point, ScrollDelta, ScrollEvent};
use serde_json::Value;

use super::window::UiHarness;

impl<'a> UiHarness<'a> {
    /// 空闲执行器并重画一帧（事件处理与渲染都落定后再断言）。
    pub fn park(&mut self) {
        self.vcx.run_until_parked();
        self.redraw();
    }

    /// 只重画一帧。`debug_bounds` 读的是上一帧的登记结果，断言前必须重画。
    pub fn redraw(&mut self) {
        self.vcx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
    }

    /// `debug_bounds` 的签名要 `&'static str`；场景驱动的 selector 来自 JSON，
    /// 只能泄漏成静态。测试进程内泄漏有界，可接受。
    fn static_str(s: &str) -> &'static str {
        Box::leak(s.to_string().into_boxed_str())
    }

    /// 某 selector 当前帧的包围盒；未渲染返回 `None`。先重画再查。
    pub fn bounds_of(&mut self, selector: &str) -> Option<Bounds<Pixels>> {
        self.redraw();
        self.vcx.debug_bounds(Self::static_str(selector))
    }

    /// 某 selector 是否渲染（只关心在不在、不关心位置的断言用它，读起来是意图本身）。
    pub fn try_selector(&mut self, selector: &str) -> Option<Bounds<Pixels>> {
        self.bounds_of(selector)
    }

    /// 断言 `inner` 的盒子完全落在 `outer` 之内（几何包含）。
    ///
    /// gpui 的命中测试尊重裁剪边界：子节点被挤出容器（父链没给 `w_full()` /
    /// `min_w(0)`，flex 子项不肯收缩）后，仍会留下一个「坐标能读到、点却永远不中」
    /// 的幽灵盒子——会话列 `×` 结束按钮曾以这种方式静默失效。只看
    /// 「selector 存在」验不出这类缺陷，必须比盒子。
    pub fn try_contains(&mut self, outer: &str, inner: &str) -> Result<(), String> {
        let out = self
            .bounds_of(outer)
            .ok_or_else(|| format!("容器未渲染：{outer}"))?;
        let ins = self
            .bounds_of(inner)
            .ok_or_else(|| format!("子节点未渲染：{inner}"))?;
        // 不能用 Bounds::contains（右/下边界半开）：等宽子元素（如整行的
        // scope-card 与容器同宽）右下角恰好落在边界外，判定恒 false。
        // 这里要的是「被裁剪就点不到」的几何包含，右/下边界按闭区间算。
        let inside = |p: &Point<Pixels>| {
            p.x >= out.origin.x
                && p.x <= out.origin.x + out.size.width
                && p.y >= out.origin.y
                && p.y <= out.origin.y + out.size.height
        };
        let corners = [
            ins.origin,
            point(ins.origin.x + ins.size.width, ins.origin.y),
            point(ins.origin.x, ins.origin.y + ins.size.height),
            point(
                ins.origin.x + ins.size.width,
                ins.origin.y + ins.size.height,
            ),
        ];
        if corners.iter().all(inside) {
            return Ok(());
        }
        Err(format!(
            "{inner} 盒子 {ins:?} 超出容器 {outer} 盒子 {out:?}（会被裁剪，鼠标点不到）"
        ))
    }

    /// 把 `selector` 滚进 `container` 的视口（注入真实滚轮事件）。
    ///
    /// 长滚动列表里靠后的行**本来就在视口外**，直接点击必然落空——那不是缺陷，
    /// 是用例没滚。先滚到能看见再点，才能把「元素在、点不到」的真缺陷区分出来。
    /// 增量符号跨平台不一致，故先正向试再反向试，换向前回滚到原位。
    pub fn try_scroll_to(&mut self, container: &str, selector: &str) -> Result<(), String> {
        let outer = self
            .bounds_of(container)
            .ok_or_else(|| format!("容器未渲染：{container}"))?;
        if self.try_contains(container, selector).is_ok() {
            return Ok(());
        }
        let at = outer.center();
        const STEP_LINES: f32 = 3.0;
        const MAX_STEPS: usize = 40;
        for sign in [1.0_f32, -1.0_f32] {
            let send = |h: &mut UiHarness<'_>, lines: f32| {
                h.vcx.simulate_event(ScrollEvent {
                    position: at,
                    delta: ScrollDelta::Lines(point(0.0, lines)),
                    ..Default::default()
                });
            };
            for step in 0..MAX_STEPS {
                send(self, sign * STEP_LINES);
                self.park();
                if self.try_contains(container, selector).is_ok() {
                    return Ok(());
                }
                // 回到原位再试另一个方向，避免累积偏移滚过头。
                if step + 1 == MAX_STEPS {
                    for _ in 0..=step {
                        send(self, -sign * STEP_LINES);
                    }
                    self.park();
                }
            }
        }
        Err(format!(
            "滚动 {container} {MAX_STEPS} 格仍无法把 {selector} 带入视口"
        ))
    }

    /// 点击 selector 中心。未渲染即 panic（带 selector 名，方便定位）。
    ///
    /// 先 `simulate_mouse_move` 再按下：gpui 的按下判定复用上一次命中测试的 hover
    /// 结果，直接 click 可能落空（`shell/ui_tests.rs` 的 titlebar 用例同因，
    /// 表现为「按钮在、坐标对、on_click 就是不触发」）。
    pub fn click(&mut self, selector: &str) {
        self.try_click(selector).unwrap_or_else(|e| panic!("{e}"));
    }

    /// [`click`](Self::click) 的不 panic 版本：场景 runner 用它把「点不到」记成
    /// **一步失败**而不是掀掉整个测试进程——一次跑完才能一次看清全部缺陷。
    pub fn try_click(&mut self, selector: &str) -> Result<(), String> {
        let Some(bounds) = self.bounds_of(selector) else {
            return Err(format!("selector 未渲染，点击落空：{selector}"));
        };
        let center = bounds.center();
        self.vcx
            .simulate_mouse_move(center, None, Modifiers::default());
        self.vcx.simulate_click(center, Modifiers::default());
        self.redraw();
        Ok(())
    }

    /// 点击聚焦后逐字键入（走真实按键分发，IME / 自动滚动路径都会经过）。
    pub fn type_text(&mut self, selector: &str, text: &str) {
        self.try_type_text(selector, text)
            .unwrap_or_else(|e| panic!("{e}"));
    }

    /// [`type_text`](Self::type_text) 的不 panic 版本。
    pub fn try_type_text(&mut self, selector: &str, text: &str) -> Result<(), String> {
        self.try_click(selector)?;
        self.vcx.simulate_input(text);
        self.redraw();
        Ok(())
    }

    /// 原样发送合成按键串（gpui 语法，如 `"enter"`、`"shift:enter"`）。
    pub fn press(&mut self, keystrokes: &str) {
        self.vcx.simulate_keystrokes(keystrokes);
        self.redraw();
    }

    /// 注入一条内核事件（同步入队；要等效果就接 `park()`）。
    pub fn emit(&self, ev: KernelEvent) {
        // 测试通道：发送失败只可能是视图已销毁，后续断言会当场抓住。
        let _ = self.tx.send(ev);
    }

    /// 注入 `Ready`（视图应翻转 connected 并拉全量快照）。
    pub fn emit_ready(&self) {
        self.emit(KernelEvent::Ready);
    }

    /// 注入一条内核通知（如 `session/update` 流式增量、`permission/request`）。
    pub fn notify(&self, method: &str, params: Value) {
        self.emit(KernelEvent::Notification {
            method: method.to_string(),
            params,
        });
    }
}
