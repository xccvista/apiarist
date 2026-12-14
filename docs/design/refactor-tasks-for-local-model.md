# apiarist 重构任务清单（面向本地模型 qwen3-coder-next-flash 执行）

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 日期：2026-12-03
> 用法：每个任务卡（T 编号）是一次完整的「模型会话」单元：输入一个卡片 + 卡片列出的文件；输出一次 commit。
> 模型约束适配：单卡改动 ≤ 3 个源文件；单卡新增/移动代码 ≤ 400 行；所有验证用命令显式给出，模型不需要自己发明验证方式。

---

## 0. 当前基线状态（2026-12-03 实测）

> **2026-12-03 更新（P0 + P1 均已完成）**——fmt / clippy `-D warnings` / test 三绿（当时 190 项，现 197）；行数门禁 4 个超限文件已全部处理（3 个目录化 + 1 个已拆分，白名单归零）。下表为**开工前快照**，保留供追溯。

**P1 完成记录（实际产出，以此为准）**：

| 卡 | commit | 结果 |
|---|---|---|
| T1.1 | `3fc9743` | `orchestrator.rs`(1156) → `orchestrator/`：`mod.rs` `types` `consts` `lifecycle` `tick` `dispatch` `verification` `outbox` `helpers` `tests/`（10 文件，最大 `tick.rs` 214） |
| T1.2 | `91184bd` | `client.rs`(786) → `client/`：`mod.rs` `endpoint` `job` `ensure` `guard` `rpc` `connection` `event` `tests`（9 文件，最大 `connection.rs` 154） |
| T1.3 | `5866888` | `mcp/registry.rs`(556) → `mcp/registry/`：`mod.rs`(167) `lifecycle`(120) `discovery`(215) `query`(51) `call`(55) |
| T1.4 | `38fcfa8` | `endpoint/prompt_1.rs`(440) → `endpoint/prompt.rs` 改名 + 行数门禁白名单豁免 |

**与任务卡的偏差（重要的经验，后续卡按此调整）**：T1.2/T1.3 的卡里写的是「扁平的兄弟文件 + 字段升 `pub(crate)`」，实际采用**目录模块**，因为 `mod.rs` 里声明的类型其字段对**子模块天然可见**（子模块是祖先模块的后代），拆分不需要放宽任何字段可见性。T1.2 只放宽了 4 个跨文件调用的方法，T1.3 同理。P2 及以后的拆卡一律用「目录模块 + `mod.rs` 存类型」形态，能少写一大批 `pub(super)`。

### 行数门禁豁免登记

`scripts/check_rs_lines.sh` 支持白名单，白名单必须同时写理由（脚本内）并在此登记：

| 文件 | 行数 | 豁免理由 |
|---|---|---|
| （空） | — | — |

> **2026-12-03 更新**：唯一的豁免条目 `endpoint/prompt.rs`（440 行）已在 T3.14 中
> 按阶段拆分（`prompt.rs` 295 + `prompt_round.rs` 257 + 测试 212），白名单归零。
> 未登记的文件超 300 行，门禁仍然失败（已验证：插入 310 行探针 → exit 1）。


| 项 | 状态 | 证据 |
|---|---|---|
| `cargo fmt --all -- --check` | ✅ 通过 | exit 0 |
| `cargo check --workspace`（lib） | ✅ 通过 | dev profile Finished |
| `cargo clippy --all-targets -- -D warnings` | ❌ apiarist-core 22+14 个 error（→ P0 后 ✅） | /tmp/apiarist_clippy.txt |
| `cargo test --workspace` | ❌ **编译失败**（E0603 两处）（→ P0 后 ✅ 190 项） | apiarist-cli / apiarist-view 引用被拆分收紧可见性的常量 |
| 行数门禁 `scripts/check_rs_lines.sh` | ❌ 4 个文件 ≥300 行 | orchestrator 1158 / client 786 / mcp/registry 556 / endpoint/prompt_1 440 |
| `#[test]` 基线 | **197**（core 158 + view 39；P0 时为 190，T3.14 新增 7 个流式单测） | 每批拆分后必须 ≥197 |
| 生产代码 unwrap/expect/panic | **238 处**（精确口径：排除 tests 目录/test_*.rs/`#[cfg(test)]` 块） | 主要在 state/ (~140) 与 orchestrator/mcp/client |
| 工作树 | ⚠️ 不干净（→ T0.1 已归位） | provider.rs→provider/ 拆分未提交；capability.rs/industry.rs 旧文件删除未提交 |

**结构性问题（本轮要治的）：**

1. **按行数硬切的后遗症**：约 90 个编号文件（`misc_1..26`、`state/*_1.._4`、`dispatch/*_1.._5`、`args_1..4` 等）。view 的 misc 系列合计 ~7200 行，与所在面板（industry/knowledge/asset…）内容重叠，可发现性差。这是上一轮「每个文件 <300 行」计划（`rust-file-split-plan.md`）的遗留：目标达成了，但命名无含义。
2. **上一轮拆分引入的可见性回归**：audit/chain 拆分后 `CHAIN_GENESIS`、`SEGMENTS` 变私有，两个下游 crate 编译失败 → **test/clippy 门禁目前是红的，任何新重构前必须先修基线**。
3. **4 个文件超 300 行门禁**，其中 `orchestrator.rs`（1158 行、24 个方法、生产 unwrap 10 处）是核心，同时是「未拆分 + 未合规」双重欠账。

**已确立的项目规范（做对的部分，后续任务必须沿用）：**

- 目录模块模式：`X/mod.rs`（声明 + 轻量类型 + 重导出）+ 职责文件 + `X/tests/`。
- 兄弟模块互访用 `pub(crate)`（state 的测试辅助 `map_*_row` 是范例）。
- 门禁：`scripts/check_rs_lines.sh`（<300 行）+ `local_review.py`（本地模型 review 批次）。

---

## 1. 执行协议（每个任务卡通用，模型必须遵守）

```
开始：
  1. git status 确认干净（不干净就停止并报告，不要继续）。
  2. git checkout -b refactor/<卡号>   （或由编排者指定分支）
做卡期间：
  3. 只做卡片「步骤」列出的操作。禁止顺手修 bug、改逻辑、改格式、改命名（卡片明确要求的除外）。
  4. 禁止改动卡片「禁改清单」之外的任何文件。
  5. 代码移动 = 整段原样剪切粘贴；除可见性标记（pub(crate)）和 use 语句外不得改动任何一行。
  6. 禁止 unwrap/expect/panic!/unsafe 新增；禁止把私有项直接放大到 pub（只允许 pub(crate)/pub(super)）。
验证（顺序执行，任一失败 → 修复 → 重跑；两轮修不好 → git checkout . 回退并如实报告）。
  ⚠ 2026-12-09 口径修订：单卡验证只跑定向检查（第 9/10 步），不跑全量
  `cargo test --workspace`——全量回归在每个编排批次最后一个任务结束后统一跑一次
  （AGENTS.md §1）；pre-commit 钩子不变，第 11 步提交仍触发五条全量门禁：
  7. cargo check --workspace
  8. bash scripts/check_rs_lines.sh          （P0 卡可跳过，P1/P2 卡必须过）
  9. cargo test -p <crate> --lib <模块路径>  （定向：本卡用例 + 受影响模块，0 failed）
 10. cargo clippy -p <受影响 crate> --all-targets -- -D warnings   （只允许比基线减少，不允许增加）
提交：
 11. git add -A && git commit -m "refactor(scope): <卡号> <一句话>"
报告（固定格式输出，供编排者验收）：
  结论：完成 / 受阻
  改动文件：<列表>
  测试数：前 <N> → 后 <M>
  clippy error 数：前 <N> → 后 <M>
  未尽事项 / 发现的异常：<无 或 列表>
```

**编排者注意**：卡与卡有依赖时按编号顺序串行；标了 `[独立]` 的可并行。每卡验收后立刻 merge 回主干，不留长分支。

---

## 2. Phase 0 —— 修红基线（P0 全完成后，门禁恢复全绿）

### T0.1 工作树归位（编排者手动执行，不给模型）

provider/ 与 capability、industry 的旧文件删除是上一轮拆分的未提交尾巴。

```
cargo check --workspace    # 确认编译通过
git add -A
git commit -m "refactor(core): 提交 provider/ 目录化与 capability/industry 旧文件清理"
```

验收：`git status --short` 为空。

### T0.2 修复 E0603 可见性回归 [独立]

**背景**：audit、chain 拆成目录模块时，`CHAIN_GENESIS`、`SEGMENTS` 从 crate 根私有变成更深层私有，下游引用断裂。**修法是在模块根补重导出，保持对外路径不变，不改下游代码。**

涉及文件（2 个）：
- `crates/apiarist-core/src/audit/mod.rs`
- `crates/apiarist-core/src/chain/mod.rs`

步骤：
1. 打开 `audit/mod.rs`：找到 `CHAIN_GENESIS` 定义所在子模块（应为 `consts.rs`），确认 mod.rs 当前 `mod consts;`。在 mod.rs 增加一行 `pub use consts::CHAIN_GENESIS;`（若 consts 已整体 `pub use`，则把该常量本身从 `pub(crate) const` 升为 `pub const`）。
2. 对 `chain/mod.rs` 的 `SEGMENTS` 做同样处理。
3. 判断依据：修复后 `crates/apiarist-cli/src/commands/audit.rs:68` 的 `apiarist_core::audit::CHAIN_GENESIS` 与 `crates/apiarist-view/src/ui/helpers_chain.rs:47` 的 `apiarist_core::chain::SEGMENTS` 能编译。

验证命令（除通用门禁外，必须跑）：`cargo test --workspace 2>&1 | grep -E "E0603|error|test result"`
回退：`git revert HEAD`
禁改：两个下游引用文件本身；其他常量可见性。

### T0.3 清理 unused imports [独立]

**背景**：上轮拆分复制代码时带下来的死 import，17 处左右。

涉及文件：clippy 报告列出的所有文件（跑步骤 1 获取实时清单，不要凭本文档猜）。

步骤：
1. `cargo clippy --all-targets 2>&1 | grep -A2 "unused import"` 得到 `文件:行号` 清单。
2. 逐条删除该 import 行。只删 unused import，不删其他任何东西。

验证：`cargo clippy --all-targets 2>&1 | grep -c "unused import"` 输出 0。
禁改：函数体、逻辑、其他 warning。

### T0.4 收敛 state 测试辅助 table_exists 的 13 份拷贝 [独立]

**背景**：`crates/apiarist-core/src/state/test_*.rs` 13 个文件各复制了一份 `fn table_exists`，其中 12 份没被使用 → clippy `dead_code` 13 个 error。

涉及文件：`crates/apiarist-core/src/state/test_helpers.rs`（新建）+ `state/mod.rs` + 13 个 `test_*.rs`。分两批做，每批 ≤7 个测试文件。

步骤（每批）：
1. 新建 `state/test_helpers.rs`，从 `test_misc_1.rs:11` 原样拷贝 `table_exists`，签名改为 `pub(crate) fn table_exists(conn: &rusqlite::Connection, name: &str) -> bool`。
2. `state/mod.rs` 的 `#[cfg(test)] mod ...` 声明区加 `#[cfg(test)] mod test_helpers;`。
3. 对批内每个 `test_*.rs`：删除本地 `table_exists` 定义，在文件顶部 `use` 区加 `use super::test_helpers::table_exists;`（若文件内已有 `use super::*;` 则改为 `use super::{test_helpers::table_exists, *};` 或按现有风格显式列出）。
4. 每批完成后跑验证，再开始下一批。

验证：`cargo clippy --all-targets 2>&1 | grep -c "table_exists.*never used"` → 0；`cargo test -p apiarist-core` 全绿且测试数不变。
回退：`git revert HEAD`（每批一个 commit）。

### T0.5 apiarist-core clippy 惯用法修复 A [独立]

**范围**（P0 期 clippy 报告中的非结构类问题，逐项按 clippy 官方建议修）：
- `needless_return`、`collapsible_if`、`single_match`、`useless_format`、`useless_conversion`、`clone_on_copy`（`Option<i64>` 去 clone）、`unnecessary_map_or`、`unused doc comment`：机械修复，照 clippy 提示改。
- `let_unit_value` 3 处（含 `endpoint/dispatch/set_config_option.rs:60`）：`let x = f();` 其中 f 返回 `()` → 改为直接 `f();`。
- `&PathBuf` → `&Path`（`permission/helpers.rs:99`）：签名改 `&Path`，检查所有调用点传 `path.as_path()` 或 `&path` 均可编译。
- `unused import` 2 处 provider/ 下（若 T0.3 未覆盖）。

约束：每处只允许最小改动；每改一处立即 `cargo check -p apiarist-core`。
验证：`cargo clippy --all-targets -p apiarist-core 2>&1 | grep "^error" | grep -v "too many arguments\|module_inception\|private_interfaces\|glob"` 应为空。
注意：本卡**不修** too_many_arguments / module_inception / glob import，留给 T0.6。

### T0.6 apiarist-core clippy 结构类修复 [独立]

- `too_many_arguments (8/7)` 3 处（`state/migrations.rs:115/122/129` 附近）：新增 `private_interfaces` 相关处理——把第 8 个参数并入已有的参数结构体，或给函数加 `#[allow(clippy::too_many_arguments)]` 并在函数上方注释说明为什么 8 个参数合理（迁移函数场景通常合理）。**优先 allow + 注释**，不重构签名（避免行为风险）。
- `module_inception` 1 处（`provider/mod.rs:11`，`mod provider` 同名）：按 clippy 提示重命名内部模块或在 mod.rs 加 `#[allow(clippy::module_inception)]` + 一行注释。优先重命名内部模块（如 `provider::provider` → `provider::inner`）并更新引用。
- `glob import doesn't reexport anything` 1 处（`provider/mod.rs:11` 的 `pub(crate) use client::*;`）：把 `client.rs` 中需要的项显式列出替换 glob。

验证：`cargo clippy --all-targets -p apiarist-core 2>&1 | grep -c "^error"` → 0。
通过标准：apiarist-core lib 与 lib test 两个 target 的 clippy 全绿。

### T0.7 apiarist-view / apiarist-cli clippy 清零 [独立，依赖 T0.3]

跑 `cargo clippy -p apiarist-view -p apiarist-cli --all-targets -- -D warnings`，把剩余 error（unused import `gpui_kit::*` 系列 15 处、`unused field repository`、`unused doc comment` 等）全部清零。全部是删行/加 `#[allow]` 级别的机械操作。
通过标准：workspace 级 `cargo clippy --all-targets -- -D warnings` **首次全绿**。

