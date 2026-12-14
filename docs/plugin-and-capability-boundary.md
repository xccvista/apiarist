# 插件与能力边界：完整思路

> **边界设计参考**。已裁定部分参见 [ADR 0015](decisions/0015-plugin-boundary-and-terminal.md)，项目覆盖和 Spec 模板按 V2-11 / V2-12 待决。 见[文档地图](README.md)。

日期：2026-11-22 · 状态：**代理设计稿（`DESIGN`）**，供用户裁定；本文**不新增任何 `USER` 裁定**，所有边界建议标 `DESIGN`，所有待裁定项标 `OPEN`，未实测项标 `UNKNOWN`。标记体系见 [README](../README.md) 状态纪律表，证据等级见 [evidence.md](research/evidence.md)。

> **读法警告**：项目曾因把代理建议误写为用户裁定、把不存在的本机仓库写成 `FACT` 而做过全库清除（[ADR 0002](decisions/0002-host-and-protocol.md) 路线演进与幻觉更正）。本文严格区分：已落地能力（带实机证据链接）、已裁定边界（带 ADR 链接）、代理建议（标 `DESIGN`）、待你裁定（标 `OPEN`）。**任何一行不得脱离标记单独引用。**

关联：[product.md](product.md) · [architecture.md](architecture.md) · [blueprint.md](blueprint.md) · [ADR 0002](decisions/0002-host-and-protocol.md) · [ADR 0004](decisions/0004-session-workspace-and-asset-governance.md) · [ADR 0010](decisions/0010-mcp-client-integration.md) · [标准体系收敛](research/agent-standards-closure.md) · [UI 融合升级说明](design/UI融合升级说明-LoopForge.md)

---

## 0. 一句话结论

**apiarist 应该做成"受控宿主 + 两级插件"，但插件化的是"业务可变层"，不是"内核权威层"。** 已落地的 MCP client 是可插拔能力的第一步样板；接下来该做的是把"视图、规则、适配器"开放成插件，而把"状态、权限、写仲裁、审计"永久钉死在内核。

---

## 1. 事实基线（先界定"事实"再谈"边界"）

### 1.1 已落地（`FACT`，带实机证据）

| 能力 | 状态 | 证据 |
|---|---|---|
| 会话 / 会话管理 / 模型管理 / OpenAI 兼容上下文 | 已实现并实机跑通 | [V0 证据包](research/probes/2026-11-09-v0/INDEX.md) |
| GPUI Kit 原生视图；视图↔内核 Job Object 绑定 | 已实现，37/37 断言 | [ADR 0007](decisions/0007-view-kernel-lifecycle.md) |
| 会话工作目录绑定 + 6 个模型工具 + 分级授权记忆 | 已实现，29/29 断言 | [ADR 0006](decisions/0006-agent-tools-and-permission.md) |
| 工具调用契约档位（generic / qwen3_strata） | 已实现，25/25 断言 | [ADR 0008](decisions/0008-tool-call-profile-strata.md) |
| 消息复制（整条 + 选区） | 已实现，22/22 断言 | [ADR 0009](decisions/0009-view-copy-and-selection-copy.md) |
| **MCP client（dual-era、stdio、前缀化工具注入、单工具授权记忆）** | **已实现，28/28 断言** | [ADR 0010](decisions/0010-mcp-client-integration.md) |

> **对"哪些已经有 MCP 了"的直接回答**：工具接入这一层**已经做完**，`rmcp 3.9.0` 已接进工具循环，`[[mcp]]` 白名单、schema 归一化、按 `<server>__<tool>` 授权记忆都已落地。任何插件方案都**不得重造工具接入层**，只能在它之上加"策略与视图"的插件化。

### 1.2 已裁定但未实现（`USER` 裁定 + 实现状态 `UNKNOWN`）

| 裁定 | 状态 |
|---|---|
| 资产治理：冷归档、写意图仲裁、软删除回收区、结构化审计、配额（[ADR 0004](decisions/0004-session-workspace-and-asset-governance.md)） | **大部分已实现**（schema v13）：冷归档 / 软删除 / 回收区 / 审计 / 文件级写意图仲裁；配额与 lease 数值仍 `OPEN` |
| OS 级沙箱启用（U9 / ADR 0003 D5） | 机制与默认档位仍 `OPEN`，**不得宣称隔离已生效** |
| 内核数据契约与唯一写入入口 | `OPEN`，需单独 ADR |
| 对外贡献 MCP 跨宿主通用性 | **明确不做**（product.md §5、ADR 0002） |

