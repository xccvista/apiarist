//! 建窗夹具：数据目录隔离 + 真实 `ApiaristView` 构造 + 视图态写盘关闭。

use std::sync::Arc;

use apiarist_core::client::{KernelClient, KernelEvent};
use gpui::{Entity, TestAppContext, VisualTestContext};
use tokio::sync::mpsc::UnboundedSender;

use super::scene::{FakeKernel, Scene};
use crate::ui::ApiaristView;

/// 一个已建好的真实 `ApiaristView` + 驱动它的测试上下文。
///
/// `vcx` 借自 `TestAppContext`，所以夹具必须在用例内创建、用例结束随上下文销毁。
pub(crate) struct UiHarness<'a> {
    pub view: Entity<ApiaristView>,
    pub vcx: &'a mut VisualTestContext,
    pub fake: Arc<FakeKernel>,
    pub(crate) tx: UnboundedSender<KernelEvent>,
}

impl<'a> UiHarness<'a> {
    /// 用给定场景建真实视图。
    ///
    /// 数据目录隔离：`APIARIST_DATA_DIR` 指向**按进程 id 命名**的共享临时目录。
    /// 所有用例写同一个值，进程级 env 因此没有竞态（各写各目录的版本会互抢）；
    /// 视图态写盘另由 `view_state_writable = false` 关闭，双保险。
    pub(crate) fn open(cx: &'a mut TestAppContext, scene: Scene) -> UiHarness<'a> {
        isolate_data_dir();
        let fake = scene.fake.clone();
        let client: Arc<dyn KernelClient + Send + Sync> = scene.client.clone();
        let tx = scene.tx.clone();
        let rx = scene.into_rx();
        cx.update(gpui_kit::init);
        let (view, vcx) =
            cx.add_window_view(move |window, cx| ApiaristView::new(client, rx, None, window, cx));
        // 构造后立即关盘：`observe_window_bounds` / `on_release` / 各交互路径都会
        // 走 `persist_view_state`，关掉后测试永远不碰数据目录。
        vcx.update(|_, cx| {
            view.update(cx, |v, _| v.view_state_writable = false);
        });
        UiHarness {
            view,
            vcx,
            fake,
            tx,
        }
    }
}

/// 进程级数据目录隔离（测试代码，`expect` 允许）。
///
/// `APIARIST_VIEW_START` 决定初始视图（`init_state.rs`），不摘掉会让用例随宿主环境漂移。
fn isolate_data_dir() {
    let dir = std::env::temp_dir().join(format!("apiarist-ui-harness-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("临时数据目录必须可创建");
    std::env::set_var("APIARIST_DATA_DIR", &dir);
    std::env::remove_var("APIARIST_VIEW_START");
}
