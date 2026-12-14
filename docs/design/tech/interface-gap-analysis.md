# 界面设计 vs 实现：逐条对照清单

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../../README.md)。

> 比对基线：提交 `c9596ba`（schema v15）。设计侧以 `docs/requirements/apiarist-requirements.md` 的 189 条 `FR-*` 为主基准，辅以 `docs/design/tech/08-view-architecture.md`、`docs/design/UI融合升级说明-LoopForge.md`、`docs/blueprint.md` §2.10。
> 实现侧以 `crates/apiarist-view/src/`（main.rs 8077 / shell.rs 756 / permission_panel.rs 209 / view_state.rs 363 / event_recovery.rs 215 行）为准。

> **注意**：§0~§5 的计数与判定是 `c9596ba` 基线快照。**当前 HEAD `3f71c81` 的重新核验见 §7**——65 项任务落地后大量 `PARTIAL`/`MISSING` 已改变状态，本文前述表格不再反映当前事实。

## 0. 总览

| 状态 | 条数 | 占比 | 说明 |
|---|---|---|---|
| `FACT` | 68 | 36.4% | 代码里已实现且有对应实现路径 |
| `PARTIAL` | 44.9% → 84 条 | 44.9% | 有雏形但不完整，缺关键交互或后端 |
| `MISSING` | 35 | 18.7% | 完全没做 |
| 合计 | 187 | 100% | 分母剔除 2 条 `FR-DEMO`（工程纪律非界面功能） |

加权完成度（`FACT`=1，`PARTIAL`=0.5，`MISSING`=0）= **58.8%**；严格口径（只算完全实现）= **36.4%**。

另计 UI 融合说明 4 项（UF-2.1~2.4）与 blueprint V-01~V-09 共 13 项，单列不并入主分母。

**视图侧实际渲染的页面**：rail 共 11 个入口，其中 **9 个是真实页面**（会话、行业、知识、编排、资产、收件箱、审计、能力、设置），**2 个是占位页**（归档 `View::Archive`、模型 `View::Models`，走 `shell::placeholder`）。

**核心判断**：视图不是「占位」，而是**只读摘要层**。9 个页面都接了真实内核账本，但几乎全部停留在「读 + 展示」——没有创建入口、没有批量操作、没有搜索、没有导出、没有编辑器、没有弹窗、没有命令面板。

---

## 1. (a) 类缺口：内核已有，视图没接（31 项）—— 成本低

内核 RPC 已存在且有测试，视图侧只需加按钮 / 面板 / 参数。

| 需求 | 功能 | 内核落点 | 视图缺什么 |
|---|---|---|---|
| FR-SESS-21 / 22 | 撤销授权记忆即时生效 | `permission/revoke`（endpoint.rs:2553）+ v15 `mcp_pins` | 授权列表页 + 撤销按钮（P2-8） |
| FR-SESS-26 / 27、FR-GOV-07 | 结束会话走冷归档、可恢复 | `session/close`、`session/reopen`（endpoint.rs:2207/2231） | 归档会话页；会话头按钮当前走 `session/delete`，应改走 `close` |
| FR-ASSET-15 | 批量归档/删除逐项校验 | `inbox/decide_batch`（逐项回显） | 资产页多选 + 批量操作 |
| FR-ASSET-19 | 回收区按会话查看 | `asset/list` 支持 state 过滤 | 回收区按会话维度筛选 |
| FR-IND-14 / 20 | 修订显式升级、跟随策略 | `industry/auto_follow`（endpoint.rs:1453） | 修订跟随策略开关 UI |
| FR-IND-16~24 | 行业包注册 / 导入 / 导出 | `industry/register`、`industry/import`、`industry/export` | 三个入口（含导入校验报告展示） |
| FR-ORCH-03 / 05 | 新建编排 | `orchestration/scope/create`（endpoint.rs:369） | 新建编排面板 |
| FR-ORCH-07 / 15 | 参数坞上限约束 | 参数坞常量 + `orchestration/scope/update` | 参数坞 UI（并发 / 预算 / 子任务数） |
| FR-ORCH-11 | 终止与重试 | `orchestration/task/retry`、`task/cancel`（endpoint.rs:698/676） | task 行终止 / 重试按钮 |
| FR-ORCH-17 / 29 | 事件日志导出（脱敏） | `orchestration/export`（endpoint.rs:734） | 导出按钮 |
| FR-ORCH-23 / 24 | 混沌注入 | `orchestration/chaos` + `chaos/replay`（endpoint.rs:778/806） | 混沌注入面板 |
| FR-ORCH-28 | 重置二次确认 | `orchestration/reset`（要求 `confirm=true`） | 重置按钮 + 确认弹窗 |
| FR-ORCH-26 / 27 | 证据背书与产物保留 | `TaskRow.claim/evidence/verdict/artifacts`（state.rs:804-807） | task 行显示 claim / 证据 / verdict / 产物 |
| FR-GOV-13 | 审计导出保留原始字段 | `audit/export`（hash 链） | 审计页导出按钮（当前页头只有筛选 chips 与事件行，无导出入口与 CLI 指引） |
| FR-GOV-10 | 容量触顶聚合汇总 | `inbox/decide` deferred（main.rs:6221 已接） | 聚合清单入口 |
| FR-MODEL-02 | 模型探活与延迟 | `_apiarist/model/check`（endpoint.rs:2459） | 模型页（在线 / 离线 / 探测中 + 延迟） |
| FR-CAP-04 | manifest 编辑走写意图 | `capability/register`（endpoint.rs:1884） | manifest 编辑器（当前只读展示） |
| FR-IND-33 | 证据基于退出码与测试统计 | `orchestrator.rs:537-556` harness | 链路 EVIDENCE 段显示 EXIT / 测试统计 |
| FR-IND-36（部分） | 主副驾接管条 | `orchestration/scope/pause\|resume` | 链路页接管条（「直接接管」内核需新增） |
| FR-ASSET-09 | 列表虚拟化 / 分页 | `asset/list` 可加分页参数 | 虚拟滚动 / 分页 |
| FR-STATE-02 | 离线与超限给可执行动作 | 内核 settings | 离线 / 超限的「切换模型 / 重启内核」引导 |
| FR-SHELL-07 | 切项目刷新全部区域 | 内核多项目查询 | 会话列、收件箱计数、rail 徽标也要刷（当前只刷当前视图） |

