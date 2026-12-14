# Rust 源码拆分重构任务 v2：每个文件 < 300 行

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 日期：2026-12-03（v2，修正 v1 的致命方案错误与数据错误）
> 状态：**任务计划（尚未执行）**；执行前先确认 v2 的可见性方案。
> 实测基线（2026-12-03，`wc -l` 口径）：
> - 48 个 `crates/**/*.rs` 源文件，合计 50,575 行，其中 **21 个文件 ≥ 300 行**；
> - `cargo test --workspace --quiet` 退出码 0：**apiarist-core 151 + apiarist-view 39 = 190 个测试全绿**；
> - 基线日志：`/tmp/apiarist-baseline-test.log`（仅本机临时文件，长期以本节数字为准）。
> 方法级执行清单：`docs/design/rust-split-inventory.md`（自动生成，含每个方法起始行、长度、目标文件、可见性标记）。

---

## 1. 目标与硬约束

1. **硬约束**：`crates/**/*.rs` 每一个文件（`wc -l`，含测试、常量、注释、空行）**严格 < 300 行**，即 ≤ 299。Phase 1.1 等中间阶段同样适用，不再出现「中间态 < 500」。
2. **行为不变**：纯组织重构。不改 RPC 方法名/字段、不改 UI 行为、不改内核语义、不修 bug（发现的问题另开任务）。
3. **公共 API 不变**：`apiarist_core` 对外导出的类型/函数路径保持兼容；必须移动时在 `lib.rs` 或 crate 根做 `pub use` 重导出。
4. **可验证**：每批完成立即执行门禁，不允许累积多批再验证（见 §5）。
5. **可回退**：每批一个独立 git commit；失败用 `git revert` 回退单批，不做大爆炸改动。
6. **行数口径统一**：全文与门禁脚本均使用 `wc -l`；v1 的 8,356 / 4,566 / 924 是编辑器行号，实测为 8,358 / 4,565 / 923，统一以后者为准。

---

## 2. 现状：21 个超限文件（`wc -l` 实测）

| # | 文件 | 行数 | 主要超长函数（起始行:长度） |
|---|---|---:|---|
| 1 | `apiarist-view/src/main.rs` | 16,320 | `render_industry` 11754:1497；`render_knowledge` 10497:1030；`render_assets` 9542:953；`render_sessions` 6889:943；`render_orchestration` 8570:923；`new` 725:639；`render_capabilities` 13930:428；`render_settings` 14403:320；`render_inbox` 13253:308 |
| 2 | `apiarist-core/src/state.rs` | 8,358 | `Store` 271 个方法 + 42 个测试；最长 `init_schema` 1234:137 |
| 3 | `apiarist-core/src/endpoint.rs` | 4,565 | **`dispatch` 256:3121**；`into_frame`（宏内，约 2489–3380 区间）；`run_prompt` 3671:426；`run_command` 4184:192 |
| 4 | `apiarist-cli/src/main.rs` | 3,766 | `industry_cmd` 2154:394；`knowledge_cmd` 1832:317；29 个顶层函数 |
| 5 | `apiarist-core/src/industry.rs` | 1,492 | — |
| 6 | `apiarist-core/src/capability.rs` | 1,373 | — |
| 7 | `apiarist-core/src/orchestrator.rs` | 1,158 | — |
| 8 | `apiarist-core/src/assets.rs` | 990 | — |
| 9 | `apiarist-core/src/schedule.rs` | 968 | — |
| 10 | `apiarist-core/src/tools/fs.rs` | 954 | — |
| 11 | `apiarist-core/src/permission.rs` | 931 | — |
| 12 | `apiarist-view/src/shell.rs` | 923 | — |
| 13 | `apiarist-core/src/client.rs` | 786 | — |
| 14 | `apiarist-core/src/approval.rs` | 682 | — |
| 15 | `apiarist-core/src/mcp/registry.rs` | 556 | — |
| 16 | `apiarist-core/src/provider.rs` | 555 | — |
| 17 | `apiarist-core/src/worker.rs` | 523 | — |
| 18 | `apiarist-core/src/chain.rs` | 518 | — |
| 19 | `apiarist-core/src/knowledge.rs` | 450 | — |
| 20 | `apiarist-core/src/audit.rs` | 398 | — |
| 21 | `apiarist-view/src/view_state.rs` | 363 | — |

