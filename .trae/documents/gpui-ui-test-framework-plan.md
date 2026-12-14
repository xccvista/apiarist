# GPUI UI 自动化测试框架方案（已批，2026-12-05 落地 P0/P1/P3）

> **落地记录（2026-12-05）**
>
> - ✅ P0：`ui/tests_harness/` 基座（scene/window/action/observe）+ `ui/test_selectors.rs`
>   契约表 + 守门用例；`tests_real_view.rs` 迁上基座；`persist_view_state` 加
>   `view_state_writable` 开关（裁定 2 = 现在加）。
> - ✅ P1：P0 级 selector（composer-input/send/stop、msg-{key}、streaming-text、
>   approval-*、new-session）；端到端语义场景 3 个（rail 导航 / 发送-流式-收尾 / 授权三档），
>   含假内核 hold/release 时序控制。
> - ✅ 观测面：`target/ui-observations/*.json` + `target/ui-scenario-report.json`，
>   模型经 `.trae/skills/apiarist-ui-automation/` skill 驱动。
> - ✅ P3：`scripts/ui_test_inventory.sh --gate`；T6/V11/AGENTS.md 口径更新（基线 401）。
> - ✅ L2a：探针复测，`gpui-base/test-support` 同样经 gpui-fast 硬依赖撞 taffy
>   （0.15.0 vs 0.15.1）——**放弃**，结论写进 apiarist-view/Cargo.toml 注释。
> - ⏸ P2 去影子化、L2b 像素 golden、L3 waydriver：未做（见 §6 顺序，各自独立可后补）。
> - Windows 像素脚本（裁定 3）：保留不再维护，由 L1 逐步取代。
> - 扫描器配套：`unwrap_scan.py` 识别 `tests_*` 前缀目录为测试代码（与文件名约定同源）。

## 0. 问题定义

apiarist 的界面是 GPUI 原生渲染，不是 Web/Electron，Playwright/Selenium 那套整体不适用。当前的界面验收方式按证据强度排序是这样的：

| 现状 | 证据强度 | 可持续吗 |
|---|---|---|
| 人工点一遍 + 截图 | 最高，但不可重放 | 否 |
| Windows Python/ctypes 像素注入（[drive-view.py](/scripts/drive-view.py)、[verify-view-copy.py](/scripts/verify-view-copy.py)） | 真窗口真操作 | 否——坐标靠像素游程反推，改一个 padding 就全红，且绑死 Win32 |
| 无头 `#[gpui::test]`（13 个用例 / 3 文件） | 渲染的是真元素 | 是，但覆盖面只有 rail + 占位页 + 输入框 IME |
| `verify-*.mjs` | 内核协议层，**完全不碰界面** | 是，但与 UI 无关 |

已立案的缺口（不用重复论证）：