> 核验：以上 13 个 RPC 在 `crates/apiarist-core/src/endpoint.rs` 中**全部命中**。视图侧命中数：`inbox/decide_batch` 已被调用（main.rs:1431，批量裁定**收件箱**，非资产页）；其余 12 个在视图侧为 0。其中 `audit/export` 等也无视图调用。

---

## 2. (b) 类缺口：内核也没有，需新做（19 项）—— 成本高

| 需求 | 功能 | 缺什么 |
|---|---|---|
| FR-SHELL-02 | 内核停机遮罩 + 重新启动内核 | 现只有 `kernel/shutdown`，无重启语义 |
| FR-SHELL-04 | 内核状态浮层 | 纯视图（端点 / 运行时长 / 数据目录 / 状态库） |
| FR-SHELL-06 / FR-SESS-05 | 新建会话按行业分组下拉 | `session/new` 不接 projectId 语义，需扩参 |
| FR-SHELL-10 / 11 | tab 条 + 文档区 + 「文件已不存在」 | **需一整套文档 tab 子系统** |
| FR-SHELL-12 | 命令面板（Ctrl+K） | 新增面板模块（P2-1）；`capability/contributions` 可作命令源 |
| FR-SESS-03 | 结束会话二次确认 + 冷归档说明 | **GPUI 弹窗基础设施目前为零** |
| FR-SESS-08 | 会话头上下文用量 / 未确认改动 | 内核需返回上下文 token 估算（`session/profile` 有 maxTokens 无用量） |
| FR-SESS-09 | Spec 进度（来自执行收据） | 内核需暴露 Spec ↔ 会话收据关联 |
| FR-SESS-14、V-02、V-05 | diff 视图 | **内核缺变更集账本**，成本最高 |
| FR-SESS-17 | 授权模式「说明」入口 | 依赖 UF-2.3 的模式模型 |
| FR-SESS-23 / 29 | 检查器装配页 + 上下文四层 | 内核需返回装配详情 |
| FR-SESS-25 | 改动逐目录确认 | 依赖 diff 账本 |
| FR-ASSET-17 / 18 | 文档查看器 / 文本资产编辑 | 需内容读取与写意图路径 |
| FR-CAP-02 | MCP 独立进程高风险标注 | MCP 账本未进 `capability/list`（视图 filter 只有 plugin / skill） |
| FR-CAP-11 / 12 | Spec 界面 | 内核有 `knowledge/spec/*`，缺 UI |
| FR-IND-27 / 28 / 29 | 检查工具生成 / 沙箱试跑 / 批准流 | 内核无 `industry/toolgen`；`sandbox/status` 是 OS 级预检且 `active=false` |
| UF-2.3 | 三挡授权模式 | **内核无 `auth_mode` 概念**，需 ADR 裁定 |
| UF-2.4 | 「直接接管」动作 | 内核 scope 无 takeover 动作 |
| FR-ORCH-06 | dispatch 回执「已受理·非完成」 | 需 outbox 状态暴露给视图 |