### 1.3 明确不做（产品非目标，`USER`）

- 软件开发生命周期治理：阶段门、角色授权矩阵、基线批准、独立 IV&V、评审轮次规则。
- 知识资格内核、文档治理、技能路由、**任务/步骤状态库及其数据权威约定**。
- MCP 跨宿主通用性作为版本主目标；第二套状态库；与 ACP 并行的领域协议。
- 浏览器 / WebView / Electron / Tauri / Wails；公网、多用户、账号体系；本机推理；fork 整棵 goose。
- 把治理责任交给模型自觉；在会话结束那一刻判定「删 / 留」。

> **这一节是插件化方案的硬边界**：LoopForge 的 SOP 阶段门、角色矩阵、RSI 改写流程**不能作为内核能力移植**，只能以"声明式业务模板"形态进入插件层，且不得取得状态权威。

### 1.4 外部事实（供借鉴，非 apiarist 能力）

- **Zed 插件架构**（官方开发文档 / 仓库一手，`FACT/A`）：`extension.toml` manifest + `schema_version`；程序部分编译到 `wasm32-wasip2`，由 `wasmtime` + WASI 执行；`CapabilityGranter` 按 manifest 显式授予能力；提供 languages / themes / debuggers / snippets / MCP servers。关键机制：**`SUPPRESSED_EXTENSIONS`——插件成熟后被收编进核心**，说明 Zed 的"核心 vs 插件"边界是动态的。
- **Agent 标准体系五种成色**（[收敛闭合](research/agent-standards-closure.md) §1.1，`FACT/A`）：正式规范（MCP `2026-07-28`、A2A `v1.0.0`、ACP 协议版本 1、AG-UI、RFC 5545/3339…）；指导性技术文件（GB/Z 185.1~185.7—2026）；行业约定（AGENTS.md、Agent Skills、OpenAI-compatible）；厂商私有契约（各家 tool calling、vLLM L1–L4）；明确无标准（跨厂商定时调度、兼容认证、统一 function calling）。
- **安全强制点必须在宿主侧**（[收敛闭合](research/agent-standards-closure.md) §1.1 第 3 条，`FACT/A`）：MCP 官方规范只给 `SHOULD` 级人工介入，且明确 "The protocol does not require this"（pin tool definitions）。

---

## 2. 边界四象限（`DESIGN`）

> 判据一句话：**能被安全外移的，是无状态、可重入、不持权限的能力；凡是回答"写哪个会话、谁批准、删还是留"的，必须留内核。**

### 2.1 象限 A — 非 apiarist 必须具备（内核权威层，不可插拔）

| 能力 | 依据 | 外移后果 |
|---|---|---|
| 单一状态库与唯一写入入口 | [architecture.md](architecture.md) §3 | 状态权威碎裂，违反"内核唯一有状态方" |
| 会话状态、轮次、批准有效性 | ADR 0006 / blueprint K 系列 | 批准可重放、轮次不可取消 |
| root set、time-of-use 复检、写意图仲裁 | [security.md](security.md) §2 / ADR 0004 | 写面失守，跨会话禁写成空话 |
| 会话工作区分配与改绑 | ADR 0006（已落地） | 目录污染、并行冲突 |
| 资产生命周期的**执行**（迁移 / 升级 / 归档 / 回收 / 审计） | ADR 0004 | 删除不可回滚、改动不透明 |
| 模型出站与凭证注入 | [architecture.md](architecture.md) §2 | 视图或工具进程拿到 token |
| ACP 单通道 + `_apiarist/*` 领域端点分发 | ADR 0002 | 出现第二套状态机 |
| 权限判定（含 MCP 按 `<server>__<tool>` 记忆） | ADR 0010 M4 | 授权退化为全局放行 |

> **关键区分**：资产生命周期的"**规则**"（哪些文件保留、引用信号、归档期）可插拔；"**执行**"不可插拔。这是象限 A 与 B 的唯一交叉点，也是业务差异化的正确入口。

### 2.2 象限 B — 建议可插件化（`DESIGN`）

