#![cfg_attr(windows, windows_subsystem = "windows")]

//! apiarist-view —— L3 原生视图（GPUI Kit 0.9.0）。
//!
//! - **独立进程**：与内核之间走**同一条** loopback WebSocket / JSON-RPC 通道，
//!   与 CLI **共用同一套协议与同一个客户端实现**（ADR 0003「ACP 单通道」）。
//! - **GPUI 类型不进入 L1**：内核只认 JSON，不认任何界面类型（ADR 0005 的 trait 边界）。
//! - **内核随视图启停**：启动时把 `apiarist.exe serve` 作为**无控制台的直接子进程**拉起，
//!   用 Windows Job Object 做生命周期硬绑定；关窗（含被强杀）时内核一并结束。
//!   复用外部手动 `apiarist serve` 时不接管其生命周期。
//! - **GUI 自身无控制台**：`windows_subsystem = "windows"`，启动失败改用弹框提示。
//!
//! 视图能力：会话列表 + 历史 + 流式回复 + 输入发送 + **工具进度与授权确认面板**。
//! 授权裁定只是输入事件，内核不信任视图：真正的路径门控与跨会话硬拒绝在
//! `apiarist-core::tools` 里强制（ADR 0004 D4）。决策收件箱、diff 视图属后续能力。

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]
// 生产代码零 panic 的编译器强制门禁；策略与豁免写法见 apiarist-core/src/lib.rs 同名属性。
mod event_recovery;
mod palette;
mod permission_panel;
mod permission_state;
mod shell;
mod ui;
mod view_state;

use apiarist_core::client::{EventClient, KernelClient};
use std::sync::Arc;
// 完整 Lucide 图标集：组件默认只打包几十个常用图标，rail 需要「流程图 / 归档 /
// 卷轴 / 拼图」这类语义图标，缺了会静默画成空白。
use gpui_kit::assets::AllAssets as Assets;
use gpui_kit::*;

pub use crate::ui::types::session::ModalKind;
pub(crate) use crate::ui::*;

// 调试用：Ctrl+Alt+I 开关 GPUI 元素检查器（仅 debug 构建注册）。
#[cfg(debug_assertions)]
gpui_kit::actions!(apiarist_view, [ToggleInspector]);

pub(crate) use crate::ui::chain_view::*;
pub(crate) use crate::ui::helpers_parse::*;
pub(crate) use crate::ui::helpers_view::should_ignore_key;
pub(crate) use crate::ui::helpers_view::*;
pub(crate) use crate::ui::lifecycle::*;

fn main() {
    // 安装 stderr logger（GUI 下 stdout/stderr 默认不可见，重定向运行时才有效）；
    // 启动失败本身另有 log_startup_failure 落 view-startup.log + 弹框。
    apiarist_core::logging::init_stderr();
    // 自动拉起内核：没在跑就作为无控制台子进程启动 `apiarist serve`（同数据目录）。
    // guard 必须活到窗口关闭；Windows Job Object / Linux PDEATHSIG 保证即便 GPUI
    // 内部直接 process::exit 或崩溃，内核也会被一并终止。
    let (_, mut kernel) = match apiarist_core::client::ensure_kernel() {
        Ok(x) => x,
        Err(e) => fatal(&format!(
            "无法启动或连接内核 —— {e}\n\n可在终端手动执行 apiarist serve 查看报错。"
        )),
    };
    let (client, events) = match EventClient::spawn() {
        Ok(x) => x,
        Err(e) => {
            kernel.stop();
            fatal(&format!("无法连接内核 —— {e}"));
        }
    };
    // 视图只依赖 `KernelClient` 这一个面；包成 trait 对象后无头测试可换假实现。
    let client: Arc<dyn KernelClient + Send + Sync> = Arc::new(client);

    let app = gpui_kit::application().with_assets(Assets);

    // 启动时读一次视图态（R9）：窗口几何先用于建窗，tab 列表等内核会话列表回来后再对齐。
    let saved = view_state::load();

    app.run(move |cx| {
        // 组件层初始化必须先于任何 GPUI Component 特性
        gpui_kit::init(cx);

        #[cfg(debug_assertions)]
        {
            cx.bind_keys([KeyBinding::new("ctrl-alt-i", ToggleInspector, None)]);
            cx.on_action(|_: &ToggleInspector, cx| {
                if let Some(handle) = cx.active_window() {
                    let _ = handle.update(cx, |_, window, cx| window.toggle_inspector(cx));
                }
            });
        }

        let window_options = WindowOptions {
            window_bounds: Some(initial_window_bounds(saved.as_ref(), cx)),
            ..Default::default()
        };
        let restore = saved;

        // 建窗失败是启动期致命错误：走统一失败出口（弹框 + 写日志 + exit 1）。
        // 此处不能 `?`（`app.run` 的回调不返回 Result），也刻意不 panic ——
        // GUI 无控制台，panic 信息用户看不到；内核由 Job Object / PDEATHSIG 兜底回收。
        if let Err(e) = gpui_kit::open_window(window_options, cx, |window, cx| {
            cx.new(|cx| ApiaristView::new(client.clone(), events, restore, window, cx))
        }) {
            fatal(&format!("无法创建主窗口 —— {e}"));
        }
    });

    // 关窗收尾：先请内核优雅退出（删 endpoint.json、收好状态库），退不掉再强杀。
    // 复用的外部内核 guard 为借用态，stop() 不会动它。
    kernel.stop();
}