> 三项最贵：**diff 视图**（内核无数据模型）、**tab + 文档区**（需子系统）、**三挡授权模式**（需 ADR 裁定）。建议先做设计裁定再排期。

---

## 3. UI 融合升级说明（LoopForge）4 项专有机制

| 编号 | 机制 | 状态 | 差距 |
|---|---|---|---|
| UF-2.1 | 交付链路视图（8 阶段） | `PARTIAL` | 8 段已渲染（内核 `chain.rs:14` `SEGMENTS` 权威），但①只是行业页第 4 页签，非独立一级视图；②**链路卡片不可点击**（main.rs:5612-5650 是纯展示 div，无 `on_click`），无法跳回原视图定位；③无「需求主线」下拉；④无「证据 / 未决 / 源文档」三页签 |
| UF-2.2 | EVIDENCE 阶段 + 证据徽章 | `PARTIAL` | 链路**有** EVIDENCE 段与 done/warn 二态（chain.rs:235-241），但①**无绿「证据通过」/ 黄「待补证据」徽章**；②不显示 EXIT 0 / 测试统计；③「完成状态需由退出码背书，不采信 Agent 自述」这句固定说明未出现在视图；④合并核对的独立 verdict 无呈现（`TaskRow.verdict` 存在但编排行不显示） |
| UF-2.3 | 三挡授权模式段控（confirm / memory / auto） | `MISSING` | **视图完全没有授权模式 UI**，`auth_mode` 在 `crates/` 下零命中。现有的 permission_panel 三按钮（允许一次 / 本会话允许 / 拒绝）是「单次请求的三种裁定」，与「会话级三挡模式」是两件事 |
| UF-2.4 | 主副驾接管条 | `MISSING` | `直接接管` / `takeover` 在 `crates/` 下零命中。「暂停 / 恢复」只在编排页 scope 卡上，且不含「直接接管」 |

> 核验：`auth_mode` 0 命中、`直接接管` 0 命中、`takeover` 0 命中、`证据通过` 0 命中、`palette` 0 命中、`Ctrl+K` 0 命中。

---

## 4. blueprint V-01~V-09

| 编号 | 功能 | 状态 | 差距 |
|---|---|---|---|
| V-01 | 任务列表（多 agent 单一控制台） | `PARTIAL` | 单一控制台成立；无任务创建 / 筛选 / 详情抽屉 |
| V-02 | 会话详情：消息流、工具调用、**diff 预览** | `PARTIAL` | 消息流与工具调用有；**diff 预览完全缺失**；虚拟列表 / 分页缺失（NFR-07） |
| V-03 | 决策收件箱：批准输入、**批量聚合预览** | `PARTIAL` | 批准输入有；无批量聚合预览（清单 / 总体积） |
| V-04 | 资源面板：改动汇总、资产清单（按目录聚合） | `PARTIAL` | 资产清单按资产不按目录；**无改动汇总面板** |
| V-05 | 日志与 diff 按需订阅 | `MISSING` | 无 diff；日志一次性取 40 条（main.rs:3923 `.take(40)`） |
| V-06 | 归档检索与恢复、回收区恢复 | `PARTIAL` | 回收区恢复有；**归档页是占位页**；归档会话检索 / 恢复无界面 |
| V-07 | 不可信文本渲染 | `FACT` | 纯文本化、禁自动打开 URI、过滤控制符与零宽、剥离终端转义、限长五项全落实（main.rs:7645-7681） |
| V-08 | 中文 IME、长历史、复制 / 选择、可访问性 | `PARTIAL` | 复制 / 选择 FACT；IME `UNKNOWN`（NFR-22）；长历史无虚拟化 |
| V-09 | 无状态：只持快照 + 事件游标 | `FACT` | 视图不缓存「已批准」 |

---

## 5. P2 批次进度（剩余执行计划口径）