**P0 出口条件**：fmt / clippy / test 三绿；check_rs_lines 只剩已知 4 文件（P1 处理）。

---

## 3. Phase 1 —— 4 个超限文件目录化（P0 全绿后开始）

拆分模板（照 `assets/` 或 `worker/` 的既有模式）：原 `X.rs` 变为 `X/`，`mod.rs` 只留 mod 声明 + 类型/常量重导出 + ≤30 行注释；方法整段搬移，`impl` 块随职责分组；`tests` 若存在保持原位。**纯移动，零逻辑改动。**

### T1.1 orchestrator.rs → orchestrator/ 目录模块（拆成 4 卡）

目标结构（方法归属照抄，行为零改动）：

```
orchestrator/
  mod.rs            ← pub struct Orchestrator + 常量(TICK_MS 等) + mod 声明 + pub use（≤120 行）
  lifecycle.rs      ← new / with_workers / with_backend / build / spawn / recover_on_start / subscribe / scheduler_state / model_calls（~110 行）
  tick_scope.rs     ← tick / tick_scope / worker_available / is_terminal（~245 行）
  dispatch.rs       ← dispatch_execution / dispatch_verification / verify_task（~200 行）
  verification.rs   ← coalesce / verify_window / emit_deterministic_verified / required_verified（~180 行）
  outbox.rs         ← drain_outbox / emit / spawn_lease_keeper / budget_limits / count_external_events（~90 行）
  tests.rs          ← 原 mod tests 原样迁移（cfg(test)）
```

- **T1.1a**：建目录与 `mod.rs`（结构体、常量、`mod` 声明、重导出），删除原 `orchestrator.rs`，所有方法临时放 `impl` 在原位——本卡仅保证 `cargo check` 通过。
- **T1.1b**：把 lifecycle + tick 两组方法移入各自文件（兄弟模块 `impl Orchestrator` 块）。跨文件调用的私有方法升 `pub(crate)`。
- **T1.1c**：移入 dispatch + verification 组。
- **T1.1d**：移入 outbox 组 + tests，跑全门禁。
- 特殊点：`Orchestrator` 字段保持私有（同目录模块是后代，可直接访问）；`budget_limits` 是 `pub fn`，在 mod.rs 重导出保持 `apiarist_core::orchestrator::budget_limits` 路径。
- 每卡验收：编译 + 测试数不变 + 该文件 <300 行。

### T1.2 client.rs → client/ 目录模块（拆成 3 卡）

```
client/
  mod.rs        ← pub use：Client / KernelGuard / EventClient / KernelEvent / ensure_kernel / endpoint_info
  endpoint.rs   ← endpoint_info / ws_url / port_alive / find_kernel_exe（~75 行）
  kernel.rs     ← mod job / KernelGuard / impl Drop / request_graceful_shutdown / ensure_kernel（~240 行）
  client.rs     ← Client / ClientCommand / connect_and_handshake / serve_connection / reconnect_delay（~280 行）
  event.rs      ← KernelEvent / EventClient（~130 行）
  tests.rs
```

- **T1.2a**：mod.rs + endpoint.rs + kernel.rs。
- **T1.2b**：client.rs + event.rs。
- **T1.2c**：tests 迁移 + 门禁收尾。
- 特殊点：`type KernelWs/KernelSink/KernelStream` 被多个新文件用 → 放 `client/mod.rs` 并 `pub(crate) type`。

### T1.3 mcp/registry.rs 拆分（拆成 2 卡）

```
mcp/
  registry.rs   （保留为目录内文件，或拆为下列）
  registry_types.rs ← McpToolRef / ServerStatus(+to_value) / Slot / RegistryState / type Client（~80 行）
  registry.rs       ← McpRegistry / new / with_store / definitions / lookup / status_json / status_of（~180 行）
  registry_conn.rs  ← connect_all / connect_one / rebuild_locked / mark_unavailable / shutdown / reload / enable（~230 行）
  registry_tools.rs ← apply_tools / log_tool_budget（~170 行）
```

- **T1.3a**：registry_types.rs + registry.rs 瘦身。
- **T1.3b**：registry_conn.rs + registry_tools.rs。
- 特殊点：`RegistryState` 字段需 `pub(crate)`（跨兄弟文件访问）；`apply_tools` 141 行是最大单体，本阶段**不拆函数**（属于逻辑重构，另立卡）。
- ✅ **实际落地（`5866888`）**：未按上面的扁平方案，改为 `mcp/registry/` 目录模块 —— `mod.rs`(类型 + `new`/`with_store`) / `lifecycle.rs` / `discovery.rs` / `query.rs` / `call.rs`。类型与字段全部保持**私有**，只有 4 个跨文件方法标 `pub(super)`（`connect_one` / `rebuild_locked` / `status_of` / `log_tool_budget`）。逐函数文本比对确认 17 个函数体与拆分前一致。

### T1.4 endpoint/prompt_1.rs → endpoint/prompt.rs（重命名 + 预拆评估）

- **T1.4a** [独立]：`git mv prompt_1.rs prompt.rs`，更新 `endpoint/mod.rs` 的 `mod prompt_1;` → `mod prompt;` 及全部 `prompt_1::` 引用（grep 确认 0 残留）。函数 `run_prompt` 保持单文件不拆——440 行虽超门禁但高内聚；**例外处理**：在 `check_rs_lines.sh` 加白名单行并在本文档记录豁免理由（单函数工具循环，拆分需先抽阶段，属逻辑重构）。
- **T1.4b**（逻辑重构，**后置到低优先级**，不在本轮）：按注释边界抽 `prompt/prepare.rs`（命令解析、端点绑定、工具快照）与 `prompt/turn.rs`（流式循环），每步独立可回退。

**P1 出口条件**：`bash scripts/check_rs_lines.sh` 通过（含 T1.4a 白名单），门禁全绿。

> ✅ **P1 出口已达成（2026-12-03）**：行数门禁 PASS、fmt PASS、clippy `-D warnings` PASS、test PASS。可以进入 Phase 2。
> （当时 `endpoint/prompt.rs` 走白名单豁免；该文件已在 T3.14 拆分，白名单现为空。）

---

## 4. Phase 2 —— 编号文件职责化改名（治「硬切后遗症」，机械卡）

> ✅ **Phase 2 已完成（2026-12-03）**：全仓 `*_[0-9].rs` 从 **108 个归零**，共 5 个 commit（`5643439` `9cb7ec0` `95447cd` `d857ca4` `8f134c9` + `dd84a98`）。
>
> | 组 | 文件数 | 结果 |
> |---|---|---|
> | 2-A cli args | 4 | `args_1..4` → `command` / `records` / `orchestration` / `runtime` |
> | 2-A cli commands | 4 | `knowledge_1/2` → `knowledge_spec`/`knowledge_card`；`industry`/`industry_2` → `industry_pack`/`industry_lifecycle` |
> | 2-B dispatch | 13 | 按 RPC 域：`industry_pack`/`industry_binding`、`orchestration_scope_edit`/`..._scope_lifecycle`/`..._task_execution`/`..._status`/`..._schedule`、`session_lifecycle`/`session_settings` 等 |
> | 2-C state | 45 + 1 删 | `types/selects/helpers/schema` 分层命名 + 各业务域；19 个 `test_*_1` 去掉数字后缀；删掉空文件 `selects_3.rs` |
> | 2-D view | 26 + 16 + 3 目录 | `misc_1..26` 按面板命名（渲染文件带 `_render` 后缀），3 个「模块根 + 同名子目录」同步改目录名；最后 16 个按动作域命名 |
>
> **四条实测经验（后续卡必读）：**
> 1. **改名是纯机械活，别让小模型碰文件**。模型没有写文件能力，用 `scripts/propose_renames.py` 把「结构清单」喂给它、只收「旧名→新名」的 JSON，落盘由脚本做（`git mv` + 父 `mod.rs` 声明替换 + 残留 grep + `cargo check`）。
> 2. **inventory 决定产出质量**。第一版没提取 RPC 方法串，模型只能看到「第 N 片」，于是把 `_1` 换成 `_first`（同义改写）；补上 `"a/b/c"` 方法提取后，同一模型给出的就是真实功能分组。**给的信息不够时，模型只会照抄你给的唯一信号。**
> 3. **必须校验顺序词**。把 `_first/_second/_third` 加进禁用词，否则「改了名但没换信息量」的方案会被当成通过。
> 4. **`X.rs` + `X/` 是合法且推荐的模块形态**（Rust 2018 非 `mod.rs` 模块根）。`misc_17.rs` 里 `mod kn_cards;` 解析到 `misc_17/kn_cards.rs`。这类文件改名必须**同步改子目录名**，否则子模块找不到文件；只看 `misc_17/` 目录会误判成死代码。
>
> 编排者仍需复核：模型在 `cli-cmd` 组给过 `knowledge_cmd`/`industry_cmd`（空转命名，且与已有 `industry.rs` 撞语义），该批被否、由人读代码重定。


> 改名卡是纯机械操作（git mv + mod 声明 + `grep -rn` 替换引用 + `cargo check`），最适合小模型。禁止在改名卡里移动代码。

改名卡模板：

```
1. git mv <旧> <新>
2. 父 mod.rs 更新 mod 声明
3. grep -rn "<旧名>" crates/ --include="*.rs" 逐个改（应只有 mod.rs；dispatch 宏可能有路径引用）
4. cargo check --workspace && cargo test --workspace
5. commit: "refactor(<crate>): 重命名 <旧> → <新>（职责命名）"
```

### 2-A apiarist-cli（2 卡）[独立]
- T2.1：`args/args_1..4.rs` → 按 `#[derive(Subcommand)]` enum 归属改为 `args/session.rs`、`args/orchestration.rs`、`args/knowledge.rs`、`args/misc.rs`（先 `grep "pub enum\|pub struct" args_*.rs` 列归属表，再逐文件改）。`commands/knowledge_1/2.rs` → `knowledge/query.rs`、`knowledge/mutate.rs`；`commands/industry_2.rs` → 并入 `industry/`（若 commands/industry.rs 尚是单文件则先目录化，按查询/变更拆）。
- T2.2：`commands/knowledge_1/2.rs`、`industry_2.rs` 的收尾与引用清零。

### 2-B apiarist-core/endpoint/dispatch（3 卡）[独立]
先跑归属分析（编排者做，产出一张「方法名 → 目标文件」表贴进卡）：
`grep -nE "fn |\"[a-z/]+\" =>" dispatch/orchestration_*.rs` 等。
- T2.3：`orchestration_1..5.rs` → 按 RPC 动词域拆名：`orchestration/scope.rs`、`orchestration/task.rs`、`orchestration/run.rs`、`orchestration/lease.rs`、`orchestration/event.rs`（以实际方法名定名，命名来自 dispatch 的 method 字符串，不新发明）。
- T2.4：`knowledge_1/2.rs`、`industry_1/2.rs`、`project_1/2.rs`、`session_1/2.rs` → `knowledge/query.rs`/`knowledge/mutate.rs` 等「查询/变更」二元组（同域两个文件时按方法名是否含 list/get 归 query，create/set/delete 归 mutate）。
- T2.5：dispatch/mod.rs 路径引用清零 + `#[allow(clippy::module_inception)]` 若出现同名 mod。

### 2-C apiarist-core/state（3 卡）[依赖 P0]
state 的编号文件是 `impl Store` 的领域方法桶，改名方向是**合并同域编号回职责名**：
- T2.6：`schema_1..3.rs` → `schema/tables.rs`、`schema/indexes.rs`、`schema/migrations_extra.rs`（按 SQL 语句归属），`state/schema.rs` 同名冲突时保留 `schema/mod.rs`。
- T2.7：`selects_1..3.rs`、`helpers_1..3.rs` 同理按「调用方域」重命名（grep 调用点决定归属；不确定时保留原名并在报告标「待人工定名」）。
- T2.8：`*_1/_2` 二元组（assets/sessions/permissions/projects/orchestration/industry/types/knowledge_1..4）→ 在文件头写一行注释说明本文件承载该域哪一半职责，文件名按该职责改（如 `sessions/read.rs`、`sessions/write.rs`）。**每卡最多处理 4 个文件**，宁可多开卡。

### 2-D apiarist-view/ui/app/misc_1..26（4 卡起，需编排者先做映射）
misc 系列 ~7200 行，**禁止小模型自行归类**。流程：
1. 编排者（或强模型）先产出映射表：`misc_N.rs 中的 fn 名 → 目标面板文件`（按函数名前缀 `render_industry_*`→`industry/render.rs` 等机械规则 + 少量人工判断）。
2. T2.9-T2.12：按映射表执行移动卡，每卡 ≤6 个函数、≤300 行，格式同 P1 模板（复制→删除→use 修正→门禁）。
3. misc 清空后删除空文件。`misc_17/18/21` 已是目录的，只改 mod.rs 声明名。

---

## 5. Phase 3 —— 生产代码零 panic（242 处，已完成）