其余 27 个源文件已达标，**本轮不动**（除非因文件转目录被动调整 `mod` 声明）。预估拆后 48 → 170–200 个文件，这是可接受的代价。

---

## 3. 关键技术决策：可见性（v1 致命错误的修正）

### 3.1 根因

Rust 私有项仅对「定义模块及其后代」可见。v1 计划把 `ApiaristView` 放 `app::mod`、把渲染 `impl` 放 `view/**`，二者是兄弟模块，`self.xxx` 会全部编译失败。同理，**私有方法**分散到兄弟模块后，跨模块的 `self.方法()` 也会失败。

实测（2026-12-03）：
- `ApiaristView` 定义 228 个私有方法，其中 **94 个**存在 `self.方法()` 调用；
- `Store` 定义 240 个方法，其中 **27 个**存在 `self.方法()` 调用；
- 完整名单见 `rust-split-inventory.md` 的「可见性」列。

### 3.2 采用方案（方案 A：`ui` 父模块）

1. `apiarist-view/src/main.rs` 瘦身为 crate 根：仅 `mod` 声明、`pub use` 重导出、`fn main()`（目标 ≤ 80 行）。
2. 新建 `ui` 模块作为**所有视图子模块的共同祖先**：
   - `ui/mod.rs`：`ApiaristView` 结构体定义（字段保持私有，后代可见）+ `ModalKind` 等共享类型 + 子模块声明；
   - `ui/app/**`：`impl ApiaristView` 的动作方法；
   - `ui/view/**`：`impl Render for ApiaristView` 与渲染方法；
   - `ui/types/**`：仅被 crate 内部共享的数据类型，字段按需要设 `pub(crate)`，并在 `ui/mod.rs` 用 `pub(crate) use` 重导出。
3. 清单中标记「需pub(crate)」的 94 个 `ApiaristView` 方法，在**首次跨模块调用出现时**把 `fn` 改为 `pub(crate) fn`；不要一次性把所有方法都放大可见性。
4. `ModalKind`、`SessionItem` 等若被 `crate::*` 路径引用，在 crate 根和 `ui/mod.rs` 两级 `pub use`，外部调用点零改动。
5. `apiarist-core` 同理：`state/mod.rs` 定义 `Store`，`state/domain/**` 放 `impl Store` 的领域方法；27 个跨调用方法按清单按需提 `pub(crate)`。
6. `endpoint/mod.rs` 定义 `App` / `AppConfig`（当前 `endpoint.rs:79/95`），`endpoint/dispatch/**`、`endpoint/frames/**` 为其后代，字段保持私有；跨模块调用的函数提 `pub(crate)`。

> v1 的另外两个备选（把类型留 crate 根 / 把字段全部放大）不采用：前者使 crate 根无法压到 300 行以内，后者过度扩大可见性。

### 3.3 拆分顺序原则

1. 先搬纯函数/类型（无副作用、无事件订阅），再搬 `impl` 方法，最后搬渲染大函数。
2. 先建模块骨架 + `pub use`，保证任何时刻 `cargo check` 都能过。
3. **按领域垂直切**，不按函数长度水平切；同一业务的方法聚合，超 300 再按子域二次拆。
4. **测试跟随被测代码**：`#[cfg(test)] mod tests` 拆到同域 `tests_*.rs` 或 `state/tests/*.rs`；测试模块置于对应领域子模块内，避免跨模块访问私有方法。
5. 显式 `use crate::...`，禁止用 `use super::*` 堆积隐式依赖（历史代码中的通配导入在移动时顺带收敛，但不改逻辑）。

### 3.4 单个超大函数的处理