| 插件类型 | 形态 | 说明 |
|---|---|---|
| **视图模块** | 声明式 + 可选 WASM | 对应"内核定型、视图可换"；资产 / 归档 / 编排 / 链路做成可开关视图模块，不再平铺占一级导航 |
| **视图主题** | 纯声明式 | 对标 Zed theme extension；GPUI 样式数据，零代码 |
| **模型 provider 适配** | WASM | 首要目标 vLLM、其他私有协议以 goose 分层为参照（[收敛闭合](research/agent-standards-closure.md) §2）；**不复用源码**（O5 未裁定） |
| **检索源 / 白名单** | 声明式规则 | 受控检索代理的域名白名单、限长、剥离规则按业务切换 |
| **业务策略规则** | 声明式规则 | 资产保留 glob、引用信号集合、归档期、授权默认档位——"不同业务选不同插件"的主要载体 |
| **业务 SOP 模板** | 声明式模板 | 纯提示词/清单模板，**不得**成为任务/步骤状态库或阶段门（product.md §5） |
| MCP server 工具 | 已有协议 | 走 ADR 0010，**不重造** |

### 2.3 象限 C — 已有标准 / MCP 覆盖（不重复自研）

| 需求 | 现成方案 | apiarist 状态 |
|---|---|---|
| 工具接入 | MCP `2026-07-28` / `2025-11-25` | **已落地**（ADR 0010） |
| Client 协议 | ACP 协议版本 1 | 已自研实现（ADR 0002） |
| agent 间通信 | A2A `v1.0.0` | 未用；单用户本机场景暂无需求 |
| 事件流 schema | AG-UI 1.0 | 参考，不引入 |
| 定时表达 | RFC 5545 RRULE / RFC 3339 / cron 方言 | 调度触发层**无跨厂商标准**；是否做定时仍 `OPEN`（F4b） |
| provider 响应契约 | Open Responses dated releases | 首要目标 vLLM，须能力探测（[vLLM 专题](research/vllm-function-calling.md)） |
| 可观测 | OTel GenAI semconv（`development`） | 未用 |
| 插件形态参考 | Agent Skills（`SKILL.md` + progressive disclosure） | 行业约定，可作 manifest 设计参考 |

### 2.4 象限 D — 明确不做（即使有插件也不开放）

见 §1.3。特别是：**阶段门 / 角色矩阵 / RSI 自动改写流程 / 任务状态库 / 跨宿主 MCP 输出**。LoopForge 的这些能力属于团队 SOP 治理，与 apiarist"单用户本机个人工作台"定位冲突。

---

## 3. 怎么做：三层能力模型（`DESIGN`）

```
┌─────────────────────────────────────────────┐
│ 层 3 · 可插拔（插件）                        │
│   视图模块 / 主题 / provider / 检索源 /       │
│   业务规则 / SOP 模板 / MCP 工具（已有）      │
├─────────────────────────────────────────────┤
│ 层 2 · 受控扩展点（内核暴露的窄接口）          │
│   只读状态投影 / 工具注册 / 视图注册 /        │
│   策略钩子 / Host Function（逐个授予）        │
├─────────────────────────────────────────────┤
│ 层 1 · 内核权威底座（不可插拔）                │
│   会话状态 / 权限判定 / 写意图仲裁 /          │
│   审计 / 资产生命周期执行 / ACP 单通道        │
└─────────────────────────────────────────────┘
```

### 3.1 插件形态两级（`DESIGN`）

| 形态 | 适用 | 成本 | 安全 |
|---|---|---|---|
| **L0 声明式插件**（`plugin.toml`，纯规则数据） | 资产保留规则、引用信号、归档期、视图布局、主题、检索白名单、SOP 模板 | 极低：内核只解析数据，**不执行插件代码** | 最高：规则可校验、可拒绝越权 |
| **L1 WASM 插件**（wasmtime + WASI，manifest 授予能力） | 需真实逻辑的适配器：新 provider、检索源、复杂业务插件 | 高：需建宿主、能力授予、资源限制 | 受控：内存隔离 + Host Function + 资源上限 |

**建议顺序：先 L0，后 L1。** 声明式规则已能覆盖"不同业务选不同插件"的大部分诉求，且不需要先建沙箱宿主。L1 只有在确需第三方代码逻辑时才建——Zed 的实践中，多数扩展也不需要 Rust 代码。

### 3.2 manifest 草案（`DESIGN`，未定稿）

```toml
# plugin.toml — L0 声明式插件
schema_version = 1
id = "biz-quant"
name = "量化业务插件"
version = "0.1.0"

[capabilities]
views = ["assets", "archive", "lineage"]   # 声明要注册的视图模块
policy = "policy.toml"                      # 业务规则数据文件

# policy.toml — 纯数据，内核解释执行
[asset]
retain_glob = ["*.sql", "*.ipynb", "*.parquet"]
reference_signals = ["notebook_ref", "test_call"]
archive_after_days = 7

[auth]
default_mode = "ask"        # 不得高于内核允许的最大档位
```