| P2 任务 | 代码事实 | 判定 |
|---|---|---|
| P2-1 命令面板 + Ctrl+K | `palette.rs` + `Ctrl+K` 拦截 + 浮层渲染与查询输入 | 已完成 |
| P2-2 检查器五页签 | `inspector_tab` 五键 match，空态说明齐全 | 已完成 |
| P2-3 11 类消息映射 | `message_kind_label` 覆盖 11 类，未知回退无泄漏 | 已完成 |
| P2-4 8 类关键状态与容量展示 | `UiState` + `classify_status` 状态条（正常 / 加载 / 失败 / 空 / 离线 / 配额 / 冲突 / 重依） | 已完成 |
| P2-5 源文档编辑入口与草稿保护 | 源文档编辑器 + 写意图 + 草稿 stash/restore | 已完成 |
| P2-6 重连与事件恢复 | 自动重连 + `events/since` 增量 | 已完成 |
| P2-7 会话项目过滤、rail 徽标实时刷新 | `session/list` 接 projectId + `list_sessions_in_project`；`refresh_all_areas`；rail 增加收件箱徽标 | 已完成 |
| P2-8 Spec 界面与授权列表 | Spec 列表 / 详情；授权列表与撤销（A1） | 已完成 |
| P2-9 Ubuntu 26 中文 IME 与多窗口 | 键事件守卫（空键 / Unidentified / Process 放行）+ Enter 空文本守卫；多窗口未做 | 代码完成，实机 IME 待验 |

**9 项中：已完成 9（P2-9 实机用例待跑）。**

> 2026-12-01 更新：按剩余设计草案补齐 6 项阻塞任务，累计落地 44 项。`cargo check --workspace` 与 `cargo test --workspace` 均通过（146 + 37 项）。新增：B11 变更集账本与 diff 页签、B15 逐目录确认、B12 三挡授权、B13 直接接管、B14 检查工具页签与 bwrap 沙箱试跑、P2-9 IME 守卫。本文其余章节的 `FACT / PARTIAL / MISSING` 计数仍以基线 `c9596ba` 为准，未重新统计。

---

## 6. 文档与代码不一致（需修正）

`docs/design/tech/08-view-architecture.md` 已落后一个版本，不宜再作为视图侧事实来源：

| 位置 | 文档说法 | 代码事实 |
|---|---|---|
| §5 组件树 | `Body --> PH["shell::placeholder"]`（其它视图） | 过时。main.rs:2897-2916 显式分发 9 个渲染函数，只有归档 / 模型走 placeholder |
| §2 模块划分 | main.rs ≈2900 行 | 过时。实际 8077 行（2.8 倍） |
| §2 模块划分 | 未列 `event_recovery.rs` | 缺失一个模块（215 行） |
| §12.1 测试表 | main 4 个测试 | 过时。实际 main 9 个 + shell 3 个 `#[gpui::test]`（shell.rs:674/697/733）|
| §7.1 字段表 | 22 个字段组 | 过时。`ApiaristView` 现有 60+ 字段，文档完全未反映 9 页专属状态 |
| §13 V1 | 「非会话视图已落地 8 页；模型页仍缺」 | 漏报——**归档页也是占位** |
| §13 V2 | 「`TARGET` 无连接重连；恢复需重启视图」 | **严重过时**。自动重连与增量恢复已落地（P2-6 已标 `FACT`） |
| §13 漏项 | — | 至少漏了：命令面板、diff 视图、归档页占位、模型探活、三挡授权模式、链路卡片跳转、接管条、EVIDENCE 徽章、撤销授权入口、各类新建入口 |

相对可信的视图侧事实来源是 `docs/design/tech/13-nfr-testing-traceability.md`（其对 rail 11 入口含 2 个占位、Spec 界面未实现、显式升级入口未实现的描述均与代码一致）。

---

## 7. 当前 HEAD 重新核验（2026-12-01，提交 `3f71c81`）

> 65 项实现任务 + 两轮 21 项接线返工落地后，按同一 189 条 FR 基准逐条重新核验。判定口径：**FACT = 内核实现 + 视图侧有真实调用链**；只有函数定义无调用点者降为 `PARTIAL`/`MISSING`。分母仍为 187（剔除 2 条 `FR-DEMO`）。

### 7.1 总览

| 状态 | 条数 | 占比 | 对比基线 |
|---|---|---|---|
| `FACT` | 90 | 48.1% | 68 → 90（+22） |
| `PARTIAL` | 83 | 44.4% | 84 → 83（−1） |
| `MISSING` | 14 | 7.5% | 35 → 14（−21） |
| 合计 | 187 | 100% | — |

**加权完成度 = 70.3%**（基线 58.8%，+11.5pp）；**严格口径 = 48.1%**（基线 36.4%，+11.7pp）。

### 7.2 分组明细

| 需求组 | 条数 | FACT | PARTIAL | MISSING |
|---|---|---|---|---|
| FR-SHELL + FR-STATE + FR-SET | 21 | 7 | 13 | 1 |
| FR-SESS | 30 | 7 | 20 | 3 |
| FR-ASSET + FR-CAP | 35 | 15 | 17 | 3 |
| FR-IND | 38 | 20 | 13 | 5 |
| FR-KN + FR-GOV | 29 | 21 | 8 | 0 |
| FR-MODEL | 5 | 4 | 0 | 1 |
| FR-ORCH | 29 | 16 | 12 | 1 |

