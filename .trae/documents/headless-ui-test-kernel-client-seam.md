# 无头 UI 自动化测试：给真实 ApiaristView 开一条可驱动的路

## Context

现在的无头 UI 测试（[ui_tests.rs](/crates/apiarist-view/src/shell/ui_tests.rs)、[tests_composer_ime.rs](/crates/apiarist-view/src/ui/tests_composer_ime.rs)）渲染的都是**影子视图** `Harness` / `ComposerHarness`——它们把生产代码的渲染分支**复刻**一遍再断言。所以「功能是否真的生效」验不到：影子视图跟 `ApiaristView` 各改各的，测试绿了产品照样可能是坏的。仓内文档已经把这个缺口记在案（`docs/design/tech/08-view-architecture.md:474` V11 PARTIAL「会话主流程无自动化」、`13-nfr-testing-traceability.md:191` T6）。

硬阻塞只有一个：[ApiaristView::new](/crates/apiarist-view/src/ui/app/init.rs#L12-L20) 要一个活的 `EventClient`，而 `EventClient` 只有 `spawn()`（要真内核 + `endpoint_info()`），字段私有、无 mock 构造入口。

目标：抽出 `KernelClient` trait + 内存假实现，让测试能在 `TestAppContext` 里渲染**真实 `ApiaristView`** 并驱动它。这是用户裁定的「只做无头语义层」，waydriver 真窗口路线留作后手。

## 已核实的事实（不用再查）

- `EventClient` 公开面只有 `spawn()` 与 `async fn call(&self, method, params) -> Result<Value>`（[event.rs:56,154](/crates/apiarist-core/src/client/event.rs#L154)），`Clone`，字段是 `UnboundedSender`，天然 `Send + Sync`。
- 字段声明只有一处：[apiarist_view.rs:17](/crates/apiarist-view/src/ui/apiarist_view.rs#L17) `pub(crate) client: EventClient`；形参两处：[init.rs:16](/crates/apiarist-view/src/ui/app/init.rs#L16)、[init_state.rs:18](/crates/apiarist-view/src/ui/app/init_state.rs#L18)；构造一处：[main.rs:105](/crates/apiarist-view/src/main.rs#L105)。
- `self.client` 的 **110 处**使用全在 `ui/app/` 下 39 个文件，形态一律是 `let client = self.client.clone();` 后在 `cx.spawn` 里 `client.call(...)`。`ui/app/`、`shell/`、`palette/` 之外零引用。
- **`ApiaristView::new` 在 `TestAppContext` 里不会 panic、不会阻塞、不需要活内核**：`build_state` 全文无 RPC、无 tokio runtime、无构造期 fs 读；`init_event_task` 只是 park 在 `events.recv().await` 上。
- ⚠️ **修正上一轮的说法**：`gpui-kit/test-support` 的 taffy 冲突**仍然成立**，实测可复现（`cargo tree --locked -F gpui-kit/test-support` 报 `gpui-fast v0.1.13` 要 `taffy =0.15.0`，与锁里的 `0.15.1` 冲突）。`gpui-fast` 虽是 `optional` 且不在 default，但只要特性图里出现 `gpui-fast?/xxx` 弱引用，cargo 就要把它拉进解析。**本轮不碰这条路**，继续用仓里已经踩通的 `debug_selector` + `debug_bounds`。
- `apiarist-core` 已直接依赖 `futures-util`（[Cargo.toml:11](/crates/apiarist-core/Cargo.toml#L11)）→ `BoxFuture` **零新增依赖**。
- workspace edition = **2021** → `std::env::set_var` 仍安全（未升 2024 的 unsafe 化）。
- `APIARIST_DATA_DIR` 是仓内既定的数据目录隔离手段（`scripts/verify-*.mjs`、`mvp-smoke.sh`、`run-v0-scenarios.sh` 都在用），[paths.rs:8-19](/crates/apiarist-core/src/paths.rs#L8-L19) 每次调用都重读、不缓存。

## 改动方案

### 第 1 步：apiarist-core 抽 `KernelClient` trait

新文件 `crates/apiarist-core/src/client/kernel.rs`（按职责命名，不进 `event.rs` 以免它逼近 300 行上限）：

```rust
pub trait KernelClient: Send + Sync {
    fn call(&self, method: &str, params: Value) -> BoxFuture<'_, Result<Value>>;
}
```

- `impl KernelClient for EventClient`：`Box::pin(async move { Self::call(self, method, params).await })`。
- **保留 `EventClient` 现有的固有 `async fn call`**（`event.rs:154` 不动）。固有方法优先于 trait 方法，`apiarist-core` 内部与未来 CLI 侧调用零影响；trait  impl 只是委托。这样 trait 是纯增量，不改任何现有语义。
- trait 对象统一写 `Arc<dyn KernelClient + Send + Sync>`：`Context::spawn` 目前不要求 `Send`（走 `boxed_local`），但 `BackgroundExecutor::spawn` 要求，加上以免后患。
- `client/mod.rs` 加 `mod kernel;` 与 `pub use kernel::KernelClient;`。

### 第 2 步：apiarist-view 换字段类型（4 个文件、约 6 行）

| 文件 | 改动 |
|---|---|
| [ui/apiarist_view.rs:3,17](/crates/apiarist-view/src/ui/apiarist_view.rs#L17) | 字段改 `pub(crate) client: Arc<dyn KernelClient + Send + Sync>` |
| [ui/app/init.rs:3,16](/crates/apiarist-view/src/ui/app/init.rs#L16) | `ApiaristView::new` 形参同步 |
| [ui/app/init_state.rs:3,18](/crates/apiarist-view/src/ui/app/init_state.rs#L18) | `build_state` 形参同步 |
| [main.rs:105](/crates/apiarist-view/src/main.rs#L105) | `Arc::new(client)` 包一层 |
| [ui/mod.rs](/crates/apiarist-view/src/ui/mod.rs#L66) | re-export 区（紧邻 `pub(crate) use apiarist_view::ApiaristView;`）加 `pub(crate) use apiarist_core::client::KernelClient;` |

**110 处业务调用点一行都不用改**：`self.client.clone()` 命中 `Arc<T>: Clone`（克隆引用计数，不 deref），`client.call(...)` 经 auto-deref 落到 `dyn KernelClient` 的 trait 方法，返回 `BoxFuture` 照常 `.await`，参数类型不变。`dyn Trait` 的方法调用不要求 trait 在作用域内，re-export 那行只为测试代码能写出类型名。

⚠️ 这一步是**纯类型替换**，按 AGENTS.md §4 先抄快照到 `target/` 再改（本仓常年脏，禁止 `git checkout --` 回滚）。

### 第 3 步：第一个真实 `ApiaristView` 无头测试

新文件 `crates/apiarist-view/src/ui/tests_real_view.rs`，注册进 [ui/mod.rs](/crates/apiarist-view/src/ui/mod.rs#L30-L49) 的 `#[cfg(test)] mod` 列表（与既有 `tests_*` 命名一致）。

内容：

1. **假内核**：`struct FakeKernel { replies: Mutex<HashMap<String, Value>>, calls: Mutex<Vec<String>> }`，实现 `KernelClient`——按 method 查表返回，未登记的方法返回 `Value::Null` 并记进 `calls`，供断言「这一路交互到底发了哪些 RPC」。放测试模块内，不进生产代码。
2. **数据目录隔离**：测试开头 `std::env::set_var("APIARIST_DATA_DIR", <temp>)`。原因是 [init_events.rs:182-196](/crates/apiarist-view/src/ui/app/init_events.rs#L182-L196) 的 `observe_window_bounds` 与 `:198` 的 `on_release` 都会同步写 `data_dir()/view-state.json`，不隔离就写坏开发者真实的 `~/.apiarist`。apiarist-view 目前没有别的测试碰 `data_dir()`，爆炸半径为零；env 是进程全局这一点写进注释。
3. **构造**：`cx.update(gpui_kit::init)` → `cx.add_window_view(|window, cx| ApiaristView::new(Arc::new(fake), ev_rx, None, window, cx))`，`ev_rx` 来自自建 `tokio::sync::mpsc::unbounded_channel()`（不发送则循环 park，drop sender 则自然退出）。
4. **驱动与断言**：沿用 [ui_tests.rs:39-45](/crates/apiarist-view/src/shell/ui_tests.rs#L39-L45) 的 `debug_bounds` + `simulate_click` + `window.draw(cx).clear(cx)` 套路，先断言真实 `ApiaristView` 的 rail / 当前视图 selector 存在，再点一个 rail 入口验证视图切换，并断言 `FakeKernel::calls` 里出现了预期的 RPC 方法名。
5. **初始视图**：[init_state.rs:66-69](/crates/apiarist-view/src/ui/app/init_state.rs#L66-L69) 读 `APIARIST_VIEW_START` 决定初始视图，测试里显式 `remove_var` 或断言时不依赖它。
6. **不要 `use gpui_kit::*;` / `use crate::*;`**——gpui-kit 的 glob 会带进它自己的 `test` 宏顶掉 `#[test]`（[shell/tests.rs:6-7](/crates/apiarist-view/src/shell/tests.rs#L6-L7) 已踩过的坑）。

**已知保真度缺口，写进测试文件头注释**（本轮不解决）：
- `add_window_view` 不包 `gpui_kit::base::Root`，而 `main.rs` 走 `gpui_kit::open_window` 会包。依赖 Root 上下文的键盘拦截 / 焦点 / `base::TextSelection` 在测试里可能不一致。
- `TestAppContext` 的 asset source 是 no-op 硬编码（`test_context.rs:174`），图标 / SVG 渲染为空白。
- `debug_bounds` 依赖 `debug_assertions`，release 构建下返回 `None`（测试构建无影响）。

## 不做的事

- **不引入 `gpui-kit/test-support`**：taffy 冲突实测仍成立，解法要动锁文件并把 `gpui-fast` 及 77 个依赖拉进解析图，收益不抵成本。`ElementSnapshot` / `window.find` 那套语义查询留作后手。
- **不引入 waydriver 及其系统依赖**（mutter / pipewire / gstreamer / at-spi2-core）：用户裁定留作后手。apiarist-view 真窗口本来就通过 `accesskit_unix` 对外说 AT-SPI，将来要接随时能接。
- **不接无头像素 golden**：`VisualTestContext::capture_screenshot` 需要注入 `HeadlessRenderer`，本机 `lvp_icd.json` 与 llvmpipe 都在、有条件做，但不在本轮。
- **不改任何 RPC 方法名 / JSON 字段 / UI 行为**，不给 `ApiaristView` 加生产逻辑。
- **不动 `AGENTS.md`**，除非本轮引入新依赖（本轮零新增）。

## 验证

```bash
cargo test --workspace                                    # 基线 396 passed，只增不减
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings     # 零警告
bash scripts/check_rs_lines.sh                            # 单文件 < 300 行
python3 scripts/unwrap_scan.py --gate                     # 生产 panic 点 = 0
```

端到端判据（这是本轮真正的验收点，不只是「编译过」）：

1. 新增的 `tests_real_view.rs` 在**没有内核、没有显示服务**的环境下 `cargo test` 通过。
2. 该测试断言的是**真实 `ApiaristView`** 渲染出的 selector，不是影子 `Harness`。
3. 断言 `FakeKernel::calls` 收到了预期的 RPC 方法名——证明交互真的穿透到了数据层，而不是渲染层自说自话。
4. 跑完测试后 `~/.apiarist/view-state.json` 的 mtime 不变（确认 `APIARIST_DATA_DIR` 隔离生效）。
5. 五条门禁全绿，取新测试基线数。

## 风险

| 风险 | 处理 |
|---|---|
| 110 处调用点里藏着解析不到的边角（例如某处把 `client` 当具体类型传参） | 第 2 步是纯类型替换，编译器会逐处报出来；按 AGENTS.md §4 以 `E0308`/`E0277` 定位，不信「应该没问题」 |
| 真实 `ApiaristView` 在无 Root 包装下渲染行为不一致，测试假绿 | 第 3 步先只做「能渲染 + 能点 + RPC 到达」这三件最弱但最真的断言，不急着铺开覆盖面 |
| `APIARIST_DATA_DIR` 进程全局，与并行测试竞争 | 当前 apiarist-view 无其他 `data_dir()` 写入方；在测试里写注释说明，将来若有冲突再给 `persist_view_state` 加开关 |
| 仓库当前脏（16 改 + 2 未跟踪） | 改前抄快照到 `target/`，禁止 `git checkout --`；本轮不 commit |