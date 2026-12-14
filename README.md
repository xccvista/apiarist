# apiarist

单用户、本机常驻的**个人 agent 工作台**。

> 一个 Rust 常驻内核持有 agent 调度、权限与唯一状态；原生 GUI 是可退出、可重连、可替换的按需视图；模型只走远端。

## 简介

apiarist 是一个本地优先的个人 agent 工作台，全部跑在你自己的机器上：

- **内核（`crates/apiarist-core`）**：常驻进程，持有 agent 调度、工具授权、审计账本，以及项目 / 编排 / 资产 / 知识 / 行业包等领域模型，状态唯一落在 SQLite。
- **视图（`crates/apiarist-view`）**：GPUI 原生桌面界面，可退出、可重连、可替换；状态不驻留视图。
- **CLI（`crates/apiarist-cli`）**：全量 RPC 透传的 `apiarist` 命令，便于脚本化与无头调用。

模型只经 OpenAI 兼容端点接入（`apiarist.toml` 的 `[[provider]]`），本地推理服务与云端 API 可互换。构建与运行见[Windows 快速开始](#windows-x64msvc)或 [Ubuntu 快速开始](#ubuntu)；第三方工具 / agent IDE 集成见 [docs/integration/README.md](docs/integration/README.md)。

**对外集成**：第三方工具 / agent IDE 读取和调用 apiarist 的统一入口见 [docs/integration/README.md](docs/integration/README.md)（编排 RPC 时序、线协议接入、任务卡派发协议、文档与 skill 索引；机器可读清单 [manifest.json](docs/integration/manifest.json)）。

## 许可证

[Apache-2.0](LICENSE) © 2026 apiarist contributors。

**阶段（2026-11-29）**：**代码事实**为 V0 + 原生 GUI + 工具 / 授权 / MCP，并已增量落地**项目 / 编排 / 资产 / 知识 / 行业包 / 收件箱 / 审计 / 能力账本 / 定时 / 设置**的账本、RPC、CLI 与视图页（schema v15；证据见 [V0](docs/research/probes/2026-11-09-v0/INDEX.md)、[GUI](docs/research/probes/2026-11-09-v1-view/INDEX.md)、[工具](docs/research/probes/2026-11-10-agent-tools/RESULT.md)、[MCP](docs/research/probes/2026-11-10-mcp/RESULT.md) 与本文 2026-11-28 追加段）。**设计事实**已扩展到完整产品规格：高保真原型 + [完整需求文档](docs/requirements/apiarist-requirements.md) 覆盖行业包 / 项目 / 知识投影 / 任务编排 / 治理 / 能力中心。原型与需求是 `DESIGN`，不是已实现能力；代码状态以 `crates/` 与证据包为准。

**平台（2026-12-14）**：保留 Ubuntu 26.04 LTS 构建入口，补齐 Windows x64（MSVC）原生构建和运行。此前的平台取舍见 [ADR 0012](docs/decisions/0012-ubuntu-26-platform-pivot.md)。两端均未实现 OS 级沙箱。

**2026-11-10 追加**：按用户裁定（[ADR 0006](docs/decisions/0006-agent-tools-and-permission.md)）落地 **会话独立工作目录（自动分配 + 可改绑）、六个模型工具、PowerShell 脚本执行、环境变量读取与分级授权记忆**，并在 CLI（终端确认）与原生视图（授权面板）两侧接通。Windows 实机端到端验证 **29/29 断言通过**，见 [实机证据](docs/research/probes/2026-11-10-agent-tools/RESULT.md)。

**2026-11-10 再追加**：实测内网部署（Strata 0.1.58 / `Qwen3.8-Flash-Next`，chat template 为 Qwen3 系 XML 工具格式）后落地 **工具调用契约档位**（[ADR 0008](docs/decisions/0008-tool-call-profile-strata.md)）：`OpenAI-compatible` 只统一了外壳，模板对思考强度取值、历史 `reasoning_content` 回灌、并行工具结果归属都有硬约束。apiarist 现按端点自动探测 `/props` 选择档位（`generic` / `qwen3_strata`），**通用档请求体零改动**。请求契约探测 **25/25 断言通过**，见 [验证记录](docs/research/probes/2026-11-10-strata-function-calling/VERIFY.md)。**边界**：这 25/25 是请求契约探测，不是 agent 工具循环在真实模型上的端到端结果；后者仍只有 mock。

> **纪律偏离（如实登记，2026-11-30 更新）**：V0 基线曾写「治理层必须先于任何写文件能力上线」。当时只落地了**写面收敛与授权确认（进程内约定级）**。此后已补：项目账本、编排账本与调度器、资产账本 / 回收区 / 墓碑 / 引用信号、知识投影（含源文档写意图、未决裁定与深链）、行业包、收件箱（含批量裁定，以及资产删除、项目归档、定时删除 / 停用的批准流）、审计查询 / 导出、能力账本与运行时装配、命令 `effect`（写意图 / 工作流动作）、定时与设置、共享路径写意图 FIFO 排队与长任务 lease 升级、项目级导出脱敏与混沌回放（schema v15）。**仍未实现**：配额 / 保留期具体数值（`OPEN`）、项目删除语义（`OPEN-01`）、OS 级沙箱、独立进程级 worker 隔离；`run_script` 获批后仍可绕过文件门控。不得把当前成果读作「治理已完成」或「隔离已生效」。端到端验证用的是 mock 模型服务（返回预设 `tool_calls`），**真实模型的 function calling 兼容性尚未实测**。

**2026-11-10 再追加**：按用户裁定（[ADR 0007](docs/decisions/0007-view-kernel-lifecycle.md)）把 `apiarist-view` 与 `apiarist.exe` 改为**父子绑定**——GUI 自身不弹控制台、内核作为无控制台的直接子进程拉起、Job Object 保证关窗（含被强杀）时内核一并结束，并新增 `kernel/shutdown` 优雅停机端点。端到端 **37/37 断言通过**，见 [实机证据](docs/research/probes/2026-11-10-view-kernel-lifecycle/RESULT.md)。

**2026-11-10 再追加**：按用户裁定（[ADR 0009](docs/decisions/0009-view-copy-and-selection-copy.md)）补上**消息复制**——整条复制（消息下方「复制」按钮，给原文）与选区复制（拖选后 `Ctrl+C`，焦点在输入框时同样可用），拖选后出现「已选中 N 字」提示条。端到端 **22/22 断言通过**，见 [实机证据](docs/research/probes/2026-11-10-view-copy/RESULT.md)。

**2026-11-10 再追加**：按用户裁定（[ADR 0010](docs/decisions/0010-mcp-client-integration.md)）落地 **MCP 作为内核可选工具来源**——`rmcp 3.9.0` 双时代 client、`[[mcp]]` 配置、stdio 子进程、`server/discover` 探测与旧版 `initialize` 回退、前缀化工具注入、按**单个 `<server>__<tool>`** 的授权记忆、结果文本化与停机回收。端到端 **28/28 断言通过**（[实机证据](docs/research/probes/2026-11-10-mcp/RESULT.md)），通用档回归 25/25、单元测试 7/7。**如实登记**：MCP server 是独立进程，获批后可绕过会话工作目录的文件门控；本轮验证的是**协议与内核行为，不是隔离强度**，ADR 0006 纪律偏离条款原样适用。

**2026-11-24 ~ 11-25 追加**：按用户裁定（[ADR 0011](docs/decisions/0011-skill-spec-plugin-scope.md)）把 **Skill / Spec / 插件**纳入范围，并要求文本类资产（`SKILL.md` / `references` / `scripts` / Spec 文档 / manifest）可查看、可修改；Skill 明确「小模型严格按步骤执行」。行业包与能力账本**已落地**（行业包注册 / 草稿 / 发布 / 导入导出 / 目录扫描 / 字段编辑；能力账本启停 / 渐进加载），**插件 / Skill 运行时装配与贡献点当时仍未实现（后续 2026-11-29 已落地 `capability/contributions` 与稳定插槽只读渲染，见下方追加段）**；已完成高保真原型与 [完整需求文档](docs/requirements/apiarist-requirements.md)。原型中的能力中心与文本编辑为 `DESIGN`，演示数据为 `DEMO`，不得当作能力证据。

**2026-11-26 追加（schema v10，`FACT`）**：按依赖顺序落地四个增量域——**项目**（`projects` + `sessions.project_id` + 默认项目）、**编排**（`scopes` / `tasks` / `task_events` / `schedules` / `outbox` + 确定性调度器）、**资产**（`assets` / `asset_refs` / `asset_events`，回收区写 `trash_items`，覆盖 scratch→artifact→archived→deleted→tombstone→L3）、**知识投影**（`kn_sources` / `kn_snapshots` / `kn_snapshot_docs` / `kn_cards`，部分唯一索引保证同一需求最多一个 `locked`）。RPC 增加 `project/*`、`orchestration/*`、`asset/*`、`knowledge/*`；CLI 增加 `apiarist project`、`apiarist orch`、`apiarist asset`、`apiarist knowledge`；视图增加编排 / 资产 / 知识三页。`cargo test --workspace` **74 项通过**（core 49 + view 25），并已用独立 `APIARIST_DATA_DIR` 跑通资产删除→回收→恢复、知识派生→重新派生→撤销的端到端验收。**边界**：收件箱批量确认、配额数值、行业包、插件 / Skill、worker 运行时与 cron 仍为 `TARGET` / `OPEN`，详见 [11](docs/design/tech/11-target-domain-architecture.md)、[05](docs/design/tech/05-data-model-storage.md)、[13](docs/design/tech/13-nfr-testing-traceability.md)。（历史段；后续进展见 2026-11-28 追加段。）

**2026-11-28 追加（schema v13，`FACT`）**：在 v10 的四个增量域之上继续落地 **行业包**（基座契约 / 注册 / 草稿 / 发布 / 导入导出 / 目录扫描 / 字段编辑 / 项目绑定）、**治理收件箱**、**审计查询与导出**、**能力账本**（插件 / Skill 启停与渐进加载）、**定时作业**（cron 校验 + 读写 + 编辑与修订展示 + `schedule.tick` 手动触发 + 内核自动 tick 循环（触发时创建 Scope 与承载流程的任务），间隔 `APIARIST_SCHEDULE_TICK_SECS` / `APIARIST_SCHEDULE_TICK_MS`）与**设置**（保留期 / 容量 / 回收窗口）。**编排**新增**进程内 worker 运行时**（`LlmWorker` 调默认模型生成正文 + `CLAIM:` 行）与 **LLM 语义核对**（严格 JSON `{"verdict","reason"}`，解析失败按失败处理）；任务级 LLM 核对已落地，合并窗口结束时按项目各做**一次** LLM 概要核对（`scheduler.verified`，`modelCalls=1`；无 worker 或失败降级确定性）。`cargo test --workspace` **105 项通过**（core 80 + view 25），并用独立 `APIARIST_DATA_DIR` + 假模型服务跑通「普通任务 → `verified`、故意失败任务 → `failed`」的端到端验收。**治理闭环**：资产删除改为「申请 → 收件箱批准 → 执行」，支持批量裁定（`inbox/decide_batch`、`apiarist inbox decide-batch`、视图「批量批准」）；申请阶段不动文件；共享路径写入由 `write_intents` 文件级仲裁（其他会话持有时拒绝）。**边界**：worker 上下文隔离 / 子会话、长任务 lease 升级与冲突排队、其他破坏性操作（项目 / 定时）批准流、导出与混沌注入当时仍为 `TARGET`；定时新建已按项目绑定拦截跨行业流程，流程不在包内也会拒绝。（历史段；后续进展见 2026-11-29 追加段。）

**2026-11-29 追加（阶段 7 运行时，`FACT` / `PARTIAL`）**：**能力运行时装配**落地 `capability/contributions`——Skill 自动贡献 `/slug` 命令，插件只注册声明的命令与稳定视图插槽（`governance-drawer` / `inspector` / `session-sidebar` / `asset-preview`），停用后下一次装配立即消失；激活阶段才读取 `SKILL.md` 正文与 `references/`、`scripts/` 清单，非法插槽在登记阶段即拒绝；配套 `apiarist capability contributions`。**8 段需求链路**落地 `chain/projection`、`chain/requirement/add`、`chain/link` 与 `apiarist chain show|requirement-add|link`：只引用会话 / 任务 / 资产 / 收件箱等权威对象，空段不预置、失效引用标 `missing`。**写意图**冲突改为 FIFO 排队（审计含队列位置），并支持长任务显式升级 lease（`write-intent/list|upgrade`、`apiarist write-intent ...`）。**worker** 每次执行创建独立子会话并记录 `parent_session_id`，prompt 不继承用户会话。**编排**新增项目级导出（`orchestration/export`、`apiarist orch export`）与混沌注入 / 故障回放（`orchestration/chaos` 的 `expire_leases` / `fail_open_tasks` 只作用当前项目，`orchestration/chaos/replay` 按项目记录重放）；导出统一走 `redact::json`（敏感字段掩蔽、命令只留摘要）。项目归档补齐前置校验（无未结束会话、无未终态任务）并停止新建会话与定时。`cargo test --workspace` **125 项通过**（core 100 + view 25）。**未完成**：GPUI 按插槽实际渲染贡献视图（缺视图描述契约）、独立进程级 worker 隔离、OS 级沙箱（`sandbox/status` 只做预检，`active=false`；ADR 0012 机制仍 `OPEN`）。

**2026-11-29 追加（P0-1 破坏性操作批准流，`FACT`）**：项目归档与定时删除 / 停用不再直接执行，统一改为「申请 → 批准 → 执行」。申请阶段只登记 `inbox_items`（`payload.action` 标明动作，目标 id 与参数同存），不产生副作用；批准时先做只读前置校验（项目：无未结束会话、无未终态任务，保留默认项目保护；定时：存在且属于条目所在项目），失败则保留 `pending` 并回显错误；校验通过后才迁移状态并执行，同一申请最多执行一次。批量裁定改为逐项处理与逐项回显，单项失败不中断整批。**凭据权限**：`endpoint.json` 写入后显式收紧为 `0600`，不再依赖父目录或 umask。`cargo test --workspace` **137 项通过**（core 110 + view 27）。**未完成**：项目删除语义仍 `OPEN-01`；冷归档流水线与容量条、配额数值仍为 `TARGET` / `OPEN`。

**2026-11-29 追加（P0-3 Linux 强杀残留回收，`FACT`）**：内核启动时把 `{pid, owner, view_pid}` 写入 `kernel.pid`（显式 `0600`）。视图再次启动时按「端口是否可连 + 记录归属」决策：外部内核或所属视图仍活着 → 复用；属于已死视图的内核 → 终止进程组后重拉；记录存在但进程已死 → 视为陈旧文件清掉；进程活着却端口不可达 → 拒绝接管并提示人工处理。`KernelGuard::stop` 与内核优雅停机都会按 pid 匹配清理记录，不会误删其他实例的记录。`cargo test --workspace` **141 项通过**（core 114 + view 27）。

**2026-11-29 追加（P1-4 定时自动跟随修订 opt-in，`FACT`）**：定时默认继续使用创建时固定的行业包修订；项目可通过 `industry/auto_follow` 显式开启「自动跟随当前修订」，开关持久化在 `settings`，默认关闭。开启且项目仍绑定同一包时按包当前修订运行，`scheduler.fire` 事件与审计同时记录 `fixedRev` / `usedRev`；解绑、切包、包软删除仍自动暂停定时，不静默换包。`cargo test --workspace` **142 项通过**（core 115 + view 27）。

**2026-11-30 追加（P1-2 知识未决与深链，`FACT`）**：知识投影补上未决治理——`knowledge/pending/list` 跨快照查询 `draft` / `conflict` / `unknown` 知识卡，`knowledge/card/decide` 把裁定写入 `kn_cards.status`（`finalized` 为吸收态，其余未决状态可重分类），两者都写审计。快照与知识卡提供确定性深链 `apiarist://knowledge/<project>/<spec>/snapshot/<id>#card-<id>`，`knowledge/snapshot/get|list`、`knowledge/pending/list`、`knowledge/card/*` 回显该字段；CLI 增加 `knowledge pending` 与 `knowledge card-decide`。源文档保存先申请写意图（路径或 `knowledge://` 标识），冲突拒绝、成功后提交，审计含意图 id，仍不触发派生、不改快照。视图知识页三栏增加未决列表（定位快照 / 确认定稿 / 复制深链）与源文档内编辑器；需求链路的 `knowledge_pending` 与知识页共用同一计数（FR-KN-15）。`cargo test --workspace` **146 项通过**（core 119 + view 27），并用独立 `APIARIST_DATA_DIR` 跑通「建 Spec → 源文档 → 派生 → 未决 → 裁定 → 链路计数」与源文档写意图审计。**未完成**：未决四类中的 claim / RTM 尚未建模；视图内多会话草稿保护归 P2-5。

**2026-11-30 追加（P0-2 授权持久化 + 事件游标，`FACT`；P0-5 文档校准）**：按已生效的 U17 / [ADR 0013 D2](docs/decisions/0013-asset-governance-baseline.md) 落地授权记忆持久化——v14 把 `permission_grants` 接入读写，`allow_session` 落库并写 `permission.grant` 审计，`fs` 前缀先 canonicalize，会话删除级联清理，`permission/list` / `permission/revoke` 支持按授权 id / 会话 / 类别 / MCP server / 工具撤销并写 `permission.revoke` 审计。内核重启**默认不续用**旧授权，只有 `auth.persistGrants=true` 显式 opt-in 才恢复；该设置不再是 `OPEN`。同时新增 append-only `client_events` 与 `client_cursors`：批准事件入库但 `replayable=0`，`events/since` 按 `(after, after+limit]` 拉取可重放事件并回写游标；CLI 增加 `apiarist permission list|revoke`、`apiarist events since`。`cargo test --workspace` **159 项通过**（core 129 + view 30）。**边界**：待审批项当时仍在内存（已于下方 v15 落库收敛）；分类 TTL 数值与独立授权列表视图仍 `OPEN`。P0-5 已同步校准 05 / 06 / 11 / 13 / README 与剩余执行计划的 `FACT` / `TARGET` / `OPEN` 表述。

**2026-11-30 追加（P2-6 重连与事件恢复，`FACT`）**：`EventClient` 后台线程断线后不再退出，按 300ms→5s 退避重连，每次重连重新读取 `endpoint.json` 以适配内核重启后的端口 / token；新增 `KernelEvent::Reconnected` 与首次 `Ready` 区分：首次加载全量快照，重连只按 `view-state.json` 的 `eventCursor` 调 `events/since` 增量刷新，不整页重置。成功的状态变更 RPC 写 `domain.changed` 可重放事件，视图按 `area` 只刷新对应页面；批准事件仍 `replayable=0`，视图侧再过滤一次且不保存批准状态。本地游标超过内核 `maxSeq` 时回退全量快照；断线时清空旧流式缓冲，避免半条回复被拼接。`cargo test --workspace` **168 项通过**（core 132 + view 36）。**边界**：重连不重放已发出的工具请求；事件超过 20 页时只恢复前 20 页并提示。待审批项内存态已由下方 v15 收敛。

**2026-11-30 追加（内存事实状态落库，`FACT`，schema v15）**：按用户裁定「状态信息应有统一 SQLite 库，不应散落内存」，新增四表并迁入此前只在内存的四类事实：`permission_requests`（待审批项请求事实 + grant 草稿 + 状态流转；oneshot sender 不跨进程，内核重启时遗留 pending 统一标 `timeout`，视图经 `permission/requests` 只恢复仍可操作项，不留僵尸卡片）；`session_overrides`（会话 temperature / reasoningEffort，内存 HashMap 已移除，SQLite 为唯一权威）；`session_drafts`（未发送文本，视图经 `draft/list` / `draft/set` 读写，内核重启与重连后自动恢复）；`mcp_pins`（工具定义指纹跨重启保留，才能发现停机期间的定义漂移并撤权——推翻 ADR 0010 M5 早期「pin 只放内存、不新增表」表述）。会话删除级联清理前三项。`cargo test --workspace` **172 项通过**（core 136 + view 36）。**边界**：分类 TTL 数值与 MCP 数据契约 ADR 仍 `OPEN`；轮次取消句柄、流式缓冲、探测缓存、UI 本地态属瞬时状态，按设计不落库。

**2026-12-03 追加（重构 P0 基线修复 + 本地模型任务派发，`FACT`）**：重构任务线 P0（T0.1~T0.7）完成——修复上轮拆分遗留的 `E0603`（`audit::CHAIN_GENESIS` / `chain::SEGMENTS` 在模块根补重导出，对外路径不变）、收敛 state 测试 13 份 `table_exists` 拷贝到 `tests_common`、清理全部 unused imports 与 `print_literal`、抽 `RailSelectCb`/`ShellActionCb` 类型别名等。**workspace 级 `cargo fmt` / `cargo clippy --all-targets -- -D warnings` / `cargo test`（当时 190 项：core 151 + view 39）首次全绿**。后续机械重构任务派发内网本地模型执行，派发方法、能力上限与任务卡规范见「本地模型任务派发」一节与 [refactor-tasks-for-local-model.md](docs/design/refactor-tasks-for-local-model.md)。

**2026-12-03 追加（重构 P1 完成，`FACT`）**：4 个超 300 行文件全部处理完——`orchestrator.rs`(1156) → `orchestrator/`（`3fc9743`）、`client.rs`(786) → `client/`（`91184bd`）、`mcp/registry.rs`(556) → `mcp/registry/`（`5866888`）、`endpoint/prompt_1.rs` → 改名 `prompt.rs` + 门禁白名单豁免（`run_prompt` 单函数流式工具循环，按阶段拆属逻辑重构）。三个目录化都采用「`mod.rs` 存类型 + 子模块存方法」形态：**字段保持私有，靠子模块可读祖先私有字段来免掉 `pub(super)` 批量放宽**，这是比原任务卡更省的方案，后续拆卡沿用。门禁状态：fmt / clippy `-D warnings` / test / 行数门禁全绿（当时 `prompt.rs` 走白名单，现已在 T3.14 拆分，白名单归零）。

**2026-12-03 追加（重构 P2 完成，`FACT`）**：全仓 `*_[0-9].rs` 从 **108 个归零**（5 个 commit）。改名不是模型直接改文件，而是 `scripts/propose_renames.py` 把每个文件的结构清单（模块文档 + 顶层类型 + enum 变体 + RPC 方法 + impl 方法名）喂给本地模型，只收「旧名→新名」的 JSON，再由脚本 `git mv` + 改父 `mod.rs` + 全仓残留 grep + `cargo check`。实测结论：**inventory 缺信息时模型只会照抄唯一的信号**（第一版没给 RPC 方法，它把 `_1` 换成 `_first`；补上方法串后立刻给出真实功能分组）；顺序词已加入禁用词校验。顺带修掉两个真问题：删掉空文件 `state/selects_3.rs`；发现 `misc_17/18/21` 是「非 `mod.rs` 模块根 + 同名子目录」而非死代码，改名时子目录必须同步改。P2 范围只动文件名与模块文档，`git diff -M` 显示 133 个文件里非重命名的只有 5 个 `mod.rs`（声明排序）+ 1 个删除 + 新脚本，`pub` 关键字净变化 0。

**2026-12-03 追加（重构 P3 完成：生产代码零 panic，`FACT`）**：242 处 panic 点归零。关键判断是**不逐处改**：其中 201 处是同一个 `self.conn.lock().unwrap()`、30 处是各结构体的 `Mutex` 取锁、7 处是 `RwLock` —— 把同一个决策抄 200 遍不是重构。改为策略集中：`apiarist_core::sync_ext` 用 `MutexExt::lock_recover` / `RwLockExt::read_recover` 承载「锁毒化时取回内部数据」这一个判断和一段理由，`state::Store::conn()` 成为全库唯一取连接入口；真正要按语义判断的只剩 11 处（`Option` 拆/`ok_or_else`/`let-else`/`if let`），逐处改写并在 `refactor-tasks-for-local-model.md` 表格里写明依据。**门禁改为编译器强制**：三个 crate 根加 `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented))]`，已用临时探针验证生产代码写 `unwrap()` 会让 clippy 直接失败。顺带清掉上一轮硬切留下的杂物间 `state/misc.rs`（254 行混装 8 个域）——按「表的归属」拆到 `store` / `settings_kv` / `trash` / `outbox` / `orchestration_task_runtime` 及既有域文件，16 个方法逐函数文本比对 100% 一致；同时删掉 `state/tests.rs` 这个 `#![cfg(test)]` 空模块。

**2026-12-03 追加（T1.4b 完成：`run_prompt` 按阶段拆分，`FACT`）**：P1 时为 `endpoint/prompt.rs`（441 行，`run_prompt` 单函数 424 行）开了行数门禁白名单。这次拆掉了，理由不是“太长”，而是**三个阶段各有独立的不变量、且原先零测试**：`collect_round`（流式收集，不碰数据库 → 可用假流测）、`persist_assistant_row`（带 tool_calls 时正文为空也必须写）、`run_tool_batch`（tool_calls 与 tool 消息必须一一对应）；另把两处逐字重复的 7 参数 `add_message_typed` 调用合成 `record_system_note`。拆分后 `prompt.rs` 295 行 + `prompt_round.rs` 257 行，**行数门禁白名单归零**；新增 7 个单测覆盖原来完全没有测试的分支（分片合并 / 兜底 id / 空名过滤 / 错误中断 / 取消 / finish+usage），测试基线 190 → **197**。等价性核对：三个函数体与原文逐行比对，差异只有参数名、`anyhow::` 前缀、字段简写和「取消时由 `break` 改为返回值」四处。

**2026-12-03 追加（T3.15 命名与内聚收尾，`FACT`）**：P2 只清了带编号后缀的文件名，`helpers` 这类“没编号但同样没信息量”的名字漏了下来。本轮按内容处理：`permission/helpers.rs` 拆成 `path_scope.rs`（路径覆盖判定 —— 免确认放行的唯一依据，不该藏在 helpers 里）+ `grant_mapping.rs`；`orchestrator/helpers.rs` → `policy.rs`；`approval/helpers.rs` → `item_resolution.rs`；`view/helpers_chain.rs` → `chain_view.rs`。另把三个“一个文件两个主题”的view 文件拆开（`industry_toolgen` 拆出 `industry_load`、`orchestration_control` 拆出 `orchestration_chaos`、两个重绑动作并入已有 `rebind_dir.rs`）。**全部为纯搬移**：与拆分前的 HEAD 版本逐函数文本比对，29 个函数「丢失 0 / 内容变化 0」。

**2026-12-04 追加（把 Rust 规范从文档约定变成机制，`FACT`）**：此前的编码规范只写在 README 与 skill 里，**agent 不主动读就会绕过**，而 review 里反复出现的 M 类问题（漏跑 clippy、`let _ =` 吞错、`too_many_arguments` 蔓延）根因就在这。本轮建三层强制：① `.githooks/pre-commit` 把五条门禁挂到提交动作上，任何作者（人或模型）绕不过，纯文档提交自动跳过；② 新增 `AGENTS.md` 作为 agent 进门必读入口，其中「本仓覆盖 skill」一节登记三处**与通用规范相反**的决定（错误处理走 `anyhow` 而非 skill 推荐的 `thiserror`、8 处平台 FFI `unsafe` 属 ADR 0014 实现依赖、core 用自研 stderr logger 而非 `env_logger`）——照抄 skill 会把它们改回去，这是设默认 skill 后必须同时存在的对冲；③ 用户级与项目级记忆均写入「写 Rust 先加载 `rust-best-practices`」。钩子阻断路径已用探针反向验证：306 行文件触发第 4 条、未 `mod` 接入的孤儿代码里写 `unwrap()` 触发第 5 条（该处 clippy 看不见，两类门禁互补）。**注意**：`core.hooksPath` 不随仓库传播，clone 后须重新执行一次。

`reference/goose` 是本机一份**只读的上游源码参考快照**（无 git 历史、被 `.gitignore` 忽略），它不是 apiarist 代码、不是 fork，也不作为事实权威；引用纪律见 [docs/research/upstream.md](docs/research/upstream.md)。当前设计范围已从会话资产扩展到**行业契约 / 项目实例 / 知识投影 / 任务编排 / 治理**；会话资产仍是治理底座，见 [ADR 0004](docs/decisions/0004-session-workspace-and-asset-governance.md) 与[需求文档](docs/requirements/apiarist-requirements.md)。**代码实现已覆盖项目 / 编排 / 资产 / 知识 / 行业包 / 收件箱 / 审计 / 能力账本 / 定时 / 设置**（schema v15；编排含进程内 worker、任务级与合并窗口级 LLM 语义核对；能力已装配为命令与稳定插槽贡献点；8 段需求链路可投影），但 GPUI 插槽渲染、独立进程级 worker 隔离与 OS 级沙箱仍未实现，不得读作全部模块已完成。

## 快速开始（V0）

### Windows x64（MSVC）

已构建时，直接双击 `dist\apiarist-view.exe`。**请将 `apiarist.exe` 和 `apiarist-view.exe` 放在同一目录**。桌面版自动启动内核，正常关窗时会关闭自己启动的内核；如果已经手动启动了内核，则只连接，不代为关闭。

从源码构建：安装 Git for Windows、Visual Studio 2022 Build Tools（「使用 C++ 的桌面开发」，含 MSVC x64 工具和 Windows SDK），通过 rustup 安装稳定版 `x86_64-pc-windows-msvc` 工具链。提交门禁另需 Git Bash 和 Python 3。在仓库根目录打开 PowerShell：

```powershell
.\scripts\build.bat             # 默认 debug；优化构建改用 .\scripts\build.bat release
.\dist\apiarist-view.exe
```

重新构建前请先关闭占用这两个 exe 的程序。脚本默认保留编译缓存。无需桌面版时，在一个终端运行 `.\dist\apiarist.exe serve`，再在另一个终端执行下列命令；桌面版已启动时可以直接使用 CLI：

```powershell
.\dist\apiarist.exe session list
.\dist\apiarist.exe model check
```

- **对话需要模型服务**。启动前将 `apiarist.toml` 中 `[[provider]]` 的 `base_url` 和模型清单改为实际可用的 OpenAI 兼容服务，也可用 `$env:APIARIST_CONFIG` 指向自己的配置文件。修改后重启内核。若服务不需要鉴权，省略 `api_key`；否则推荐写 `api_key = "env:APIARIST_API_KEY"` 并在启动内核的环境里设置该变量。
- Windows 凭据管理器按端点名称保存密钥，不同配置中的不同服务请用不同名称。写入失败时内核会告警并跳过该端点的本次导入，不会把密钥改存到 SQLite 明文字段。
- 默认数据目录为 `%LOCALAPPDATA%\apiarist`，可用 `$env:APIARIST_DATA_DIR` 覆盖。Windows 继承目录访问权限，数据里有会话和内核连接令牌，请勿选用共享目录。

2026-12-14 Windows x64 验证：`cargo test --workspace --locked --no-fail-fast` 为 1105 通过、0 失败、2 忽略（依赖内网模型服务）。另用 debug 构建验证桌面启动、CLI 会话、模拟服务流式工具调用、中文路径文本替换与关窗回收；不代表真实模型兼容性验证。

### Ubuntu

```bash
cargo build
./target/debug/apiarist serve                                    # 常驻内核（前台）
./target/debug/apiarist model add lan "本地模型网关" http://localhost:8000/v1 --model qwen3.8-27b
./target/debug/apiarist model check
./target/debug/apiarist chat "用一句话说明 Rust 的所有权规则"
./target/debug/apiarist session list
./target/debug/apiarist session new --dir ~/work/my-project     # 新建会话并直接绑定工作目录
./target/debug/apiarist session workspace <会话ID>                        # 查看当前工作目录
./target/debug/apiarist session workspace <会话ID> ~/work/other  # 改绑（须已存在、不与其他会话重叠）
./target/debug/apiarist chat --session <会话ID> "把结果写到 report.txt"     # 触发工具时终端会要求授权
./target/debug/apiarist mcp list                                         # 查看已接入的 MCP server 与工具状态
./target/debug/apiarist project list                                     # 项目账本与当前项目
./target/debug/apiarist asset add /abs/path/report.md --purpose "产物"    # 登记资产
./target/debug/apiarist asset list --state artifact                      # 按状态筛选
./target/debug/apiarist asset request-delete <资产ID>                    # 登记删除申请（不动文件）
./target/debug/apiarist inbox list --state pending                      # 待决条目（含删除申请）
./target/debug/apiarist inbox decide <条目ID> approved                   # 批准后执行删除，进回收区
./target/debug/apiarist inbox decide-batch --all approved               # 批量批准当前项目待决
./target/debug/apiarist asset restore <资产ID>                           # 回收区回滚
./target/debug/apiarist knowledge spec-new "需求 A"                       # 新建需求 Spec
./target/debug/apiarist knowledge source-add <SpecID> a.md --body "..."   # 源文档
./target/debug/apiarist knowledge lock <SpecID>                          # 锁定派生（只读快照）
./target/debug/apiarist industry contract                                # 基座契约（9 能力 / 14 组声明 / 10 步）
./target/debug/apiarist industry register pack.json                     # 注册行业包（rev 1）
./target/debug/apiarist industry edit software pack.json                # 生成 rev+1 草稿
./target/debug/apiarist industry publish software                       # 发布（旧修订不可变）
./target/debug/apiarist industry bind software                          # 绑定当前项目
./target/debug/apiarist industry import packs.json                      # 先校验；--confirm 才写入
./target/debug/apiarist industry scan ./packs                           # 扫描目录预览；--confirm 导入
./target/debug/apiarist industry patch software /name '"软件交付 v2"'    # 字段级编辑草稿（JSON Pointer）
./target/debug/apiarist industry export --out packs.json                # 导出（剥离草稿）
./target/debug/apiarist inbox list                                      # 收件箱待决
./target/debug/apiarist audit list --action asset                       # 审计按动作前缀筛选
./target/debug/apiarist audit export --out audit.json                   # 导出原始字段 + hash 链
./target/debug/apiarist audit verify --input audit.json --alert         # 回读校验；失败写入收件箱告警
./target/debug/apiarist capability list --all                           # 能力账本（默认停用）
./target/debug/apiarist capability enable skill pdf-tools              # 显式启用
./target/debug/apiarist schedule create "每日研报" --pack software --flow "迭代" --cron "0 9 * * 1-5"
./target/debug/apiarist schedule tick                                   # 手动触发一次 tick（内核默认每 30s 自动检查）
./target/debug/apiarist schedule edit <定时ID> --cron "0 10 * * 1-5"     # 编辑并按新 cron 重算下一次
./target/debug/apiarist settings get && ./target/debug/apiarist settings set assets.trashWindowDays 7
./target/debug/apiarist permission list --session <会话ID>                 # 查看会话授权记忆
./target/debug/apiarist permission revoke --session <会话ID> --kind exec   # 按条件撤销并写审计
./target/debug/apiarist events since --after 0 --client cli                # 按游标增量拉取可重放事件
```

> **Linux 已知差异（[R2](docs/research/open-items/R2-linux-runtime-port.md)）**：`run_script` 已按平台选择 shell —— Linux `bash -lc`（`APIARIST_SHELL` 可覆盖）、Windows PowerShell。Windows 用 `scripts\build.bat`，Linux 用 `./scripts/build.sh`（`release` / `--full-clean`，产物落 `dist/`）。

模型服务也可由**配置文件**提供：根目录 `apiarist.toml` 的 `[[provider]]` 块（内核启动时读取并加载，模型清单自动从 `/models` 路由拉取；查找顺序 `$APIARIST_CONFIG` → 从当前目录逐级向上 → 从可执行文件目录逐级向上 → 数据目录，向上递归以兼容从 `dist/`、`target/debug/` 等子目录启动）。每次新建会话自动做两项预检并随 `session/new` 返回：**检查模型**（在线清单校验，失败回退库内缓存）与**检查上下文**（装配参数合法性）。

一键复现三个验收场景：`bash scripts/run-v0-scenarios.sh`（`BASE_URL` / `MODEL` 可覆盖）。数据目录在 Linux 上回退 `~/.apiarist`，用 `APIARIST_DATA_DIR` 覆盖；最终默认路径待 [ADR 0012](docs/decisions/0012-ubuntu-26-platform-pivot.md) §3 定。

原生 GUI 视图（独立进程，**内核随视图启停**：打开时把同目录的 `apiarist serve` 作为**无控制台的直接子进程**拉起并等端口就绪；正常关窗走 `kernel/shutdown` 优雅停机并清理 `endpoint.json`。**Linux 上视图被强杀时**，内核把归属写入 `kernel.pid`，下次启动自动终止属于已死视图的残留进程组并重拉；外部手动内核只复用、不接管。复用手动启动的内核时不干涉）：

```bash
./target/debug/apiarist-view        # 左侧会话列表（行内 × 删除会话）+ 右侧消息流 + 底部输入框（Enter 发送）
```

**消息可以直接复制**：每条消息下方有「复制」按钮（复制的是**原文**，工具消息给的是全文而非界面上的 800 字预览）；也可以**选中一段**再按 `Ctrl+C` 复制——这条路径**不抢输入框的焦点**，焦点还在输入框里时照样能用；拖选后消息区下方会出现「已选中 N 字 / 按 Ctrl+C 复制选中内容」的提示条。细节与踩过的坑见 [ADR 0009](docs/decisions/0009-view-copy-and-selection-copy.md)。

当前原生视图已有**会话 / 消息 / 输入 / 授权面板**，以及**编排**（Scope / Task / 定时 / 事件）、**资产**（台账 / 配额 / 详情 / 状态动作 / 删除申请）、**知识**（需求 / 源文档编辑 / 快照时间线 / 知识卡 / 未决裁定与深链定位）、**行业**（基座契约 / 行业包 / 项目实例 / 需求链路）、**收件箱**、**审计**（筛选 / 事件表）、**能力中心**（插件 / Skill 启停与渐进加载）、**设置**（保留期 / 容量 / 回收窗口）九页。视图是账本的真实读写端；不写入界面未实现的演示数据。

## 便携版（免安装，[ADR 0023](docs/decisions/0023-portable-portal-form.md)）

`./scripts/package.sh` 产出 Linux 便携包（`tar.gz` + `.sha256`），解压即用、无安装器。包内布局：

```
apiarist-<版本>-linux-<arch>/
├── apiarist / apiarist-view    # 内核（含 CLI）与图形视图；视图自动拉起同目录内核
├── APIARIST_PORTABLE       # 便携标记：exe 同目录存在该文件 → 数据根 = <本目录>/data
├── apiarist.toml           # 配置模板（脱敏；密钥用 env:VAR 引用，勿写明文）
├── VERSION / NOTICE.txt
└── data/               # 全部运行数据（状态库 / 日志 / 交付 / worktree），运行时自建
```

行为与边界（如实声明）：

- **数据根解析**：`APIARIST_DATA_DIR`（最高，测试 / 逃生通道）→ 便携标记 → 平台默认（`~/.apiarist` 等）。便携模式下 `apiarist.toml` 候选只限本目录内（`$APIARIST_CONFIG` 仍可显式覆盖），不做向上搜索。
- **目录只读即显式报错**（含失败路径），绝不静默回落到 `~/.apiarist`——回退就背叛了隔离承诺。
- **exFAT / FAT32 U 盘**没有 POSIX 权限位，`endpoint.json` 的握手 token 失去文件权限保护；敏感场景请用 ext4/NTFS(带 ACL) 承载。
- **升级** = 覆盖 `apiarist` / `apiarist-view` 二进制，保留 `data/` 与 `apiarist.toml`；**迁移已有数据** = 把 `~/.apiarist` 内容整体拷入 `data/`（布局一致，无导入工具）。
- 同一释放目录只能跑一个实例；同一机器可放多份，各自数据互不冲突。
- **收编边界**：只保证 apiarist 自身写入落 `data/`；npm/npx 缓存、git 全局配置等第三方副作用仍走各自默认位置。视图依赖系统层 Vulkan / GPU 驱动与中文字体，无法随包分发。
- 项目级 `.apiarist/` 骨架仍落在用户项目仓库，与本目录无关。

## 联网与浏览器

联网工具按场景分三层：`web_search` 找链接 → `web_fetch` 读静态正文 → 浏览器引擎负责 JS 重页面与交互。前两层内核自带；第三层 opt-in，以内置插件能力位（治理抽屉「联网浏览」卡片 + `/browser-guide` 命令）呈现，工具本体按 `[browser]` 配置以 MCP 预设注入——内核不内置浏览器。

内核自带两个只读联网工具（免授权，逐调用落审计）：

- `web_search` — 检索网页，返回标题 / 链接 / 摘要。默认走免密钥的 DuckDuckGo；设置 `BRAVE_API_KEY` 或 `SEARXNG_BASE_URL` 后自动改用对应源（结果缓存 15 分钟）。
- `web_fetch` — 抓取单个 `http/https` 页面并抽取正文；**不做 JS 渲染**，正文限长 2 MiB。两者输出都按外部不可信内容处理，尾部固定附免责声明。

JS 重页面、需要登录态或页面内交互时，走**浏览器 MCP 委托**，三种接入方式（可并存，工具按前缀区分）：

**方式 A（轻量隔离引擎 obscura，无需登录态）** —— `apiarist.toml` 加一行并重启内核：

```toml
[browser]
engine = "obscura"
```

内核会拉起 `obscura mcp`（obscura 原生 MCP，stdio）。obscura 是 Rust 编写的无头浏览器引擎（V8 渲染真 JS、毫秒级启动、约 30 MB 内存，见 [github.com/h4ckf0r0day/obscura](https://github.com/h4ckf0r0day/obscura)，Apache-2.0，Linux 有预编译包）。前置条件：已安装 obscura 并在 PATH。**无登录态**——需要登录的页面用方式 B。未安装时该 server 只标不可用，不阻断内核启动。工具对外为 `obscura__*`，每次调用仍经授权面板确认。想指定 obscura 路径或改启动参数时，关掉该开关、直接写显式 `[[mcp]]`（同名用户配置优先）。

**方式 B（推荐，用你已登录的浏览器）** —— `apiarist.toml` 加一行并重启内核：

```toml
[browser]
extension = true
```

内核会拉起 `npx -y @playwright/mcp@latest --extension`，经浏览器扩展接管现有标签页（复用 cookie / 登录态 / 已装扩展）。前置条件：本机有 Node.js（`npx`），且在 Chrome 或 Edge 安装 [Playwright Extension](https://chromewebstore.google.com/detail/playwright-extension/mmlmfjhmonkocbjadbfplnigmagldckm)。工具对外为 `playwright__browser_*`，每次调用仍经授权面板确认；扩展缺失时该 server 只标不可用，不阻断内核启动。**首次启用**会下载 Playwright 包，若超过内核 20s 连接探测而被标不可用，先手动执行一次 `npx -y @playwright/mcp@latest --help` 预热缓存，再 `apiarist mcp reload playwright`。需要指定浏览器 profile 或改启动参数时，关掉该开关、直接写显式 `[[mcp]]`（预设不覆盖同名用户配置）。

**方式 C（自带浏览器 / 云浏览器）** —— 用显式 `[[mcp]]` 接 CDP 端点，例如 Playwright MCP：

```toml
[[mcp]]
name = "browser"
command = "npx"
args = ["-y", "@playwright/mcp@latest", "--cdp-endpoint=http://127.0.0.1:9222"]
```

`--cdp-endpoint` 指向任何暴露 CDP 的浏览器/服务：CloakBrowser（`docker run -p 127.0.0.1:9222:9222 cloakhq/cloakbrowser cloakserve`，需自带 license）、Steel、Lightpanda、obscura（`obscura serve --port 9222`）、或自己以 `--remote-debugging-port` 启动的 Chromium。**注意 Chrome 136+ 对默认 profile 关闭了 `--remote-debugging-port`**（2025-04 安全改造），这条路必须用非默认 `--user-data-dir`；想直接接管日常浏览器请用方式 B。既有的 `chrome-devtools-mcp` / `browser-use` 等 MCP server 同样按显式 `[[mcp]]` 接入，无需改内核。

`[browser]` 的两个开关（`extension` / `engine`）相互独立、可同时开启：一个接管登录态浏览器，一个跑轻量隔离引擎，覆盖不同场景。

## 能力线

| 能力域 | 内容 | 文档 |
|---|---|---|
| 产品边界 | 单用户本机、内核常驻、远端模型、高性能低占用、当前目标 Ubuntu 26.04 | [docs/product.md](docs/product.md) |
| 架构 | 内核 / 托盘 / 原生视图、ACP 单通道、会话工作区、数据契约 | [docs/architecture.md](docs/architecture.md) |
| 蓝图 | 功能清单（66 项带编号）、分层架构图、七条端到端业务流程图、追溯矩阵、已收敛与待裁定索引 | [docs/blueprint.md](docs/blueprint.md) |
| 完整需求文档 | 按高保真原型逐视图、逐功能拆解；覆盖行业 / 项目 / 知识 / 编排 / 治理；需求编号、验收标准、演示数据与真实能力分离 | [docs/requirements/apiarist-requirements.md](docs/requirements/apiarist-requirements.md) |
| 高保真原型 | 工作台 / 会话 / 行业 / 项目 / 知识 / 编排 / 治理的交互规格；全部为 `DESIGN` + `DEMO` | [docs/design/apiarist-ui-prototype.html](docs/design/apiarist-ui-prototype.html) |
| 插件与能力边界 | 插件 / Skill / MCP / Spec 的权威层级、扩展点与 P1–P7 待裁定 | [docs/plugin-and-capability-boundary.md](docs/plugin-and-capability-boundary.md) |
| 多 Agent 编排 / Agent 标准 | 编排可靠性路径、事件日志、定时与混沌测试；A2A / AG-UI / OTel 与 vLLM function calling 调研 | [编排研究](docs/research/multi-agent-orchestration.md) · [标准闭合](docs/research/agent-standards-closure.md) · [vLLM](docs/research/vllm-function-calling.md) |
| V0 基线 | 最简版本范围（会话 / 会话管理 / 模型管理 / OpenAI 兼容上下文）、架构、30 条功能需求、验收场景与证据口径 | [docs/v0-baseline.md](docs/v0-baseline.md) |
| V0 实现状态 | 30 条需求逐条回填（已实测 / 已实现未触发 / 已砍）、三个验收场景实机结果、已知限制 | [docs/v0-baseline.md §10](docs/v0-baseline.md) |
| 安全 | root set、time-of-use 校验、OS 级沙箱（兜底；机制仍 `OPEN`） | [docs/security.md](docs/security.md) |
| 会话资产 | 会话目录、共享路径写意图仲裁（冲突拒绝）、生命周期冷归档、软删除 / 回收区、改动审计（`FACT`，schema v15；配额与 lease 数值仍 `OPEN`） | [ADR 0004](docs/decisions/0004-session-workspace-and-asset-governance.md) · [需求 §7 / §11](docs/requirements/apiarist-requirements.md) |
| Agent 工具与授权 | 工作目录绑定、六个工具、系统 shell（Linux `bash -lc` / Windows PowerShell）、分级授权与覆盖前快照 | [ADR 0006](docs/decisions/0006-agent-tools-and-permission.md) · [ADR 0013](docs/decisions/0013-asset-governance-baseline.md) · [实机证据](docs/research/probes/2026-11-10-agent-tools/RESULT.md) |
| 工具调用契约档位 | 面向 Strata / Qwen3 部署的模板约束适配（思考强度白名单、思考回灌、并行结果归属），按端点探测与隔离 | [ADR 0008](docs/decisions/0008-tool-call-profile-strata.md) · [验证记录](docs/research/probes/2026-11-10-strata-function-calling/VERIFY.md) |
| 消息复制 | 整条复制（消息下方「复制」按钮，给原文）+ 选区复制（拖选后 `Ctrl+C`，不抢输入框焦点）+ 选区提示条 | [ADR 0009](docs/decisions/0009-view-copy-and-selection-copy.md) · [实机证据](docs/research/probes/2026-11-10-view-copy/RESULT.md) |
| MCP 工具接入 | dual-era client（`2026-07-28` / `2025-11-25`）、stdio、`[[mcp]]` 白名单与 schema 归一化、前缀化注入、单工具授权记忆、pin 内存快照与停机回收 | [ADR 0010](docs/decisions/0010-mcp-client-integration.md) · [接入研究](docs/research/mcp-integration.md) · [实机证据](docs/research/probes/2026-11-10-mcp/RESULT.md) |
| 未收敛项调研 | R1–R14 的优先级、方法、验证命令、产出与验收；分批执行与进度登记 | [PLAN](docs/research/open-items/PLAN.md) |
| 参考边界 | goose 只读参考快照、引用纪律、许可边界 | [docs/research/upstream.md](docs/research/upstream.md) |
| 证据 | 一手来源、Ubuntu 基准（历史 Windows 读数保留）、验证方法、UNKNOWN 清单 | [docs/research/evidence.md](docs/research/evidence.md) |
| 上游能力对照 | goose 声称 / 实测能力全景，与 apiarist 计划逐项对照 | [docs/research/goose-capability-analysis.md](docs/research/goose-capability-analysis.md) |
| 实机证据 | goose 1.58.0 编译运行、ACP / MCP / 真实模型探测的可回读证据 | [证据包](docs/research/probes/2026-11-08-goose/INDEX.md) |
| V0 实机证据 | apiarist V0 三场景实机输出、状态库实读、凭证不落明文扫描、已知限制登记（V1–V10） | [证据包](docs/research/probes/2026-11-09-v0/INDEX.md) |
| GUI 实机证据 | GPUI Kit 原生视图：连接内核、会话列表、GUI 发送 → 流式渲染 → 落库的截图与驱动脚本 | [证据包](docs/research/probes/2026-11-09-v1-view/INDEX.md) |
| 视图 / 内核生命周期绑定 | 无控制台直接子进程 + Job Object 硬绑定、关窗优雅停机、强杀兜底、GUI 自身无控制台、外部内核不接管 | [ADR 0007](docs/decisions/0007-view-kernel-lifecycle.md) · [实机证据](docs/research/probes/2026-11-10-view-kernel-lifecycle/RESULT.md) |
| 源码导读 | goose 源码逐模块注释、端到端业务流程、核心必读 / 借鉴重写 / 后续不再需要 三档清单 | [导读](docs/research/goose-source/INDEX.md) |
| 决策 | 范围与归档 / 宿主与协议 / 原生 GUI 与参考定位 / 会话工作区与资产治理 / L3 视图框架改判 / Agent 工具与授权 / 视图与内核生命周期绑定 / 工具调用契约档位 / 消息复制与选区复制 / MCP 接入 / Skill / Spec / 插件范围与文本资产编辑 / Ubuntu 26 平台转向 | [0001](docs/decisions/0001-scope-and-archive.md) · [0002](docs/decisions/0002-host-and-protocol.md) · [0003](docs/decisions/0003-native-gui-and-reference-only.md) · [0004](docs/decisions/0004-session-workspace-and-asset-governance.md) · [0005](docs/decisions/0005-ui-framework-gpui-kit.md) · [0006](docs/decisions/0006-agent-tools-and-permission.md) · [0007](docs/decisions/0007-view-kernel-lifecycle.md) · [0008](docs/decisions/0008-tool-call-profile-strata.md) · [0009](docs/decisions/0009-view-copy-and-selection-copy.md) · [0010](docs/decisions/0010-mcp-client-integration.md) · [0011](docs/decisions/0011-skill-spec-plugin-scope.md) · [0012](docs/decisions/0012-ubuntu-26-platform-pivot.md) |

> 状态提示：`V0 基线`、`Agent 工具与授权`、`MCP`、`消息复制`、`视图 / 内核生命周期` 有代码与 Windows 实机证据（当前环境需按 [ADR 0012](docs/decisions/0012-ubuntu-26-platform-pivot.md) 重跑）；**资产 / 知识 / 行业包 / 收件箱 / 审计查询 / 能力账本与运行时装配 / 定时（含自动 tick）/ 设置 / 编排 worker 与任务级 LLM 语义核对 / 8 段需求链路投影 / 混沌回放已有代码与测试**（`FACT`：schema v15、`cargo test --workspace` 172 项通过；授权记忆落库、opt-in 恢复、按条件撤销并写审计，事件游标可按 seq 增量拉取且批准事件不重放，视图断线后自动重连并按游标增量刷新；待审批项 / 会话参数 / 草稿 / MCP pin 四类事实状态已落库；知识未决可查询与裁定、快照 / 知识卡提供深链、源文档保存走写意图与审计；资产删除、项目归档、定时删除 / 停用均走收件箱批准流并支持批量逐项回显；`endpoint.json` 与 `kernel.pid` 显式 `0600`，视图重启会回收已死视图的残留内核；定时默认固定修订，项目可 opt-in 自动跟随；共享路径写入有 `write_intents` 仲裁；插件视图已按四类稳定插槽只读渲染；命令可声明 `effect` 并映射到写意图 / 编排创建，停用即失效；行业页「需求链路」已渲染 8 段投影，缺失段与失效引用显式标注；审计导出自带 sha256 hash 链，`audit/verify` 回读可检出篡改并写入收件箱告警）；`高保真原型` 仍是 `DESIGN` + `DEMO`。**`TARGET`**：项目删除语义（`OPEN-01`）、插件 UI 宿主（`OPEN-11`）、Spec 界面与视图授权列表（CLI / RPC 已可用）、OS 沙箱（机制 `OPEN`）。文档条目存在不等于能力已实现。

## 状态纪律

读任何文档前先看这张表。**代理建议不得当作用户裁定引用。**

| 标记 | 含义 |
|---|---|
| `USER` | 用户明确裁定，带日期 |
| `FACT` | 一手可回读事实，附证据等级 |
| `DESIGN` | 技术设计定型，代理职责内确定，非产品裁定 |
| `OPEN` | 待用户裁定，不得作为依据 |
| `UNKNOWN` | 未实测 / 未核实，不得写成能力 |

证据等级：`A` 官方或源码可回读；`B` 二手，不作结论；`C` 本机用户观察；`U` 未找到权威数据。

**七条最容易被误读的边界**：

1. 视图形态**已裁定**：原生 GUI，不做浏览器；goose **仅作只读源码参考**，不 fork、不整棵复用。依据见 [ADR 0003](docs/decisions/0003-native-gui-and-reference-only.md)。
2. OS 级沙箱已裁定启用（U9），但**具体机制、默认档位与目标 Windows 版本 / edition 仍是 `OPEN`**；2026-11-25 已按 [ADR 0012](docs/decisions/0012-ubuntu-26-platform-pivot.md) **后置**，不撤销裁定。在此之前不得宣称隔离已生效。
3. 任何本机路径、commit、remote、tag 或「已完成的实现」，写进文档前必须能在本机回读验证；验证不到就写 `UNKNOWN`，不得填充细节。早前文档曾把一份不存在的所谓本机 fork 写成 `FACT`，已按 ADR 0003 清除，**不得再被引用或推断**。
4. 文档一致性检查、链接扫描与哈希复核 **不等于** 能力证明。此前所有评审只覆盖文档，未跑性能或安全实测。
5. **会话资产仍是治理底座，但设计范围已扩展**：按 [ADR 0004](docs/decisions/0004-session-workspace-and-asset-governance.md)，默认写入收敛到当前会话目录、跨会话目录禁写、共享路径由 L1 仲裁；**会话结束只做冷归档、默认不删成果**；清理与改动可见性由平台侧强制，不依赖模型自觉。2026-11-25 需求文档又把它扩展为行业 / 项目 / 知识 / 编排的完整规格；**设计收敛 ≠ 代码完成**，不得把原型中的资产页、收件箱、归档读作已上线。
6. **工具已上线 ≠ 治理已上线**：[ADR 0006](docs/decisions/0006-agent-tools-and-permission.md) 落地的是**进程内约定级**的写面收敛与授权确认，不是 OS 沙箱；脚本执行获批后可绕过文件门控。`run_script` 已按平台选择 shell（Linux `bash -lc`、Windows PowerShell）；Linux 进程回收（`PDEATHSIG`）仍待补，见 [R2](docs/research/open-items/R2-linux-runtime-port.md)。资产治理（冷归档 / 软删除 / 回收区 / 审计 / 共享路径写意图仲裁）**已落地代码**（schema v15）；配额与 lease 数值仍 `OPEN`。**MCP server 同理且边界更宽**：它是独立进程，能力不受工作目录门控约束，[ADR 0010](docs/decisions/0010-mcp-client-integration.md) 的授权只回答「这次要不要问」。引用「实测通过」时必须区分「协议与内核行为已验证」与「隔离强度已验证」——后者从未验证。
7. **原型 ≠ 实现，演示数据 ≠ 证据**：`docs/design/apiarist-ui-prototype.html` 与需求文档中的会话、资产、审计、行业包、定时作业等全部是 `DEMO` 夹具；截图、走查与评审材料只能证明设计意图，不能证明内核能力、隔离强度或性能。

## 编写 Rust 代码（agent 必读）

**约定入口是 [`AGENTS.md`](AGENTS.md)**（agent 进门必读，含本仓对通用规范的覆盖决定）。核心一条：
写 / 改 / 重构 / review 任何 Rust 代码，第一步调用 **`rust-best-practices`** skill 并按其工作流执行，
不需要用户点名，也不因「改动小」跳过。

规范不靠自觉，靠机制——**pre-commit 钩子在提交时强制跑五条门禁**：

```bash
git config core.hooksPath .githooks      # clone 后需重新执行一次（该配置不随仓库传播）
```

| # | 门禁 | 失败含义 |
|---|---|---|
| 1 | `cargo test --workspace` | 回归（基线数字不在此抄录——以 **AGENTS.md §3** 为准，只增不减；构成沿革亦见 §3） |
| 2 | `cargo fmt --all -- --check` | 格式未跑 |
| 3 | `cargo clippy --workspace --all-targets -- -D warnings` | 有警告 |
| 4 | `scripts/check_rs_lines.sh` | 有文件 ≥ 300 行（豁免须登记理由） |
| 5 | `scripts/unwrap_scan.py --gate` | 生产代码出现 `unwrap`/`expect`/`panic` |

钩子在暂存区**无任何 `.rs` / `Cargo.toml` 改动时自动跳过**，纯文档提交不受影响。
第 1~3 条依赖编译、第 4~5 条是文件扫描——两类互补：一段未 `mod` 接入的孤儿代码里写 `unwrap()`，
clippy 看不见，第 5 条会抓到（已用探针反向验证：两条阻断路径均 `exit 1` 并打印规范出处）。
`git commit --no-verify` 只允许用户明确要求时使用，**agent 不得用它绕过**。

**全量回归的运行时机制（2026-12-09 裁定）**：开发迭代与单卡验收只跑定向检查（模块级
`cargo test -p <crate> --lib <模块路径>`、fmt/clippy 限受影响 crate、卡内断言）；
全量回归在**每个编排批次最后一个任务结束后统一跑一次**，对发现的问题再修复。
钩子不受本条约束，代码提交仍照跑五条全量门禁。

## 本地模型任务派发

> 目的：把**机械、可验证、边界清晰**的重构 / 清理任务派给内网本地推理模型并行消化，加快开发进度。编排者（当前 agent 或人）负责任务拆分、验收与合并；本地模型只做「单张任务卡」内的改动。**派发纪律：本地模型产出一律经门禁验证后才可合入，不得盲信。**

### 端点与模型标识（`FACT`，2026-12-09 实测 `GET /v1/models` + `/props?model=…`）

端点已是**多模型网关**（Strata）：一个 Base URL 挂两个模型，`/props` 必须带
`model` 参数否则 400；旧快照里的 `radiance` 已不在清单，照抄旧 id 会直接报错。

| 项 | `qwen3.8-27b` | `qwen4-35b-a3b-iq8r` |
|---|---|---|
| 架构 | 稠密 27B | MoE 35B-A3B（激活 3B），iq8r 量化 |
| 并发槽位（`total_slots`） | 8 | 16 |
| GPU 占用 | tp=2，cards [0,1] | tp=2，cards [0,1]（**与左侧共享同两张卡**） |
| 上下文窗口 | `262144`（256K） | `262144`（256K） |
| 输入 / 输出模态 | text + image + video / text | text + image + video / text |
| 加载方式 | `parked` 按需加载，restore ≈2.4s，TTL 900s | `parked` 按需加载，restore ≈4.4s，TTL 900s |
| 实测吞吐（2026-12-09 探测） | ≈94 tok/s | ≈49–65 tok/s |
| 推理习惯（探测样本小，仅供分工参考） | 思考预算充裕（单卡探测 274–365 reasoning tokens） | 极省（8–143 reasoning tokens），直接给答案 |

**单次输出上限**：端点硬上限 `262136`；**思考链会占用输出预算**，实践建议
`max_tokens: 32000`（32K）给含 reasoning 的响应。

### 模型角色分工（2026-12-09 用户裁定）

能力定位（用户裁定）：**`qwen3.8-27b` 在上下文边界明确的情况下，写代码与推理能力处于较高水平；
`qwen4-35b-a3b-iq8r` 在通用任务能力上较高。** 两个模型接口完全相同（同端点，只差请求里
`model` 字段），分工按「一码器一通用」组织：

| 角色 | 模型 | 承担 |
|---|---|---|
| **代码执行器** | `qwen3.8-27b` | **上下文边界明确**的代码任务卡：机械修 lint、编号文件改名、按表搬移、单函数 unwrap→Result、SEARCH/REPLACE 精确锚点改写。前置条件是卡片给足边界（整卡 + 涉及文件全文 + 验证命令）；开放式、需要自行探索边界的代码任务不派 |
| **通用角色** | `qwen4-35b-a3b-iq8r` | 通用任务能力较强的一侧：结构化 review 与代码卡**反审**（`local_review.py` 默认用它，避免执行者自审）、摘要与清单提取、文档/需求理解、多模态（截图类）任务、日常问答；代码执行器不可用时的顶替 |

派发规则：

1. **代码卡只派 27b，且必须边界明确**：卡片未给全锚点 / 文件全文 / 验证命令的，先由编排者补齐再派；补不齐的属于「不适合派发」清单，不硬派。
2. **通用任务默认派 a3b；代码卡反审必须由 a3b 做**：执行者与审查者不得是同一模型。单模型不可用时允许顶替（a3b 代执行 / 27b 代审），但必须在验收记录里注明；**顶替时执行与反审仍必须是两个独立会话**，不得让模型在同一会话里审自己的产出（aider 实测：即便同模型拆成两段，也优于单会话一把梭）。
3. **不跨模型并发大批量**：两模型共享同两张 GPU 卡，同时大批量使用会触发 park/restore 倒换（restore 2–4s，TTL 900s）。需要并发时优先**同一模型跑 2 张卡**（槽位 8/16 足够）；跨模型只用于「执行 → 反审」串行接力。
4. **验收纪律不变**：任一模型的产出一律过五条门禁后才可合入，不以模型自述为准（本节开头纪律对两模型同等生效）；全量回归的跑法见上「门禁」小节——迭代与单卡验收跑定向检查，批次末统一跑全量。
5. **口径校准**：能力定位来自用户裁定 + 小样本探测（2026-12-09 两轮，两模型均通过机械修 lint 与陷阱卡 6/6 项检查；吞吐与推理习惯数据见上表）——每批卡完成后在任务台账按模型记录失败与返工，据此修订；模型 id / 端点变更以实时 `GET /v1/models` 为准。

### 同类软件参照（2026-12-09 调研，本分工的依据）

| 软件 | 角色规划 | 提示词 | 会话处理 |
|---|---|---|---|
| [aider](https://aider.chat/2024/09/26/architect.html) | Architect/Editor **按认知职能拆双模型**：强推理模型描述解法、指令遵循强的模型专职产出编辑格式；o1-preview+deepseek 组合 85% 超各模型 solo 基线，**同模型拆两段也优于 solo**；压缩等辅助杂务另派「弱模型」 | Architect 自由描述解法、不带格式负担；Editor 只专注编辑格式合规 | 历史超限递归分块摘要，摘要任务交给弱模型 |
| [Claude Code](https://docs.claude.com/en/docs/claude-code/sub-agents) | 子代理 = **声明式角色文件**（description + tools 白名单 + model + 独立上下文），单一职责，reviewer 是独立角色且「写完代码主动触发」 | Markdown + frontmatter：角色定义 → 触发时机 → 编号工作流 → 检查清单 → **输出分级（Critical/Warnings/Suggestions）** | 每个子代理独立上下文窗口，主会话只收结果摘要；agentId + transcript 可续接；子代理不得再生成子代理 |
| [Roo Code](https://roocodeinc.github.io/Roo-Code/basic-usage/using-modes/) | Mode = 人设 + 工具限制 + **粘性模型**（每模式记住上次所用模型，随模式自动切换）；Orchestrator 无直接工具、只派活 | 每模式自定义指令；越出职责时主动建议切换模式 | Boomerang：每子任务独立会话与 token 预算，结果回投编排者综合 |
| [goose](https://block.github.io/goose/docs/experimental/subagents/) | Recipe = 可复用角色配置（instructions + extensions + prompt 模板 + 参数）；外部子代理可接其他厂商 CLI | instructions 即任务宣言；prompt 为 Jinja 模板带参数占位 | 子代理临时实例（默认 10 轮 / 5 分钟），返回结构化 `task_results`；**禁递归派生、禁改配置、禁改定时** |
| [OpenHands](https://docs.openhands.dev/sdk/guides/agent-delegation) | 主代理派生子代理并行处理，按关注点分职 | — | 子代理独立会话上下文，结果 collapse 回父事件流 |
| [AutoGen](http://microsoft.github.io/autogen/0.5.6/user-guide/agentchat-user-guide/selector-group-chat.html) / [CrewAI](https://docs.crewai.com/v1.15.21/en/concepts/agents) | 群聊选择者提示词按 {roles}+{history} 选下一发言者；CrewAI 角色 = role/goal/backstory 三元组，每角色可指定 LLM | role-play 式提示词实测优于纯任务清单式（AutoGen 论文） | 共享群聊历史，由管理器统一选人与终止 |

**对本仓的映射（调研如何落进上面的分工）：**

1. **派发协议与 aider Architect/Editor 同构**：编排者（人 / 强模型）写任务卡 = Architect，本地模型执行卡 = Editor。用户裁定「27b 在边界明确时写代码与推理较强」与该调研结论互证——Editor 位需要的是指令遵循与编辑技能，开放推理责任在编排者侧，所以「边界不明的卡不硬派」不是保守，而是角色定位使然。
2. **角色提示词是文本资产**：每个角色有一份固定 system prompt 文本、可查看可修改（reviewer 角色现成原型是 `scripts/local_review.py` 的 `SYSTEM`；执行器角色的规范写在卡片 system 段）。角色分工不留在口头约定里。
3. **会话纪律**：一卡一会话、卡间零上下文（同 Claude Code / Roo 的隔离实践）；模型只回**结构化收据**（改动文件清单 / 验证结果 / 遗留问题），验收看收据加门禁、不看过程叙述；反审输入是结构化审查包而非原始 diff（`local_review.py` 已同构）；派给本地模型的卡不得再转派（本地模型无工具能力，天然满足 goose 式反递归约束）。
4. **辅助杂务归通用角色**：摘要、清单提取、压缩类任务派 a3b，对应 aider「弱模型干杂务、强模型干主业」的实践。

### 能力上限与边界（派发前必读）

**适合派发**（机械、有确定验证、单卡 ≤3 文件、移动/改动 ≤400 行）：

- 机械修 lint：unused import、`clone_on_copy`、`collapsible_if`、`useless_format`、`print_literal`、`needless_return` 等（照 clippy 提示改，风险极低）。
- 编号文件职责化改名：`git mv` + `mod` 声明更新 + `grep` 替换引用 + 编译验证（纯机械，P2 主线）。
- 单函数 / 单文件的 `unwrap` → `Result`/回退改写（给了原 panic 语义的情况下）。
- 按既有 `impl` 归属把方法搬进已规划好的目录模块兄弟文件。
- 结构化 review：给定「删改前顶层项清单 + 新增模块公共签名 + 测试计数」做一致性核对（见 `local_review.py` 模式）。

**不适合 / 禁止派发**（编排者自己做，或换强模型）：

- 拆 >250 行的单函数、改 RPC 语义、改 UI 行为、改内核逻辑——涉及行为判断，不是机械操作。
- 需要跨多文件推理的架构决策（如「misc_1..26 该如何归类到各面板」）——先由编排者 / 强模型产出映射表，再把「按表移动」这一步派下去。
- 任何 `unsafe` 引入、并发语义改动、数据库迁移新增。
- 一次改 >5 个文件或 >600 行的批量任务（超出后失败率骤升，且难回退定位）。

**已知弱点**（旧模型 `radiance` 实测本仓库时观察到，新模型派发时同样留意）：长上下文里对「超长 DSL 行」（`#[rustfmt::skip]` 的几百列单行）容易误判；`else if`、`collapsible_if` 类判断在压缩行上不可靠——这类点由编排者人工 `#[allow]` + 注释，不派给模型硬改。

### 派发方法（任务卡 → 执行 → 验收 → 合并）

1. **取任务卡**：从 [refactor-tasks-for-local-model.md](docs/design/refactor-tasks-for-local-model.md) 取一张 `T*.*` 卡（含背景、涉及文件、逐步操作、逐条验证命令、禁改清单、回退方式）。编排者按依赖图决定哪些卡可并行。
2. **准备工作分支**（编排者侧）：`git checkout -b refactor/<卡号>`，确认 `git status` 干净、门禁基线绿。
3. **组装 prompt**：system 用固定审查/执行规范（见 `scripts/local_review.py` 的 `SYSTEM`，可复用），user 段贴**整张任务卡** + 卡内列出的源文件全文（单卡输入远低于 256K）。明确要求「只做卡片列出的操作，禁止顺手改逻辑，失败两轮就回退并如实报告」。
4. **调用接口**：

   ```bash
   curl -s http://localhost:8000/v1/chat/completions -H 'Content-Type: application/json' -d '{
     "model": "qwen3.8-27b",
     "messages": [
       {"role": "system", "content": "<执行规范>"},
       {"role": "user", "content": "<任务卡 + 源文件>"}
     ],
     "response_format": {"type": "json_object"},
     "max_tokens": 32000,
     "temperature": 0.1
   }'
   ```

   `model` 字段按角色分工填：代码执行卡用 `qwen3.8-27b`，通用任务（反审、review、
   摘要、问答）用 `qwen4-35b-a3b-iq8r`（见上节）。响应正文在 `choices[0].message.content`；
   若该字段为空但 `reasoning_content` 有值（模型只吐思考），取 `reasoning_content`
   （`local_review.py` 已处理此情况）。

   **输出统一为 JSON 收据**（2026-12-09 采纳，约束解码升级）：字段固定为
   `changed_files`（改动文件清单）、`edits`（SEARCH/REPLACE 编辑块，字符串字段）、
   `verification`（模型自述的验证结果，仅参考）、`leftovers`（遗留问题）。
   `response_format: {"type": "json_object"}` 在解码层强制可解析——实测（2026-12-09）
   58 网关对两个模型均生效；原生 GBNF `grammar` 字段被网关拒绝（400，
   「chat template produced no grammar」），故约束只到 JSON 结构层，收据内部质量
   仍靠门禁与人工验收裁决。注意 `max_tokens` 要给足：实测 64 token 预算会被思考链吃光、
   `content` 返回空串。
5. **验收以人类最终把关为准**（2026-12-09 用户裁定：不做多候选采样——任务量化本来就难，
   采样把流程复杂化且浪费时间；一卡一次生成，验收看门禁 + 人工，不看模型自述）。
   模型产出的改动由**编排者（人）**落盘后跑门禁；本仓已启用 pre-commit 钩子，
   改动经 `git commit` 时会自动跑全套，提交前想先自查，直接执行钩子即可
   （五条见「编写 Rust 代码」一节）：

   ```bash
   bash .githooks/pre-commit               # 与提交时完全一致的五条门禁
   ```

   单条排查用：

   ```bash
   cargo check --workspace
   bash scripts/check_rs_lines.sh
   python3 scripts/unwrap_scan.py --gate
   cargo test --workspace                  # 测试数不得少于基线（现行口径见 AGENTS.md §3）
   cargo clippy --workspace --all-targets -- -D warnings
   ```

6. **合并 / 回退**：全绿且人工复核通过则 `git commit` + 合回主干（一卡一 commit，便于 `git revert` 单批回退）；任一步失败先交回模型修一轮，仍失败则编排者接手或放弃该卡。

### 配套脚本

| 脚本 | 用途 |
|---|---|
| `scripts/local_review.py <base> [<target>]` | 对一个 commit 批次构造**结构化审查包**（变更清单 + 新增模块公共签名 + 删除文件顶层项 + 测试计数 + 行数门禁），调用本地模型按固定清单 review，输出「通过 / 有风险 / 阻断」。用于验收模型产出的拆分批次是否丢项、放太可见性、留重复。 |
| `scripts/gen_split_inventory.py` | 重生成 `docs/design/rust-split-inventory.md`（每个方法的起始行、长度、目标文件、是否需提 `pub(crate)`），为改名 / 搬移卡提供权威归属表。 |
| `scripts/propose_renames.py --group <组> [--apply]` | P2 改名卡入口：`--list` 列组、不带 `--apply` 只出方案（校验 snake_case / 组内唯一 / 无编号与顺序词 / 不漏文件）、`--apply` 执行 `git mv` + 父 `mod.rs` 声明替换 + 残留 grep + `cargo check`（要求工作树干净）。组：`dispatch` `state` `view-misc` `view-panels` `cli-args` `cli-cmd`。 |
| `scripts/unwrap_scan.py [--detail <文件>] [--json] [--gate]` | 生产代码 panic 点**盘点**（不是门禁本体）：剥离内联 `#[cfg(test)]`、排除 `unwrap_or*` 兜底后按文件统计 `unwrap`/`expect`/`panic!`。剥离这一步是必需的——裸 grep 在本仓得 642 处，实际 242 处。 |
| `scripts/check_rs_lines.sh` | 行数门禁：任一 `crates/**/*.rs` ≥ 300 行即 exit 1，作为每卡验收硬闸门。例外走脚本内 `allow_paths` 白名单（**当前为空**；理由必须写在脚本里并登记在 `refactor-tasks-for-local-model.md`）；**新增白名单条目必须同时写理由并登记，否则视为违规**。 |

> 端点地址、模型 id 若变更，以实时 `GET /v1/models` 为准，不要照抄本文数字；本文数字为 2026-12-09 快照。

## 明确不做

- **组织级**软件开发流程治理：角色授权矩阵、基线批准、独立 IV&V、评审轮次；行业包只声明阶段 / 产物 / 检查语义，不代替组织治理，也不把阶段门做成强制流程引擎。
- 独立的知识资格内核或文档治理系统；知识投影只是项目内的派生读模型，不建立第二套文档权威。
- 把 Spec 当作第二套任务/步骤状态库或阶段门；完成态以内核执行收据为准。
- 把 Skill / 插件当作内核权限层，或让文本编辑、技能路由、脚本执行绕过授权与审计；把行业包 / 插件的权限声明当作已授权。
- 把 MCP 跨宿主通用性当作主目标；第二套状态库或与 ACP 并行的领域协议。
- **浏览器视图、WebView 渲染、Electron / Tauri / Wails 等桌面壳**；每个 agent 一个窗口。
- **以 WSL2 作为开发或运行环境**；上游 goose 的 WSL2 构建流程与桌面 UI 不迁入。
- **fork 整棵上游 goose**；上游的本地推理、Electron 桌面、文档站与贡献者治理材料不构成 apiarist 能力线。
- 公网部署、多用户与账号体系；本机部署推理模型。
- 数字内存门槛、把未批准的预算数字当验收依据。
- **不把「模型会自己清理临时文件 / 主动汇报改动」当作治理手段**；不把临时产物默认写进源码树再靠事后清理兜底。
- **不在会话结束那一刻判定「删 / 留」**；不用「用完即删」换工作区干净，避免误删成果。

## 目录

```
README.md                     项目入口与状态纪律
AGENTS.md                     agent 进门必读：强制加载 rust-best-practices skill、五条门禁、本仓覆盖决定
.githooks/pre-commit          提交时强制五条 Rust 门禁（需 `git config core.hooksPath .githooks` 启用）
apiarist.toml                     配置文件：[[provider]] 模型服务块 + [[mcp]] 外部工具块（内核启动时加载）
Cargo.toml                    Rust workspace（apiarist-core / apiarist-cli / apiarist-view）
crates/apiarist-core/             内核：状态库 / 模型管理 / OpenAI 兼容客户端 / 上下文装配 / 工具循环 / 分级授权 / MCP client / 端点 / 服务 / 共享 WS 客户端
crates/apiarist-cli/              CLI 客户端：serve / session / chat / model / mcp
crates/apiarist-view/             原生视图（GPUI Kit）：会话列表 / 消息流 / 输入框 / 授权面板，独立进程
scripts/run-v0-scenarios.sh   V0 三个验收场景的可复现脚本
scripts/verify-agent-tools.mjs  工作目录 / 工具循环 / 授权治理的端到端验证（自包含 mock 模型服务）
scripts/verify-mcp.mjs         MCP client 端到端验证（mock 模型 + modern/legacy 两个 stdio mock server + 真实内核，28 条断言）
scripts/fixtures/mcp-mock-server.mjs  stdio mock MCP server（可切 2026-07-28 / 2025-11-25 两种时代）
scripts/verify-tool-profile.mjs  工具调用契约档位的端到端验证（按端点探测 / 隔离 / 通用档零回归）
scripts/probe-strata-function-calling.mjs  真实部署的函数调用契约探测（/props 自述 + chat 请求矩阵）
scripts/verify-view-kernel-lifecycle.mjs  视图↔内核进程树 / 无控制台 / 启停绑定 / 优雅停机 / 强杀兜底的端到端验证
scripts/verify-view-copy.py  视图整条复制 / 选区复制 / 提示条的端到端验证
scripts/build.bat             Windows 原生构建入口（MSVC；输出两个 exe 到 dist/）
scripts/build.sh              同上（Git Bash 版）
docs/product.md               产品定义、用户裁定、能力域、非目标
docs/architecture.md          分层架构、会话工作区、ACP 通道、数据契约
docs/security.md              权限、会话资产治理、OS 级沙箱、原生渲染安全
docs/blueprint.md             功能清单与蓝图：功能编号、分层架构图、业务流程图、已收敛与待裁定索引
docs/v0-baseline.md          V0 最简基线：范围、架构、功能需求、验收场景、**实现状态与实测结果**
docs/requirements/           完整需求文档：按 UI 原型逐视图 / 逐功能拆解，含验收标准与演示数据附录
docs/design/                 高保真 UI 原型与设计说明（`DESIGN` + `DEMO`，不是实现证据）
docs/design/refactor-tasks-for-local-model.md  面向本地模型的细粒度重构任务清单（P0~P3 任务卡 + 派发协议）
docs/design/rust-file-split-plan.md            每个文件 <300 行 拆分计划（v2）
docs/design/rust-split-inventory.md            方法级拆分清单（gen_split_inventory.py 自动生成）
docs/plugin-and-capability-boundary.md  插件 / Skill / MCP / Spec 的权威层级、扩展点与待裁定项
docs/decisions/               ADR：范围、宿主协议、原生 GUI、会话工作区与资产治理、L3 视图框架改判、Agent 工具与授权、视图与内核生命周期绑定、工具调用契约档位、消息复制、MCP 接入、Skill / Spec / 插件范围与文本资产编辑、Ubuntu 26 平台转向
docs/research/upstream.md     goose 参考快照登记、引用纪律、许可边界
docs/research/evidence.md     一手证据索引、基准、验证方法、UNKNOWN（第 11 节为 MCP 接入证据）
docs/research/mcp-integration.md  MCP 接入 apiarist 的落地研究：规范事实、代码对照、设计与裁定结果
docs/research/goose-capability-analysis.md   上游声称 / 实测能力全景与 apiarist 对照
docs/research/multi-agent-orchestration.md   多 Agent 编排：可靠性路径、状态机、事件日志、定时与混沌测试设计
docs/research/agent-standards-closure.md     Agent 标准收敛结论（A2A / AG-UI / OTel 等）
docs/research/agent-standards-landscape.md   Agent 标准全景与采用边界
docs/research/vllm-function-calling.md       vLLM / 私有部署 function calling 契约调研
docs/research/open-items/    未收敛项调研计划与逐项记录（PLAN + R1 / R2 / R3 …）
docs/rust-gui-nsh-gpui-2026.html             Rust GUI / Native SDK / GPUI 选型调研
docs/research/goose-source/    goose 源码注释地图、端到端业务流程、核心/弃用三档清单
docs/research/probes/2026-11-08-goose/       goose 1.58.0 实机证据包（F1–F12）
docs/research/probes/2026-11-09-v0/           apiarist V0 实机证据包（V1–V10）
docs/research/probes/2026-11-09-v1-view/      apiarist 原生 GUI 视图实机证据包（截图 × 3 + 驱动脚本）
docs/research/probes/2026-11-10-agent-tools/   Agent 工具 / 授权治理端到端实机证据（RESULT.md，29 条断言）
docs/research/probes/2026-11-10-view-kernel-lifecycle/  视图与内核生命周期绑定实机证据（RESULT.md，37 条断言）
docs/research/probes/2026-11-10-strata-function-calling/  Strata/Qwen3 函数调用契约探测（PROBE-QUICK.md + VERIFY.md，25 条断言）
docs/research/probes/2026-11-10-mcp/       MCP client 端到端实机证据（RESULT.md，28 条断言）
docs/research/probes/2026-11-10-view-copy/ 消息整条 / 选区复制实机证据（RESULT.md，22 条断言）
docs/research/probes/2026-11-09-gpui-kit-spike/  GPUI Kit G1/G2 前置验证记录与证据
reference/goose/              [被忽略] 外部只读源码参考，非项目代码
```

## 已收敛与待裁定

> 2026-11-25 复核：把「已由 ADR / 需求文档定型的 `DESIGN`」与「仍需用户裁定的 `OPEN`」分开。`DESIGN` 只表示交互与语义已定，不表示代码已实现；实现状态以 `crates/` 与证据包为准。

### 已收敛（`DESIGN` / `FACT`）

| 项 | 结论 | 依据 |
|---|---|---|
| 信息架构 | 9 个主入口 + 设置；资产归项目工作区，不单列一级入口；行业 → 项目 → 会话 / 资产 / 知识 / 编排 | 需求 §4 / §5；原型 |
| 行业与项目 | 行业 = 契约，项目 = 实例；会话 / 资产 / 知识 / 编排按项目隔离；行业包草稿 → 发布 rev+1，已加载会话固定旧修订 | 用户裁定；需求 §4 / §8 |
| 资产状态机 | `scratch → artifact → archived → tombstone`；会话结束全量冷归档；删除先入回收区；artifact 不自动淘汰 | 需求 §7 / §11；ADR 0004 |
| 引用信号 | 读取 / 打开 / 复制 / 搜索命中 / 文档引用 / 提交 VCS / 显式保留；命中升级 artifact | 需求 §7.6；ADR 0004 §4.1 |
| 审计字段 | 时间、会话、动作、路径、批准方式、前后 hash；只追加、不可编辑 | 需求 §11.3 |
| 共享路径仲裁 | 默认乐观写集（`baseline_hash` 比对）+ 长任务升级 lease；锁以文件级为主，不跨工具调用持锁 | ADR 0013（U17） |
| 授权记忆 | 落库随会话、跨内核重启默认不续用（opt-in）、会话删除级联清理；撤销写审计 | ADR 0013（U17） |
| 破坏性操作 | 按批次聚合确认 + 升级条件；覆盖内容不同按破坏性处理；删除 `rename` + `trash_items`、覆盖写前快照 | ADR 0013（U17） |
| 定时行业包修订 | 创建时固定 + 显式升级；自动跟随 opt-in；包删除 / 解绑则定时暂停并进收件箱 | ADR 0014（U18） |
| 项目删除 / 归档 | 本期仅归档（可逆），不动用户源码目录；删除只清元数据并保留审计 | ADR 0014（U18） |
| 会话 / tab 恢复 | 视图态 `view-state.json`：tab 列表 + 激活项 + 窗口几何；滚动仅活动会话；草稿不恢复 | ADR 0014（U18） |
| 检查工具 / 跨模型 | 新增 `checker` 受限执行；hunk 展示、claim 裁定、仅冲突进收件箱、不自动合并 | ADR 0014（U18） |
| 需求链路 schema | Spec 修订 + `requirement_links` + append-only `chain_events` 投影；不建第二套任务状态 | ADR 0014（U18） |
| 多窗口 | 单视图进程多窗口，最后一窗关停内核；Linux 补 `PDEATHSIG`；授权面板固定主窗口 | ADR 0014（U18） |
| 插件边界 | P1–P7 已定：内核不可插拔、抽屉收敛、先 L0、暂不 WASM、不覆盖内核、链路横切、定时归编排 | ADR 0015（U19） |
| 终端入口 | 不保留 Ratatui；增强 CLI（会话浏览、续聊、非交互授权策略） | ADR 0015（U19） |
| 知识投影 | 源文档永远可编辑；锁定派生只读快照；撤销 / 重新派生保留全部历史 | 需求 §9 |
| 编排 | scope / task 状态机、合并窗口、双时钟、项目级定时、事件日志、混沌注入 | 需求 §10 |
| 视图 / 内核 | 分进程 + loopback WS + 生命周期绑定（Windows 为 Job Object；Linux 等价方案待 [R2](docs/research/open-items/R2-linux-runtime-port.md)）；ACP 单通道保留 | ADR 0007；代码 `FACT`（Windows） |
| 能力边界 | 内核权威不可插拔；插件不获写句柄；Skill 三阶段；MCP 单工具授权 | ADR 0011 / 0010；插件边界文档 |

> 上表只关闭「交互与语义」。`FACT`：状态库已到 **schema v15**，含会话 / 消息 / 模型端点 / 项目 / 编排 / 审计 / 资产 / 知识 / 行业包 / 收件箱 / 能力账本 / 设置 / 客户端事件与游标 / 待审批项 / 会话参数 / 草稿 / MCP pin，迁移台账 `schema_migrations` v2–v15 与升级前备份均已落地；原生视图有会话、编排、资产、知识、行业、收件箱、审计、能力、设置九页。
>
> `TARGET`（未实现，不得写成已完成）：OS 级沙箱（机制 `OPEN`，当前只有 `sandbox/status` 预检且 `active=false`）；插件 UI 宿主（`OPEN-11`）；Spec 界面与视图授权列表（授权 CLI / RPC 已可用）。
>
> `OPEN`：定时触发的行业包修订策略（当前按触发时刻项目绑定）；授权记忆持久化（默认关闭）；配额 / 保留期实测数值。

### 部分收敛（已有 `DESIGN` 默认，仍需确认或实测）

| 项 | 已定 | 还缺 |
|---|---|---|
| 配额 / 保留期 / 容量 | 冷归档上限按可用空间比例；触顶给聚合汇总并可延期 | 具体数值不构成产品承诺；需实测与产品裁定 |
| 引用信号权重 | 信号集合已定（见上） | 权重、片段级成果提取、跨会话共享提升规则 |
| 批量确认阈值 | 按批次聚合，超阈值升级目录级确认 | 条目数 / 体积 / 受保护路径的具体阈值 |

### 仍需裁定（`OPEN`）

1. **OS 级沙箱（后置）**：具体机制与默认档位；目标 Windows 版本与 edition。按 [ADR 0012](docs/decisions/0012-ubuntu-26-platform-pivot.md) 与 U16 暂不投入，完成前不得宣称隔离已生效（ADR 0004 §5 / §8）。
2. **内核数据契约**：`FACT` 已落地 SQLite + WAL + `schema_migrations` 台账 + 升级前 `VACUUM INTO` 备份（见 [state.rs](crates/apiarist-core/src/state.rs)）；资产、审计、知识、编排、行业包、收件箱、能力账本、设置表均已建。`OPEN` 仍是跨版本回滚策略、导出 / 导入整库与长期归档格式。调研见 [R3](docs/research/open-items/R3-kernel-data-contract.md)。
3. **GPUI Linux G2**：`G2-1 ~ G2-10` 正式人工用例改为 Linux / Wayland 对应项（中文 IME、高 DPI、多显示器、长历史），仍未闭环；G1 整体与 go / no-go 由用户裁定（ADR 0005）。先看 [R1](docs/research/open-items/R1-linux-gpui.md)。
4. **Spec 存储与检查器契约**：Spec 权威存储形态、claim / unknown / RTM 归属、`checker` 输出 schema、L0 规则 schema；插件 P1–P7 与 Ratatui 已由 [ADR 0015](docs/decisions/0015-plugin-boundary-and-terminal.md) 裁定（[R11](docs/research/open-items/R11-requirement-chain-schema.md) / [R10](docs/research/open-items/R10-checker-sandbox-and-cross-model.md) 遗留）。

**处理建议**：先补内核数据契约（资产 / 审计 / 写意图表是后续设计落地的前置），并行推进 Linux 可运行性（R1）与运行时移植（R2）；配额 / 仲裁参数在实现中实测后再定；插件宿主与多窗口放到能力中心 / 多视图阶段。逐项方法、验收与进度见 [未收敛项调研计划](docs/research/open-items/PLAN.md)。

> `product.md §2` 的 `OPEN` 仍是产品级口径；本节只登记已有设计结果，不替用户关闭产品裁定。

## 历史

继承材料已按 [ADR 0001](docs/decisions/0001-scope-and-archive.md) 彻底清理，原始快照保存在 git 首个提交 `dc2f1eb`（87 个文件）；需要追溯时 `git show dc2f1eb:<path>`。随后按 [ADR 0003](docs/decisions/0003-native-gui-and-reference-only.md) 清除「本机独立 fork」幻觉并收敛视图形态；再按 [ADR 0004](docs/decisions/0004-session-workspace-and-asset-governance.md) 把设计重心改判为会话资产治理、并行写入隔离与改动透明度。工作区只保留以 apiarist 为主语、且可回读验证的内容。

2026-11-09 在规格之上落地 V0 最简版本：新增 `crates/apiarist-core`（状态库 / 模型管理 / OpenAI 兼容 SSE 客户端 / 上下文装配 / ACP 兼容端点 / 单实例内核）与 `crates/apiarist-cli`，三个验收场景在真实模型上跑通，证据落盘于 [V0 实机证据包](docs/research/probes/2026-11-09-v0/INDEX.md)。**这是 V0 而非产品完成**：写面收敛、资产生命周期、审批与原生视图当时均未实现，见 [docs/v0-baseline.md §10.3](docs/v0-baseline.md)（**当日状态**；后续进展见下一段与 ADR 0006）。

同日随后落地**原生 GUI 视图** `crates/apiarist-view`（GPUI Kit 0.9.0，独立进程）：共享 WS 客户端层下沉到 `apiarist-core::client`，GUI 与 CLI 走同一条 loopback 通道、共库可见（GUI 发的消息 CLI 立即可见）。实机验证：连接内核、会话列表、GUI 打字发送 → 流式渲染 → 会话自动改名 → 落库一致，截图与驱动脚本落盘于 [GUI 实机证据包](docs/research/probes/2026-11-09-v1-view/INDEX.md)。**注意**：ADR 0005 的正式 G2 人工用例仍未执行，本轮只证明「能跑通」，不构成 G2 go 裁定。

2026-11-10 按用户四项裁定（[ADR 0006](docs/decisions/0006-agent-tools-and-permission.md)）把模型从「只能对话」推进到「能在会话工作目录里干活」：状态库升到 schema v3，新增 `tools` / `permission` 模块，打通 `run_prompt` 的多回合工具循环、上下文工具配对回灌，CLI 加终端授权确认、GUI 加授权面板与工作目录展示。`scripts/verify-agent-tools.mjs` 用 mock 模型服务 + 真实内核跑端到端，**29/29 断言通过**（[证据](docs/research/probes/2026-11-10-agent-tools/RESULT.md)）。**同时如实登记纪律偏离**：V0 基线要求的「治理先于写文件能力」只完成了写面与授权部分，资产治理与 OS 级沙箱仍未落地。

2026-11-10 再按用户裁定（[ADR 0007](docs/decisions/0007-view-kernel-lifecycle.md)）**反转** 2026-11-09 的「分离启动、关窗后内核继续存活」：`apiarist-view.exe` 改为 GUI 子系统（自身不弹控制台），`apiarist.exe serve` 改为无控制台直接子进程并放进 `KILL_ON_JOB_CLOSE` 的 Windows Job Object，正常关窗经新增的 `kernel/shutdown` RPC 优雅停机，强杀视图也由 Job 带走内核。新增 `scripts/verify-view-kernel-lifecycle.mjs`，**37/37 断言通过**（[证据](docs/research/probes/2026-11-10-view-kernel-lifecycle/RESULT.md)）：进程树父子关系、无控制台窗口、正常关窗清理、强杀兜底、残留自恢复、复用外部内核不误杀。复用外部手动 `apiarist serve` 时仍不接管其生命周期；如需「总是关闭」，不要预先手动启动 `serve`。

2026-11-10 按用户裁定（[ADR 0009](docs/decisions/0009-view-copy-and-selection-copy.md)）补上**消息复制**：每条消息下方「复制」按钮给原文，拖选一段后 `Ctrl+C` 复制选区（**焦点在输入框时同样可用**，不抢焦点），拖选后出现「已选中 N 字」提示条。新增 `scripts/verify-view-copy.py`，**22/22 断言通过**（[证据](docs/research/probes/2026-11-10-view-copy/RESULT.md)）：整条 277 / 23 字逐条一致、选区 31 字为全文真子串、无选区时不劫持剪贴板、提示条字数随选区长度变化。过程中定位并修掉两个真实缺陷：提示条字数读的是 gpui-base 失效投影的 fallback（显示 277 而实际只选 31），以及在 paint 阶段直接更新视图导致 `flush_effects` 提前、gpui-base 把参与者误判为失效而清空整条选区。

2026-11-10 用户以「按照建议进行处理吧」逐条裁定 [MCP 接入研究](docs/research/mcp-integration.md) 第 7 节 M1–M8（含遗留的 F4 版本选择），落地 [ADR 0010](docs/decisions/0010-mcp-client-integration.md)：引入 `rmcp 3.9.0`，在 `tools` 层新增 `mcp/` 模块，把外部 MCP server 的工具接进现有工具循环——`[[mcp]]` 配置、stdio 子进程、`auto` 双时代探测、白名单与 schema 归一化、`<server>__<tool>` 前缀、按单工具的授权记忆、pin 内存快照、`_apiarist/mcp/*` 与 `apiarist mcp` / `/mcp` 管理通道、停机回收。ACP 单通道、`messages` 表与回灌链路未动。`scripts/verify-mcp.mjs` 用 mock 模型服务 + modern/legacy 两个 stdio mock server + 真实内核跑 **28/28 断言通过**（[证据](docs/research/probes/2026-11-10-mcp/RESULT.md)），通用档回归 25/25、单元测试 7/7。**如实登记**：验证的是协议与内核行为，不是隔离强度；MCP server 是独立进程，获批后可绕过工作目录文件门控，ADR 0006 纪律偏离条款原样适用。

2026-11-24 ~ 11-25 按用户裁定（[ADR 0011](docs/decisions/0011-skill-spec-plugin-scope.md)）把 Skill / Spec / 插件纳入范围，并完成从「功能清单」到「可评审产品规格」的收敛：维护 [高保真 UI 原型](docs/design/apiarist-ui-prototype.html)，把行业 = 契约 / 项目 = 实例、行业包草稿 → 发布、资产状态机与冷归档、知识投影快照、项目级编排与定时、决策收件箱、能力中心等逐视图细化；随后产出 [完整需求文档](docs/requirements/apiarist-requirements.md)（20 章、189 条需求编号、验收标准与 `DEMO` 数据附录）。**本轮没有新增产品代码**；所有新模块仍是 `DESIGN`，原型内数据是 `DEMO`。

2026-11-25 按用户裁定（[ADR 0012](docs/decisions/0012-ubuntu-26-platform-pivot.md)）把**目标平台改为物理机 Ubuntu 26.04 LTS**，Windows 与 OS 级沙箱暂时后置：现有 Windows 实机证据降级为历史事实；本机环境（Wayland/GNOME、Intel + NVIDIA 双显卡、Rust 1.100.0）已回读。同时产出 [未收敛项调研计划](docs/research/open-items/PLAN.md)（R1–R14）并启动 R1 / R2 / R3 调研。**已验证**：CLI / 内核 / 视图（含完整 GPUI Linux 依赖树）均可编译，`apiarist serve` 可运行，视图可启动并拉起内核；**已复现缺口**：`SIGTERM` 视图后内核残留、`run_script` 仍绑定 PowerShell。**平台转向不等于 Linux 适配完成**：窗口绘制 / 中文 IME、进程回收与脚本执行仍需实测与实现。