治理（KN+GOV）与行业（IND）完成度最高；会话（SESS）虽然任务落地最多，但严格口径仅 7/30——大量功能卡在「内核有、视图半接」。

### 7.3 仍为 `MISSING` 的 14 条（全清单）

| 需求 | 缺口 |
|---|---|
| FR-SHELL-13 | 命令面板无副作用命令路径，授权确认规则无从触发 |
| FR-SESS-04 | 会话列表无资产数列，`SessionRow` 也无资产计数 |
| FR-SESS-16 | 发送前不校验模型在线；`can_send = connected && selected.is_some()` |
| FR-SESS-29 | 检查器无上下文四层投影与 token 估算（估算在会话头） |
| FR-ASSET-05 / 06 | 资源管理器树、归档节点只读态完全不存在 |
| FR-ASSET-18 | 文本资产编辑路径不存在（视图明确标注「需内核写意图接口」） |
| FR-CAP-04 | manifest 编辑保存复用 `capability/register`，已存在 id 必被拒（实质不可用） |
| FR-IND-14 | 会话修订升级无内核路径、无 UI 入口 |
| FR-IND-29 | 检查工具无人工批准环节，`SUPPORTED_ACTIONS` 无对应 action |
| FR-IND-30 / 31 | 新建项目无目录唯一校验、无绑定行业包，且视图无新建项目入口 |
| FR-IND-38 | 无阶段推进逻辑 |
| FR-ORCH-15 | 参数坞只读，无 `scope/update`，参数只能创建时设定 |

### 7.4 系统性缺口（降为 `PARTIAL` 的主因）

1. **项目胶囊恒为占位**：`shell.rs:326-349` `project_pill()` 硬编码「（占位）」，导致 FR-SHELL-01/07、FR-ASSET-01 无法判 FACT。
1. **命令面板能力不足**：`palette.rs:33-45` 仅 9 个视图跳转项，无来源标注、无关键动作、无键盘上下选择。
2. **内核有、视图无调用点**：`asset/list` 的 `query` 三字段搜索、`_apiarist/mcp/list|reload|enable` 系列、`auth.persistGrants` 之外的 OPEN 标注。
4. **视图与内核取值不一致**：FR-ORCH-11 终态判定漏 `verified`（按钮点击必报终态）；FR-ORCH-26 verdict 颜色匹配 `pass/fail` 而内核是 `verified/failed`，恒为 MUTED。
4. **语义打折**：FR-SESS-26 只迁 scratch 不迁 artifact 且 `sessionManifest` 设置项无人使用；FR-SESS-27 `reopen_session` 仅改 status，为「最小实现」。
6. **验证边界**：FR-ORCH-23 混沌注入仅 2/11 种；FR-IND-28 试跑不是提交的前置条件；FR-IND-33 仍采信模型返回的 verdict。

### 7.5 UF / blueprint 单列项现状

| 编号 | 当前判定 | 说明 |
|---|---|---|
| UF-2.1 交付链路视图 | PARTIAL → 接近 FACT | 八段可跳转已落地；需求主线三页签仍缺 |
| UF-2.2 EVIDENCE 徽章 | PARTIAL | 徽章落地，但退出码/测试统计未解析，固定说明未出现 |
| UF-2.3 三挡授权 | PARTIAL | 三挡 UI 与门控齐全；「说明」入口全仓缺失（FR-SESS-17） |
| UF-2.4 直接接管 | PARTIAL | 调度器 human 分支 + RPC + UI 落地；链路页无接管条、终态仍显示按钮 |
| V-02 diff 预览 | FACT 边缘 | 按文件增删行与内容齐全，>1200 行无虚拟化/折叠 |
| V-06 归档检索恢复 | PARTIAL | 归档页不再是占位，但恢复仅改 status，资产不回滚 |
| V-01/03/04/05/08 | PARTIAL | 批量聚合预览、按目录聚合、日志游标分页、长历史虚拟化仍未做 |
| V-07 / V-09 | FACT | 无变化 |

---

## 8. 第三轮补齐（2026-12-01，工作区在 `3f71c81` 之上未提交）

> 针对 §7.3 的 14 条 `MISSING` 与 §7.4 的 6 项系统性缺口，用 `scripts/fix-unwired-orchestrator.py` 第 3 轮 24 张任务卡委托本地模型落地。判定口径同 §7：**FACT = 内核实现 + 视图侧有真实调用点**。本轮 24/24 卡片通过，`cargo check --workspace` 无错误、`cargo test --workspace` 核心 146 + 视图 37 全通过，关键符号逐个 grep 确认「定义 + ≥1 处真实调用」。