> **2026-12-03 完成记录（`FACT`）**：全仓生产路径 panic 点 **242 → 0**（238 `unwrap` + 4 `expect`），
> 门禁改为**编译器强制**——三个 crate 根都加了
> `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented))]`，
> 并用临时探针验证过：生产代码里写 `unwrap()` 会让 `cargo clippy -D warnings` 直接失败。
>
> **与下图原任务卡的两处偏差（重要）**：
> 1. 卡片按「每文件 ≤15 处」拆分，实际勘察后 **80% 是同一模式**：`self.conn.lock().unwrap()`
>    （201 处）+ 各结构体 `Mutex/RwLock` 取锁（约 37 处）。逐文件改 200 遍同一行不是重构，
>    而是把同一个决策复制 200 份。改为**策略集中**：新增 `apiarist_core::sync_ext`
>    （`MutexExt::lock_recover` / `RwLockExt::read_recover` / `write_recover`）承载
>    「锁毒化时取回内部数据」这一个判断 + 一段理由，`state::Store::conn()` 作为全库唯一取连接入口。
>    真正需要按语义判断的只有 **11 处**，逐个处理。
> 2. 卡片里的文件名是 P2 改名前的（`state/sessions_1.rs` 等），已作废；下表按当前文件名重列。
>
> | 类别 | 处理 | 结果 |
> |---|---|---|
> | `Store` 连接锁 | 201 处 → `Store::conn()`（1 处策略） | 27 个 state 文件零改动语义 |
> | `Mutex` 取锁 | 30 处 → `lock_recover()` | mcp / orchestrator / permission / endpoint |
> | `RwLock` 取锁 | 7 处 → `read_recover()` / `write_recover()` | mcp/registry |
> | 逻辑 `unwrap` | 11 处逐处改写（详见下表） | 0 |
>
> 11 处逻辑点的判断依据：
>
> | 位置 | 原写法 | 改法 | 依据 |
> |---|---|---|---|
> | `models.rs` `upsert` | `map(..).unwrap_or(false)` + `api_key.unwrap()` | `api_key.filter(..)` 一次解构 | 同一事实判断了两次 |
> | `mcp/transport.rs` `child_process` | `expect("validate 已保证")` | `ok_or_else(..)` | 不依赖跨函数约定 |
> | `tools/exec.rs` | `stdout.take().expect(..)` ×2 | `ok_or_else(..)` | 已 piped，但报错优于 abort |
> | `industry/import_export.rs` | `.get("id")…unwrap()` ×2 | 抽 `required_id(&Value) -> Result<String>` | 两处重复，且错误要带上下文 |
> | `client/guard.rs` `stop_with` | `is_none()` + `as_mut().unwrap()` | `let Some(child) = .. else { return }` | 同一检查做了两次 |
> | `client/ensure.rs` | `child.as_mut().unwrap().try_wait()` | `KernelGuard::try_exit_status()` | 把「复用外部内核时无子进程」的语义显式化 |
> | `apiarist-view/main.rs` | `open_window(..).expect(..)` | `if let Err(e) { fatal(..) }` | GUI 无控制台，panic 信息用户看不到 |
> | `ind_chain.rs` | `is_none()` + `unwrap()` | `else if let Some(p) = projection` | 等价且少一次断言 |
>
> **T3.13（收尾，随 P3 一并完成）**：`state/misc.rs`（254 行）是上一轮「按行数硬切」
> 遗留的杂物间 —— 一个文件里混了 8 个不相干的域：Store 构建、settings 键值、变更评审、
> 权限请求收尾、会话摘要、回收区、outbox、task 运行时。P2 只改了带编号的文件名，
> 它没有编号所以漏了。本次按**表归属**拆散（16 个方法，逐函数文本比对 100% 一致）：
>
> | 去向 | 方法 |
> |---|---|
> | `state/store.rs`（原为只有文档的空占位） | `open` / `data_dir` / `path_for_test` |
> | `state/settings_kv.rs`（新） | `settings_get` / `settings_set` |
> | `state/changes.rs` | `pending_review_dirs`（`change_reviews` 表） |
> | `state/permissions_grants_requests.rs` | `expire_pending_requests`（`permission_requests` 表） |
> | `state/sessions_messages.rs` | `replace_with_summary`（`messages` 表） |
> | `state/trash.rs`（新） | `insert_trash_item` / `mark_trash_restored` |
> | `state/orchestration_task_runtime.rs`（新） | `escalate_watchdog` / `tick_budget` / `submit_claim` |
> | `state/outbox.rs`（新） | `pending_outbox` / `mark_outbox_delivered` / `mark_outbox_failed` |
>
> 顺带处理两个死占位：`state/tests.rs` 是 `#![cfg(test)]` 空模块（所有测试实际在
> `test_*.rs`），删除；`state/store.rs` 是只有一行模块文档的空文件，正好用来放
> `open` / `data_dir`。分节注释（如「---------- 写意图仲裁 ----------」
> 挂在 `settings_get` 上方）一并删除 —— 它们与实际内容不符，比没有更糟。
>
> **T3.14（P1 遗留的 T1.4b，已完成）**：`endpoint/prompt.rs` 的 `run_prompt` 原本 424 行，
> 一个循环里塞了「组装请求 → 消费流 → 落库 → 执行工具 → 判停」五件事。按**阶段**而非
> 按行数拆出 `endpoint/prompt_round.rs`：
>
> | 抽出的步骤 | 为什么它该独立 |
> |---|---|
> | `collect_round`（流式收集） | 只累积与转发、**不碰数据库**，因此可以用假流单独测 |
> | `persist_assistant_row`（落库） | 承载「带 tool_calls 时正文为空也必须写」这条持久化规则 |
> | `run_tool_batch`（工具批） | 承载「assistant.tool_calls 与 tool 消息一一对应」这条协议约束 |
> | `record_system_note`（系统提示） | 原来两处 7 参数调用逐字重复，合并后各 1 行 |
>
> 结果：`prompt.rs` 441 → 295 行，`prompt_round.rs` 257 行，**白名单归零**。
> 行为等价性用两种方式核对：① 三个函数体与原文逐行比对，差异只有参数名、
> `anyhow::` 前缀、字段简写、以及「取消时由 `break` 改成返回值」这四处预期改动；
> ② 新增 7 个单测覆盖原来完全没有测试的流式分支（分片合并 / 兜底 id / 空名过滤 /
> 错误中断 / 取消 / finish+usage 捕获），测试基线 **190 → 197**。
>
> **T3.15（命名与内聚收尾）**：P2 只处理了「带编号后缀」的名字，`helpers` / `misc`
> 这类**没有编号但同样没有信息量**的名字漏了下来。本轮按内容重命名/拆开：
>
> | 原 | 现 | 依据 |
> |---|---|---|
> | `permission/helpers.rs`(121) | `path_scope.rs`(70) + `grant_mapping.rs`(67) | 前者是**安全关键的路径覆盖判定**（免确认放行的唯一依据），藏在 helpers 里不可接受 |
> | `orchestrator/helpers.rs`(51) | `policy.rs` | 全是调度策略纯函数（终态/阈值/预算），改一个数就改语义 |
> | `approval/helpers.rs`(57) | `item_resolution.rs` | 只做「从条目里取出动作与目标、定位待决」 |
> | `view/helpers_chain.rs`(125) | `chain_view.rs` | 8 段链路的段视图与状态色 |
> | `view/app/industry_toolgen.rs`(220) | `industry_toolgen.rs`(108) + `industry_load.rs`(123) | 「发起生成」与「取数据填面板」是两个阶段 |
> | `view/app/industry_pack_io.rs`(233) | `industry_pack_io.rs`(152) + 两个重绑动作并入 `rebind_dir.rs` | 重绑目录已有渲染文件，动作归它才是完整切片 |
> | `view/app/orchestration_control.rs`(253) | `orchestration_control.rs`(201) + `orchestration_chaos.rs`(63) | 改真实运行状态 vs 注入故障压测，风险等级不同 |
>
> 全部为纯搬移：`git show HEAD:<旧文件>` 与拆分后的函数集合逐文本比对，
> 4 个文件 29 个函数「丢失 0 / 内容变化 0」。保留未动的：`assets/helpers.rs`(94，
> 模块内共享工具箱，7 个函数各有明确职责)、`view/helpers_parse.rs`(255)、
> `view/helpers_view.rs`(167) —— `helpers_<主题>` 已能表达归属，再拆只增文件数。
>
> 工具：`scripts/unwrap_scan.py`（`--detail` / `--json` / `--gate`）。它不是门禁本体，
> 只做**盘点**——因为要正确统计必须剥离内联 `#[cfg(test)] mod tests`（不剥离会虚高 3 倍：
> 裸 grep 得 642，剥离后 242），并排除 `unwrap_or` / `unwrap_or_else` / `unwrap_or_default`
> 这类不 panic 的兜底（仓库里约 90 处）。门禁本体是上面的 clippy 属性。



> 原则（实施后修订）：锁毒化**不**在调用点写 `unwrap_or_else(|e| e.into_inner())`（那是把同一决策抄 200 遍），统一走 `apiarist_core::sync_ext` 的 `lock_recover` / `read_recover` / `write_recover`；其余按语义处理——能 `?` 传播的传播，能 `let-else` / `if let` / `ok_or_else` 表达前置条件的就显式表达。**禁止**用 `unwrap_or_default()` 掩盖真实错误而无注释。

按文件出卡（每卡一个文件、≤15 处）：
- T3.1：`state/sessions_1.rs`（13）；T3.2：`state/orchestration_1.rs`（13）；T3.3：`state/assets_1.rs`（13）；T3.4：`state/sessions_2.rs`（11）+ `state/orchestration_2.rs`（11）；T3.5：`state/knowledge_1.rs`（11）+ `knowledge_2.rs`（8）；T3.6：`state/projects_1.rs`(9)+`projects_2.rs`(6)+`clients.rs`(9)；T3.7：`state/permissions_1/2.rs`(14)；T3.8：`state/industry_1/2.rs`(13) + `state/capabilities.rs`(7) + `state/write_intent.rs`(6)；T3.9：`mcp/registry.rs`（9，Mutex 毒化统一处理）；T3.10：`orchestrator/…`（10）；T3.11：`client/…`（6）+ `apiarist-view`（8，注意 view 侧多为 UI 回退语义）。
- 每卡验证加重：`grep -cE "\.unwrap\(\)|\.expect\(|panic!\(" <该文件>` 前后计数写进报告；该文件生产路径计数 →0。
- 收尾卡 T3.12：在 CI/脚本加生产代码 unwrap 门禁扫描（可复用 skill `rust-best-practices` 的 `rust_check.py` 扫描逻辑），此后门禁常态化。

---

## 6. 依赖与顺序总览

```
T0.1(人工) → {T0.2 T0.3 T0.4 T0.5 T0.6 T0.7 并行} → P0 出口
  → {T1.1a→b→c→d, T1.2a→b→c, T1.3a→b, T1.4a 并行四条线} → P1 出口
  → {2-A, 2-B, 2-C, 2-D(需先做映射表) 并行} → Phase 2 出口
Phase 3 与 Phase 2 可并行（不同文件域），但 T3.10 须在 T1.1 之后。
```

## 7. 不做清单（本轮明确排除，防止模型越界）

- 不改任何 RPC 方法名/JSON 字段/UI 行为。
- 不拆 >250 行的单函数（`apply_tools` 141 行、`run_prompt` 426 行等）——函数级重构另立项。
  （`run_prompt` 已在 T3.14 完成：理由不是「太长」，而是三个阶段各有独立不变量且原先零测试；
  `apply_tools` 141 行未动，它没有同样的可测性收益。）
- 不动 `docs/research/probes/` 与 `reference/` 下的代码。
- 不引入新依赖、不改 Cargo.toml 依赖版本。
- 不合并/删除测试（测试数只增不减，基线 197）。

---

## 8. Review 整改轮（2026-12-03，rust-best-practices checklist）

对 P1-P3 完成后的代码做了一次最佳实践 review（依赖实际引用、unsafe 语境、
错误丢弃点、文档覆盖、测试分层），按严重度 M1-M11 整改。

| 项 | 内容 | 结果 |
|----|------|------|
| M1/M2 | 删除 4 个零引用依赖（thiserror、tokio-stream、cli 的 futures-util/serde/tokio-tungstenite）；workspace tokio 从 `full` 收敛到实际 API 面 | ✅ `905cb7f` |
| M3 | 8 处 unsafe 补标准 `// SAFETY:` 注释（job.rs 含 mem::zeroed 的 POD 论证） | ✅ `905cb7f` |
| M4 | 新增 `logging::LogErr::ignore_with_log`：71 处可容忍错误丢弃点改 warn 留痕；13 处语义合理的静默点补注释；`out_tx`/provider 通道类（连接断开语义）保留 | ✅ `905cb7f` |
| M7 | apiarist-core 的 println!/eprintln! 全部迁移 `log` 门面（warn 28 / info 23）；新增零依赖 stderr logger；两个二进制入口 `init_stderr()` | ✅ `905cb7f` |
| M8 | workspace `[profile.release]`：lto / codegen-units=1 / strip | ✅ `905cb7f` |
| M11 | sync_ext 的 `ignore` doctest 改为可运行文档测试 | ✅ `905cb7f` |
| 附带 | runtime.rs 因 SAFETY 注释到 304 行 → 内联测试拆到 `runtime/tests.rs` | ✅ `6a3ac13` |
| M6 | **首个集成测试** `crates/apiarist-core/tests/endpoint_ws.rs`：真实 axum + WS 客户端，6 用例（握手成功/坏 token/未握手/非法帧后续用/未知方法/session/new 往返） | ✅ `594a299` |

留痕守则（M4 的约定，后续 PR 请沿用）：
- 次要路径失败但可容忍 → `.ignore_with_log("中文短句说明丢了什么")`；
- 失败语义即「对端已消失」→ 保留 `let _ =` 并写一行注释说明为何静默；
- 主流程错误 → 仍必须 `?` / 显式分支，禁止用 ignore_with_log 伪装成功。

测试基线：197 → **208**（core 单测 161 + 集成 6 + view 39 + doctest 2）。
未处理（review 判定为低优先或需单独立项）：M5（215 个 pub fn 的 `# Errors`
段——建议只对 CLI/view 实际调用的对外 API 面补）、M9/M10（12 处
too_many_arguments 的参数结构体化）。

## 9. Review 收尾批（2026-12-03 晚）：M9/M10 + M5

| 项 | 内容 | 结果 |
|----|------|------|
| M9/M10 | 消除 `too_many_arguments`：新增 `state/types_inputs.rs`（13 个 `*Input` 参数结构体，字段与表列 1:1、`Copy` 转发）；13 个 Store 方法 + `orchestrator::emit` + `audit::chain_material`（→`ChainMaterial`，字段顺序即哈希协议）改具名入参；44 个调用点文件批量转换 + 编译器兜底 | ✅ `9b6139f` |
| M5 | 对外 API 面（被 cli/view 实际调用的 20 个 Result 方法）补 `# Errors` 段：写明错误条件与**失败副作用**（open 迁移失败不动备份、delete_session 整体回滚、settings.update 不部分生效） | ✅ `e57b3d5` |

allow 台账：`too_many_arguments` 从 15 处 → 1 处（仅 `schedule::create`：字段集
与 `ScheduleInput` 不重合且调用方仅 3 处，注释说明理由）。

`*Input` 包装守则（后续 PR 沿用）：
- 「一次写入的完整描述」且 ≥7 参数 → 包 `NewXxx`/`XxxInput` 结构体，函数体首行解构；
- 单列更新（`set_xxx`/`mark_xxx`）与 ≤6 参数 → 保持位置参数，不值得包装;
- 新代码禁止再加 `#[allow(clippy::too_many_arguments)]`，除非注释写明字段集为何不重合。