- `dispatch`（3,121 行）：保留 ≤ 200 行的分派骨架在 `endpoint/mod.rs`，按 §4 Phase 4.1 的 19 个前缀调用 `dispatch_*`；**逐分支原样搬移**，不改 match 守卫。
- `render_*`（900–1,500 行）：拆成 `render_xxx`（主布局 ≤ 200 行）+ `render_xxx_sidebar/list/detail/panel` 等子函数，落 `ui/view/xxx/*.rs`。
- `new`（639 行）：拆 `init_inputs` / `init_states` / `init_subscriptions` / `init_window`，落 `ui/app/init*.rs`。
- `into_frame`（约 882 行，宏内）：按消息角色拆到 `endpoint/frames/{user,assistant,tool,permission,system}.rs`，保持宏展开语义一致。

---

## 4. 阶段任务清单

> 每个 Phase 内的子批都是独立 commit。工时按「AI 辅助执行 + 人工 review」估，仅用于排期。
> 方法→目标文件的逐项映射见 `docs/design/rust-split-inventory.md`；下表只列批次边界与验收点。

### Phase 0 — 准备与基线（0.5 天）

| # | 任务 | 完成标准 |
|---|---|---|
| 0.1 | 新分支 `refactor/split-rs-under-300`；把已有的 3 个未跟踪设计文档先单独提交（或加入 `.gitignore`，二选一，由用户决定） | `git status --short` 干净 |
| 0.2 | 复跑基线测试并记录 | `cargo test --workspace --quiet` 退出码 0，core 151 + view 39 |
| 0.3 | 新增 `scripts/check_rs_lines.sh`（完整内容见 §5.1） | 当前能列出 21 个超限文件并以退出码 1 失败 |
| 0.4 | 先跑 `cargo fmt --all -- --check`；无差异则跳过，有差异则**单独一个 commit** 只做格式变更 | 格式 diff 不与逻辑 diff 混在一批 |

### Phase 1 — `apiarist-view/src/main.rs`（16,320 行；4 子批，约 60 个目标文件）

目标模块树（每个文件 ≤ 299 行）：

```
src/main.rs              ≤ 80   crate 根：mod 声明、pub use、main()
src/ui/mod.rs            ≤ 250  ApiaristView 定义 + 共享类型 + 子模块声明
src/ui/types/            session.rs / message.rs / project.rs / selection.rs / ui.rs
src/ui/app/              init.rs / init_inputs.rs / init_events.rs / session.rs /
                         composer.rs / model.rs / project.rs / industry.rs / asset.rs /
                         knowledge.rs / orchestration.rs / inbox.rs / audit.rs /
                         capability.rs / settings.rs / modal.rs / palette.rs / slash.rs /
                         changes.rs / inspector.rs / recovery.rs / helpers.rs
src/ui/view/             render.rs / shell_bridge.rs / archive.rs / models.rs / inbox.rs /
                         audit.rs / capabilities.rs / settings.rs / modal.rs / project.rs /
                         doc.rs / kernel.rs / shared.rs
src/ui/view/sessions/    render.rs / sidebar.rs / header.rs / thread.rs / tabs.rs / diff.rs
src/ui/view/orchestration/ render.rs / panels.rs / create.rs / chaos.rs / reset.rs
src/ui/view/assets/      render.rs / list.rs / detail.rs / preview.rs
src/ui/view/knowledge/   render.rs / spec.rs / snapshot.rs / source.rs
src/ui/view/industry/    render.rs / contract.rs / packs.rs / instances.rs / import.rs / toolgen.rs
```

