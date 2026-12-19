---
name: apiarist-ui-automation
description: apiarist 仓 GPUI 界面的无头观测与点击模拟。用于 UI 测试、验证界面改动、复现交互缺陷、与设计稿比对布局。触发词包括 UI 测试、无头测试、场景脚本、selector、观测界面、模拟点击。不用于写生产功能代码。
---

# apiarist UI 自动化（无头语义层）

先读仓根 `AGENTS.md`。本 skill 只覆盖「怎么观测和驱动界面」，Rust 红线（零 panic、
门禁全绿等）以 AGENTS.md 与 rust-best-practices 为准。

## 核心循环：观测 → 动作 → 断言 → 比对

界面是 GPUI 原生渲染，**不要截图猜、不要改生产代码来调试**。用 JSON 场景脚本驱动
真实 `ApiaristView`（假内核、隔离数据目录），每步产出机器可读的观测：

```
crates/apiarist-view/tests/ui/scenarios/*.json   ← 你写的场景（唯一需要你编辑的文件）
        │  cargo test -p apiarist-view scenario_runner -- --nocapture
        ▼
target/ui-scenario-report.json               ← 每步 ok/error（失败定位看这里）
target/ui-observations/{label}.json          ← 每步 dump 的状态 + selector 坐标
```

## 第一步永远是观测

不知道界面长什么样时，先写一个只有 `emit_ready` + `dump` 的场景跑一遍，
读 `target/ui-observations/*.json`：

- `state`：`view / connected / busy / status / selected / sessions / messages /
  streaming_chars / permissions / modal_open / current_model / current_endpoint /
  model_online / notice / composer_value / window`
- `selectors`：每个契约 selector 的 `{x,y,w,h}` 或 `null`（未渲染）。
  `null` = 该元素当前不可见/不存在，**这就是你的可见性事实**，不要猜。

## 场景词汇表（op）

| op | 参数 | 效果 |
|---|---|---|
| `park` | — | 空闲执行器并重画一帧 |
| `click` | `selector` | hover + 点击（未渲染即场景失败） |
| `type_text` | `selector`, `text` | 点击聚焦后逐字键入 |
| `press` | `keys` | 合成按键（gpui 语法；注意 `enter` 在 Textarea 里是换行不是提交，提交走点击发送按钮） |
| `emit_ready` | — | 注入内核 Ready（connected 翻转 + 拉快照） |
| `notify` | `method`, `params` | 注入内核通知：`session/update`（流式增量，params 带 `sessionId` + `delta.text`）、`permission/request` / `permission/resolved` |
| `hold` / `release` | `method` | 扣住/放行某 RPC 的应答——流式时序确定性的唯一手段 |
| `dump` | `label`, `selectors`? | 观测落盘；`selectors` 省略时用默认集 |
| `assert_selector` | `selector`, `present` | 存在 / 不存在 |
| `assert_rpc` | `method` | 假内核收到过该 RPC |
| `assert_state` | `field`, `equals` | 状态字段等于给定值（字段见上） |

`scene` 取值：`rail_only`（空）/ `session_two`（两会话 + 预载消息 + 在线端点）。
步骤可加任意 `note` 字段自注释；一步失败即停，后面的步骤不再执行。

场景骨架抄 `tests/ui/scenarios/02-session-send-flow.json`。已知产品行为，别当 bug 绕：

- 端点在线未确认时**第一次发送被拦**（状态「尚未确认模型在线」）并触发探活；
  `park` 后第二次发送才真正出去。
- 发送按钮在空输入时静默不做事（连探活都不触发）。
- busy 时同一按钮变「插话」，selector 不变。

## selector 契约

- 唯一真源：`crates/apiarist-view/src/ui/test_selectors.rs`。生产渲染与测试都引用常量，
  改名即编译失败。
- 命名：`{区域}-{组件}[-{键}]`，kebab-case，只用稳定键（枚举 key / 实体 id），
  **禁止中文文案**（文案会变，键不会）。
- 动态键约定：`session-{id}`、`msg-{key}`（DB 消息 `db-{id}`、乐观消息 `local-{n}`）、
  `approval-{once|session|deny|card}-{request_id}`、`streaming-text`。
- 新加可交互元素：渲染处挂 `.debug_selector(...)` **同时**在契约表登记一行，
  必要时进 `CONTRACT_FIXED`（守门用例逐条断言默认视图渲染得到）。
- `debug_selector` 仅 debug 构建生效；release 下恒为 None，别在生产逻辑依赖它。

## 写 Rust 用例（需要比 JSON 更强的断言时）

用 `ui/tests_harness/` 基座，**禁止新写影子 Harness**（`shell/ui_tests.rs` 里的
`Harness` 是历史包袱，只许迁移不许新增）：

```rust
let mut h = UiHarness::open(cx, Scene::session_two());
h.emit_ready(); h.park();
h.click("session-s1"); h.park();
h.type_text("composer-input", "你好");
h.fake.begin_hold("session/prompt");
h.click("composer-send"); h.park();
let obs = h.dump("my-label", &["composer-send"]);  // 或直接读 h.view 实体状态
```

动作语义只在 `tests_harness/action.rs` 实现一处；要加动作加在那里，不要在使用点拼。

## 与设计稿比对

1. 让界面到达目标状态（场景脚本），`dump` 并记下 `selectors` 坐标与 `state` 文本。
2. 逐项对照设计稿：元素是否存在（null = 缺失）、相对位置与尺寸（x/y/w/h）、
   文案（`state.status` / `notice` / `composer_value`）、开关态（`busy` / `model_online`）。
3. **像素级比对不在本层承诺内**：图标/SVG 在测试里渲染为空白（asset source 是 no-op），
   字体度量也可能有偏差；比对布局结构与文案，不比像素。
4. 把比对结论固化成场景断言（`assert_selector` / `assert_state`），下次回归自动跑。
   设计稿改版时只改断言，不改驱动逻辑。

## 已知保真度边界（写进结论前先想）

- 测试窗不包 `gpui_kit::base::Root`：依赖 Root 的键盘拦截/焦点行为可能与真机不一致。
- 图标空白（见上）。
- 数据目录按进程隔离且禁写盘：不要断言 `view-state.json` 落盘行为。

## 门禁

改完跑五条（AGENTS.md §1），UI 资产另跑 `bash scripts/ui_test_inventory.sh --gate`
（#[gpui::test] 数、selector 常量数、场景文件数只增不减）。
测试基线以 `cargo test --workspace` 实跑为准。