### 8.1 总览

| 状态 | 条数 | 占比 | 对比 §7 |
|---|---|---|---|
| `FACT` | 103 | 55.1% | 90 → 103（+13） |
| `PARTIAL` | 84 | 44.9% | 83 → 84（+1） |
| `MISSING` | 0 | 0% | 14 → 0（−14） |
| 合计 | 187 | 100% | — |

**加权完成度 = 77.5%**（§7 为 70.3%，+7.2pp；基线 58.8%）；**严格口径 = 55.1%**（§7 为 48.1%，+7.0pp；基线 36.4%）。

### 8.2 分组明细（本轮后）

| 需求组 | 条数 | FACT | PARTIAL | MISSING |
|---|---|---|---|---|
| FR-SHELL + FR-STATE + FR-SET | 21 | 7 | 14 | 0 |
| FR-SESS | 30 | 10 | 20 | 0 |
| FR-ASSET + FR-CAP | 35 | 19 | 16 | 0 |
| FR-IND | 38 | 24 | 14 | 0 |
| FR-KN + FR-GOV | 29 | 21 | 8 | 0 |
| FR-MODEL | 5 | 5 | 0 | 0 |
| FR-ORCH | 29 | 17 | 12 | 0 |

### 8.3 §7.3 那 14 条的收敛结果

| 需求 | §7 判定 | 本轮 | 落地点 |
|---|---|---|---|
| FR-SHELL-13 命令面板副作用命令 | MISSING | PARTIAL | `palette.rs` 加 `PaletteAction` 枚举，13 项（9 视图跳转 + 3 动作）；`main.rs:1271 run_palette_action`。**仍缺来源标注与上下键选择** |
| FR-SESS-04 会话资产数 | MISSING | FACT | 内核 `SessionRow.asset_count` 原有；会话列表行渲染（`main.rs:5074`）+ 解析（`:12464`） |
| FR-SESS-16 发送前模型在线门禁 | MISSING | FACT | `block_send_if_model_offline`（`:1916`），含「切换模型 / 检查服务」提示 |
| FR-SESS-29 检查器上下文四层 | MISSING | FACT | `context_layer_rows`（`:3879`）→ 检查器渲染（`:12078`），`context::system_text` 改 pub 供 token 估算 |
| FR-ASSET-05/06 资源管理器树 + 归档只读 | MISSING | FACT | 三组树（项目仓库 / workspaces / archive，`main.rs:7436 tree_column` 已挂载）；`asset_readonly` 判定（`:3064`）渲染只读徽章（`:7726`）；`sessionId` → `session_id` 字段名 bug 一并修正 |
| FR-ASSET-18 文本资产编辑 | MISSING | FACT | 内核 `assets::update_text`（写意图 claim/commit/abort + 审计）、`state::update_asset_content`、端点 `asset/update`；视图 `asset_start_edit` / `asset_save_text` + 详情面板编辑器（`asset-edit-open/save/cancel`） |
| FR-CAP-04 manifest 编辑保存 | MISSING | FACT | 端点 `capability/update`（`endpoint.rs:2225`），视图改走 update 而非 register |
| FR-IND-14 会话修订升级 | MISSING | FACT | 内核 `set_session_industry_rev`、端点 `session/upgrade_industry`、视图入口（`main.rs:2749`，`can_upgrade` 判定 `:5785`） |
| FR-IND-29 检查工具人工批准 | MISSING | FACT | `SUPPORTED_ACTIONS` 4→5、`target_id_of` 加 `checkerKey`、`request_checker_approve`、`precheck`/`apply` 两臂、`industry::approve_toolgen`；`industry/toolgen/submit` 改为「只登记待批」 |
| FR-IND-30/31 新建项目实例 | MISSING | FACT | 内核 `create_project_bound`（目录 canonical 唯一 + 行业包校验）、`project/create` 改造、视图 `create_project_instance` + 行业页表单 |
| FR-IND-38 阶段推进 | MISSING | PARTIAL | 新增裁决端点 `orchestration/task/verdict`（此前内核无处写 verdict）+ `industry/stage` 只读端点 + `lifecycle_stages` / `stage_advance` + 编排页阶段条。**推进规则（verified 裁决数 → 阶段序号）属内核自定策略，需求未规定，待产品确认** |
| FR-ORCH-15 参数坞可调整 | MISSING | FACT | 内核 `update_scope`（只改 scopes 行、仅 running/paused）、端点 `orchestration/scope/update`、视图三输入 + 「应用参数」表单；顺带修正 `budget` 取值（对象取 `budgetMs`，旧代码恒为 0） |
| FR-MODEL-04 离线不得发送 | MISSING | FACT | 与 FR-SESS-16 同一门禁 |