| 子批 | 内容 | 验收 |
|---|---|---|
| 1.1 | 建 `ui` 骨架；类型与常量外迁（清单 §1 的非 `ApiaristView` 类型、`EFFORTS`/`TEMPS`/颜色常量）；`main.rs` 与 `ui/mod.rs` 加 `pub use` | `cargo check -p apiarist-view`；**本批新增文件**均 < 300；`main.rs` 只需行数下降，< 300 在 Phase 1.4 后统一验收 |
| 1.2 | `ApiaristView` 定义与 `new()` 外迁到 `ui/mod.rs` + `ui/app/init*.rs`；事件订阅/恢复逻辑落 `ui/app/init_events.rs`、`ui/app/recovery.rs` | `cargo check -p apiarist-view`；`new()` 拆成 ≥ 4 个函数 |
| 1.3 | 94 个动作方法按清单外迁到 `ui/app/*.rs`；按需提 `pub(crate)` | `cargo test -p apiarist-view` 39/39；每个文件 < 300 |
| 1.4 | 渲染方法外迁到 `ui/view/**`，5 个 900+ 函数各自拆子函数；`impl Render` 落 `ui/view/render.rs`；末尾 3 个 `mod tests` 落 `ui/view/*_tests.rs` | `cargo test -p apiarist-view` + 行数门禁 |

> 1.4 最重，可再按 `render_sessions` → `render_orchestration` → `render_assets` → `render_knowledge` → `render_industry` 顺序拆成 5 个小批，每批独立提交。

### Phase 2 — `apiarist-view` 其余文件（0.5 天）

| 源文件 | 目标 | 说明 |
|---|---|---|
| `shell.rs` (923) | `shell/mod.rs` + `view.rs` + `titlebar.rs` + `rail.rs` + `widgets.rs` + `shell_tests.rs` | `View` enum 与 `View` impl 合并到 `view.rs`；测试单独拆 |
| `view_state.rs` (363) | `view_state/mod.rs` + `geometry.rs` + `tabs.rs` | 窗口几何与会话 tab 恢复分离 |
| `permission_panel.rs` / `palette.rs` / `event_recovery.rs` 等 | 不动 | 已达标 |

### Phase 3 — `apiarist-core/src/state.rs`（8,358 行；3 子批）

| 子批 | 目标模块 | 内容 |
|---|---|---|
| 3.1 | `state/mod.rs` + `state/schema.rs` + `state/migrations.rs` + `state/mappers.rs` | `Store` 定义、`open`、`init_schema`、19 个版本迁移、权限收紧、全部 `map_*_row`；迁移常量集中到 `migrations.rs` |
| 3.2 | `state/domain/*.rs` | 按清单 §2 的领域：sessions / projects / industry / audit / changes / permissions / clients / capabilities / assets / knowledge（再拆 spec/source/snapshot/cards）/ orchestration / inbox / mcp / write_intent；27 个跨调用方法提 `pub(crate)` |
| 3.3 | `state/tests/*.rs` | 42 个测试按领域分组到 15–20 个测试文件，`mod tests` 只留入口 |

### Phase 4 — `apiarist-core/src/endpoint.rs`（4,565 行；3 子批）

**`dispatch` 实测数据（替换 v1 的错误数字）**：3,121 行（`endpoint.rs:256–3376`）、135 个 match 分支、132 个唯一方法名、20 个前缀，其中 `_apiarist/*` 内部方法 11 个。分布：

`orchestration` 27、`industry` 16、`knowledge` 13、`asset` 12、`_apiarist` 11、`session` 9、`project` 8、`capability` 6、`inbox` 5、`chain` 4、`changeset` 4、`permission` 4、`audit` 3、`draft` 2、`write-intent` 2、`settings` 2、`kernel` 1、`sandbox` 1、`events` 1、`set_config_option` 1。

| 子批 | 目标模块 | 内容 |
|---|---|---|
| 4.1 | `endpoint/dispatch/*.rs` | 按上表 20 个前缀各一个分派函数；`orchestration` 再拆 scope/task/schedule/event/other；`dispatch` 骨架留在 `endpoint/mod.rs` ≤ 200 行；逐分支原样搬移 |
| 4.2 | `endpoint/frames/*.rs` | `into_frame` 按消息角色拆 5–6 个文件，保持宏展开语义 |
| 4.3 | `endpoint/{prompt,commands,session_ops,helpers}.rs` | `run_prompt`(426) 拆 `prompt/{prepare,stream,tools}.rs`；`run_command`(192)、`new_session`、`assign_working_dir`、`run_compact`、`resolve_profile`、`notify_tool` 等归位；测试外迁 |