至此 rust-best-practices review 的 M1–M11 全部关闭。测试基线保持 208。

## 10. 知识真值裁决 W1（2026-12-09 登记，ADR 0021 解冻）

任务源：[16 号文设计](tech/16-knowledge-verdict-w1.md) + [17 号文实现计划](tech/17-knowledge-verdict-w1-impl-plan.md)（T1–T6 逐卡规格、锚点、验收以其为准）。执行方式：apiarist 编排派发本地模型（试点 scope），编排者按「verify 分支验证 → 门禁 → 合入」纪律收口。依赖序：T1 → (T2 ∥ T3) → T5，T4 独立可并行，T6 依赖 T5。

| 卡 | 内容 | 状态 |
|----|------|------|
| T1 | V23 迁移四处同步 + 迁移测试（零行为变更） | ✅ 完成（实际迁移号 v29，merge 73c23da；`test_migrations.rs` 超限拆为目录模块） |
| T2 | `state/knowledge_verdicts.rs` + types/inputs/mappers + 6 测试 | ✅ 完成（merge 45ddd1a，+6） |
| T3 | `state/knowledge_provenance.rs` + 4 测试（本波无生产调用方） | ✅ 完成（merge 0fd161b，+4；`types_records.rs` 逼近红线，知识域行结构纯搬移到新 `types_records_knowledge.rs`） |
| T4 | `knowledge/projection/` 目录模块 + verdict 纯函数 + 判定表穷举 | ✅ 完成（merge ad7b26b，+12：verdict 10 + provenance 2；与 T2/T3 并行派发） |
| T5 | `knowledge/verdict.rs` 业务门面 + 审计 + 6 测试 | ✅ 完成（merge 653e383，+6；`knowledge/tests.rs` 拆为 `tests/` 目录模块，纯搬移） |
| T6 | `endpoint/dispatch/knowledge_verdict.rs` + 注册 + 3 RPC 测试 | ✅ 完成（merge 8a6a0e4，+3） |

W1 收口（2026-12-09）：六卡全部经「worktree 隔离派发 → git 证据核验 → verify 分支
门禁 → 合入 refactor/w1-verdict」收口，测试基线 683 → 715（净增 32）。三处与 17 号文
预案的偏差均为红线驱动：T1 迁移号 v23→v29（编号已被占用）、T3 增加 `types_records.rs`
拆分、T5 增加 `knowledge/tests.rs` 拆分；核对器三次「缺文件」误判均按 git 证据推翻
（worker 实际交付完整）。

## 11. mcode 吸收波次 1（2026-12-09 登记，本地模型派发）

任务源：[mcode 吸收实施技术规格](mcode-absorption-spec.md) §8.1 工单 T0a–T3 +
[edit_file 工具面设计](edit-file-tool-surface-design.md)（契约 §5.1–5.6）。执行方式
（2026-12-09 更新）：编排者拟卡（`scripts/cards/mc*.json`）→ apiarist 编排通道派发本地模型
qwen3.8-27b（scope fanout + isolation=worktree；worker 与主会话共用
`agent/turn.rs::run_turn`，写边界=worktree）→ finalize 自动提交 `apiarist/wt-N` 分支 →
`worktree/merge` 登记收件箱 → 人工裁定 → `--no-ff` 合回主线 → 编排者独立验收
（迭代与单卡只跑定向检查；**全量回归在批次最后一个任务结束后统一跑一次**、
对发现的问题再修复——2026-12-09 裁定，见 AGENTS.md §1）。
验收看门禁不看模型自述；回滚目标是跑前快照不是 HEAD。
原 `scripts/run_card.py` 单发通道两轮失败（round2 process_lost）后弃用，改走编排通道。

| 卡 | 内容 | 状态 |
|----|------|------|
| T0a（MC1） | `tools/mod.rs` 的 `definitions()` 纯搬移到 `defs.rs` | ✅ 完成（commit ded6daf；逐字节比对丢失 0/变化 0；`def` 升 pub(crate)，`fs/tests/mod.rs` glob 链断链修复） |
| T0b（MC2） | `read_file` 文本输出加 `N→` 行号前缀 + 格式单测 2 例 | ✅ 完成（commit 6fdb899，+2 基线 741；qwen3.8-27b 一轮通过、回包与卡面提示逐字一致，编排者仅 fmt 修测试断言换行；UI 场景盘点 PASS——apiarist-view 只断言图像元数据，无场景需更新） |
| T1 第一步（MC3） | `tools/fs/edit/` 匹配纯函数层：精确梯 + 批量逆序应用 + 行号前缀剥离重试，9+2 例单测锁定 | ✅ 完成（编排通道首卡：worker 交付 dd21eac + 验收修复 f05009f，merge 7e08402；+11 基线 752。worker 收尾轮被 max_tokens 截断（8192 全是 reasoning）未自验，语义核对正确判 failed——编排者按卡规则代跑门禁，抓出三层问题：①卡片块⑥给定测试漏 `Ok`/`Err` 包装（拟卡 bug，worker 逐字照抄即编译不过）；②worker matcher.rs 两处编译错（String 传 `&str` 参、`u32::is_ascii_digit` 不存在）；③两处规则偏差（replace_all 也应走剥前缀重试、前缀形态须严格 `^\d+→`）+ `pub mod fs` 提升暴露 gate_fs/Authz 可见性倒挂（private_interfaces，gate_fs 收窄 `pub(in crate::tools)`、re-export 随收窄）。scope ab4a29a6 因截断声明按 0/1 收敛 failed，DB 记录与实际交付不一致，以本行为准；合并经收件箱 dd1328ff 用户批准。教训：**卡内给定的测试代码派发前必须先编译验证**；本地模型收尾轮有截断风险，编排者代跑门禁是兜底而非例外） |
| T1 第二步（MC4） | `tools/fs/edit/` 受控模糊回退梯：归一化比较视图（NFKC + 去行尾空白 + BOM 剥离 + CRLF→LF + smart-quote 折叠）+ 原文 span 映射 + 保真/膨胀双守卫（阈值 2×+3 行 / 4×+500 字符入具名常量）+ 写回保留原风格 + `MatchOptions.fuzzy` 配置开关（§8 Q1） | ✅ 完成（编排者自做，commit bddb32d，+32 基线 784：归一化视图 8 + 守卫 6 + 模糊梯 13 + 应用/写回 5。新依赖登记：unicode-normalization 0.1.26（NFKC 契约 §5.2 所需；纯 Rust、无 FFI、无平台面、无构建脚本，归一化表内置）。已知近似：NFKC 按单字符展开，跨字符规范组合（分解变音符→预组合）不做，由保真守卫 fail-closed 兜底，模块头注释已登记。结构：matcher.rs（梯编排）/normalize.rs（视图+映射）/guard.rs（双守卫）/apply.rs（批量+风格还原）。批次 2 收口全量回归实测 784 passed / 0 failed / 2 ignored，AGENTS.md §3 已回填） |
| T1 | `edit_file`（匹配梯 + 三重护栏 + 逆序应用 + 原子写 + 快照 + 审计 + 文案矩阵） | ✅ 完成（MC3 dd21eac+f05009f / MC4 bddb32d / MC5a/b f8eb6fd / MC5c 2e05afd，见下）。MC5 主体卡失败后拆小卡 MC5a（messages.rs 文案矩阵）+ MC5b（atomic.rs 原子写）并行派发成功；MC5c 主入口（编排者自做）：fs/edit/tool.rs（gate_fs 写档/worker 硬限/读档拒绝非 UTF-8 与不存在/计数+apply 双阶段批量原子/快照审计 edit+overwrite_snapshot/原子写/回收区/asset/文案矩阵）+ defs 注册 + execute 分发，+21 例（edit_tool 7 + edit_tool_write 6 + defs 1 + search tool 接线 7）。合并经收件箱 3ec91198（wt-8）/ f25326f6（wt-7）用户批准，--no-ff a917935 / 2abff87；MC5c cherry-pick 2e05afd 零冲突。 |
| T2 前置（T2-DEPS） | regex/globset/ignore 升为 workspace 直接依赖（纯 Rust、无 FFI、无平台面；交付说明按仓规登记：regex 1.13.1 正则引擎 / globset 0.4.21 glob 匹配 / ignore 0.4.34 忽略规则与遍历过滤） | ✅ 完成（编排通道：worker 交付 21371af + 用户批准合并 8987084。定向验证：cargo check ✓、clippy -D warnings 门禁 exit 0 ✓、lock 零新增包——仅 apiarist-core 依赖列表 3 行合法更新，卡面「零 lock 变化」断言过严，实际断言为零新增包/版本不变。两条观察：① worker 收尾轮再次被 max_tokens 截断（2/2 同因，声明止于「现在跑自验：」），语义核对判 failed——DB 记录 failed 而实际交付验证通过，以台账为准；内核改进候选：收尾轮预留 token 或截断时要求重交声明。② cargo 1.100 新 lint `cargo::unused_dependencies` 对 ignore/regex 出 2 条临时警告（依赖先于实现落地的预期态，T2 实现卡落地后自消；不影响 clippy 门禁退出码） |
| T2 | `grep` / `glob`（路线 A，regex/globset/ignore 三依赖） | ✅ 完成（T2-DEPS 21371af + T2-SEARCH 实现卡 6e9597f +16 例：grep_tool/glob_tool 纯检索核心 + 真实 temp 目录测试；接线由 MC5c 2e05afd 完成：search/tool.rs gate_fs 读档 + 参数透传 + 分页尾注 + grep 默认 limit 200，defs 注册 + execute 分发，fs/search 按豁免承诺收窄回 pub(crate)。worker 收尾轮预算耗尽未自验，编排者验收修复 9 处后 16/16 绿）。 |
| T3 | 只读性元数据登记（read/grep/glob/list_dir/get_env） | ✅ 完成（编排通道零读取组装卡 `scripts/cards/t3-readonly.json`：defs.rs 登记 `READ_ONLY_TOOLS` 常量 + `is_read_only()` + 4 例（5 只读判定 / 写侧判定 / 未登记 fail-closed / 登记表与定义表防漂移），mod.rs 一行 `pub use` 重导出豁免 dead_code。worker 交付 4571480 与编排者派发前预验证**逐字一致**（卡面代码先在临时 worktree 编译验证再派发——MC3 教训落地）；verdict=failed 为收尾轮截断（第 3 次同因：MC3/T2-SEARCH/T3），编排者代跑定向门禁全绿后按实际交付验收。合并经收件箱 f6771bc8 用户批准 → cb8baca。设计决定：元数据只落 Rust 侧不进 wire format；list_env 不在裁定清单按 fail-closed 归写侧；`agent/tools.rs` 未动（行为零变化）。波次 1 完结：T0a–T3 全部落地，并行化立项（A5 前置：qwen3_strata 档归属核对）留接口未启动。） |

存量债登记（与本波卡片无关，pattern_scan --gate 的 2 项 ERROR）：
`assets/helpers.rs` 杂物间命名（E1）、`worker/cancel.rs:58` 手写锁毒化恢复（E2）。
另 read.rs 的 async 内同步 I/O（W1）为既有模式，非本波引入。

> 2026-12-10 更新：E1/E2 已在 d15096b 修复（pattern_scan --gate 清零），此登记仅留档。

### 批次 3 派发记录（2026-12-09，MC4 收口后）

- **批次 2 收口**：MC4 模糊回退梯已提交（bddb32d，+32 基线 784）；收口全量回归实测
  **784 passed / 0 failed / 2 ignored**，AGENTS.md §3 已回填。
- **MC5 主体卡失败教训**：`scripts/cards/mc5-edit-tool.json`（7 文件，要求 worker 照
  write.rs 模板读大量既有代码）派发批次 3（scope 60de3264）后 **failed**——
  `worker/loop_chat/mod.rs` 的 `MAX_ROUNDS = 8` 轮次预算被「读代码」耗尽，
  零交付（wt-6 worktree 空）。**卡纪律回写**：单卡 ≤ 3 源文件 + 最小读取面；
  MC3 的成功经验 = 代码/文案/签名逐字进卡面，worker 只做照抄组装。
  内核侧改进候选（未裁定）：轮次预算按卡片 files_allow 规模自适应，或「读取轮」
  不计入预算。
- **MC5 拆小卡**：MC5a（messages.rs 文案矩阵，`scripts/cards/mc5a-messages.json`）
  + MC5b（atomic.rs 原子写，`scripts/cards/mc5b-atomic.json`）——均零读取组装卡，
  批次 3b（scope 0766fff7）并行派发；主入口卡 MC5c（tool.rs，重读取）待 a/b 合并后
  再拟卡派发（或编排者自做，视 a/b 结果定）。
- **T2-SEARCH**（8 文件，批次 3）同样超「≤3 文件」约束，但其交付模式以新建文件为主、
  读取面小（redact.rs + mod.rs 两处），派发时已在跑故未撤，观察其终态；
  若同样预算耗尽，按 MC5 教训拆小重派。

### 批次 3 收口记录（2026-12-09，波次 1 完结）

- **合并**：wt-8（MC5a/b，f8eb6fd）经收件箱 3ec91198 用户批准 → `--no-ff` a917935；
  wt-7（T2-SEARCH，6e9597f）经 f25326f6 批准 → `--no-ff` 2abff87。两合并均零冲突。
- **MC5c（编排者自做）**：verify/mc5c 预写分支（wt-8 + merge wt-7 + 主入口）五门禁全绿后
  cherry-pick 2e05afd 落主线，零冲突（树基与合并后主线一致）。内容：fs/edit/tool.rs
  主入口（gate_fs/读档校验/批量原子/快照审计/原子写/回收区/文案矩阵）+ search/tool.rs
  接线 + defs 三工具注册与契约测试 + execute 分发 + fs/search 收窄回 pub(crate)
  （T1 豁免承诺兑现）。+21 例。
- **全量回归（批次末统一跑）**：`cargo test --workspace` 实测
  **835 passed / 0 failed / 2 ignored**（784 + 14 + 16 + 21，与预期一致）。
  AGENTS.md §3 基线已回填 835。
- **worktree 回收**：/tmp/mc5c-prep、/tmp/mc5-verify 已 remove，verify/mc5c、
  verify/mc5ab 分支已删。内核 worktree wt-7/wt-8 已合并可回收；wt-4/wt-5/wt-6
  未裁定不动。
