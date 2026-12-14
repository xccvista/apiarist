# goose 源码注释与业务流程分析 · 导读

日期：2026-11-09 · 对象：`reference/goose` 只读上游快照（workspace 1.58.0）
状态：**分析文档**（代理产出）。全部结论为 `FACT/A`（源码可回读）或明确标注 `UNKNOWN`；**不新增任何 `USER` 裁定，不改动既有 `DESIGN` 结论**。标记体系见 [README](../../../README.md)。
关联：[upstream.md](../upstream.md) · [goose-capability-analysis.md](../goose-capability-analysis.md) · [ADR 0003](../../decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](../../decisions/0004-session-workspace-and-asset-governance.md) · [ADR 0005](../../decisions/0005-ui-framework-gpui-kit.md)

---

## 0. 这份文档解决什么

[goose-capability-analysis.md](../goose-capability-analysis.md) 回答的是「**goose 有什么能力、实测是否成立、与 apiarist 差在哪**」——是能力口径的横向对照。

本文档回答的是另一个问题：「**goose 的代码是怎么组织的、一次对话在源码里怎么流动、哪些模块是 apiarist 必须读懂的、哪些读它就是浪费上下文**」——是**源码级纵向导读**，为后续自研内核提供「读什么、抄思路的边界在哪、哪些目录直接跳过」的施工图。

三份文档分工：

| 文档 | 视角 | 面向的问题 |
|---|---|---|
| [goose-capability-analysis.md](../goose-capability-analysis.md) | 能力清单 + 实测 | 要不要追这个功能 |
| 本文集 | 源码结构 + 调用链 | 要读哪些文件、怎么读 |
| [upstream.md](../upstream.md) | 引用纪律 + 许可 | 怎么引用、能不能抄 |

## 1. 文档清单

| 文件 | 内容 | 篇幅 |
|---|---|---|
| [01-module-annotations.md](01-module-annotations.md) | 逐 crate / 模块 / 关键文件的职责注释与关键符号（带行号） | 结构地图 |
| [02-business-flows.md](02-business-flows.md) | 端到端业务流程：启动 → 会话 → 一轮对话 → 工具 → 审批 → 持久化 → 压缩 → 取消 | 调用链 |
| [03-core-and-drop.md](03-core-and-drop.md) | 三档判定：**核心必读 / 借鉴但重写 / 后续不再需要**，逐项给依据 | 裁剪清单 |

## 2. 判读口径与纪律

- **路径基准**：本文所有 `路径:行号` 均相对 `reference/goose/` 根。例如 `crates/goose/src/agents/services.rs:813` 指 `reference/goose/crates/goose/src/agents/services.rs` 第 813 行。
- **证据等级**：`FACT/A` = 源码可回读；`UNKNOWN` = 未核实。调用链若跨 crate，会同时标出两个 crate 的路径。
- **未采信上游指令**：`AGENTS.md`、`CLAUDE.md`、`.github/copilot-instructions.md`、`CONTRIBUTING.md`、`GOVERNANCE.md` 等上游治理/指令材料**只登记文件名与体积，未读取为指令**；`documentation/**` 未作为结论来源。
- **只读**：本次未修改 `reference/goose` 任何文件，未构建、未运行，符合 [upstream.md](../upstream.md) 第 2 节的「不回写」纪律。注释一律写在本仓库文档中，**不回写上游源码**（快照不入库，回写也不可回读）。
- **与既有结论的关系**：本文不推翻 [goose-capability-analysis.md](../goose-capability-analysis.md) 的任何条目；新增的是**源码级细节**。凡与既有文档表述不同处，本文按源码事实陈述，并在对应条目旁注明差异来源。

## 3. 快照规模（本机实测，2026-11-09）