> 验收除单测外，必须做一次 RPC 冒烟：`session/list`、`project/list`、`audit/list`、`orchestration/status`、`_apiarist/*` 各挑 1 个，确认响应字段不变。

### Phase 5 — `apiarist-cli/src/main.rs`（3,766 行）

`cli/main.rs`（clap 定义 + 分派，≤ 200）+ `cli/commands/{session,project,orchestration,asset,knowledge,industry,inbox,audit,capability,write_intent,chain,schedule,settings,misc}.rs`。29 个顶层函数逐项映射见清单 §3。`industry_cmd`(394)、`knowledge_cmd`(317) 必须再拆子函数。

### Phase 6 — `apiarist-core` 两个大型领域文件（0.5 天）

| 源文件 | 目标模块 |
|---|---|
| `industry.rs` (1,492) | `industry/{mod,types,validate,packs,drafts,import_export,toolgen,stage,governance,tests}.rs` |
| `capability.rs` (1,373) | `capability/{mod,types,manifest,commands,effects,assemble,registry,tests}.rs` |

### Phase 7 — `apiarist-core` 中大型文件（1 天，按序提交，不并行）

| 源文件 | 目标模块 |
|---|---|
| `orchestrator.rs` (1,158) | `orchestrator/{mod,engine,workers,scheduler,events,tests}.rs` |
| `assets.rs` (990) | `assets/{mod,registry,refs,events,governance,tests}.rs` |
| `schedule.rs` (968) | `schedule/{mod,store,runner,tests}.rs` |
| `tools/fs.rs` (954) | `tools/fs/{mod,read,write,guards,tests}.rs` |
| `permission.rs` (931) | `permission/{mod,broker,grants,requests,tests}.rs` |

### Phase 8 — `apiarist-core` 其余超限文件（1 天）

| 源文件 | 目标 |
|---|---|
| `client.rs` (786) | `client/{mod,connect,events,reconnect,tests}.rs` |
| `approval.rs` (682) | `approval/{mod,flow,tests}.rs` |
| `mcp/registry.rs` (556) | `mcp/registry/{mod,discover,tools,tests}.rs` |
| `provider.rs` (555) | `provider/{mod,profile,checks,tests}.rs` |
| `worker.rs` (523) | `worker/{mod,run,tests}.rs` |
| `chain.rs` (518) | `chain/{mod,segments,tests}.rs` |
| `knowledge.rs` (450) | `knowledge/{mod,projection,tests}.rs` |
| `audit.rs` (398) | `audit/{mod,query,tests}.rs` |

> `mcp/registry.rs` 转目录后需同步调整 `mcp/mod.rs` 的模块声明。

### Phase 9 — 全量验收（0.5 天）

| # | 检查 | 期望 |
|---|---|---|
| 9.1 | `bash scripts/check_rs_lines.sh` | 无输出，退出码 0 |
| 9.2 | `cargo fmt --all -- --check` | 通过 |
| 9.3 | `cargo test --workspace --quiet` | 退出码 0；core 151 + view 39，用例数不增不减 |
| 9.4 | `cargo clippy --workspace --all-targets -- -D warnings` | 无**新增**告警；历史告警另记清单 |
| 9.5 | GUI 冒烟（Xvfb 方案见 `.workbuddy/memory/2026-12-03.md`） | 会话页能新建、发送消息、切视图；重点回归 Phase 1 涉及的渲染页 |
| 9.6 | 更新 `docs/design/tech/02-code-structure.md` 目录树 | 与新结构一致 |

---

## 5. 门禁与工程细节

### 5.1 `scripts/check_rs_lines.sh`（完整内容，Phase 0.3 落地）

```bash
#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.."
report="$(mktemp)"
trap 'rm -f "$report"' EXIT
find crates -name '*.rs' -type f -print0 | xargs -0 wc -l \
  | awk '$1 >= 300 && $2 != "total" {printf "%6d  %s\n", $1, $2}' > "$report"
if [ -s "$report" ]; then
  echo "以下文件达到或超过 300 行：" >&2
  cat "$report" >&2
  exit 1
fi
echo "PASS: 所有 crates/**/*.rs 均 < 300 行"
exit 0
```