> 越权规则（如 `default_mode = "auto"` 超出内核档位、保留规则试图写其他会话目录）由内核**拒绝加载**并记审计。
>
> 注：上文 `[capabilities].views` 是早期草案；已落地的登记形态是 `views[]` 对象数组，字段以 §3.2.1 为准。

### 3.2.1 视图描述契约 v1（`FACT`）

插件视图只做**只读、声明式**展示，不执行代码、不新增一级导航。登记（`capability/register`）、装配（`capability/contributions`）与原生视图渲染共用同一份契约：

| 字段 | 必填 | 类型 | 约束 | 语义 |
|---|---|---|---|---|
| `slot` | 是 | string | 必须属于四类稳定插槽 | 挂载位置 |
| `view` | 是 | string | `^[a-z0-9][a-z0-9-_]*$`，槽内唯一 | 插槽内标识 |
| `title` | 否 | string | 空值回退为 `view` | 卡片标题 |
| `content` | 否 | string | ≤4000 字符，纯文本 | 只读正文 |
| `items` | 否 | string[] | ≤20 条，单条 ≤200 字符 | 只读条目 |

稳定插槽（ADR 0015 D2）：`session-sidebar`、`inspector`、`asset-preview`、`governance-drawer`。

- **安全边界**：不接受 HTML / 样式 / 脚本 / WASM / 外部资源引用；视图只渲染纯文本，`content` 与 `items` 之外的字段一律忽略。
- **校验时机**：登记时拒绝越界声明；装配时再次防御并记入 `problems`；视图侧反序列化失败的帧视为无贡献，不阻断页面。
- **生命周期**：内核 `Ready` 时装配一次，能力启停后刷新；停用后下一次渲染即消失（FR-CAP-03）。
- **非目标**：自定义一级导航、可点击动作、事件回调、富文本布局。需要交互的能力应走命令贡献点或后续 L1 WASM 宿主，而不是扩展视图契约。

### 3.2.2 命令描述契约 v2（`FACT`）

插件命令与会话命令共用 `commands[]` 声明，执行入口是会话输入框的 `/slug`（内核 `session/prompt` 路径）。

| 字段 | 必填 | 类型 | 约束 | 语义 |
|---|---|---|---|---|
| `slug` | 是 | string | `^[a-z0-9][a-z0-9-_]*$` | 命令名，输入为 `/slug` |
| `title` | 是 | string | 非空 | 展示名 |
| `description` | 否 | string | 纯文本 | 说明 |
| `risk` | 否 | `low` / `medium` / `high`，默认 `medium` | 仅展示与排序，不等于授权 | 风险档 |
| `prompt` | 否 | string | ≤4000 字符，纯文本 | 插件命令的执行说明，注入本轮 system |
| `effect` | 否 | `none` / `write-intent` / `workflow-action`，默认 `none` | 只描述意图，不携带可执行代码 | 命令影响类型 |
| `write` | 视 `effect` | object | `effect = write-intent` 时必填 | 写意图声明 |
| `write.path` | 是（当 `write` 存在） | string | 工作目录内相对路径，≤512 字符；拒绝绝对路径 / 盘符 / `..` / 控制字符 | 目标路径 |
| `write.purpose` | 否 | string | ≤200 字符 | 用途说明 |
| `workflow` | 视 `effect` | object | `effect = workflow-action` 时必填 | 编排动作声明 |
| `workflow.title` | 是（当 `workflow` 存在） | string | 非空，≤200 字符 | 编排 / 首任务标题 |
| `workflow.mode` | 否 | `fanout` / `pipeline` / `copilot` / `custom`，默认 `fanout` | 与编排接口一致 | 编排模式 |
| `workflow.maxTasks` | 否 | integer 1–5，默认 3 | 与编排接口一致 | 子任务上限 |

Skill 命令不声明 `prompt`：激活阶段读取 `SKILL.md` 正文作为执行说明（FR-CAP-05）；Skill 命令固定 `effect = none`。