### 8.4 本轮同时修掉的真实缺陷

1. **`finish_task` 从未被裁决路径调用**：全仓只有 cancel 用到，`tasks.verdict` 永远为 NULL——新增 `orchestration/task/verdict` 补上。
1. **`asset/update` 缺字段名**：视图 `asset_session_options` 用 `sessionId` 取 camelCase，而 `AssetRow` 是 snake_case，导致「按会话」筛选恒空。
2. **参数坞 budget 恒 0**：`scope.get("budget").as_i64()` 对 JSON 对象永远返回 None；改为 `scope["budget"]["budgetMs"]`。
4. **`scope/update` 会冲掉未提交的预算**：端点缺省值原为硬编码 18_000，改为回退当前值。
4. **绕过审批的后门**：模型在改造 `industry/toolgen/submit` 时，把旧的「直接写草稿」逻辑保留成新端点 `industry/toolgen/legacy`，等于留了免审批写入通道，已删除（60 行）。
6. **`if`/`else` 分支类型不一致**：资产编辑按钮两分支一个 `Stateful<Div>` 一个 `Div`，编译期拦下并修正。

### 8.5 仍未闭环（下一轮的输入）

1. **命令面板**：`FR-SHELL-13` 仍缺来源标注、上下键选择、动作前置条件提示。
1. **阶段推进策略**：`FR-IND-38` 的推进规则需产品确认；确认后只需改 `industry::stage_advance` 一处。
2. **系统性缺口的剩余部分**（§7.4 第 3、5、6 项）：`_apiarist/mcp/*` 与 `asset/list` 的 query 无视图调用点；`sessionManifest` 设置项仍无人使用；混沌注入 2/11 种；`FR-IND-28` 试跑仍不是提交前置。
4. **PARTIAL 的 84 条**：其中 30 条属于「内核有、视图半接」，建议下一轮按「视图调用点缺失」批量扫描，而不是再按 FR 逐条核。

---

## 9. 第四轮：补「内核有端点、视图无入口」的断头（2026-12-01，在 `eb6a7ef` 之上）

> 第三轮把 14 条 `MISSING` 清空后，换个角度扫描：**内核有端点、视图从不调用**。
> 用 `scripts/fix-unwired-orchestrator.py` 第 4 轮 15 张卡（D1–D15）委托本地模型落地，15/15 通过，
> `cargo check` 无错误、`cargo test` 核心 146 + 视图 37 全通过。

### 9.1 度量口径的转变

前几轮按 FR 逐条核，容易漏掉「FR 判 PARTIAL 但具体缺的是哪个按钮」。这一轮改成机械扫描：

1. 从 `endpoint.rs` 抽出全部方法名（122 个）；
2. 在 `apiarist-view/src` 里找字面量调用**与** `format!("前缀/{变量}")` 拼接调用；
3. 两者都没有 = 视图无入口。

初版扫描漏掉了拼接式调用（`asset/{action}`、`industry/{action}`、`orchestration/scope/{action}`），
把 24 个已接线的端点误报成断头。修正前缀提取后得到准确清单：**24 个真断头**，本轮清掉 11 个，剩 13 个（见 9.4）。

### 9.2 本轮补上的 15 个入口

