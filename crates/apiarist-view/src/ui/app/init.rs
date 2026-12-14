//! 视图构造入口。

use apiarist_core::client::{KernelClient, KernelEvent};
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::ui::*;
use crate::view_state;

use super::init_events::init_subscriptions;
use super::init_inputs::init_inputs;
use super::init_state::build_state;
use super::init_task::init_event_task;

impl ApiaristView {
    /// `client` 收 trait 对象而不是具体的 `EventClient`：无头测试要能塞内存假实现，
    /// 而不必为测试起一个真内核（见 `ui/tests_real_view.rs`）。
    pub(crate) fn new(
        client: Arc<dyn KernelClient + Send + Sync>,
        events: mpsc::UnboundedReceiver<KernelEvent>,
        restore: Option<view_state::ViewState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let inputs = init_inputs(window, cx);
        let subscriptions = init_subscriptions(
            cx,
            window,
            &inputs.input_state,
            &inputs.search_state,
            &inputs.rename_name,
        );
        let event_task = init_event_task(events, cx);
        build_state(
            client,
            window,
            cx,
            inputs,
            restore,
            subscriptions,
            event_task,
        )
    }
}
