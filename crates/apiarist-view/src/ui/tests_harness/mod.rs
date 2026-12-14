//! 无头 UI 测试基座：在 `TestAppContext` 里建**真实 `ApiaristView`** 并驱动它。
//!
//! 与影子视图（`shell/ui_tests.rs`、`ui/tests_composer_ime.rs` 的 `Harness`）的区别：
//! 这里渲染的是生产实体本身，「功能是否真的生效」才验得到。可行性前提是
//! `ApiaristView` 只依赖 `KernelClient` 一个内核面（`apiarist-core/src/client/kernel.rs`），
//! 测试给一个内存假实现即可，不必起真内核。
//!
//! 用法（一行建窗 + 场景化驱动）：
//!
//! ```ignore
//! let mut h = UiHarness::open(cx, Scene::session_two());
//! h.emit_ready();
//! h.park();
//! h.click("session-s1");
//! h.type_text("composer-input", "你好");
//! h.click("composer-send");
//! let obs = h.dump("after-send", &["composer-send"]);
//! ```
//!
//! 语义标签一律取自 [`crate::ui::test_selectors`] 契约表，不写散字面量。
//!
//! 已知保真度缺口（继承自首版 `tests_real_view.rs`，写在这里免得后人误判）：
//!
//! - `add_window_view` 不包 `gpui_kit::base::Root`，而 `main.rs` 走 `gpui_kit::open_window`
//!   会包一层。依赖 Root 上下文的键盘拦截 / 焦点 / `base::TextSelection` 在测试里可能不一致。
//! - `TestAppContext` 的 asset source 是 no-op 硬编码，图标 / SVG 会渲染成空白。
//! - `debug_bounds` 读 `debug_selector`，依赖 `debug_assertions` + gpui `test-support`；
//!   release 构建下恒为 `None`。
//!
//! ⚠️ 使用本基座的测试文件**不要写 `use gpui_kit::*;` 或 `use crate::ui::*;`**：
//! gpui-kit 的 glob 会带进它自己的 `test` 宏，把内置 `#[test]` 顶掉（`shell/tests.rs` 已踩过）。

pub(crate) mod action;
pub(crate) mod observe;
pub(crate) mod reveals;
pub(crate) mod scene;
pub(crate) mod survey;
pub(crate) mod window;

pub(crate) use scene::Scene;
pub(crate) use window::UiHarness;