- [13-nfr-testing-traceability.md:191](/docs/design/tech/13-nfr-testing-traceability.md#L191) T6「视图会话交互（发送、插话、切换、删除）的无头测试 → UI 回归只能靠人工」，**无任何完成标记**。
- [08-view-architecture.md:474](/docs/design/tech/08-view-architecture.md#L474) V11 PARTIAL「会话主流程无自动化」。
- 同文 [180](/docs/design/tech/13-nfr-testing-traceability.md#L180)：端到端层「**缺失**（人工验收）」；[205](/docs/design/tech/13-nfr-testing-traceability.md#L205) 交互类证据只认「截图 / 录屏」。

两个结构性缺陷，比覆盖面更严重：

1. **影子视图**：[shell/ui_tests.rs](/crates/apiarist-view/src/shell/ui_tests.rs)、[tests_composer_ime.rs](/crates/apiarist-view/src/ui/tests_composer_ime.rs) 渲染的是测试自己复刻的生产渲染分支。测试绿了产品可以是坏的。
2. **语义标签稀缺**：全仓生产代码只有 **7 处** `.debug_selector()`（[rail.rs](/crates/apiarist-view/src/shell/rail.rs)、[placeholder.rs](/crates/apiarist-view/src/shell/placeholder.rs)、[titlebar.rs](/crates/apiarist-view/src/shell/titlebar.rs)、[session_render.rs](/crates/apiarist-view/src/ui/app/session_render.rs)）。这是无头语义层的天花板——没标签就定位不到，定位不到就断言不了。

## 1. 已经打通的地基（本方案建立在它之上，不重做）

上一波已落地并通过五条门禁（未 commit，基线 **399 passed**）：

- [kernel.rs](/crates/apiarist-core/src/client/kernel.rs)：`KernelClient` trait，`EventClient` 实现之。视图侧对内核的依赖收敛成一个 `call`。
- `ApiaristView.client` 改成 `Arc<dyn KernelClient + Send + Sync>`，**110 处业务调用点零改动**。
- [tests_real_view.rs](/crates/apiarist-view/src/ui/tests_real_view.rs)：内存 `FakeKernel` + `APIARIST_DATA_DIR` 隔离，在 `TestAppContext` 里渲染**真实 `ApiaristView`**，3 个 `#[gpui::test]` 验到「事件 → 视图状态 → RPC 方法名」三段穿透。

结论：**「真实视图能被无头驱动」这个前提已经成立且被验证**。剩下的问题是工程化——覆盖面、断言强度、可持续性，而不是可行性。

## 2. 分层框架

```
L3  真窗口 / 对模型可见层   waydriver + AT-SPI + PipeWire 截图   ← 后手，重系统依赖
L2  保真增强层              语义快照（可选）+ 像素 golden（可选）  ← 条件性
L1  无头语义层 ★主力        真实 ApiaristView + 场景化假内核 + selector 契约
L0  既有静态/协议层         五条门禁 + verify-*.mjs 内核 E2E     ← 不动
```

### L1 无头语义层（主力，方案的 80%）

**定位**：进 pre-commit 的唯一 UI 自动化层。判据是「不需要显示服务、不需要内核、不需要模型、秒级、可重放」。

四个组成部分：

**(a) Fixture 基座** — 把 [tests_real_view.rs](/crates/apiarist-view/src/ui/tests_real_view.rs) 里的一次性脚手架提成可复用夹具，新目录 `crates/apiarist-view/src/ui/harness/`（遵守单文件 <300 行，按职责拆）：

| 职责 | 文件 | 说明 |
|---|---|---|
| 建窗 | `harness/window.rs` | `UiHarness::open(cx, scene)`：`gpui_kit::init` → 假内核 → 数据目录隔离 → `add_window_view( ApiaristView::new )` |
| 场景 | `harness/scene.rs` | 声明式场景表：方法名 → 返回值 / 错误 / 按序多值；`KernelEvent` 注入序列 |
| 动作 | `harness/action.rs` | `click(sel)` `type_text(sel, s)` `press_key(k)` `send_text(s)` `emit(ev)` `park()`——每个动作内部封装 `debug_bounds` + `simulate_*` + `window.draw(cx).clear(cx)` 这套必须三连 |
| 断言 | `harness/assert_ui.rs` | `expect_view(V)` `expect_rpc("session/list")` `expect_selector(sel)` `expect_no_selector(sel)` `expect_status_contains(s)` |

价值不只是少写样板：**动作语义只有一处实现**，将来 `debug_bounds` 换成语义快照（L2a）或换成 AT-SPI（L3），用例文本一行不改。这是可持续性的关键收口。

**(b) selector 契约表** — 新增 `crates/apiarist-view/src/ui/test_selectors.rs`，所有语义标签的唯一真源：

```rust
pub(crate) const RAIL_CHAT: &str = "rail-chat";
pub(crate) const COMPOSER_INPUT: &str = "composer-input";
pub(crate) const COMPOSER_SEND: &str = "composer-send";
// 会话行、审批卡、模型选择器、状态条……按需增列
```

生产代码从这里取常量（`debug_selector(move || COMPOSER_SEND.to_string())`），测试代码同样引用常量——**改名即编译失败，不会静默失配**。现状是字符串字面量散在渲染代码里，改文案顺手就把测试改了。

配套一个**守门用例**：遍历 selector 表，对当前视图渲染出的元素逐个断言 `debug_bounds(...).is_some()`。它把「标签被删/被改名」变成一条明确的红，而不是「某测试的 expect 突然找不到元素」。

命名规范（写进 AGENTS.md §3）：`{区域}-{组件}[-{键}]`，kebab-case，**只用稳定的键（枚举 key / 实体 id 前缀），绝不用中文文案**；同一语义在一个视图里唯一。

**(c) selector 覆盖面铺开** — 这是扩大无头覆盖的唯一杠杆，也是 T6 的实际工作内容。按会话主流程优先级补标签：

| 优先级 | 元素 | 为什么必须先有它 |
|---|---|---|
| P0 | 输入框（Textarea）、发送按钮 | 没有它们就没有「发送」这条主流程 |
| P0 | 消息气泡（用户/助手）、流式增量文本 | 发送后唯一的可见证据 |
| P0 | 审批卡 + 允许/拒绝按钮 | 权限流程是最高风险路径 |
| P1 | 会话行、新建会话、结束会话、筛选 chips、排序档 | 会话增删改查闭环 |
| P1 | 模型选择器、项目选择器、状态条文案 | 配置可见性 |
| P2 | 命令面板项、文档页签、资产行 | 二级视图 |

⚠️ 落地面比看起来脏：[session_render.rs](/crates/apiarist-view/src/ui/app/session_render.rs) 里大量渲染是 `#[rustfmt::skip]` 的一整行长链，加标签要顺着链插，改前按 AGENTS.md §4 先抄快照到 `target/`。

**(d) 去影子化** — [shell/ui_tests.rs](/crates/apiarist-view/src/shell/ui_tests.rs) 的 `Harness` / [tests_composer_ime.rs](/crates/apiarist-view/src/ui/tests_composer_ime.rs) 的 `ComposerHarness` 逐个把断言搬到真实 `ApiaristView` 上。**不是删测试**（AGENTS.md：测试只增不减），是把同一断言在真实体上重建、影子版保留到覆盖确认无缺口后再退役。搬移按纯搬移纪律逐行比对。

### L2 保真增强层（条件性，不进 pre-commit）

**2a 语义快照（可选，性价比最高的一步）**

上游 `gpui_base::test_support::ElementSnapshot` 已带 `role / label / value / checked / selected / expanded / disabled / focused / bounds / path`——正是「对模型可见」需要的语义。有了它，断言能从「selector 存在」升级到「气泡文本等于 X、审批卡 selected=true」。

⚠️ **一条命令可判的开放项，别猜**：[apiarist-view/Cargo.toml](/crates/apiarist-view/Cargo.toml) 里已写明「不走 `gpui-kit/test-support`，避免弱特性把 gpui-fast 拉进解析导致 taffy 冲突（gpui-fast 0.1.13 要 `taffy =0.15.0`，锁里是 `0.15.1`）」——这条已实测复现，注释不可删。但 `gpui-base` 的 `test-support` 是**弱特性**（`gpui-fast?/test-support`），可能不必经 gpui-kit 就能单独打开。判定实验：给 apiarist-view 的 dev-dependencies 临时加 `gpui-base = { version = "=0.9.0", features = ["test-support"] }`，跑 `cargo tree --locked -p apiarist-view`，看 gpui-fast 是否进图。**进图即放弃 2a**，不再动锁文件版本。

**2b 像素 golden（可选，只做少量关键视图）**

`VisualTestContext::capture_screenshot` 需要注入 `HeadlessRenderer`；本机 `lvp_icd.json` 与 llvmpipe Vulkan ICD 已确认可用，条件具备。

定位为「少量关键视图的视觉回归」，**不做全量 golden**：字体渲染、subpixel、GPU 驱动差异会让 golden 变成噪音源，全量 golden 的维护成本高于它防住的回归。建议只锁 5–8 张（rail、会话空态、消息流、审批卡、设置页），存 `crates/apiarist-view/tests/golden/`，带 `APIARIST_UPDATE_GOLDEN=1` 刷新流程与像素容差阈值（差异比例超阈值才红，不要求逐位相同）。跑在独立脚本 `scripts/verify-ui-golden.sh`，不进 pre-commit。

### L3 真窗口 / 对模型可见层（后手）

用户已裁定本轮不做，这里只把路线钉住，避免将来重新调研：

- apiarist-view 真窗口本来就走 `accesskit_unix 0.22.1`（已在 Cargo.lock）对外说 AT-SPI，**语义树是现成的**，不需要为可测试性新做一套。
- `waydriver 0.3.10` + `waydriver-mcp`：Mutter headless + AT-SPI XPath 定位 + PipeWire 截图。这条路线的独特价值是**AI 模型能自己看见界面并自证**——把「截图 + 人工验收」升级成「模型自己点、自己看、自己判」。
- 代价：系统依赖 mutter / pipewire / gstreamer / at-spi2-core；本机 grim / scrot / portal 全断，所以系统截图路线已排除，只能走 PipeWire 这条路。
- 定位：**发布前冒烟 + 模型可自证的验收面**，跑在 `scripts/verify-ui-real.mjs`，绝不进 pre-commit。
- 与 L1 的接口：selector 契约表同时作为 AT-SPI 侧的定位依据，**一套命名两处用**。⚠️ 开放项：需验证 gpui 是否把 `debug_selector` / `.id()` 映射进 AT-SPI 树；若否，L3 落地时补一层 a11y label，命名规范不变。

## 3. 可持续性机制

| 机制 | 落地 | 防的是什么 |
|---|---|---|
| selector 单一真源 | `test_selectors.rs` 常量 + 生产/测试双向引用 | 改名静默失配、字面量漂移 |
| selector 守门用例 | 遍历常量表断言 `debug_bounds` 存在 | 标签被删导致覆盖面悄悄缩水 |
| 动作语义收口 | `harness/action.rs` 一处实现 | 换定位技术时要改用例文本 |
| 度量门禁 | 新脚本 `scripts/ui_test_inventory.sh`：统计 `#[gpui::test]` 数、selector 表条目数、真视图用例数，写基线只增不减 | 「删测试让门禁变绿」 |
| pre-commit 复用 | L1 就是 `cargo test --workspace` 的一部分，零新增执行面 | 无人跑、跑不起 |
| 分层执行面 | L1 每次提交；L2b/L3 手动或 nightly 独立脚本 | 重依赖拖垮提交体验 |
| 文档同步 | T6 / V11 状态随波更新；AGENTS.md §3 加一条「新增可交互元素必须同时登记 selector」 | 框架建完没人喂 |
| 最小 CI | 现在仓内**完全没有 CI**（无 `.github/`、无 `.gitlab-ci.yml`、无 Makefile），唯一执行面是 pre-commit，且 [pre-commit:22](/.githooks/pre-commit#L22) 对非 `.rs` 改动整体跳过 | 换机器/漏装 hook 即无门禁；建议先只加一条 headless `cargo test --workspace` |

顺带修正一处过期口径：AGENTS.md 写的基线 393、台账写的「`#[test]` 基线 197」都与实测 399 passed / view 侧 187 处 `#[test]` 脱节，建议随本方案第一波一起更正（AGENTS.md §3 的基线数字）。

## 4. 每层成本与风险

| 层 | 改动面 | 新增依赖 | 系统依赖 | 执行面 | 主要风险 |
|---|---|---|---|---|---|
| L1 | apiarist-view 测试代码 + 渲染代码加标签；apiarist-core 不动 | **零** | 无 | pre-commit | 渲染代码是 `#[rustfmt::skip]` 长链，插入点脏；`APIARIST_DATA_DIR` 是进程级 env，将来别的用例读 `data_dir()` 会互抢 |
| L2a | 仅 dev-dependencies + 断言层 | `gpui-base` 0.9.0（dev） | 无 | pre-commit | **可能撞 taffy 冲突** → 一条命令判定，撞了就放弃 |
| L2b | 新增 golden 目录与脚本 | 零（用 gpui 自带） | 需 llvmpipe/Vulkan | 独立脚本 | golden 脆弱；`TestAppContext` 的 asset source 是 no-op，图标渲染空白，golden 会固化这个缺陷 |
| L3 | 仅脚本，不改生产代码 | waydriver（外部工具） | mutter/pipewire/gstreamer | 独立脚本 | 环境重建成本高；AT-SPI 语义映射未验证 |

已知保真度缺口（继承自上一波，写进了 [tests_real_view.rs:10-15](/crates/apiarist-view/src/ui/tests_real_view.rs#L10-L15)）：

1. `add_window_view` 不包 `gpui_kit::base::Root`，生产 `open_window` 会包 → 依赖 Root 的键盘拦截 / 焦点 / `base::TextSelection` 在测试里可能不一致。**这是 L1 目前最大的假绿风险**，P0 里要单独验一次「能否在 harness 里包上 Root」，包不上就把「不覆盖 Root 相关行为」写成明确边界。
2. `TestAppContext` 的 asset source 是 no-op → 图标/SVG 空白。语义层不受影响，像素 golden 会受害（见 2b）。
3. `debug_bounds` 依赖 `debug_assertions`，release 构建恒 `None`。测试构建无影响，L3 不受影响。

## 5. 不做什么

- **不迁移 Windows 像素注入驱动**（[drive-view.py](/scripts/drive-view.py)、[shoot-view.py](/scripts/shoot-view.py)、[verify-view-copy.py](/scripts/verify-view-copy.py)）。它们是坐标反推、绑死 Win32 的一次性取证工具，用 L1 逐步取代，不投钱改造。
- **不引入 `gpui-kit/test-support`**，不为 `ElementSnapshot` 动 Cargo.lock 里的依赖版本（taffy 冲突实测成立）。
- **不做全量像素 golden。**
- **不把 mutter / pipewire 拉进 pre-commit。**
- **不改 RPC 方法名 / JSON 字段 / UI 行为**，不为「好测」给 `ApiaristView` 加生产逻辑。
- **不引入 gpui-testing-library**：0.1.0 钉死 `gpui-pre=0.3.9`，与仓里的 0.3.11 不兼容。
- **不追求覆盖率数字**。GPUI 渲染树没有现成的行覆盖口径，先度量「selector 数 / 真视图用例数」这种能直接对应回归风险的量。

## 6. 落地顺序（每波独立过五条门禁）

| 波 | 内容 | 验收判据 |
|---|---|---|
| P0 | `harness/` 基座 + `test_selectors.rs` + selector 守门用例；把 [tests_real_view.rs](/crates/apiarist-view/src/ui/tests_real_view.rs) 迁到基座上 | 现有 3 个真视图用例改跑基座后仍全绿；守门用例能因删一个 selector 而变红 |
| P1 | 会话主流程 P0 级标签（输入框 / 发送 / 气泡 / 审批卡）+ 场景化假内核 + 「输入→发送→流式渲染→审批卡出现」端到端语义用例 | **T6 的四个动作（发送、插话、切换、删除）各有用例**；断言 `FakeKernel` 收到的 RPC 序列 |
| P2 | 去影子化迁移 | rail / 占位页 / 输入框选区断言都能在真实 `ApiaristView` 上复现 |
| P3 | 度量脚本 + AGENTS.md 与 tech 文档口径更新 + 最小 CI 建议 | `ui_test_inventory.sh` 报数；T6 / V11 状态更新 |
| P4 | L2a 语义快照（**先跑那条依赖判定命令**） | 仅在 gpui-fast 不进图时做 |
| P5 | L2b 像素 golden（≤8 张） / L3 waydriver | 各自独立脚本可跑，不进 pre-commit |

P0→P1 是本方案的实质收益所在，P4/P5 明确可砍。

## 7. 待你裁定的三件事

1. **范围**：按 P0→P3 做，还是只做 P0（基座）就停？
2. **`APIARIST_DATA_DIR` 竞态**：harness 会有更多用例建真视图，进程级 env 互抢的风险会从「当前为零」变成真实风险。现在就给 `persist_view_state` 加一个关闭开关（干净），还是先沿用 env 隔离、出现冲突再说（省事）？
3. **Windows 那三个像素脚本**：确认「保留但不再维护、由 L1 取代」，还是要我在 P1 之后正式删除？