- **后续候选（未裁定，登记备查）**：
  1. worker `MAX_ROUNDS` 按卡片 files_allow 规模自适应（MC5 主体卡 8 轮耗尽零交付、
     T2-SEARCH 收尾轮截断，两案同因）；或「读取轮」不计入预算。
     → **已裁定并落地**（2026-12-09，取「files_allow 自适应」路线，见下「轮次预算自适应收口记录」）。
  2. 行号前缀剥离重试目前只剥 `old_string`；模型把 `N→` 前缀误粘进 `new_string`
     时会把前缀写进文件——是否对称剥离待定（§5.4 文案矩阵已给恢复引导，
     误粘 new_string 属低频且可被下次编辑纠偏）。
     → **已裁定并落地**（2026-12-10，对称剥离，见下「new_string 对称剥离微卡收口记录」）。
- **T3（只读性元数据登记）解除阻塞**：依赖的 T1、T2 均已完成，可拟卡派发。

### 轮次预算自适应收口记录（2026-12-09，编排者自做）

- **裁定**（用户）：后续候选 ① 取「files_allow 自适应」路线，公式
  `max_rounds = min(24, 8 + len(files_allow) + len(selfcheck))`，规模计数取
  `TaskRow.description` 的卡 JSON；非卡 JSON / 字段缺失 / 类型不对一律回退基线 8。
  「读取轮不计入预算」备选未取——取证显示 T2-SEARCH 的探索几乎全走 `run_script`
  （fail-closed 属写侧），该路线对它无收益、对 T3 只省 1 轮。
- **取证修正**（内核 DB 逐轮还原，修正此前「三案同因」口径）：MC5 / T3 / T2-SEARCH
  确为 `tool_limit` 轮次耗尽——MC5 的 8 轮全是探索（list_dir/read_file/run_script ls）；
  T3 被掐在自检中途（1 读批 + 2 写 + 5 自检脚本 = 8 轮，fmt/clippy/行数/unwrap 未跑完，
  语义核对按「自检未全绿」判 failed 而实际交付正确）；T2-SEARCH 两次空响应续跑后
  末段 run_turn 的 8 轮烧在写盘与游荡（读 cargo registry 源码）。**MC3 实为 4 工具轮、
  死因 max_tokens 截断（8192 全是 reasoning），与轮次预算无关**，归「收尾轮预留 token」
  另一候选，不在本卡范围。
- **落地**（commit 438aed0，主线）：`worker/loop_chat/mod.rs` 新增 `round_budget` 纯函数 +
  `MAX_ROUNDS_CAP = 24`，`TurnPolicy.max_rounds` 接线改为按卡计算；共用 `run_turn`
  零改动，主会话 `MAX_TOOL_ROUNDS` 不动。+10 例：`loop_chat/tests.rs` 单测 8
  （公式相加 / None·空串·空白 / 自由文本 / 缺字段与空数组 / 错类型按 0 / 顶层非对象 /
  恰在界上 / 越界封顶）+ `worker_tool_loop/rounds.rs` 集成 2（大卡预算 16 端到端
  11 请求跑满 / 无卡 JSON 基线 8 不变且报「轮次预算耗尽」）。
- **回归**：全量实测 **849 passed / 0 failed / 2 ignored**（839 + 10），AGENTS.md §3 已回填。
- **附带观察（未处理，非本卡引入）**：`worker/loop_chat/collect.rs` 是无任何 `mod`
  声明指向的孤儿文件（内部还带着已废除的 120s 单次调用超时），属 agent 执行统一波
  的清理遗漏，删除与否待裁定。**（2026-12-09 后续：已裁定删除并在工作区删除，
  全仓 grep 零引用，随门禁提交。）**

### A1–A4/A8 只读对账（2026-12-09，编排者派只读调研，证据核到行级）

波次 1 余下五项「待实施」对照仓内原生机制的三态裁定：

| # | 机制精华 | 三态裁定 | 证据 | 缺口 / 说明 |
| --- | --- | --- | --- | --- |
| A1 | 统一重试预算 + honor Retry-After/reset 头，首 token 前才可重试 | **需补差** | `provider/sse.rs:136`（429 仅翻译文案）；`provider/stream.rs:12`（单次请求无重试循环）；`endpoint/overflow.rs:25,49-73`（仅超窗路径有 MAX_RESENDS=2 重发预算） | 429/5xx/连接抖动零自动重试，Retry-After/reset 头解析完全缺失；重发预算骨架可复用 overflow 的循环 |
| A2 | 流中断保留已收内容 + 整轮显式报中断 | **已原生** | `agent/round.rs:65-117`（中断不提前返回、已收分片全保留，`round_tests.rs:182` keeps_text 有测试）；`agent/turn.rs:166`（中断分支前 persist 部分内容）+ `:169-189`（补悬空 tool 结果、record_system_note「模型调用中断」、cancelled 单独判停） | 无缺口，可直接销账；台账「待实施」状态已过时 |
| A3 | 超限输出落盘为 artifact、上下文换成可回取引用 | **需补差** | `tools/outcome.rs:59-64`（24K 硬截断即丢失）；反例对照 `tools/search/tool.rs:149-153`（检索侧 next_offset 续读）；`endpoint/overflow.rs:97-110`（历史工具输出裁成占位符、不可回取） | 通用工具路径无落盘句柄、无「路径+首尾预览+字节数」替换、无归档清理策略；仅搜索工具靠分页天然可回读 |
| A4 | 内容级复读窗口（reasoning/text 重复判定） | **不需要** | `agent/liveness.rs:16-19`（注释明载裁定：正文重复是思考模型复述，停它是「跟模型想得多过不去」，只判工具调用重复）；`:56-75`（LoopWatch 连 3 轮相同 tool_calls 判停） | 内容级判定被仓内有据有意否决，非遗漏；工具级空转检测已覆盖确定性空转，实测复读浪费显著再重开 |
| A8 | continuation_hint 结构化续读 + head_tail 保两头 | **需补差** | 已有：`tools/search/tool.rs:134-154`（续读传 offset=next 且保留其余搜索参数 + 越界显式文案）；`worker/loop_chat/mod.rs:178-224`（MAX_CONTINUES=3 自动续跑、EMPTY_CONTINUE_TEXT 携带停轮原因）；`agent/turn.rs:156-163`（截断 tool_calls 整体作废+系统提示）。缺：`CONTINUE_TEXT="继续。"` 不携带截断原因；`outcome.rs:62`「已截断」文案无续读指引；head_tail 首尾保全与 UTF-8 安全切分不存在 | 搜索侧分页协议已是 continuation_hint 的事实范本 |

**总体结论**：A2 销账（已原生）；A4 改「不吸收」（仓内有带论证的相反裁定，强行吸收
违背「判活看有没有输出」的既有教训）；值得拟卡的按优先级——**A3+A8 同卡先行**
（数据丢失类缺陷，搜索侧范本已给出，成本最低收益可测），**A1 单独一卡**
（韧性最大差距，可与工具面并行派发）。

### 收尾轮截断改进收口记录（2026-12-09，用户裁定 + 编排者自做）

- **取证**（MC3 会话 b493bce5 逐条还原，endpoint=main/generic 档、qwen3.8-27b）：
  4 个工具轮已完成实际工作（6 次写文件 + 自检脚本 exit 0）；收尾声明轮 reasoning
  吃满 8192/8192（100%）被截断、正文 0 字；三次「继续。」续跑同样 8192/8192 全
  reasoning——话术零信息，模型每次从头再想；最终交付只剩上文片段
  "Now run the self-verification:"，语义核对判 failed（「缺改动清单与自验结果」）。
- **裁定**（用户）：不取「收尾轮预留 token / 改续跑话术 / 降 effort」路线，直接
  把单轮输出预算上调 32K——32K 是本地模型输出甜点（含思考链），超过质量下降，
  预算用不完没有代价，更小必截断。教训固化 AGENTS.md §3。
- **落地**（commit 53ce3dd，主线）：`worker/loop_chat` `MAX_TOKENS` 8192→32768；
  `worker/impl_backend` verify_window 8192→32768（verify 本就 32K，口径对齐）；
  `AppConfig::default().max_tokens` 1024→32768（主会话 generic 端点无
  `min_max_tokens` 下限保护，1024 属同类隐患）。意图识别 / 压缩摘要这类设计上
  effort=low 的小 JSON 调用不动。纯常量调整、无新分支、无新增测试（基线 849 不变）；
  fmt / clippy / 定向测试（worker 29 例）绿，五条门禁全绿提交。
- **附带收口**：① worktree 槽位 7 个全部回收——wt-1/2/4/5/6/9 分支已合入 main，
  RPC `worktree/remove` 移除后 `git branch -d` 清分支；wt-3 的未合入提交 dc7a236
  （test_orchestration_retry flaky 夹具整改，对应任务已 cancelled）经用户裁定
  cherry-pick 入 main（**e65cfa5**，定向测试 3/3）后移除槽位与分支；wt-2 当时遗留
  的未提交改动与 dc7a236 为同一修复（仅注释差 2 行），删除前补丁快照留
  `tmp/wt2-uncommitted-test_orchestration_retry.patch`。② collect.rs 孤儿文件
  删除落地 commit **2adb73c**（五条门禁全绿，内无测试用例、基线不受影响）。

### A5 并行化前置研究结论（2026-12-09，编排者派只读调研）

- **ADR 0008 §1 隐患 3**（docs/decisions/0008-tool-call-profile-strata.md:31-32）：
  strata 模板把连续多条 tool 消息合并进同一块、只读 content、忽略
  tool_call_id/name → 并行结果首尾相接无法归属。**缓解已落地**：`shape_messages`
  （tool_profile/mod.rs:115-167）对连续 ≥2 条 tool 结果加 `[工具 <name> 的结果]`
  前缀；但并行归属**未实机验证**（ADR 0008 §5:117 待办挂账）。
- **现状执行路径**：工具执行唯一一份 `agent/tools.rs::run_tool_batch`（turn.rs:226
  调用，worker 共用），`for c in calls` **串行**，结果严格按 tool_calls 顺序落库；
  取消不变量 = 未执行调用补失败结果，保证 assistant.tool_calls 与 tool 消息 1:1。
- **is_read_only 现状**：defs.rs:179 登记 READ_ONLY_TOOLS（read_file/grep/glob/
  list_dir/get_env，未登记 fail-closed 归写侧），生产消费方**确为零**——注释自证
  「并行立项的接口预留」。
- **最小安全路径**：`run_tool_batch` 内按 is_read_only 切段——连续只读段并行，
  遇写工具断开保序串行；结果仍按原始顺序落库（按位收集再顺序 record），取消补位
  逻辑不动。strata 约束不构成阻塞（name 前缀正是为并行结果设计）；generic 档不动
  tool 消息。剩余风险：并行归属未实机验证 + start/result UI 帧可能交错。
- **拟卡建议（待用户立项裁定）**：切两张——卡 1 按 ADR 0008 §5 待办在 strata 实机
  验证并行调用归属（顺带清 429 挂账）；卡 2 改 run_tool_batch 只读段并行 + 切分/
  保序用例。**卡 1 通过前卡 2 不验收**。

### 三档低优先收口（2026-12-09）

- **E1/E2 清零**（commit d15096b）：`assets/helpers.rs` 杂物间按职责拆分——回收站
  三件套（trash_root/window_days/move_file）→ delete.rs、hash_file/infer_kind →
  register.rs、模块级 load/record → mod.rs（六文件共用、无单一职责归宿）；纯搬移
  7/7 逐字核验（快照比对抓出一处转写漏参，已修正后复验）。`worker/cancel.rs`
  手写锁毒化恢复改走 `sync_ext::MutexExt::lock_recover`（本地 helper 更名
  `registry()`）。
- **new_string 前缀对称剥离**：维持「搭车」——不单独拟卡，随下一张 edit_file
  相关卡搭车（低频、可被下次编辑纠偏，§5.4 文案矩阵已给恢复引导）。
  → **已单独收口**（2026-12-10，用户裁定不再等搭车，见下「new_string 对称剥离
  微卡收口记录」）。

### new_string 对称剥离微卡收口记录（2026-12-10，编排通道派发）

- **卡**：`scripts/cards/nstring-symstrip.json`（NSTRIP，零读取组装卡，4 文件）；
  scope d829ec7d（fanout + worktree 隔离）→ 任务 6ee4cb09（qwen3.8-27b）
  **verified**——本卡 worker 自查全绿、无截断（MC3/T2-SEARCH/T3 三次收尾截断后
  首次零干预通过）。
- **修法**：`apply.rs` 的 `apply_all_edits_with` 落盘前，new_string **每一行**都呈
  `^\d+→` 形态即对称剥掉再写；`matcher.rs` 两个 helper（`has_line_number_prefix` /
  `strip_line_number_prefix`）升 `pub(super)`，函数体零改动。设计裁定细节：剥离
  守卫**不要求** old_string 走过剥离重试（`stripped_prefix`），old 精确命中而 new
  全前缀形态同样视为误粘剥掉；混合形态（含普通行）与非数字头（如 `A → B`）
  保守不剥，防误伤含 `→` 的普通文本。
- **用例**（NS1–NS3，tests/strip_prefix.rs +3）：双侧误粘剥后落盘 / old 精确命中
  路径 new 仍剥 / 混合形态原样落盘。定向 `tools::fs::edit` 60 passed；
  基线 887 → 预期 890（批次末全量回归确认）。
- **流程复用**：派发前临时 worktree 预验证全绿（MC3 教训）→ worker 交付与预验证
  **逐字节一致**（T3 式成功）→ 合并经收件箱 531ebca9 用户批准 → `--no-ff` 378c29b；
  wt-1 worktree 与预验证区均已回收，apiarist/wt-1、verify/nstring-prep 分支已删。

### B2 前缀窗口冻结收口记录（2026-12-10，编排通道派发）

- **卡**：`scripts/cards/b2-window-freeze.json`（B2WINDOW，零读取组装卡，五文件）；
  scope 28919e7f（fanout + worktree 隔离）→ 任务 ca893b66（qwen3.8-27b）
  **verified**，一次通过零干预；交付与预验证**代码零差异**（diff 仅 docs/卡文件）。
- **修法**：新增 `agent/window.rs`（`ToolWindow`，内存态不落库）——`defs_for`
  窗口起点快照冻结、`changes_since_announce` 以尾部系统注记呈现 MCP 增删改
  （同一变更只通知一次）、`clear` 挂在 `run_compact` Accept 分支（窗口终点 =
  压缩成功）；`AgentRuntime` 增 `window` 字段；`turn.rs` 装配块改走冻结集合
  （禁用集每轮照常过滤——策略是调用方形态，不是会话状态）。