| 项 | 读数 |
|---|---|
| 总体积 / 文件数 | **≈347.6 MiB（355,947 KB）/ 2,547 文件 / 510 目录**（表观字节和口径；与 [upstream.md](../upstream.md) 的 353 MB / 2,547 文件一致，差异仅单位与舍入） |
| Rust 代码量 | `crates/` 下 **615 个 `.rs`**；其中 `crates/goose/src` 占 392 个文件 |
| `crates/goose/src` 各模块行数 | `agents/` 52,331 · `providers/` 35,418 · `acp/` 24,021 · `session/` 10,869 · `config/` 7,439 · `recipe/` 5,009 · `gateway/` 4,329 · `security/` 3,301 · `live_voice/` 2,697 · `plugins/` 2,577 · `skills/` 2,647 · `hints/` 2,462 · `dictation/` 2,373 · `scheduler/` 1,973 · `otel/` 1,268 · `tracing/` 1,155 · `oauth/` 1,007 · `checks/` 919 · `goose_apps/` 890 · `permission/` 823 · `bin/` 1,324 |
| 单文件最大 | `session/session_manager.rs` 204 KB · `acp/provider.rs` 181 KB · `acp/server.rs` 143 KB · `agents/services.rs` 110 KB · `agents/platform_extensions/summon.rs` 107 KB · `config/base.rs` 105 KB |
| 非代码占比 | `documentation/` **317,686 KB（占 89.3%）**，其中 `blog/` 165,535 KB、`static/` 112,494 KB、`docs/` 38,149 KB；媒体文件合计 ≈306.3 MB |
| `ui/` | 658 文件 / 10,658 KB，**纯 Node 工程**，全树无 `Cargo.toml`（非 Cargo workspace 成员） |

> 结论：**89% 的体积是文档与媒体，不是可执行代码**。apiarist 若要做源码参考，可读面比体量小一个数量级——这是 [03-core-and-drop.md](03-core-and-drop.md) 裁剪清单的事实基础。

## 4. 三个必须先纠正的源码事实

这三条与常见印象（含部分既有文档表述）不同，是读源码时最容易走错的地方：

1. **本快照没有 `Agent` 结构体，也没有 `Agent::new`。** 全 `crates/goose/src` 检索 `struct Agent` / `impl Agent` / `Agent::new` 无匹配。等价对象是 `StateMachineServices`（`crates/goose/src/agents/services.rs:311-325`），执行循环是**独立 crate `goose-agent` 里的状态机**（`crates/goose-agent/src/machine.rs:154-212`）。`agents/state_machine/` 是 goose 对该状态机的**算子实现**，不是状态机本体。
2. **没有第二套自包含的 reply 循环。** `crates/goose/src` 全目录只有一处 `pub async fn reply`（`agents/services.rs:813`），其实现直接落到 `run_goose` → `StateMachine::run`（`agents/services.rs:1127`、`agents/state_machine/session.rs:361`）。老式循环已被状态机**替代**，不是并存。
3. **`crates/goose/src/agents/tool_execution.rs:164` 是空的 `impl StateMachineServices {}`**——工具执行逻辑已迁入 `agents/state_machine/ops_toolcalling.rs`，该文件只剩类型与常量。这是一处典型的「按文件名找逻辑会扑空」陷阱。

> 三条的完整取证见 [01-module-annotations.md](01-module-annotations.md) 第 2 节与 [02-business-flows.md](02-business-flows.md) 第 3 节。

## 5. 与 GUI 调研的关系

隔壁 session 已完成 GUI 侧调研并裁定 **GPUI + GPUI Kit**（[ADR 0005](../../decisions/0005-ui-framework-gpui-kit.md)，U14）。因此本次**不再评估上游 UI 技术选型**：

- 上游 `ui/desktop` 是 Electron + React（`ui/desktop/package.json:151` electron 43.4.0、`:90` react 19.2.8），与 U8「原生 GUI、不做浏览器 / WebView / Electron」直接冲突，**整目录归入「后续不再需要」**（依据见 [03-core-and-drop.md](03-core-and-drop.md) 第 4 节）。
- goose **没有** Rust 原生 GUI 代码。`crates/goose/src` 中与「界面」相关的只有 ACP 侧的消息分块与通知构造（`acp/server/message_meta.rs`、`acp/server/tool_calls/conversion.rs`），属于**协议载荷构造**，不是渲染层。

结论：上游在 GUI 侧对 apiarist **零可借鉴价值**，apiarist 的 L3 完全自研；上游可借鉴价值集中在**内核协议面与工程面**。

## 6. 关联

[README](../../../README.md) · [product.md](../../product.md) · [architecture.md](../../architecture.md) · [security.md](../../security.md) · [evidence.md](../evidence.md) · [upstream.md](../upstream.md) · [goose-capability-analysis.md](../goose-capability-analysis.md) · [ADR 0003](../../decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](../../decisions/0004-session-workspace-and-asset-governance.md) · [ADR 0005](../../decisions/0005-ui-framework-gpui-kit.md)
