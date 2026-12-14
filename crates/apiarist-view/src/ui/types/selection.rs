//! 窗口级选区探针：在 paint 阶段读取精确投影。

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::*;

use crate::ApiaristView;

// ---------------------------------------------------------------------------
// 选区探针
// ---------------------------------------------------------------------------

/// 窗口级选区的快照：探针在 **paint 阶段**读到的精确投影。
#[derive(Default)]
pub(crate) struct SelectionState {
    /// 选中的原文（多段参与时按文档顺序拼接）
    pub(crate) text: String,
    /// 选区字数（去掉首尾空白后的字符数，与 Ctrl+C 复制到的一致）
    pub(crate) chars: usize,
}

/// 选区探针：挂在消息区之后，**等所有正文画完之后**读一次窗口级选区。
///
/// 为什么需要它：gpui-base 的精确投影只在 **paint 阶段**由 `update_runs` 写入，
/// 而快照一变就被 `set_snapshot_quietly` 清成 `None`——此时
/// `TextSelection::selected_text` 命中的是 fallback（整条消息全文）。
/// render 阶段永远赶不上这一拍（render 在 paint 之前），所以提示条只能吃
/// 探针在 paint 末尾记下的这份，顺带也修掉了「显示 277 字、实际只选 31 字」。
///
/// 探针必须排在所有可选正文**之后**：GPUI 按子元素顺序绘制，
/// 只有这样读到的才是当帧刚写下的投影。
pub(crate) struct SelectionProbe {
    /// 与视图共享的选区快照
    pub(crate) state: Rc<RefCell<SelectionState>>,
    /// 视图弱引用：选区变化时通知重绘提示条
    pub(crate) view: WeakEntity<ApiaristView>,
}

impl IntoElement for SelectionProbe {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for SelectionProbe {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        // 到这里，本帧所有可选正文都已经画完，投影是当帧最新的。
        let selected = base::TextSelection::selected_text(window, cx);
        {
            let mut slot = self.state.borrow_mut();
            if slot.text == selected {
                return;
            }
            slot.text = selected;
            // 与 Ctrl+C 复制到的一致：都去掉首尾空白。
            slot.chars = slot.text.trim().chars().count();
        }
        // 回填完成后要通知视图重绘提示条，但**不能在这里直接更新视图**：
        // `Entity::update` 会立刻 `flush_effects`，把 gpui-base 排在 prepaint
        // 阶段的「选区收尾」提前到 paint 中途执行——那时参与者还没重新登记，
        // 会被误判成失效 participant，锚点所在的整条选区被清掉。
        // 延到 effect 阶段（帧画完之后）再通知，既不打断绘制，投影也仍是当帧的。
        let view = self.view.clone();
        cx.defer(move |cx| {
            let _ = view.update(cx, |_, cx| cx.notify());
        });
    }
}