- **用例**（W1–W5，window.rs 内嵌 +5）：首次快照后冻结 / 清除后重规划 /
  无变化不通知 / 变更通知一次即静默 / 会话间隔离。基线 897 → 902。
- **未覆盖（登记为后续项）**：被移除工具的「unavailable 专属文案」✅ 已收口（B2FU1，
  merge 690ce13，+6 例，见下 B2FU1 收口记录）；system 内可变段整段重排（消息级布局
  不变量已天然满足）仍登记。

### B2FU1 窗口内被移除工具专属 unavailable 文案收口记录（2026-12-10，编排通道派发 + 预验证人工合并）

- **卡**：`scripts/cards/b2fu1-unavailable.json`（B2FU1，零读取组装卡，3 文件 7 块逐字，
  由脚本自预验证文件提取生成并逐字自检）；scope 7e4f7b4b（fanout + worktree 隔离）
  → task 105a169c（qwen3.8-27b）。
- **worker 结果**：轮次预算耗尽零交付——「worker 无交付：轮次预算耗尽，模型仍在调用工具、
  未写出交付文件」（epoch 1；apiarist/wt-1 分支与 worktree 零改动）。轮次预算耗在冷 worktree
  编译验证上，未落一行代码。用户裁定：按预验证口径人工合并（D7 cc98b4b 先例）。
- **交付**：预验证 f0f6fd2（verify/b2fu1-prep）→ merge 690ce13（--no-ff），+6 例（基线
  967 → 973）。实现：`ToolWindow` 增 `removed` 集（`changes_since_announce` 维护、工具
  重现 live 即剔除）+ `unavailable_outcome` 三重条件替换（会话有快照 + 工具名在移除集 +
  结果非取消失败，排除幻觉名 / 重加竞态 / 取消语义）；`run_tool_batch` 串行路径两行钩子
  ——被移除工具必为 MCP 工具、`is_read_only` fail-closed 归写侧恒走串行段，故只挂串行
  路径即完备（只读并行段永不会遇到被移除工具）。
- **验证**：预验证五条门禁全绿（含 cargo test --workspace 全量回归与性能预算门禁）；
  定向 agent::window 9 passed / agent::tools 12 passed；batch.rs 卡后 299 行（<300 门禁
  零余量，卡面明令禁加行）。
- **教训（登记为派发手册）**：① 零读取组装卡 + 冷 worktree 全验证集 = 轮次预算黑洞——
  后续同类卡卡内验证只留定向测试（fmt/clippy/行数/unwrap 门禁交给 worker 提交的
  pre-commit），或编排者代跑；② 派发 projectId 必须用绑仓库的项目（test-cleanup/
  3a2f4d25）——default 项目无仓库绑定，任务创建后 144ms 即失败且零事件；③
  orchestration/event/list 仅按项目过滤（无 scope/task 参数），排查须按 scope_id 列
  客户端过滤。

### B3 显式准入失败语义收口记录（2026-12-10，编排者自做：复核 + 轻量对齐）

- **复核结论**：**无静默超限发送路径**——`guard_turn` 压缩失败按原历史发起是
  一期明示裁定（宁可撞服务端超长报错也不丢用户输入）；超窗后 overflow 两段降级
  耗尽即显式上抛服务端错误 + 系统注记。规格「如有静默路径则对齐」条件不成立。
- **轻量对齐**：降级耗尽的超窗错误附本地尺寸诊断——`context_guard` 增纯函数
  `admission_note`（占用/窗口/百分比/来源如实标注 + `/clear` 恢复建议）与
  `admission_diagnostic`（量当前占用拼文案，测量失败退化为通用提示不掩盖原错）；
  `overflow::stream` 的最终超窗 Err 分支拼接诊断。用例 +2（诊断带数字与来源 /
  带恢复动作）。基线 902 → 904。
- **通道适配理由**：改动 ~60 行、纯增量分支，且复核本身就是只读活——按
  「需复核数据面的活编排者可自做」先例自做；预验证分支五条门禁全绿后并入主线。
- **未对齐（登记）**：mcode「压缩后主动全量重测拒绝发送」需精确度量（无分词器），
  以服务端拒绝为最后防线；是否补主动重测待效率台账数据说话。

### B4 压缩候选阶梯收口记录（2026-12-10，编排通道派发）

- **卡**：`scripts/cards/b4-compact-ladder.json`（B4LADDER，零读取组装卡，三文件
  全文逐字给定）；scope add49276（fanout + worktree 隔离）→ 任务 6c3d001b
  （qwen3.8-27b）**verified**，一次通过零干预。
- **修法**：`compact.rs` 增 `COMPACT_LADDER`（三档摘要指令，约束单调递增，输出
  预算恒 512 不动——压缩摘要是 32768 单轮预算的显式例外区）；`collect_summary`
  以 `Delta::FinishReason("length")` 判截断；纯函数 `ladder_action`（截断/空摘要
  → 降级重试，末档 → 显式耗尽）。行为变更：旧的「空摘要立即报错」被阶梯取代
  （先降级重试、三档耗尽才报错）；模型调用错误与取消仍是硬失败不重试。
- **用例**（B4-1~7，tests_compact.rs 新建 +7）：stop 不截断 / length 截断 /
  取消中断 / 接受矩阵 / 降级至耗尽 / 空摘要同梯 / 三档契约锁定。定向
  `endpoint::command` 全绿；基线 897 → 预期 904（批次末全量回归确认）。
  测试夹具教训：watch 发送端必须留在作用域——sender drop 后 `changed()` 立即
  就绪，select 会随机走进取消分支（实测踩坑，已写进夹具注释）。
- **流程复用**：编排者预验证分支全绿（五条门禁 + 897 passed）→ 卡面从预验证
  产物程序化生成（零转写误差）→ worker 交付与预验证**逐字节一致**
  （`git diff` 为空）→ 合并 4c38192；wt-1 worktree 与分支已回收，合并裁定
  以收件箱条目 51d52471（resolved）留痕。
- **未覆盖（如实登记）**：run_compact 端到端（真模型截断复现）不在自动化范围；
  阶梯只降摘要约束、不调大输出预算（512 是裁定值）。

### D5 效率台账收口记录（2026-12-10，编排者自做：纯工具活）

- **通道适配理由**：本卡读内核 SQLite 数据面（`~/.apiarist/apiarist.db`）并生成 markdown
  台账，worker 沙箱无法验证内核数据面的活——按「需内核数据面的活编排者可自做」
  先例（A5 卡 1/卡 2 同款）自做。
- **交付**：`scripts/efficiency_ledger.py`（标准库、零新依赖、只读 `mode=ro` 连接）
  + 台账产物 [docs/research/efficiency-ledger.md](../research/efficiency-ledger.md)。
  固定任务集 = 当前 11 个真实派发任务（test-cleanup 项目），重跑脚本即刷新。
- **口径要点**：tokens 取 messages 表 assistant 行 `usage_json`（输入含缓存命中、
  输出含思考分项）；请求数 = 带 usage 的 assistant 消息数；工具错误**可测**
  （`tool_json.ok=false`，修正了盘点时「按未测量登记」的预判）；墙钟 =
  tasks.updated_at − created_at；轮数无独立字段，登记为未测量。分类按标题关键词
  （改代码标志词优先，防 `test_orchestration` / `globset` 误归类）。
- **首份快照事实**（只记事实不做收益结论）：11 任务合计 96 请求、输入 1136.9k
  （缓存命中 768.0k ≈ 67.6%）、输出 113.8k（思考 78.4k）、工具调用 131 次 / 错误 1 次；
  3 verified / 6 failed / 1 cancelled / 1 paused。失败任务中 T2-SEARCH 单任务
  输入 312.1k 为最大税点（B1/B2 的对照基准）。
- **质量门**：规格 §9.1 的非劣性判定（预注册 margin + 配对 bootstrap CI）MVP
  **未实施**，已在脚本输出与规格 §9.1 双登记；待任务集扩到 10–20 个再落地。

### B1/B6/B7 收口记录（2026-12-10，编排者自做：波次 2 余量 + 波次 3 先行项）

- **通道适配理由**：B1 触碰 MCP 授权语义需 ADR 先行 + 装配层接线，B6/B7 是
  纯契约/脚本活——均按「需 ADR 登记或纯工具活的编排者可自做」先例自做。
- **B1 MCP 延迟披露**（017703e，+16）：ADR 0010 §4A 增补裁定 L1–L5 先行登记；
  `mcp/registry/deferred.rs`（双阈值判定 + server 分组目录 + 关键词打分检索，
  保底集纪律：分组头与全部名字绝不因预算丢弃）+ `tools/mcp_proxy.rs`
  （`tool_search` / `mcp_invoke` 代理工具；invoke 复用 `mcp_call` 同一套
  授权门 / 校验 / 审计 / 超时取消，零旁路）+ `turn.rs` 装配分支（延迟形态 =
  内建 + 代理工具 + 目录系统注记，形态随 B2 窗口起点定格）。真 mock MCP
  server 端到端不在自动化范围；收益验证走 D5 台账（T2-SEARCH 输入 312.1k
  是对照基准）。
- **B6 工具描述契约**（9a98ab9，+7）：`tools/defs_description_tests.rs` 七条
  契约（描述实质性 / 授权语义声明 / 免授权显式声明 / 参数 description 全覆盖 /
  edit_file 反模式引导 / 检索分页协议 / grep 禁绕道）。契约测试当场抓到真实
  缺口：`update_plan.tasks[].status` 无参数描述，已修复。
- **B7 性能门禁**（16ae2cd）：`scripts/perf_gate.py`——mcode 回归预算原样吸收
  （时长 >25% 且 >1s、CPU >20% 且 >0.5 core-秒、RSS >20% 且 >32MiB；5 对中
  ≥4 对超预算判 REGRESSION；噪声限极差 > 中位数 30% 剔除）。默认度量
  `cargo build --workspace`；pre-commit 条件触发（Cargo.toml/lock 或
  apiarist-core 源码变化时）。AGENTS.md §1 登记为第六条门禁。

### C1–C5 收口记录（2026-12-10，编排者自做：波次 3 状态一致性）

- **C1 能力租约**（f0e4197，+9）：`mcp/registry/lease.rs`——`LeaseRegistry`
  （generation 计数 + 按代际在租计数 + 退役代际回收）+ `ServerPhase` 状态机
  （合法迁移表）+ `LeaseGuard` RAII（drop 即归还，`?` 提前错误路径同样覆盖）。
  接线：`turn.rs` 装配点 `LeaseGuard::new`；`discovery::apply_tools` /
  `lifecycle` 停用与降级分支推进代际。「轮中 reload 不影响 in-flight 轮」
  有机制保证（B2 窗口冻结是第一防线，租约是第二防线）。
- **C2 历史提交版本号**（6c9f1e4，+5）：v30 迁移给 messages 加 per-session
  单调 `revision`（存量行按 id 顺序回填，幂等护栏同 v29）；写入统一走
  `add_message_typed`（拆出 `sessions_messages_revision.rs`）：插入即
  `COALESCE(MAX(revision),0)+1` + 同连接写后回读校验（读不回显式失败）；
  `replace_with_summary` 旁路补 `revision=1`；新增 `list_messages_after`
  增量回读锚点（`idx_messages_session_revision` 索引）。幂等命中不占新 revision。
- **C3 轮次围栏**（7a6ecb4，+5）：`permission/fence.rs`——`TurnHandle`
  （进程级代际 + ActiveFlag，drop 置失效）+ `deliver_or_block`（reply 先验
  相位再投递，失效轮次拒绝并清残留 pending）+ `close_session_turn`。接线：
  `ask` 发起捕获句柄；`session/cancel` 置位取消后同步关缝；`orch_cancel`
  经 `cancel_task_with_fence` 取消 worker 时反查会话键关缝。此前缺口：
  pending 在轮次取消/超时后可能残留，迟到裁定会「成功」投进没人听的缝。
- **C4 消费确认**（2aa681c，+3）：幂等键 = `receipt-{task_id}-{epoch}`，
  `settle_execution` 收敛入口统一判定（`task_event_exists`）：同代际重复
  收敛跳过产物 / receipt / claimed 三段落库。新增 `task.receipt` 事件类型
  （受理凭证）与 `task.claimed`（进入核对的流转）分开记。不改 schema、
  不改 RPC 方法名与 JSON 字段。编排语义登记见规格 §6 C4 落地记录。
- **C5 轮次边界报告合并 + 水位补投**（290f15d，+3）：`merge_round_boundaries`
  以通知游标为起点聚合真终态任务（按事件 task_id 回查任务行状态），每 scope
  每轮一条 `scheduler.round_report`；outbox 投递游标 `delivered_cursor`
  只进不退（建库基线 = 最大 `created_at`，历史不重放，重连补投走
  `event/list`）。编排语义登记见规格 §6 C5 落地记录。
- **全量回归（批次末统一跑）**：`cargo test --workspace` 实测
  **951 passed / 0 failed**（904 + 47）。AGENTS.md §3 基线已回填 951。

### B5 apiarist-cli 结构化输出收口记录（2026-12-10，编排通道派发）

- **卡**：零读取照抄组装卡（5 文件全文逐字给定）；scope 14a0c86a（worktree
  隔离，与 D7 并发 2）→ 任务 922ce2cc（qwen3.8-27b）**verified**，一次通过。
- **交付**：`apiarist-cli/src/output.rs`（新建 217 行）——`--output-format json|stream-json`
  + `--output-schema`（`STRUCTURED_OUTPUT_INVALID` 前缀显式报错）+ 退出码表
  （0/1/2/3）；`args/command.rs`、`commands/rpc.rs`、`main.rs` 接线。
- **依赖登记**：`jsonschema 0.65.0`（`default-features = false`），连带 16 个
  传递依赖全纯 Rust 无 FFI（Cargo.lock +193 行）。
- **用例**（output.rs 内嵌 +9）：格式解析 / schema 加载与校验 / 违规前缀 /
  NDJSON 信封等。基线 951 → 预期 960。
- **流程复用**：编排者预验证分支（五条门禁全绿 + 真内核功能冒烟：schema 不过
  退出 3 且 stdout 零字节、坏格式值退出 2）→ worker 交付与预验证
  **零差异**（`git diff` 为空，Cargo.lock 顺序亦一致）→ 卡面 5 条验证在 main
  复跑全绿 → `--no-ff` 合并 358c188；收件箱条目 2ee8a7d3（resolved）留痕。