- **优先级**：内置命令（`/help`、`/new`、`/workspace`、`/compact`、`/clear`、`/model`、`/temperature`、`/effort`、`/mcp`）优先；与内置同名时内置胜出。
- **执行语义**：命中贡献点后先校验能力仍启用 → 记 `capability.command` 审计并累加激活计数 → **执行声明的 effect** → 把 `SKILL.md` 或 `prompt` 作为本轮 system 指令注入（effect 的内核动作摘要会追加在指令末尾）。用户在会话里看到的与落库的仍是原始 `/slug 参数`。
- **`effect = write-intent`**：按 `write.path` 在会话工作目录内登记写意图，复用 `claim_write_intent`；冲突返回持有者与队列位置并拒绝本次执行，不静默覆盖；成功后写 `capability.effect.write_intent` 审计。
- **`effect = workflow-action`**：在会话所属项目创建编排 Scope 与首个 Task（`source = session`），写 `capability.effect.workflow_action` 审计；会话未绑定项目或项目已归档时拒绝。
- **声明 ≠ 授权**：`effect` 只决定走哪条内核既有能力，仍按会话、路径、项目与破坏性逐次裁决；不新增权限层，也不执行插件代码。
- **校验时机**：登记时整体拒绝非法声明；装配时再次防御，单条非法声明跳过并记入 `problems`；停用后命令与 effect 一并失效（FR-CAP-03）。
- **无执行体**：已装配但 Skill 缺 `SKILL.md` 或插件缺 `prompt` 时，明确返回「未执行」；若 effect 已产生内核动作，回显动作摘要而不伪装完整执行。
- **未知命令**：`/x` 不属于内置或贡献点时，仍走原有帮助提示。
- **非目标**：执行 shell / 脚本 / WASM、命令自定义 UI、绕过工具与授权边界。命令只是「声明式指令入口」，写操作仍走写意图与授权。

### 3.3 插件生命周期（`DESIGN`，借鉴 Zed）

- **发现 / 安装**：从本地插件目录读取 manifest，按 `schema_version` 校验；`schema_version` 不兼容直接拒绝（Zed 同类机制）。
- **激活**：按需惰性加载——打开某视图时加载该视图模块，触发某策略时加载规则，避免启动即全量加载。
- **更新**：工具/规则定义变更 → 撤销该插件的会话级授权（对齐 ADR 0010 M5 的 pin 快照机制）。
- **收编 / 移除**：借鉴 Zed `SUPPRESSED_EXTENSIONS`——某插件能力成熟后收编进内核，插件标为内置并停止独立加载；反之内核能力是否允许被插件覆盖，需逐项裁定（`OPEN`）。

### 3.4 安全不变量（`DESIGN`，比 Zed 更严）

Zed 插件基本只读文件；apiarist 的工具要**写**文件，因此：

1. 插件**不得**直接获得写句柄，只能提交"写意图"，由内核按 ADR 0004 仲裁并执行。
2. 插件**不得**持有会话状态，状态只读投影走快照 + 事件游标。
3. 插件**不得**自行出网，出网统一收敛到 L1 受控检索代理（architecture.md §2）。
4. 插件**不得**绕过 time-of-use 复检；授权回答"要不要问"，不是"进程能做什么"（ADR 0010 §4 纪律）。
5. `description` / `annotations` 等外部文本一律视为不可信，不参与信任判定（ADR 0010 §3）。
6. L1 WASM 插件必须有 CPU / 内存上限，资源耗尽即终止（Zed wasmtime 同类配置）。

---

## 4. 事实与边界对照：为什么这样切

| 关切 | 抽成 MCP/插件的后果（不采纳） | 留在内核 / 分层插件的后果（采纳） |
|---|---|---|
| "资产太多显得臃肿" | 资产状态外移 → 唯一写入入口被打破，与 ADR 0004 冲突 | 视图模块可开关，内核能力不删，默认只显示必要入口 |
| "归档要按业务不同" | 归档执行外移 → 软删除/回收/审计不可控，可能误删成果 | 归档**规则**做 L0 插件，执行仍内核，默认全留不删 |
| "编排/链路要通用" | SOP 阶段门外移 → 触碰 product.md 非目标 | 编排/链路做成视图模块或横切透镜，无状态权威 |
| "方便多厂商 agent 公用" | 把内核能力做成 MCP server 输出 → 违反 ADR 0002 / product.md §5 | 做 MCP **client** 接入别人工具（已落地），内核能力不输出 |
| "不同业务不同插件" | 整棵内核按业务 fork → 状态库分裂、维护灾难 | 同一内核 + 不同声明式规则插件，规则可校验可拒绝 |

---

## 5. 分阶段路线（`DESIGN` 建议，非计划）

