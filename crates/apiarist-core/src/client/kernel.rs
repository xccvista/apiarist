//! 视图侧对内核的依赖面：一个方法，够无头测试注入假实现。
//!
//! [`EventClient`] 只有 `spawn()` 一个构造入口，而它要活的端点文件与真内核，
//! 于是 `ApiaristView` 在 `TestAppContext` 里根本构造不出来——无头 UI 测试只能去渲染
//! 复刻生产分支的影子视图，验不到真实功能。本 trait 把「视图能用内核做什么」
//! 收敛成一个 `call`，测试给一个内存实现即可渲染真实视图。
//!
//! 用 `BoxFuture` 而不是 `async fn`：`async fn` 在 trait 里不是 dyn 兼容的，
//! 而这里要的正是 `dyn KernelClient`。`futures-util` 已是本 crate 的直接依赖，
//! 不为此引入新包。

use anyhow::Result;
use futures_util::future::BoxFuture;
use serde_json::Value;

use super::event::EventClient;

/// 视图对内核的全部依赖。生产实现是 [`EventClient`]，测试实现是内存查表。
///
/// 要求 `Send + Sync` 是为了让 `Arc<dyn KernelClient + Send + Sync>` 既能被
/// `cx.spawn` 的前台任务持有，将来也能交给要求 `Send` 的后台执行器。
pub trait KernelClient: Send + Sync {
    /// 发起一次请求并等待响应；语义与 [`EventClient::call`] 完全一致。
    ///
    /// 返回的 future 同时借用 `self` 与 `method`，所以两个生命周期必须绑成同一个 `'a`
    /// （写 `'_` 会被 elision 判成只绑 `&self`，编译期 E0621）。
    fn call<'a>(&'a self, method: &'a str, params: Value) -> BoxFuture<'a, Result<Value>>;
}

impl KernelClient for EventClient {
    fn call<'a>(&'a self, method: &'a str, params: Value) -> BoxFuture<'a, Result<Value>> {
        // 走的是 `EventClient` 的**固有** `call`（固有方法优先于同名 trait 方法），
        // 不是递归；写成限定路径是为了让这一点一眼可辨。
        Box::pin(async move { EventClient::call(self, method, params).await })
    }
}