### D6 MCode Stack 技能改编收口记录（2026-12-10，编排者自做：纯文本资产）

- **通道适配理由**：纯 markdown 技能资产、零 Rust 改动——按「纯文本活编排者
  自做」先例自做，不占 worker 槽位。
- **交付**：五件技能改编落 `.trae/skills/`——`context-tax-audit`、
  `subagent-split-check`、`long-session-check`、`independent-review`、
  `evidence-first-review`（出处 `MiniMax-AI/mcode-stack`，MIT；逐件标注出处
  与 apiarist 落点）。零代码零测试计数。
- **提交**：a5c7bb5（main）。

### D7 trash 护栏收口记录（2026-12-10，编排通道派发 + 预验证口径人工合并）

- **交付**：`tools/fs/gate.rs`——`protected_ancestor` 纯函数（受保护系统目录
  `/etc` `/usr` `/bin` `/sbin` `/lib*` `/boot` `/dev` `/proc` `/sys` + 根 +
  home 下 `.ssh`/`.gnupg`/`.password-store`；词法折叠 `..` 防绕道，组件边界
  比较防 `/etcx` 误判）+ 写侧硬拒绝接线（授权 / worker 模式均不豁免，读侧与
  目录列举不受影响）；`defs.rs` `run_script` 描述加删除引导。定位「防误不
  防攻」——符号链接绕道属 OS 沙箱远期项（规格 D7 后半，未实施已登记）。
- **用例**（净增 7）：gate 受保护判定 6 例 + 描述契约 1 例。基线 → 预期 +7。
- **worker 三度失败（如实登记）**：任务 b519d20f 两个 epoch + 重试 scope
  4d9799e4 任务 76d106f2，三次均因**完成声明截断**被判 failed——worker 只
  报告 5 条验证中第 1 条（gate 6/6）的证据，声明以待续措辞（「继续：」「跑
  验证 2。」）收尾，语义核对按「验证不全 + 待续」拒绝采信。文件落盘三次
  均正确。
- **人工合并依据**：worker 交付（wt-4 @ 68a11ab）与编排者预验证分支
  （74e27da，提交时 pre-commit 五条门禁全绿）**内容零差异**（`git diff` 为空；
  wt-2/wt-3 两次早期交付同样零差异）→ 按预验证口径 `--no-ff` 合并 cc98b4b；
  main 上定向复跑全绿（gate 6 + defs_description 8 + clippy + 行数 + unwrap）。
  收件箱条目 6b8ba0f9（risk/high，resolved）留痕。
- **教训（回写卡纪律候选）**：验证命令 ≥4 条的组装卡，worker 声明反复在首条
  验证后截断——疑与收尾轮输出预算被思考链吃满有关；后续卡可把验证命令压缩
  到 ≤2 条或在卡面显式要求「逐条验证摘要一次性写入声明」。
- **回收**：wt-1~wt-4 worktree 经 RPC `worktree/remove` 全部移除；
  apiarist/wt-1、apiarist/wt-4（已合并）`git branch -d`，apiarist/wt-2、apiarist/wt-3 与
  预验证分支 refactor/b5-output、refactor/d7-trash-guard（内容均已入 main、
  逐一 diff 核对为空）`git branch -D`。两个终态 scope（14a0c86a / 4d9799e4）
  按内核规则不可删除，留作账本历史。

### B2FU2 + D2 批次 5 收口记录（2026-12-10，编排通道派发 + 预验证人工合并）

- **卡**：`scripts/cards/b2fu2-system-layout.json`（B2FU2，零读取组装卡，4 文件 6 块逐字）；
  `scripts/cards/d2-work-ledger.json`（D2，零读取组装卡，**28 块逐字——派发用旧卡为 27 块**：
  预验证发现缺 `backup_maintenance.rs::record_migrations` 台账清单 `(31, MIGRATION_V31)`
  一行，首提被 pre-commit 拦截——test_store_core / test_store_support 3 个迁移台账用例
  断言 SCHEMA_VERSION−1 不符；已重生成 28 块卡随本记录入库）。scope 3754dc69
  （fanout + worktree 隔离）→ task 7bf0c7c3（B2FU2）/ 883dee57（D2），qwen3.8-27b。
- **B2FU2（worker verified，一次通过）**：worker 交付 3426b86（apiarist/wt-1）与编排者预验证
  f0355fd（verify/b2fu2-prep，五条门禁全绿含全量回归）**零差异**（`git diff` 为空，
  两分支基点同 55942f8）——逐字复刻卡面，验收免逐块核对。merge dbdf843（--no-ff），
  +2 例。实现：`compose_turn_system` 段序重排为编排摘要 → 行业包摘要 → 意图机制段 →
  命令贡献点（每消息可变段恒在末位，稳定前缀跨轮字节级不变，vLLM prefix caching
  可命中）；tests/common.rs 两个基线 helper 按新序复算（关闭态逐字节等值契约的新基准）。
- **D2（worker 零交付，按预验证口径人工合并）**：completion 仅 400 tokens 即终态，
  claim / model_output / delivered_files 全空——与 B2FU1（轮次预算耗尽）、D7（声明截断）
  同族模式；worker 分支内核记账提交 b5f3fb0（apiarist/wt-2）仅 17 行残片：5 个既有文件
  接线 hunk，6 个新建文件全缺、引用未定义符号（`MIGRATION_V31` 等），不可编译。
  用户裁定按预验证口径人工合并（B2FU1 f0f6fd2、D7 74e27da 两度先例）——
  cherry-pick 581d7d1（verify/d2-ledger，五条门禁全绿含全量回归与新 9 例）→ c65c6a0，
  +9 例（state 4 + worker prompts 2 + dispatch 3）。实现：v31 `work_ledger` 表
  （四 kind / 三 status 词表写入侧校验 + CHECK 兜底，只追加显式关账）+ Store
  append/list_active/close/supersede + worker 任务卡有界注入（LEDGER_BUDGET=1500
  字符，读失败降级空串不阻断派发）+ `orchestration/ledger/*` RPC（守卫全在 Store 层）。
- **验证**：批次末 `cargo test --workspace` 全量回归 984 passed / 0 failed / 2 ignored
  （基线 973 → 984，只增不减）。
- **回收**：wt-1 / wt-2 worker worktree 移除、apiarist/wt-1 / apiarist/wt-2 分支删除；预验证
  worktree .worktrees/b2fu2-prep、.worktrees/d2-ledger 移除，verify/b2fu2-prep、
  verify/d2-ledger 分支保留（口径追溯，同 verify/b2fu1-prep 处置）。

### D3 /rewind + /fork 批次 6 收口记录（2026-12-10，编排通道派发 + 零差异验收）

- **立项与预验证**：波次 4 方向项裁定 D3 立项（spec §7）——/rewind 与 /fork 各一卡，
  /btw 缓行（ADR 0020 run_turn 唯一实现约束）。编排者先做预验证：
  `verify/d3-rewind`（76dcc7d：v32 `file_snapshots` 台账 + 按 revision 删后缀 +
  覆盖文件从回收区还原 + `/rewind` 命令与 `session/rewind` RPC，+11 例）与
  `verify/d3-fork`（5deee99：消息前缀复制（保留 revision/created_at，dedup_key
  不复制防跨会话撞 v20 幂等索引）+ `/fork` 与 `session/fork`，+5 例），
  各自五门禁全绿（含全量回归与 perf）。两卡从预验证提取为零读取组装卡
  （scripts/cards/d3-rewind.json 25 块 / d3-fork.json 13 块），生成脚本带双向自检
  （旧块唯一命中 + 按块序应用后与 tip 逐字节一致），menu_render 上限块（8→12）
  两卡逐字相同——为并行卡合并预消解的冲突点。
- **派发**：scope 411cf4db（fanout + worktree，concurrency 2，worker 位 qwen3.8-27b——
  ADR 0022 角色分工的首次正式派发）；task 7a8e19ba（rewind）/ 70dfa01b（fork）。
  卡内验证只留定向测试（B2FU1 教训①），全量回归编排者代跑。
- **验收（本批次关键异常）**：两任务终态 verdict 均 **failed**——rewind 末轮
  374 tokens 截断（完成声明停在「现在应用 20 处编辑：」）、fork 的 claim 是完整
  完工声明且自报卡内验证全绿，仍被判 failed。但**两份交付与预验证零差异**：
  apiarist/wt-1（orch 7c48b5c）≡ verify/d3-rewind、apiarist/wt-2（orch d52820f）≡
  verify/d3-fork，`git diff` 均为空，worker worktree 无未提交改动。按 B2FU2
  零差异先例验收合并（merge d00e5ab 先合 rewind、1be37b7 后合 fork），裁定偏差
  录此。**教训**：verdict 通道对完整交付连续 2/2 假阴性，验收依据必须是交付树
  与预验证的逐字节比对而非 verdict 状态；verdict 自动化判定逻辑（截断终态 /
  claim 与 verdict 的联动）待查——若下批次仍复现，考虑在编排 RPC 面加
  「交付树比对」作为 verdict 之外的独立验收通道。
- **合并**：rewind 先合（无冲突）；fork 后合，冲突仅两处注册点（endpoint/mod.rs
  mod+再导出、state/mod.rs 测试 mod），手工解保留双方；command_consts /
  command/mod / dispatch / palette 自动合并（两卡插入点刻意错开）。合并后
  全量回归实测：**1000 passed / 0 failed / 2 ignored**（基线 984 → 1000，
  +16 = rewind 11 + fork 5，只增不减）。
- **回收**：wt-1 / wt-2 worker worktree 移除、apiarist/wt-1 / apiarist/wt-2 分支删除；
  预验证 worktree .worktrees/d3-rewind、.worktrees/d3-fork 移除，verify/d3-rewind、
  verify/d3-fork 分支保留（口径追溯，同 verify/b2fu1-prep 处置）。
- **遗留登记（后续）**：① /fork 的 worktree 隔离端口未做（D3 裁定仅登记；
  复用 `worktree/create.rs::add_worktree`，与 ADR 0019 同向）；② /btw 缓行
  （ADR 0020）；③ rewind 对新建文件只报告不删除（change_sets 时间锚点筛选，
  毫秒级关联仅报告用途）；④ 快照台账未与资产账本联动。

### verdict 假阴性根因确认与修复收口记录（2026-12-10，编排者自做：批次 6 教训排查）

- **排查结论**：批次 6 教训段「verdict 自动化判定逻辑待查」清账——两任务
  verdict=failed 是**确定性代码缺陷，非模型抖动、非截断终态**。根因：
  `worker/prompts.rs::verify_artifacts` 对整个产物 8000 字符硬截断，而
  `delivered_files` 清单（`worktree::changed_files`）排序是「已跟踪 M 在前、
  未跟踪 ?? 新建在后」、每文件附 1500 字符正文——D3 两任务清单分别 27930 /
  17473 字符，截断点必然落在尾部新建文件上：核对器只看得到头部 6 个 M 文件，
  据此必然误判「新文件未落盘」。两条失败理由与截断位置逐字吻合（rewind
  「仅含 6 个 M 文件，5 个新建文件完全缺失」、fork「仅含 6 个修改文件，缺少
  3 个新建核心文件」）。**入库 artifacts 本身完整**（RPC事后可见全量清单），
  截断的只是核对器输入；确定性兜底 verify_task 走该路径两任务都会 verified。
- **修复**（fix 分支 ecf597e，merge e670378）：新模块 `worker/verify_input.rs`
  （verify_artifacts 一并迁出——prompts.rs 已近 300 行门禁）——`delivered_files`
  产物单独渲染：**存在性清单永不截断**（文件名+状态 M/?? 全量），正文摘录保持
  8K 总预算（2026-12-08「不撑爆核对器上下文」裁定不回退），超预算文件明示
  「正文未展示，是否落盘以清单为准」。其余产物（model_output 等）维持原有
  单产物截断。+5 例（`worker/tests/verify_input.rs`：尾部新文件在场回归 /
  状态列完整 / 摘录有界+缺省注记 / 目录扫描形态字节数 / 非清单产物截断不变）。
- **验收口径更新**：批次 6 教训「验收依据必须是交付树与预验证的逐字节比对」
  **保留**为验收纪律；「交付树比对独立验收通道」建议降级为可选——修复后
  worktree 隔离任务的核对器证据输入完整，看下批次是否复现假阴性再定。
  DB 中两任务 verdict=failed 保留为历史记录（已按零差异先例验收合并，不追溯改判）。
  内核需以新二进制重启后修复才生效。
- **基线**：1000 → 1005（全量回归实测 1005 passed / 0 failed / 2 ignored，只增不减）。

### A5 卡 1 收口记录（2026-12-09，编排者自做：strata 实机复测）

- **环境变化**：端点已从 Strata 0.1.58 单模型升级为 radiance 2.6.0 多模型网关
  （qwen3.8-27b / qwen4-35b-a3b-iq8r，8 slots）；旧探测脚本硬编码模型名 `radiance`
  已失效。`scripts/probe-strata-function-calling.mjs` 三处适配：`PROBE_MODEL`
  环境变量（默认 qwen3.8-27b）、`/props` 带 `?model=`、新增 `--retest` 模式
  （产物 PROBE-RETEST.md，不覆盖历史 PROBE*.md）。
- **复测结果（6 场景全 HTTP 200，无一排队/限流）**：
  - **S1 流式 tools**：`finish_reason=tool_calls` ✅（复测清单第 1 条清账）；
    tool_calls 分片形态 = `index` 恒 0、`arguments` 按 token 切多片到达
    （`{"city":"北京"}` 切 3 片），apiarist 现有流式收集器按 index 拼接可承接。
  - **S11 并行结果回灌 · 带 `[工具 <name> 的结果]` 前缀**（apiarist strata 档
    `shape_messages` 实际发送形态）：归属**完全正确**——21°C/晴 → get_weather、
    苹果 → read_file ✅。缓解形态实机有效。
  - **S12 无前缀对照组**：归属**也正确**。radiance 2.6.0 模板比旧 Strata 0.1.58
    宽松（旧模板静态证据为「合并 tool 消息、忽略 tool_call_id/name」）；
    前缀降级为无害兜底，**保留不动**（对其他 strata 系部署仍是必要缓解）。
  - **S6 effort=off**：**HTTP 200**（静态证据预测的 4xx 未复现），
    `reasoning_tokens=0` —— off 在 radiance 2.6.0 实际生效（思考真关）。
    `normalize_effort` 的 off→low 降级仍是保守兜底，改行为需另行裁定。
  - **S13 effort=xhigh**：200 ✅，与 v7 试点（whitelist 收 xhigh、拒 high）一致。