### 5.2 每批统一门禁

```bash
bash scripts/check_rs_lines.sh \
  && cargo fmt --all -- --check \
  && cargo test --workspace --quiet
```

特殊批次（Phase 1/4）追加 `cargo check -p apiarist-view` 或 RPC 冒烟。

> **门禁口径**：Phase 1/3/4 拆分中途，`main.rs` / `state.rs` / `endpoint.rs` 仍会超限，行数门禁在**该 Phase 完成时**才要求全量通过；中途只检查本批新增文件 < 300。最终以 Phase 9 全量门禁为准。

### 5.3 文件转目录的 git 操作

git 不跟踪目录，统一按此顺序，避免 diff 混杂：

```bash
git mv crates/apiarist-core/src/state.rs crates/apiarist-core/src/state_tmp.rs
mkdir -p crates/apiarist-core/src/state
git mv crates/apiarist-core/src/state_tmp.rs crates/apiarist-core/src/state/mod.rs
# 再逐个新建子模块文件；同批只提交这个领域
```

适用：`state.rs`、`endpoint.rs`、`shell.rs`、`industry.rs`、`capability.rs`、`orchestrator.rs`、`assets.rs`、`schedule.rs`、`tools/fs.rs`、`permission.rs`、`client.rs`、`approval.rs`、`mcp/registry.rs`、`provider.rs`、`worker.rs`、`chain.rs`、`knowledge.rs`、`audit.rs`、`view_state.rs`。

### 5.4 提交规范

`refactor(<scope>): split <file> into <module tree>`，例如 `refactor(view): split render_industry into ui/view/industry/*`。每个 commit 只含一个领域；diff 应只有移动、`use` 调整与必要的可见性提升，无逻辑改动。

---

## 6. 风险与对策

| 风险 | 对策 |
|---|---|
| 子模块访问私有字段失败 | 采用 §3.2 的 `ui` 父模块方案；字段定义必须与 impl 在同一祖先链上；仅跨模块**方法**按需提 `pub(crate)` |
| `crate::ModalKind` 等路径断裂 | crate 根 + `ui/mod.rs` 两级 `pub use`，外部路径不变 |
| `#[cfg(test)]` 访问私有方法 | 测试模块放对应领域子模块内部；确需跨模块时把被测方法设 `pub(crate)` |
| `use super::*` 堆积隐式依赖 | 每批移动时显式 `use crate::...`；不新增通配导入 |
| `dispatch` 拆分改变错误响应 | 逐分支原样搬移、不改守卫；每批跑 core 单测 + RPC 冒烟 |
| 行数卡在 300–320 | 优先外迁测试、`map_*_row`/`field_row` 类 helper，或按子域二次拆；不牺牲领域聚合 |
| 批次过大难 review | 每 commit 一个领域；Phase 1.4 按 5 个渲染函数再细分 |
| fmt 产生全库巨大 diff | Phase 0.4 先 `--check`；有差异则单独 commit，不与逻辑 diff 混合 |

---

## 7. 验收 definition of done

- [ ] `bash scripts/check_rs_lines.sh` 通过（全部 < 300）
- [ ] `cargo test --workspace --quiet` 全绿，core 151 + view 39，与基线一致
- [ ] `cargo fmt --all -- --check` 通过
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` 无新增告警
- [ ] 公共 API 与 RPC 字段零变化（diff 仅移动/导入/可见性）
- [ ] 无 `pub(crate)` 泛化滥用（仅清单标记处）
- [ ] 文档目录树 `docs/design/tech/02-code-structure.md` 已更新
- [ ] 每批一个可独立回退的 commit

---

**下一步**：用户确认 §3.2 的 `ui` 父模块方案后，从 Phase 0 → Phase 1.1 开始执行；每批提交后回报行数与测试结果，再继续下一批。