| # | 能力 | 端点 | 落点 |
|---|---|---|---|
| D1 | 知识页新建需求规格 | `knowledge/spec/create` | Spec 页签工具栏「新建需求」+ 输入框；创建后自动刷新并选中 |
| D2 | 知识页新建源文档 | `knowledge/source/create` | 源文档区「新建源文档」+ 名称/正文；项目归属由内核按需求推导 |
| D3 | 知识页新建知识卡 | `knowledge/card/create` | 卡片区「新建知识卡」；固定 `status=draft` |
| D4 | 编排页新建定时 | `orchestration/schedule/create` | 定时区「新建定时」+ 名称/flow/cron/产出；packId 取自当前项目绑定的行业包 |
| D5 | 定时编辑状态与方法 | `orchestration/schedule/update` | `start_edit_schedule` / `save_schedule` / `cancel_edit_schedule`；只提交非空字段 |
| D6 | 定时编辑入口与表单 | — | 行内「编辑」+ 展开表单；`specs` 数组 3→4 |
| D7 | 审计链完整性验证 | `audit/verify` | 审计页「验证链」：先 `audit/export` 取全量事件，再带 `alert=true` 校验；断裂自动开收件箱项 |
| D8 | 内核优雅停机 | `kernel/shutdown` | 内核浮层「优雅停机」，二次确认后变「确认停机」 |
| D9 | 项目重命名/归档状态 | `project/rename` / `project/archive` | `start_rename_project` / `rename_project` / `request_archive_project` |
| D10 | 项目卡挂操作入口 | — | 项目卡「重命名」「归档申请」+ 行内改名表单 |
| D11 | 命令面板来源标注 | — | `PaletteItem.source` + `PaletteItem::builtin()`，渲染右侧显示来源 |
| D12 | 命令面板上下键与回车 | — | `↓/↑` 循环选择、`Enter` 执行选中项 |
| D13 | 检查工具页沙箱预检 | `sandbox/status` | toolgen 区状态条：OS / 是否启用 / 可用机制数 / note +「检查沙箱」 |
| D14 | 资产页登记本地文件 | `asset/register` | 资产页「登记文件」+ 路径/用途；kind 由内核按后缀推断 |
| D15 | 需求链路新增需求条目 | `chain/requirement/add` | 链路页「新增需求条目」+ key/标题/验收标准 |
| D16 | 命令面板并入 Skill/插件命令 | — | `palette_items()` 把 `cap_contributions["commands"]` 合成条目，来源显示 `Skill · 能力id` / `插件 · 能力id`；点击只提示 `/slug` 触发方式（内核无 `command/invoke`，不做假执行） |

### 9.3 对应的 FR 变化

**升为 FACT**：

- **FR-SHELL-05**（优雅停机必须先落盘未提交事件，再停止调度）：此前视图只有「重新启动内核」，没有停止入口；现在内核浮层提供二次确认的优雅停机，落盘顺序由内核 `kernel/shutdown` 保证。
- **FR-ORCH-21**（cron 非法时不得保存；必须给出示例）：新建定时表单的 cron 占位符给出 `0 9 * * 1-5` 示例，非法 cron 由内核拒绝并把错误原样写进状态栏。
- **FR-SHELL-12**（命令必须能到达所有一级视图与关键动作；命令必须显示来源：内置/Skill/插件）：D11 加 `source` 字段与渲染，D12 补上下键循环与回车执行，D16 把 `cap_contributions["commands"]` 并入面板并标注 `Skill · 能力id` / `插件 · 能力id`。三类来源齐全；贡献命令因内核没有 `command/invoke` 端点而只做提示，不伪造执行。

**仍为 PARTIAL（本轮改善但未闭环）**：

- **FR-IND-28**（沙箱试跑是必要条件；未通过不得批准）：现在能看见沙箱是否可用，但没有把「试跑通过」变成「提交批准」的前置条件——`OPEN-07` 明确沙箱实现与批准界面待单独设计。

其余 11 项属**能力补齐**，没有对应的 FR 状态跃迁（对应的 FR 原本就因别的原因判 PARTIAL）。

### 9.4 剩余 13 个「视图不调用」的端点

| 端点 | 处置 |
|---|---|
| `orchestration/task/{claim,create,heartbeat,resume,artifact,list}`、`orchestration/event/list`、`orchestration/schedule/tick`（8 个） | **设计如此**：由 worker 与调度器调用，视图走 `orchestration/state` 聚合读取，不应直连 |
| `project/delete` | **不做**：`FR-IND-32` 明确本期范围外（`OPEN`），原型也未提供入口 |
| `orchestration/task/verdict` | **不做 UI**：裁决入口若开放给人点，等于绕过 `FR-ORCH-26` 的证据门禁；保留给 CLI / agent |
| `chain/link` | 遗留：把需求条目关联到 8 段链路的具体引用，需要先定「人在界面上如何选段」的交互 |
| `inbox/add` | 遗留：手动造收件箱项，日常流程用不到，优先级最低 |
| `capability/register` | 遗留：视图已改走 `capability/update`；`register` 留给首次注册 |

### 9.5 仍未闭环

1. **阶段推进策略**（`FR-IND-38`）：仍未获产品确认。
2. **混沌注入 2/11 种**（`FR-ORCH-23/24`）：需要真实故障注入，不是接线问题。
3. ~~**知识卡新建的默认快照**~~：**已核实为误判**——`load_kn_spec`（`main.rs:3896`）在加载需求时就把 `kn_selected_snapshot` 回退到 `status == "locked"` 的快照（`or_else` 到列表首项），所以只要打开过该需求，新建卡片就有默认快照，不需要额外改动。
4. **PARTIAL 的 80 余条**：多为「内核有、视图半接」，下一轮可继续用 9.1 的扫描口径，但要扩展到「视图里有字段、没渲染」这一类。