- **结论**：ADR 0008 §5 待办三条（真实工具调用链路 / 并行归属 / effort 实码）
  全部清账；「并行归属未实机验证」这一卡 2 的验收前置**已满足**——
  strata 约束不构成 run_tool_batch 只读段并行化的阻塞。证据：
  docs/research/probes/2026-11-10-strata-function-calling/PROBE-RETEST.md + raw/s1/s6/s8/s11/s12/s13。

### A5 卡 2 收口记录（2026-12-09，编排者自做：run_tool_batch 只读段并行化）

- **改动**：`agent/tools.rs`（244 行）拆为目录模块 `agent/tools/{mod.rs, batch.rs}` + `tests/`。
  `mod.rs` 保留原模块文档 + 重导出（`record_tool_result` / `run_tool_batch` / `ToolBatch`），
  turn.rs 导入路径零改动。**纯搬移**核验：8 项（`TOOL_NOTIFY_CHARS` / `ToolBatch` / `tool_env` /
  `run_one` / `record_tool_result{,_with_images,_full}` / `notify_tool`）逐字比对 HEAD，
  丢失 0 / 变化 0（核验脚本 `target/a5c2-snapshot/verify_move.py`，git 识别为 rename 56%）。
- **并行化**（新增，非搬移）：
  - `read_segments(calls) -> Vec<(usize, usize)>`：按 `tools::is_read_only`（先 `name.trim()`）切段，
    连续只读合并为一段；未登记工具 fail-closed 独立成段（宁可串行，不可误并行）。
  - `run_tool_batch` 改段循环：单调用段走原串行路径；只读段（≥2 调用）走 `run_read_segment`。
  - `run_read_segment`：先发全部 `start` 帧 → `futures_util::future::join_all` 并发
    （每任务 `cancel_rx.clone()`；`watch::Receiver` 可 Clone、取消广播到所有克隆；`join_all`
    不加 `Send` 约束——单任务内并发 I/O）→ 按调用顺序逐条 `commit_outcome`。
  - `commit_outcome`：落库 + `result` 帧 + 取消判定，串行/并行共用，避免两处维护漂移。
- **不变量保持**：结果按原始顺序落库；取消时未执行调用补「（本轮已取消，工具未执行）」保证
  `assistant.tool_calls` ↔ `tool` 消息 1:1；`run_one` / `tools::execute` 签名不变；
  `ToolBatch::Cancelled` 上抛语义不变。
- **用例清单（+10，只增不减）**：

  | 编号 | 层 | 断言（一个用例一事实） |
  |---|---|---|
  | S1 | segments | 空批 → 空段 |
  | S2 | segments | 连续全只读（read/grep/list_dir）→ 单段 (0,3) |
  | S3 | segments | 读·写·读 → 三段 (0,1)(1,2)(2,3) 保序 |
  | S4 | segments | 未登记 `list_env` fail-closed，不与相邻只读合并 |
  | S5 | segments | 单只读调用 → 单调用段（走串行） |
  | E1 | batch | 全只读 3 调用 → tool 消息按序、toolCallId 一一对应、各含自身内容 |
  | E2 | batch | 混合 [read,list,write] → 整体保序 + 写侧实际落盘 |
  | E3 | batch | 预取消 → 全补位「未执行」ok=false + `Cancelled` + 无工具执行 |
  | E4 | batch | deny 集命中 → 失败结果保序、未禁用调用仍成功、仍 `Done` |
  | E5 | batch | 并行段帧序 = 全部 start 帧先于任何 result 帧 |

- **门禁**：定向 `cargo test -p apiarist-core --lib agent::tools` 10 passed；提交触发 pre-commit
  五条全量门禁全绿（`cargo test --workspace` 0 failed、fmt、clippy --workspace、行数 <300、
  unwrap 零 panic）。基线 **849 → 859**（AGENTS.md §3 计数批次末统一登记）。
- **提交**：`e3ccc21`（main）。
- **登记同步**：`tools/mod.rs` / `tools/defs.rs` 注释更新——`is_read_only` 由「波次 1 无消费方」
  改为「首个生产消费方 = `agent::tools` 只读段切分（A5 卡2）」。

### A3+A8 卡收口记录（2026-12-09，编排者自做：超限归档 + 结构化续读）

- **改动**：
  - 新增 `tools/archive.rs`（+ `archive/tests.rs`）：`cap_outcome` 在 `tools::execute`
    **唯一漏斗**收口——超限（>24K 字符）全文归档到 `<Store::data_dir>/tool-archive/`
    （文件名 `{微秒时标}-{uuid}.txt`，目录 0700 / 文件 0600 落盘即收紧），上下文换成
    `head_tail` 首尾预览（16K + 8K = 24K，**上下文成本不高于旧硬截断**）+ 总字符/字节数 +
    归档路径 + `read_file path/offset/limit` 续读指引（范本 = 检索侧分页尾注）。
    归档失败降级为首尾预览 + 显式「归档失败/中段已丢失」标注（不假装可回取）；
    每次写入顺带 best-effort 清理 mtime > 7 天的过期归档（A3 缺口「清理策略」的最小面）。
  - `tools/outcome.rs`：构造器摘除 24K 硬截断 `cap()`——收口移交漏斗，构造器不截断
    （全部工具结果含 MCP 兜底都经 `execute`；`agent/tools/batch.rs` 的直构均为短固定文案）。
  - `tools/mod.rs`：`execute` 在审计前插一行 `cap_outcome(env.store, outcome)`。
  - `paths.rs`：`restrict_dir` 升 `pub(crate)`（unix / 非 unix 两个形态同步）。
  - `endpoint/overflow.rs`（A3「历史裁剪不可回取」同病一并改）：`trim_history_tool_outputs`
    加 `root` 参数，裁前逐条 `archive_text` 落盘，占位符携带归档路径（裁后可回取）；
    幂等哨兵由全等 `TRIMMED` 改前缀 `TRIMMED_PREFIX`（已裁消息不重裁、不重复归档）；
    归档失败退回原纯占位并 `log::warn` 留痕。
  - `worker/loop_chat/mod.rs`（A8）：`CONTINUE_TEXT`「继续。」→ 携带截断原因与续读指引
    （「因单轮输出预算（max_tokens）用尽而被截断。请从截断处继续：不要重复已输出的内容，
    也不要重新开始。」）；`EMPTY_CONTINUE_TEXT` 注释同步。
- **归档根口径**：经 `Store::data_dir()` 派生而非 `paths::data_dir()`——测试把库开在临时目录
  时归档也落临时目录，不碰真实数据目录、不改进程级环境变量（与 `orchestrator::workspace_dir`
  同口径，见该处注释）。worker 免审批路径读归档：`audit_only` 下 Broker 直接放行 + 逐调用审计。
- **用例清单（+11，只增不减；overflow 既有 3 例改造适配、continue_turn 集成 1 例断言适配）**：

  | 编号 | 层 | 断言（一个用例一事实） |
  |---|---|---|
  | A-S1 | archive | 未超限原样直通、不落盘 |
  | A-S2 | archive | 恰 == 24000 字符不归档（边界是 `>` 不是 `>=`） |
  | A-S3 | archive | 超限 → 头 16K 字符起 + 尾 8K 字符止 + 「共 54000 字符 / 54000 字节」+ .txt 归档路径 |
  | A-S4 | archive | 归档文件内容与原文逐字符一致（可回取的证据） |
  | A-S5 | archive | head_tail 按字符切分，中文 + emoji 不撕裂 |
  | A-S6 | archive | head_tail 边界：≤ head+tail 返回（全文, 空）；head=0 / tail=0 单侧取 |
  | A-S7 | archive | 归档根被文件占位 → 降级首尾预览 + 「归档失败/中段已丢失」，不 panic |
  | A-S8 | archive | prune：ttl=0 清旧档；正常 TTL 保留新档 |
  | A-W1 | archive | cap_outcome 归档根经 Store::data_dir 派生（临时库 → 临时归档） |
  | A-W2 | archive | archive_text 同微秒不重名 + 目录 0700 / 文件 0600（unix） |
  | O-T1 | overflow | 裁前两轮的占位带哨兵 + 归档路径，档内容 = 原输出，最近一组与 system 保留 |
  | O-T2 | overflow | 幂等：再裁计 0、内容不二次覆盖、不重复归档 |
  | O-T3 | overflow | 归档失败退回原 TRIMMED 文案，裁剪计数不受影响 |
  | C-T1 | loop_chat | CONTINUE_TEXT 含「输出预算」「从截断处继续」「不要重复」 |

- **门禁**：定向 `cargo test -p apiarist-core --lib`（581 passed / 0 failed，构造器改动波及全部
  工具路径故跑整 lib）+ `--test worker_tool_loop` 9 passed；提交触发 pre-commit 五条全量
  门禁全绿。基线 **859 → 870**（+11，批次末以 `cargo test --workspace` 实测核实并登记
  AGENTS.md §3）。
- **提交**：`643f1d1`（main）。
- **遗留观察（已销账）**：`.apiarist/project.json.bak` 经调研为与已跟踪 `project.json`
  逐字节相同的手工备份散件（零引用、零信息量），2026-12-10 用户裁定删除，
  并在 .gitignore 增加 `*.bak` 防再犯。

### A1 卡收口记录（2026-12-09，编排者自做：provider 统一重试预算 + Retry-After/reset 头解析）

- **改动**：
  - 新增 `provider/retry/` 目录模块：`mod.rs`（统一重试预算 `send_with_retry` +
    判定纯函数 + 传输错误文案统一）、`wait_hint.rs`（Retry-After 秒/HTTP-date 与
    x-ratelimit-reset epoch 秒解析；HTTP-date 手搓 days_from_civil + 锚点测试，
    不为一个响应头给全 workspace 的 chrono 开 parsing feature）、`tests.rs`（10 用例，
    时间注入不碰真实时钟）。
  - `provider/stream.rs` / `provider/client.rs`：`stream_chat` 与 `list_models` 的
    请求阶段统一改走 `send_with_retry`（原「单次请求即抛」与两处重复的连接失败
    文案随之移除）；全部调用方（主会话 / worker / compact / 意图识别 / 模型探测）
    自动共享同一预算，无需各自接线。
  - `provider/mod.rs`：`mod retry` + `send_with_retry` 重导出。
- **四条裁定**（写进模块顶注释，与本节对账表互证）：
  1. **首 token 前才可重试**：重试循环只覆盖请求阶段（建连 → 拿到状态码）；
     2xx 后流交 spawned task，中途断开不重发（A2 裁定：保留已收内容 + 显式报中断）；
     I5 用「200 空流即断 → 恰 1 请求」钉死。
  2. **预算与超窗降级预算相互独立**：`MAX_RETRIES=2`（首次 + 2 重试）与 overflow
     的 `MAX_RESENDS=2` 互不占用；429/5xx 从不带超窗标记，两条路径不干扰。
  3. **服务端指示等待超上限（10s）就不重试**：Retry-After/reset 值超上限视为
     不可重试、错误直接抛出（文案已含「稍后重试」），不让一轮对话为限流干等；
     无指示 → 指数退避 1s/2s（无随机抖动：单客户端无惊群，确定性可测试）。
  4. **读超时不重试**：按 `UPSTREAM_READ_SECS` 裁定它只在「真 stalls」触发，
     重发只会双倍等待；建连类失败（拒绝/DNS/建连超时）才算抖动。
  - 预算耗尽追加文案：发生过重试时附「（已自动重试 N 次，仍失败）」；未重试原样
    返回（保住超窗标记等控制流信息——超窗状态码不可重试，attempt 恒 0）。
- **用例清单（+17，只增不减）**：

  | 编号 | 层 | 断言（一个用例一事实） |
  |---|---|---|
  | U1 | retry | Retry-After 秒数在限内 → 遵守（429+3s → 等 3s） |
  | U2 | retry | 无指示 → 指数退避（attempt0→1s、attempt1→2s） |
  | U3 | retry | 指示超上限（3600s / 远未来日期）→ 不重试直接抛错 |
  | U4 | wait_hint | HTTP-date 按注入 now 计算：未来 5s→等 5s；已过去→0 |
  | U5 | wait_hint | x-ratelimit-reset epoch 秒：now+5→5s；过去→0（**开发期暴露数字语义混用 bug，已修**） |
  | U6 | wait_hint | 非法值（`soon`）→ 视为无指示，退回退避 |
  | U7 | retry | 状态码矩阵：429/5xx 可重试；200/4xx（除 429）不可 |
  | U8 | retry | 预算封顶：attempt≥MAX_RETRIES 恒 None |
  | U9 | retry | 耗尽文案：attempt=0 原样；重试过带「已自动重试 N 次」 |
  | U10 | wait_hint | 历法锚点：1970-01-01→0、2000-01-01→10957、2024-02-29→19782（手算常量） |
  | I1 | 集成 | 429 后成功：正文完整 + 服务端恰收 2 请求 |
  | I2 | 集成 | 5xx 后成功：同预算同路径，2 请求 |
  | I3 | 集成 | 预算耗尽：「被限流」+「已自动重试 2 次」，恰 3 请求 |
  | I4 | 集成 | 401 不重试：「认证失败」，1 请求 |
  | I5 | 集成 | 响应已开始（200 空流即断）不重试：「未正常结束」，1 请求 |
  | I6 | 集成 | 连接拒绝：退避重试至耗尽 →「连接失败」（唯一慢例 ~3s） |
  | I7 | 集成 | list_models 共享同一预算：500 后成功、清单正确、2 请求 |

- **门禁**：定向 `cargo test -p apiarist-core --lib` 591 passed / 0 failed（+10）+
  `--test provider_retry` 7 passed；fmt / clippy --all-targets / 行数 <300 /
  unwrap 扫描全绿；提交触发 pre-commit 五条全量门禁全绿。基线 **870 → 887**
  （预期 +17，批次末以 `cargo test --workspace` 实测核实并登记 AGENTS.md §3）。
- **提交**：`2bf9265`（main）。
- **测试侧附带修复**：集成假服务端 `read_request` 的 body 读取循环未把读到的字节
  追加进 buf（潜在死循环，localhost 单包到达才侥幸通过）——改为边读边追加。