| 阶段 | 内容 | 前置条件 | 风险 |
|---|---|---|---|
| **P0** 声明式规则插件 | `plugin.toml` / `policy.toml` 规则文件；资产策略钩子；视图模块可开关（治理视图收进抽屉） | 无新增依赖 | 规则语言设计需克制，避免变成脚本引擎 |
| **P1** 视图模块化落地 | 把 9 个视图收敛为"会话主视图 + 治理抽屉 + 透镜"，插件可注册视图 | P0 | 与 GPUI 视图框架的模块边界需实测（G1–G6 未闭环） |
| **P2** WASM 适配器插件 | wasmtime 宿主、manifest 能力授予、资源上限；provider / 检索源插件 | 确有三方插件需求；ADR 0003 参考边界复核 | 宿主复杂度与内存占用，与"低占用"目标冲突风险 |
| **P3** 收编与生态机制 | 内置/外部插件收编、schema 版本治理、来源与完整性校验 | P2 | 生态治理超出单用户本机定位，可能不必要 |

> **不建议**在 OS 级沙箱机制（`OPEN`）和数据契约 ADR（`OPEN`）落地前启动 P2——插件宿主会放大这两个未决问题的爆炸半径。

---

## 6. 待裁定（已裁定，见 [ADR 0015](decisions/0015-plugin-boundary-and-terminal.md)）

> 2026-11-25：P1–P7 已由用户采纳建议并写入 [ADR 0015](decisions/0015-plugin-boundary-and-terminal.md)。下表保留原始问题与影响，作为追溯；结论以 ADR 0015 为准。

| # | 待裁定 | 影响 |
|---|---|---|
| P1 | 是否采纳"内核权威不可插拔 / 业务可变层插件化"这条总边界 | 决定后续所有工作方向 |
| P2 | 视图模块化的粒度：抽屉式收敛 vs 保留平铺入口 | 决定 UI 改造范围 |
| P3 | 是否启动 L0 声明式插件（先做资产策略钩子） | P0 范围 |
| P4 | 是否以及何时启动 L1 WASM 插件宿主 | P2 范围，与低占用目标权衡 |
| P5 | 内核能力是否允许被插件覆盖（Zed `SUPPRESSED` 的反向） | 安全模型 |
| P6 | 是否把"交付链路"做成独立视图还是横切透镜 | 与上一轮 UI 改造相关 |
| P7 | F4b 是否做定时/调度；O5 是否允许复用 goose 源码 | 既有遗留裁定项，本方案不碰 |

## 7. `UNKNOWN`（未实测，不得写成能力）

- Zed 插件 `schema_version` 与能力授予的具体字段约束：本文只确认机制存在，未逐字段回读 manifest schema。
- GPUI Kit 动态视图模块化的可行性与内存表现：G1–G6 验证未闭环，不能假设可热插拔。
- 声明式规则语言表达力是否足够覆盖真实业务差异：需 P0 用真实业务样例验证。
- WASM 插件宿主在目标 Windows 的构建链与资源开销：未实测。
- 外部标准（A2A / AG-UI / OTel）是否在本机场景有实际需求：未评估，不预设需要。

---

## 8. 与既有裁定的兼容性检查

| 既有裁定 | 本方案是否冲突 | 说明 |
|---|---|---|
| ADR 0002 宿主与协议 | 不冲突 | 保持 ACP 单通道；MCP 仅 client 接入，不输出跨宿主 |
| ADR 0004 资产治理 | 不冲突 | 规则可插，执行不可插；默认全留不删保持 |
| ADR 0006 工具与授权 | 不冲突 | 插件不绕过既有授权门 |
| ADR 0010 MCP client | 不冲突 | 直接复用，不重造工具接入 |
| product.md §5 非目标 | 不冲突 | SOP 模板仅声明式，无状态权威、无阶段门 |
| "内核定型，视图可换" | 强化 | 视图模块化正是这条裁定的落地 |

---

## 9. 关联

[README 状态纪律](../README.md) · [产品边界](product.md) · [架构基线](architecture.md) · [功能蓝图](blueprint.md) · [安全](security.md) · [标准体系收敛](research/agent-standards-closure.md) · [MCP 接入研究](research/mcp-integration.md) · [UI 融合升级说明](design/UI融合升级说明-LoopForge.md) · ADR [0002](decisions/0002-host-and-protocol.md) / [0004](decisions/0004-session-workspace-and-asset-governance.md) / [0006](decisions/0006-agent-tools-and-permission.md) / [0010](decisions/0010-mcp-client-integration.md)
