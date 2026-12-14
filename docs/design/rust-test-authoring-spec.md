# Rust 测试用例编写规范

| 项 | 内容 |
|---|---|
| 文档状态 | `DESIGN`（团队规范，经网络调研 + 仓库现状核对，2026-12-09） |
| 适用对象 | apiarist 仓全部 Rust 代码的测试作者、评审者、后续接手者；亦适用于本地模型派发的测试任务卡 |
| 上游约束 | [AGENTS.md](/AGENTS.md) §1 门禁、§3 编码惯例；`rust-best-practices` skill 的 [references/testing.md](file://~/.workbuddy/skills/rust-best-practices/references/testing.md) 与 [checklist.md](file://~/.workbuddy/skills/rust-best-practices/references/checklist.md) |
| 本文范围 | 测试分层与落点、命名、结构、断言、公共设施、依赖替身、专项手法、可靠性、本仓门禁、反模式、自查表 |
| 不在本文 | 产品级验收映射与 NFR 追溯（见 [13-nfr-testing-traceability.md](tech/13-nfr-testing-traceability.md)）；UI 无头测试基座细节（见 [tests_harness](/crates/apiarist-view/src/ui/tests_harness)） |
| 与 testing.md 的关系 | testing.md 给「三层 / 边界矩阵 / 确定性断言」的最小骨架；本文在其上**补全**命名、组织、替身、专项手法与反模式，冲突时以 AGENTS.md 为准 |

---

## 0. 标记口径

本文每条规则标注来源等级，便于判断强制力：

| 标记 | 含义 |
|---|---|
| 【通用】 | Rust 社区/官方共识，有调研来源支撑（见附录 A） |
| 【本仓】 | apiarist 仓已落地的约定或门禁，优先级高于通用建议 |
| 【取舍】 | 存在多种做法，本文给出裁定与理由 |

> 冲突裁决顺序：用户裁定 > AGENTS.md > 本规范【本仓】条 > 本规范【通用】条 > 社区博客。

---

## 1. 测试分层与落点

Rust 内建三层测试，**不需要选框架**，工具链自带 harness。【通用】

| 层 | 位置 | 可见性 | 覆盖目标 |
|---|---|---|---|
| 单元测试 | 源码内 `#[cfg(test)] mod tests` | 可触达**私有**项 | 单个函数/模块的正反路径、状态转换、序列化 |
| 集成测试 | crate 根 `tests/*.rs` | 仅 `pub` API | 公开契约、跨模块协作、真实 I/O 流水线 |
| 文档测试 | `///` 文档注释内的示例代码块 | 仅 `pub` API | 公开示例可编译、行为正确；文档过期即编译失败 |

来源：Rust Book ch11.1 / ch11.3【cite 1,2】、Pragmatic Rust Guidelines `M-INTEGRATION-TESTS`【cite 4】、Rust Patterns ch14【cite 5】。

### 1.1 本仓的四种落点【本仓】

apiarist 在标准两层之外，因「单文件 < 300 行」门禁与目录模块拆分惯例，实际用四种落点：

| 落点 | 形态 | 何时用 | 实例 |
|---|---|---|---|
| 内联单测 | 源文件底部 `#[cfg(test)] mod tests` | 私有纯函数、少量用例，拆出去反而碎 | [provider/sse.rs](/crates/apiarist-core/src/provider/sse.rs) |
| 目录测试模块 | `src/<模块>/tests/mod.rs` + 职责子文件 | 用例多、需按职责分文件，且要触达祖先私有字段 | [assets/tests/](/crates/apiarist-core/src/assets/tests/mod.rs)、[orchestrator/tests/](/crates/apiarist-core/src/orchestrator/tests) |
| 顶层集成测试 | `tests/*.rs`（可含子目录 + `harness.rs`/`fakes.rs`） | 走公开入口的端到端、真 git、WS 契约 | [tests/orch_worktree_commit.rs](/crates/apiarist-core/tests/orch_worktree_commit.rs)、[tests/worker_tool_loop/](/crates/apiarist-core/tests/worker_tool_loop) |
| UI 无头测试 | `src/ui/tests_harness/` 基座 + `tests/ui/scenarios/` JSON 场景 | 渲染真实 `ApiaristView` + 假内核 | 见 AGENTS.md §3 |

### 1.2 落点裁定规则【取舍】

按以下顺序判断，**不靠感觉**：

1. 是否只测一个私有纯函数、用例 ≤ 3 个？→ 内联 `#[cfg(test)]`。
2. 是否要测私有项但用例较多 / 需分文件？→ `src/<模块>/tests/` 目录模块（目录模块可直接读祖先私有字段，**不必**为此升 `pub(crate)`，见 AGENTS.md §3）。
3. 是否只依赖 `pub` API、模拟真实调用方？→ 顶层 `tests/`。
4. 是否渲染界面？→ UI 无头基座，**不要**新写影子 harness（AGENTS.md §3）。

> 反例：把只用私有函数的测试塞进顶层 `tests/`，会逼着把内部项升 `pub` 才能编译——这是为了测试破坏封装，禁止。

---

## 2. 测试命名

### 2.1 函数名：裸描述句，不加 `test_` 前缀【本仓 + 通用】

**apiarist 现行惯例是「裸描述句」**：用一句 snake_case 描述被测行为，不加 `test_` 前缀。

```rust
// 好：读名字就知道在测什么、防的是什么回归
#[test]
fn asset_state_machine_and_references() { /* ... */ }

#[test]
fn ending_session_archives_scratch_but_not_artifacts() { /* ... */ }

// 差：test_ 前缀冗余（#[test] 已表明是测试），且名字没信息量
#[test]
fn test_asset() { /* ... */ }
```

依据：rustc-dev-guide「Name the test after what it's trying to exercise or prevent regressions of」【cite 3】、Saluki「prefer a bare, descriptive sentence; do not add the `test_` prefix」【cite 7】、Rust Book 用 `it_works`【cite 1】。apiarist 全部现存用例遵循此惯例（如 [assets/tests/lifecycle.rs](/crates/apiarist-core/src/assets/tests/lifecycle.rs)）。

**【取舍】社区存在两派**：`test_<函数>_<场景>_<期望>` 前缀派（部分团队规范、AI 技能库）与裸描述句派。本文裁定**从裸描述句派**，理由：① 与 apiarist 现存 715 个用例一致，避免风格分裂；② rustc 官方与多个严肃项目站此派；③ `#[test]` 属性已表明身份，前缀是噪音。**新代码禁止再引入 `test_` 前缀。**

### 2.2 命名三原则【通用】

- **以「防的是什么回归」命名**，而非以 issue 号命名。issue 号写进注释链接，不做名字主体。
- **简洁但信息完整**：能一眼看出「输入/场景 → 期望」。
- **避免 `issue-xxxxx` 前缀**：会劣化 `--test-args` 过滤与 tab 补全；如需引用 issue，放在模块 `//!` 注释里。

### 2.3 文件/模块名：按职责，禁杂物间【本仓】

测试文件按**职责**命名，禁止 `misc.rs` / `helpers.rs` / `utils.rs` / `xxx_1.rs`（AGENTS.md §3，P2 已清零不得回退）。`tests/mod.rs` 只声明子模块，不含用例：

```rust
//! assets 测试子模块。
mod approval;
mod common;   // 公共设施，见 §5
mod lifecycle;
mod register;
mod trash;
```

---

## 3. 测试结构

### 3.1 Arrange–Act–Assert【通用】

每个用例三段清晰分离：准备（构造输入/环境）→ 行动（调用被测）→ 断言（校验结果）。段间可用空行或注释分隔。

```rust
#[test]
fn add_ref_promotes_scratch_to_artifact_once() {
    // Arrange
    let (root, store, ws) = setup();
    let file = ws.join("a.py");
    write(&file, "print(1)");
    let a = register(&store, "default", None, file.to_str().unwrap(), None, None, false).unwrap();

    // Act
    let first = add_ref(&store, &a.id, "session", "s1", None).unwrap();

    // Assert
    assert!(first.is_some(), "首次引用应产生引用记录");
    assert_eq!(store.get_asset(&a.id).unwrap().unwrap().state, "artifact");
}
```

### 3.2 一个用例一个行为【通用】

- 一个 `#[test]` 聚焦**一个行为/一条契约**。多行为拆多用例，失败时定位更快。
- 允许一个用例内对同一行为做**一组相关断言**（如状态 + 计数 + 幂等），但不要在用例里塞入无关分支。
- 边界场景各自独立成例：空/0、恰在界上、越界、典型正常值（边界矩阵见 testing.md §3，本文不重复）。

### 3.3 最小化测试内容【通用】

- 只保留触发目标行为所必需的代码；非关键的语法/类型噪音会污染断言与报错。
- 需要抑制无关 lint 时用 `#![allow(...)]` / `#![expect(...)]` 并**注明原因**，不要全局放宽。
- 非平凡用例（复杂构造、平台相关、外部依赖行为）加注释说明**意图与背景**，可链接 issue/讨论。依据 rustc-dev-guide「Test descriptions」。

### 3.4 测试内允许 panic 式断言【本仓】

`unwrap()` / `expect()` **仅允许出现在测试代码**（测试失败即 panic 是预期行为）；生产代码零 `unwrap/expect/panic/todo`（AGENTS.md §1，`scripts/unwrap_scan.py --gate` 把关）。

---

## 4. 断言规范

### 4.1 带消息、断具体值【通用 + testing.md】

- `assert_eq!(actual, expected, "上下文: {var}")`：失败时直接看到实际值与上下文，不要裸 `assert!(cond)`。
- 错误断言要能**区分错误种类**，不要裸 `is_err()`：枚举错误用 `matches!(result, Err(Variant { .. }))`；**本仓统一 `anyhow`、没有变体可匹配**，故断言错误文案/来源——`result.unwrap_err().to_string()` 包含关键文案，或 `downcast::<具体类型>()` 命中预期类型。
- 依赖稳定排序的输出，断言**顺序**而非仅「包含」。

### 4.2 禁止「自证预言」测试【通用】

`M-TAUTOLOGICAL-TESTS`：测试不得把被测逻辑**再实现一遍**当作期望值，也不得只断言「代码刚写出的值等于它自己」。期望值必须来自**独立的真值来源**（手工算例、规范文本、对照实现）。apiarist 知识投影的「真值裁决」即此原则的领域化（见 AGENTS.md §3 测试基线说明）。

### 4.3 确定性【通用】

断言不得依赖：当前时间、随机数、哈希迭代顺序、文件系统遍历顺序、网络结果。需要时注入可控替身（见 §6）或固定种子。

---

## 5. 公共设施与夹具

### 5.1 `common.rs` 收敛共享 setup【本仓】

测试目录下的 `common.rs` 放共享夹具，用 `pub(super)` 暴露给兄弟子模块，**不**进生产 API：

```rust
//! assets 测试公共设施。
use crate::state::Store;
use std::path::{Path, PathBuf};

pub(super) fn setup() -> (PathBuf, Store, PathBuf) {
    let root = std::env::temp_dir().join(format!("apiarist-asset-test-{}", uuid::Uuid::new_v4()));
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let store = Store::open(&data.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    (root, store, workspace)
}
```

### 5.2 临时资源用 RAII / 唯一命名 + 清理【通用】

- 文件/目录夹具用 `std::env::temp_dir()` + **唯一名**（uuid）避免并发冲突，用毕 `remove_dir_all` 清理；或封装实现 `Drop` 的 `TempDir`，靠 RAII 自动回收（Rust Patterns ch14【cite 5】）。
- 数据库用内存库或临时库；事务型副作用用事务回滚隔离。
- 禁止用例间共享可变全局状态；每个用例自给自足（test independence）。

### 5.3 测试工具 feature 门控【通用】

仅供测试使用的公开工具函数应 feature 门控（`M-TEST-UTIL`），避免混入生产构建面。

---

## 6. 依赖替身与 mock

### 6.1 首选 trait 依赖注入 + 手写替身【通用】

Rust 的 trait 系统天然支持依赖注入，**多数场景不需要 mock 框架**。把外部依赖（时钟、HTTP、进程、模型上游）抽象成 trait，生产注入真实现，测试注入手写替身：

```rust
trait Clock { fn now(&self) -> std::time::Instant; }

struct MockClock { fixed: std::time::Instant }
impl Clock for MockClock { fn now(&self) -> std::time::Instant { self.fixed } }
```

依据：Rust Patterns ch14「Mock via trait generics + test doubles, not mock frameworks」「prefer real dependencies in integration tests, trait-based mocks in unit tests」【cite 5】。

### 6.2 何时引入 mock 框架【取舍】

依赖图复杂、需大量声明式桩/期望校验时，可用 `mockall`（`mock!` 宏）或 `traitstub`（零依赖声明式宏）。引入前须按 AGENTS.md §4 在交付说明写清 crate 名、版本、用途与新增构建面。**apiarist 现状**：以手写假上游/假内核为主（[tests/worker_tool_loop/fakes.rs](/crates/apiarist-core/tests/worker_tool_loop/fakes.rs)、UI 的 `KernelClient` 测试缝），未引入 mock 框架；新增须评审。

### 6.3 I/O 与系统调用必须可 mock【通用】

`M-MOCKABLE-SYSCALLS`：I/O 与系统调用不得写死在业务逻辑里，须经可替换边界，否则该路径无法单测。

### 6.4 集成测试优先真依赖【通用】

集成测试尽量用**真实**依赖（真 git、真临时库、真 WS），单元层才用替身。替身只用于「真依赖不可控/太慢/有副作用」的单元场景。

---

## 7. 专项测试手法

### 7.1 属性测试（proptest）【通用】

输入空间大、想覆盖「没想到的边界」时，用 `proptest` 生成随机输入并自动收缩到最小反例。典型性质：往返（roundtrip）、幂等、不变量保持。

```rust
proptest! {
    #[test]
    fn reverse_twice_is_identity(v in prop::collection::vec(any::<i32>(), 0..100)) {
        assert_eq!(reverse(&reverse(&v)), v);
    }
}
```

依据：Rust Patterns ch14【cite 5】、proptest 文档【cite 10】。【取舍】`proptest` 用显式 `Strategy`、收缩控制强；`quickcheck` API 更小、基于类型自动派生。apiarist 未引入，**引入前按 AGENTS.md §4 评审**。

### 7.2 基准测试（criterion）【通用】

性能结论必须有固定负载基准，禁止凭感觉。用 `criterion` 做统计严谨的基准并产出 HTML 报告。apiarist 的 NFR-06「性能无数字门槛」正缺此证据（见 13-nfr §2.2），补基准时在此登记。

### 7.3 文档测试【通用 + testing.md】

公开 API 至少 1 个可运行 `# Examples`；需要演示 panic 的示例用带 `should_panic` 属性的代码块。文档测试让「过期文档」变成编译失败而非静默谎言（Rust SME Cookbook【cite 6】）。

### 7.4 panic 行为测试【通用】

测溢出/断言等 panic 时用 `#[should_panic(expected = "...")]`；注意 debug/release 差异（如整数溢出检查仅 debug 开启），必要时 `#[cfg(debug_assertions)]` 门控或改用 `checked_*`（Rust Patterns ch14【cite 5】）。

---

## 8. 可靠性：杜绝 flaky

**Flaky 测试比没有测试更糟**——它在无关 PR 里随机失败、污染整套测试集的可信度、浪费 CI 资源。依据 rustc-dev-guide【cite 3】。【本仓】落地要求：

- 所有用例**可复现、可靠**：不依赖时间/网络/随机/执行顺序（见 §4.3）。
- 并发用例用唯一资源名（uuid 临时目录），避免相互踩踏。
- 昂贵/慢用例用 `#[ignore]` 标记，默认跳过，CI/本地按需显式运行；`#[ignore]` 须注明**为什么慢/为何跳过**。
- 发现 flaky 先修根因（隔离、去时序依赖），**不得**用重试掩盖。

---

## 9. 本仓门禁与纪律【本仓】

### 9.1 测试以准确可靠覆盖为准，基线口径见 AGENTS.md §3【本仓】

- **测试的唯一要求是准确可靠地覆盖 apiarist 各项功能**（2026-12-11 用户裁定；此前「只增不减」表述系臆造，作废）。零断言、名不副实、无法甄别回归的用例必须修正或删除——不可靠用例比没有用例更糟（§8 同旨）。基线数字只作观测，以实跑为准。
- **全量回归的运行时机制**（2026-12-09 裁定，AGENTS.md §1）：开发迭代与单卡验收只跑定向检查（模块级 `cargo test -p <crate> --lib <路径>`、fmt/clippy 限受影响 crate）；全量回归在每个编排批次最后一个任务结束后统一跑一次；pre-commit 钩子不变，提交仍强制五条门禁。
- 计数**以 `cargo test --workspace` 为准**，禁止用 `grep -c "#\[test\]"`——本仓还有 `#[gpui::test]`。
- 增删用例后同步更新 AGENTS.md §3 的基线口径说明。

### 9.2 五道门禁，提交即验证【本仓】

pre-commit（`git config core.hooksPath .githooks`，clone 后需重跑一次）自动执行，任一失败阻断提交；**不得** `--no-verify` 绕过：

```bash
cargo test --workspace                                  # 全绿
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings   # 零警告
bash scripts/check_rs_lines.sh                          # 单文件 < 300 行
python3 scripts/unwrap_scan.py --gate                   # 生产 panic 点 = 0
```

> 300 行门禁会挤占测试空间：**测试放独立文件/目录模块**（`src/<模块>/tests/` 或 `tests/`），不要硬塞进生产源文件。

### 9.3 无 CI，本地执行【本仓】

仓库暂无 `.github/workflows`，测试依赖本地执行。派发本地模型任务时，单卡验收以定向检查为准（模块级测试、fmt/clippy 限受影响 crate），全量回归批次末统一跑一次（2026-12-09 裁定，AGENTS.md §1），提交仍由 pre-commit 五条门禁强制；新建文件须先由编排者落地再派发接线任务（避免锚点预检因文件不存在失败，见项目记忆）。

### 9.4 UI 测试纪律【本仓】

- 无头 UI 测试走 `crates/apiarist-view/src/ui/tests_harness/` 基座（真实 `ApiaristView` + 假内核 `KernelClient`），**不**新写影子 harness。
- 可交互元素的 `.debug_selector()` 必须登记进 `ui/test_selectors.rs` 契约表（kebab-case、稳定键、禁中文文案）。
- 模型可读写的 JSON 场景放 `crates/apiarist-view/tests/ui/scenarios/`；资产盘点用 `bash scripts/ui_test_inventory.sh --gate`。

---

## 10. 反模式清单

以下做法会破坏测试价值，评审见即打回（综合 rustc-dev-guide「Test Sabotage Field Manual」与社区共识）：

| 反模式 | 为什么坏 | 正解 |
|---|---|---|
| 用 issue 号当名字（`issue-123.rs`） | 无法过滤、需翻 git 考古 | 以行为命名，issue 号进注释 |
| 用例巨大、塞无关分支 | 失败定位难、噪音多 | 拆小、一用例一行为 |
| 无注释说明意图/背景 | 后人看不懂防的是什么 | `//!` + 关键注释 + 链接 |
| `ignore-*`/`#[ignore]` 不写原因 | 无法判断是否该修 | 注明为何跳过 |
| 自证预言断言 | 永远绿、抓不到 bug | 期望值来自独立真值 |
| 共享可变全局状态 | 顺序依赖、flaky | 用例自给自足 |
| 依赖时间/网络/随机 | flaky | 注入可控替身 |
| 为测试把内部项升 `pub` | 破坏封装 | 用目录测试模块触达私有项 |
| flaky 用重试掩盖 | 掩盖根因、浪费资源 | 修隔离/时序根因 |
| 测试放生产文件撑爆 300 行 | 触发门禁、难维护 | 独立测试文件/目录模块 |

---

## 11. 交付前测试自查表

在 `rust-best-practices` checklist（§6 单元覆盖、§7 集成覆盖错误场景、§10 全绿）基础上，逐项核对：

| # | 检查项 | 判定 |
|---|---|---|
| T1 | 落点正确（内联 / 目录模块 / 顶层 / UI 基座） | §1.2 规则 |
| T2 | 函数名为裸描述句，无 `test_` 前缀 | §2.1 |
| T3 | 文件名按职责，无 misc/helpers/utils | §2.3 |
| T4 | 一用例一行为，AAA 三段清晰 | §3 |
| T5 | 断言带消息、断具体值、错误区分种类（枚举 `matches!` / anyhow 断文案或 downcast） | §4.1 |
| T6 | 无自证预言断言 | §4.2 |
| T7 | 无时间/网络/随机/顺序依赖 | §4.3、§8 |
| T8 | 边界矩阵覆盖（空/0、界上、越界、正常） | testing.md §3 |
| T9 | 每个错误变体至少 1 个用例触达 | checklist §7 |
| T10 | 临时资源唯一命名 + 清理，无共享可变状态 | §5.2 |
| T11 | `#[ignore]` 注明原因 | §8 |
| T12 | 测试代码内才允许 unwrap/expect | §3.4 |
| T13 | `cargo test --workspace` 全绿且计数已登记 | §9.1、§9.2 |

---

## 附录 A：调研来源

按源分级（P0 官方 > P1 权威二手 > P2 社区）。所有结论均可回读，未核实项不写入本文。

**P0 官方**

1. The Rust Programming Language — ch11.1 *How to Write Tests* — https://doc.rust-lang.org/book/ch11-01-writing-tests.html
2. The Rust Programming Language — ch11.3 *Test Organization* — https://doc.rust-lang.org/book/ch11-03-test-organization.html
3. Rust Compiler Development Guide — *Best practices for writing tests*（rustmax 镜像）— https://www.rustmax.net/library/rustc-dev-guide/tests/best-practices

**P1 权威二手**

4. Pragmatic Rust Guidelines — *Checklist*（`M-INTEGRATION-TESTS` / `M-TEST-UTIL` / `M-MOCKABLE-SYSCALLS` / `M-TAUTOLOGICAL-TESTS`）— https://microsoft.github.io/rust-guidelines/guidelines/checklist/index.html
5. Rust Patterns & Engineering How-Tos — ch14 *Testing and Benchmarking Patterns* — https://microsoft.github.io/RustTraining/rust-patterns-book/ch14-testing-and-benchmarking-patterns.html

**P2 社区**

6. Rust SME Cookbook — *Testing Basics* / *The Rust Testing Model* — https://rust.codeguides.io/testing/testing-basics/
7. Saluki — *Testing patterns*（裸描述句命名、文件名单测试同名）— https://datadoghq.dev/saluki/development/testing-patterns
8. Rust Brasil — *Testes em Rust: Estratégias e Boas Práticas (2026)*（描述性命名、一测试一断言、独立性、无副作用）— https://www.rustlang.com.br/blog/testes-rust-estrategias-boas-praticas-2026/
9. ck — *Testing Guidelines*（单元同文件、集成入 `tests/`）— https://charleswiltgen.github.io/ck/contributing/testing.html

**工具/生态**

10. proptest — https://crates.io/crates/proptest （属性测试，显式 Strategy + 收缩）
11. criterion — 基准测试（经 Rust Patterns ch14 引介）
12. mockall — 声明式 mock（经 Google Cloud Rust 文档引介）— https://docs.cloud.google.cn/rust/docs/mocking
13. traitstub — 零依赖声明式 trait 桩 — https://crates.io/crates/traitstub

**本仓内部依据**

- [AGENTS.md](/AGENTS.md) §1 门禁、§3 编码惯例与测试基线
- `rust-best-practices` skill：[references/testing.md](file://~/.workbuddy/skills/rust-best-practices/references/testing.md)、[references/checklist.md](file://~/.workbuddy/skills/rust-best-practices/references/checklist.md)
- [13-nfr-testing-traceability.md](tech/13-nfr-testing-traceability.md)（测试资产与缺口台账）

## 附录 B：未决与边界

- 本文不裁定是否引入 `proptest` / `criterion` / `mockall`——这些属依赖变更，须按 AGENTS.md §4 单独评审并在交付说明登记构建面。
- 性能基准（NFR-06）目前无证据，补 `criterion` 基准后回写 13-nfr §2.2 与本文 §7.2。
- 社区命名两派（`test_` 前缀 vs 裸描述句）已按 apiarist 现状裁定为后者；若未来全仓迁移成本变化，须以 ADR 正式改判，不得静默漂移。