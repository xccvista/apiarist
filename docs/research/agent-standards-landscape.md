# Agent 功能开发的标准体系调研

日期：2026-11-08 · 状态：外部一手事实 `FACT/A` + 二手材料 `B`（不作结论）+ 适用性建议 `DESIGN` + `UNKNOWN`。  
标记体系见 [README](../../README.md)，证据等级定义见 [evidence.md](evidence.md)。

> **范围与方法**：本轮只做外部标准/规范的检索与核实，检索截止 2026-11-08。优先抓规范正文、官方博客与官方帮助中心；中文技术博客、百科、行业分析一律降为 `B` 级，只用于提示线索，**不作结论、不写进能力判断**。  
> **本轮未改动任何既有文档**：README、evidence.md、ADR 0002/0003/0004、architecture.md、security.md 均未被本轮修改。工作区中 `README.md` 现存的未提交改动来自更早的 goose 能力对照与实机证据登记（`git diff` 可回读），与本轮无关。第 7 节列出可升级项，等用户示下。  
> **未新增 `USER` 裁定，未改动既有 `DESIGN`**。第 7 节仅为代理建议。
>
> ⚠️ **后续更正（2026-11-08 第二轮）**：UNKNOWN 追查发现本文 3.1、3.3、3.4、4.3、4.4、5.2、6.4 等处存在事实性偏差或需补充（共 8 条），详见 [UNKNOWN 追查与更正](agent-standards-unknown-followup.md) 第 2 节。本文正文暂按原文保留以便审计，**引用结论时请以追查报告为准**；是否回填由用户裁定。
>
> ⚠️ **后续补充（2026-11-09 第三轮）**：vLLM 专题调研发现本文第 5 节「模型只产调用、应用执行并回传结果」的共同底座表述需按路径分层 —— vLLM 在 Responses API + `--tool-server` / `type: "mcp"` 路径下由**推理服务端作为 MCP client 执行工具**（新增更正编号 **X9**）；第 9 节 C1 / C4 亦有新进展。详见 [vLLM function calling 专题](vllm-function-calling.md) 第 4、5 节。本文正文仍按原文保留以便审计，是否回填由用户裁定。
>
> ✅ **系列收敛闭合（2026-11-09 第四轮）**：本系列四轮的**最终引用基准为 [收敛闭合与 provider 支撑裁定](agent-standards-closure.md)**。第四轮换源复核新增更正 **X10–X14**，其中 **X10 推翻本文 3.2「该页未出现 DPoP → UNKNOWN」**（生态内确有 DPoP 实验扩展与 SDK 实现）、**X11 推翻第二轮 D2「官方页面无 certification 字样」**（LF 提供 MCPA 个人技能认证）；C1 逐字 docstring 已完全收口。本文第 9 节全部 UNKNOWN 已在闭合报告第 5 节归入 T1–T5 终局分类。本文正文仍按原文保留以便审计，是否回填由用户裁定。



---

## 1. 结论先行

用户看到的说法**基本成立，但三类例子的「标准成色」完全不同**，且其中一类是常见误读：

| 用户的例子   | 实际对应层          | 标准成色                                      | 一句话结论                                                                                    |
| ------- | -------------- | ----------------------------------------- | ---------------------------------------------------------------------------------------- |
| MCP     | 工具 / 上下文接入协议   | **正式规范**：有版本号、有 normative 关键字、有弃用策略、有中立治理 | 当前权威版本是 **2026-07-28**，不是 2025-11-25；已做无状态化重构                                            |
| 定时任务    | 调度 / 触发层       | **没有跨厂商的 agent 调度协议标准**                   | 只有「时间表达标准」（cron、RFC 5545 RRULE、RFC 3339）+ 各家平台私有实现；协议里的 `Tasks` 是**异步长任务**，不是定时          |
| 模型商工具调用 | 模型 ↔ 应用 API 契约 | **厂商私有契约 + 事实标准 + 刚出现的开放规范**              | 三家字段互不相同；共同底座是 JSON Schema 与「模型只产调用、应用执行」；2026-10-22 起有 AAIF 托管的 **Open Responses** 试图统一 |

**三个最容易混淆的点（`FACT/A`）**：

1. **MCP Tasks ≠ 定时任务**。它是 Beta 扩展 `io.modelcontextprotocol/tasks`，解决「调用耗时长 → 返回耐久句柄、轮询、中途要输入、断线可续」，规范正文没有任何 cron / 周期 / 延迟触发概念。
2. **A2A Task ≠ 定时任务**。A2A v1.0 的 `Task` 是跨 agent 委派的状态机，含 polling / streaming / webhook 三种更新交付方式；规范正文未定义 scheduling / cron。
3. **MCP ≠ function calling**。MCP 规定「host/client 怎么发现并调用一个工具服务」；function calling 规定「模型怎么输出一个工具调用请求」。两者在不同层，模型商现在把 MCP 作为 `tools` 里的一种工具类型直接接入，因此看起来像一层，实则不是。

**全景**：这套标准不是一张平铺的清单，而是 **L0–L7 共八层的分层栈**（治理与可观测已收在 L7，不另立第三类）。第 2 节给分层表，第 3–6 节按层给一手证据，第 4 节专门处理「定时任务」纠偏。

---

## 2. 分层全景（分层框架为代理 `DESIGN`；表内条目为 `FACT/A`，除标注）

| 层                  | 解决什么                        | 代表标准 / 契约                                                                                                                              | 治理 / 状态                                                        |
| ------------------ | --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| L0 基础协议            | 消息、Schema、传输、授权、时间          | JSON-RPC 2.0、JSON Schema 2020-12、HTTP / SSE、OAuth 2.1 draft-13 + RFC 8414 / 8707 / 9728 / 9207、RFC 3339                                | IETF / W3C 既有标准                                                |
| L1 模型 ↔ 应用         | 模型如何声明工具、产出调用、回传结果          | OpenAI Chat Completions / Responses API、Anthropic Messages `tool_use`、Gemini Interactions / `generateContent`；**Open Responses**（统一尝试） | 前三者厂商私有；OpenAI-compatible 是 `B` 级事实标准；Open Responses 由 AAIF 托管 |
| L2 工具 / 上下文接入      | host 如何发现并调用外部能力            | **MCP 2026-07-28** 核心 + 6 个官方扩展、MCP Registry、WebMCP（草案）                                                                                | AAIF；扩展分 Experimental / Beta / Stable                          |
| L3 agent ↔ agent   | 跨框架发现、委派、交换结果               | **A2A v1.0**                                                                                                                           | 2026-08-17 转入 AAIF；规范自有 TSC                                    |
| L4 agent ↔ 宿主 / UI | 编辑器与 agent、前端与 agent、会话内 UI | **ACP v1**、AG-UI、MCP Apps（`io.modelcontextprotocol/ui`）                                                                                | ACP 官方现行仍为 v1；AG-UI 维护者页面未明示                                   |
| L5 指令 / 知识资产       | 项目约定与可复用专长                  | **AGENTS.md**、**Agent Skills（SKILL.md）**、Skills over MCP                                                                               | AGENTS.md / Agent Skills 均在 AAIF                               |
| L6 调度 / 触发         | 何时再跑一次                      | cron（5-field）、**RFC 5545 RRULE**、RFC 3339、CloudEvents（事件信封）；ChatGPT / Claude Code 定时任务                                                 | **无跨厂商 agent 调度协议标准**                                          |
| L7 安全 / 治理 / 可观测   | 授权边界、审计、追踪、国标               | MCP Authorization + Security Best Practices、AAIF 工作组、**GB/Z 185.1~185.7—2026**                                                         | MCP 的授权是 `OPTIONAL`；国标为**指导性技术文件**                             |

> 这张表是**分类框架**（代理 `DESIGN`），不是任何官方组织发布的标准栈。官方唯一明确宣称「同一栈」的是 AAIF，其表述见第 6.4 节。

---

## 3. MCP：目前最完整、也最容易用过时信息的一层

### 3.1 版本线与现行版本（`FACT/A`）

| 版本             | 关键事实                                                                                                                                                                                              | 来源                                                           |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| 2025-06-18     | 早期修订；作为 2025-11-25 changelog 的比较基线                                                                                                                                                                | `modelcontextprotocol.io/specification/2025-11-25/changelog` |
| 2025-11-25     | OIDC Discovery 1.0 发现、URL mode elicitation、sampling 支持 `tools`/`toolChoice`、Client ID Metadata Documents、**实验性 tasks（SEP-1686）**、**JSON Schema 2020-12 设为默认方言**、RFC 9728 对齐、正式治理结构 / 工作组 / SDK 分级 | 同上                                                           |
| **2026-07-28** | **现行权威版本**（`specification/latest` 指向该版；schema 权威为 `schema/2026-07-28/schema.ts`）                                                                                                                  | `modelcontextprotocol.io/specification/latest`               |

**2026-07-28 的九项 major changes（`FACT/A`，来自官方 changelog + raw mdx 双读一致）**：

1. 移除协议级 session 与 `Mcp-Session-Id`；`tools/list` 等列表不再随连接变化（SEP-2567）。
2. **无状态化**：移除 `initialize` / `notifications/initialized` 握手；每个请求在 `_meta` 自带 `io.modelcontextprotocol/protocolVersion`、`clientCapabilities`；建议带 `clientInfo` / `serverInfo`；版本不匹配返回 `UnsupportedProtocolVersionError`（SEP-2575）。
3. 新增 `server/discover`，servers **MUST** 实现，用于宣告版本、能力与身份。  
   |  |  |  
   | --- | --- |
4. 用 `subscriptions/listen` 取代 HTTP GET 与 `resources/subscribe|unsubscribe`。
5. 移除 `ping`、`logging/setLevel`、`notifications/roots/list_changed`；日志级别改为按请求 `_meta` 传递。
6. **实验性 tasks 移出核心**，成为官方扩展 `io.modelcontextprotocol/tasks`；`tasks/result` 阻塞式改为 `tasks/get` 轮询 + `tasks/update` 中途输入，移除 `tasks/list`（SEP-2663）。
7. 引入 **MRTR（Multi Round-Trip Requests）**：服务器返回 `resultType: "input_required"` + `inputRequests`，客户端带 `inputResponses` 重试原请求，取代 server-initiated 的 `roots/list`、`sampling/createMessage`、`elicitation/create`（SEP-2322）。
8. 所有结果 **MUST** 带 `resultType`（`complete` / `input_required`）；对旧版省略该字段的结果按 `complete` 处理。
9. 移除 SSE 可恢复性（`Last-Event-ID`）；断流必须重发新请求。

**Minor 里对工程最要紧的（`FACT/A`）**：`inputSchema` / `outputSchema` 放开到任意 JSON Schema 2020-12 关键字并加 `$ref` 解析要求；`tools/list` 等结果新增必填 `ttlMs` / `cacheScope`；`tools/list` 建议确定性顺序以命中 prompt cache；记录 OpenTelemetry trace context 在 `_meta` 的 `traceparent` / `tracestate` / `baggage` 约定；错误码分段（`-32020~-32099` 保留给规范）。

**Deprecated（`FACT/A`）**：Roots、Sampling、Logging 三个特性（建议分别迁到工具参数 / 直连模型商 API / stderr+OTel）；HTTP+SSE 传输；`includeContext` 的 `thisServer` / `allServers`；**RFC 7591 动态客户端注册**改为 Client ID Metadata Documents。新增 feature lifecycle 政策：**最少 12 个月弃用窗口** + 弃用特性登记表 + PR 化的 SEP 流程。

> ⚠️ 对 apiarist 的直接含义：网上大量中文教程、SDK README、以及本机 `reference/goose` 快照仍以 **2025-11-25** 为「latest」（`B` 级观察 + 上游 `Cargo.toml` 依赖 `rmcp 3.4.1` 属本地 `FACT/A` 但未核实其协议版本）。**引用时必须写清协议版本**，否则「MCP 是标准」这句话会指向两套不兼容的线格式（详见第 7 节第 2 条的版本裁定项）。

### 3.2 核心原语与扩展机制（`FACT/A`）

- 基础：JSON-RPC 2.0；三方角色 Host / Client / Server；`MUST`/`SHOULD` 按 BCP 14（RFC 2119 / 8174）解释。
- **Server 侧**：Resources、Prompts、Tools；**Client 侧**：Elicitation。附加能力：Configuration、进度、取消、错误。
- **扩展框架**：identifier 格式 `{vendor-prefix}/{extension-name}`，官方前缀 `io.modelcontextprotocol`；阶段 `Experimental → Beta → Stable`，`Stable` 与 core protocol revision 绑定、已发布修订不可变；**扩展默认关闭，需开发者在每一阶段显式 opt-in**；通过 `extensions` 能力字段协商，一方不支持时须优雅降级。
- **官方扩展清单（6 个，3 Stable + 3 Beta）**：OAuth Client Credentials、Enterprise-Managed Authorization、MCP Apps（Stable）；MCP Tasks（Beta，目标 Core）、Skills over MCP、MCP Server Cards（Beta）。
  - 注：官方 overview 页未逐项明示全部 identifier 与名称的映射；`io.modelcontextprotocol/tasks` 与 `io.modelcontextprotocol/ui` 有正文/示例依据，其余按前缀 + slug 推定，**推定的 identifier 标 `UNKNOWN`，不写成规范条文**。
- **Tools 原语（2026-07-28）**：`inputSchema` 是必填有效 JSON Schema（无 `$schema` 时默认 2020-12）；`outputSchema` 可选，一旦提供 server **MUST** 返回符合的结构化结果、client **SHOULD** 校验；`structuredContent` 可是任意 JSON 值，**与模型的 structured outputs 不是一回事**；工具级 `annotations` client **MUST** 视为不可信（除非来自可信 server）；错误分 Protocol Errors（JSON-RPC error）与 Tool Execution Errors（`isError: true`，**SHOULD** 交给模型自纠正）；规范 **SHOULD** 保留 human in the loop 以拒绝调用。
- **无状态状态句柄（非规范性设计指引，但对本项目的写入仲裁极重要）**：规范原文「The protocol has no concept of a state handle; from the wire's perspective a handle is an ordinary string in a tool result and an ordinary argument to subsequent tool calls」。指导要求：handle 是名称而非 capability，每次调用都要校验授权；未认证 server 的 handle 必然是 bearer token，需足够熵与有限生命周期；保持不透明；过期返回 tool execution error 让模型可恢复。

### 3.3 授权与安全（`FACT/A`）

- **Authorization 本身是 `OPTIONAL`**；STDIO 传输 `SHOULD NOT` 走该规范，改从环境取凭据。
- 若实现：OAuth **2.1 draft-13**；MCP server **MUST** 实现 RFC 9728 Protected Resource Metadata、client **MUST** 用它做 AS 发现；AS **MUST** 提供 RFC 8414 或 OIDC Discovery 之一、client **MUST** 两者都支持；client **MUST** 实现 **RFC 8707 Resource Indicators**，`resource` 同时出现在授权请求与 token 请求；`Authorization: Bearer` **MUST** 用于每次 HTTP 请求，token **MUST NOT** 进 query string；server **MUST** 校验 audience 且 **MUST NOT** 接受非签发给自己的 token；授权响应 `iss` 按 RFC 9207 校验（`SHOULD` 发送，未来版本预计升 `MUST`）。
- `Client ID Metadata Documents` 为 `SHOULD`；RFC 7591 DCR 已 deprecated 仅作兼容。**该页未出现 DPoP**，是否在授权扩展中定义 → `UNKNOWN`。
- **Security Best Practices 的硬要求**：confused deputy → proxy **MUST** 实现 per-client consent、`redirect_uri` exact match、`state` 单次使用；token passthrough → server **MUST NOT** 接受非签发给自己的 token；**state handle hijacking → 实现授权的 server `MUST` 校验所有入站请求，`MUST NOT` 把「持有 handle」当作身份认证**，应把 handle 在服务端绑定到已认证 user；授权 URL **MUST** 只允许 http/https（生产 `MUST` https），**MUST NOT** 用 shell 打开 URL。
- 规范 overview 明说：「MCP itself cannot enforce these security principles at the protocol level」；工具描述/注解应视为不可信。
- 该「Security Best Practices」页**未覆盖** prompt injection 与 tool description trust 的专门章节 → 本轮 `UNKNOWN`，不据此外推。

### 3.4 周边（`FACT/A` + `UNKNOWN`）

- **MCP Apps**（Stable 扩展）：工具声明 `_meta.ui.resourceUri` 指向 `ui://` 资源；host 在 **sandboxed iframe** 渲染 HTML；app 与 host 用 postMessage 上的 JSON-RPC 方言通信（`ui/initialize`、`tools/call` 等）；`_meta.ui.csp` / `permissions` 控制外域与权限；官方站列出 Claude、Claude Desktop、VS Code GitHub Copilot、Microsoft 365 Copilot、Goose、Postman 等支持。
- **MCP Registry**：`registry.modelcontextprotocol.io` 官方发现服务，页面自述「Built in the open by MCP contributors」；**`server.json` schema 与 discovery API 细节本轮未在页面正文取到** → `UNKNOWN`。
- **WebMCP**（`webmachinelearning/webmcp`）：`document.modelContext.registerTool()` / `getTools()` / `executeTool()`、`AbortSignal`、`toolchange`、Permissions Policy `allow="tools"`、origin 隔离、`exposedTo` / `fromOrigins`；2025-08-13 首发、2026-01-26 加入 initial spec draft；**页面未给出正式 W3C 阶段标签**，属提案 / 规范草案，很多问题仍 open。
- **OpenTelemetry GenAI semconv**：`opentelemetry.io/docs/specs/semconv/gen-ai/` 已明确 **Moved**，迁到 `github.com/open-telemetry/semantic-conventions-genai`；旧目录列出 `gen-ai-agent-spans`、`mcp`、`gen-ai-events`、`gen-ai-metrics` 等子页。**新仓库的具体条目与稳定性本轮未读** → `UNKNOWN`。

---

## 4. 「定时任务」：这一层到底有没有标准（重点纠偏）

### 4.1 结论（`FACT/A` + `DESIGN`）

> **截至 2026-11-08，未找到任何跨厂商、跨 agent 平台的「定时 / 周期调度」协议标准。** 这一层由两类东西拼成：① 通用的**时间表达 / 事件格式**标准；② 各平台的**私有调度实现**。中间缺一个「agent 平台之间如何交换调度意图」的协议。

已核实的「有标准」部分只在表达层：

| 名称                             | 性质                             | 一手结论                                                                                                                                                                                                                                                                                     | 等级        |
| ------------------------------ | ------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------- |
| **RFC 5545 / iCalendar RRULE** | IETF **Standards Track**       | §3.3.10 `RECUR` 值类型：`FREQ` 必需且只能一次；`UNTIL` 与 `COUNT` **MUST NOT** 同时出现；`BYxxx` 求值顺序为 BYMONTH→BYWEEKNO→BYYEARDAY→BYMONTHDAY→BYDAY→BYHOUR→BYMINUTE→BYSECOND→BYSETPOS；生成时 `FREQ` 必须排首位（向后兼容）；无效日期实例 **MUST** 忽略且不计入。`Obsoletes: RFC 2445`。RFC 7529 等 `Updated by` 关系来自索引元数据、非本次正文 → `B` 待复核 | `A`       |
| **RFC 3339**                   | IETF **Standards Track**       | ISO 8601 的 Internet profile / conformant subset，只管「某一瞬间的时间戳」；强制四位年份与 UTC 关系（`Z` / `±HH:MM`）；**不覆盖时间段与区间**；页面注明已被 **RFC 9557** 更新                                                                                                                                                         | `A`       |
| **cron（5-field）**              | 非 IETF RFC 的 de facto 语法       | Claude Code 官方文档明确 `CronCreate` 接受 standard 5-field cron，并在 DOM/DOW 同时受限时遵循 **standard vixie-cron semantics**；**不支持** `L` / `W` / `?` 与 `MON` / `JAN` 别名                                                                                                                                 | `A`（产品文档） |
| **CloudEvents**                | CNCF **Graduated**（2024-01-25） | 通用**事件信封 / 事件描述格式** + 协议/格式绑定 + CloudEvents SQL 过滤；**不是调度标准**，不定义排程、cron 或作业调度语义                                                                                                                                                                                                         | `A`       |


### 4.2 协议里的 `Task` 全部不是「定时」（`FACT/A`）

| 协议对象 | 真实语义 | 有无定时 |
|---|---|---|
| **MCP Tasks**（`io.modelcontextprotocol/tasks`，Beta 扩展，目标 Core） | 长耗时调用 → `resultType: "task"` 返回 `taskId` / `ttlMs` / `pollIntervalMs`；`tasks/get` 轮询、`tasks/update` 中途输入、`tasks/cancel` 协作式取消、可通过 `subscriptions/listen` 推 `notifications/tasks`；状态 `working` / `input_required` / `completed` / `failed` / `cancelled`；用途举例 CI 流水线、批处理、人工审批、包装外部 job ID、弱网 | **无** cron / 周期 / 延迟触发；句柄是耐久任务，不是定时器 |
| **A2A v1.0 `Task`** | 委派工作单元；状态 `submitted` / `working` / `completed` / `failed` / `canceled` / `rejected` / `input_required` / `auth_required`；`return_immediately` 决定阻塞与否；polling / streaming / push notifications 只是**更新交付方式**；`ListTasks.statusTimestampAfter` 只是过滤参数 | **规范正文未见 scheduling / cron**；只能说本页无证据，不能断言整个生态绝无扩展（`UNKNOWN`） |

### 4.3 平台私有实现（一手产品文档，`FACT/A`）

**ChatGPT Scheduled Tasks**（`help.openai.com/en/articles/10291617-scheduled-tasks-in-chatgpt`）：
- 一次性 / 周期 / 监控（检查变化、满足终止条件）/ **事件触发（webhook）** 三类；事件源 Gmail、Slack、GitHub，需连接应用并审阅 Trigger / Condition / Prompt。
- 活跃任务上限：Free/Go 3、Plus 5、Business/Edu 10、Pro/Enterprise 15；Free 周期任务至多每天一次且只有模糊时段，付费支持至多每小时与精确时间；事件任务合计 30 次/小时、720 次/天。
- 敏感动作需批准、任务会暂停等待；**页面不暴露 cron / RRULE 表达式**；明确「Codex uses separate automations」。

**Claude Code Scheduled Tasks**（`code.claude.com/docs/en/scheduled-tasks`）：
- 三档：Cloud（Anthropic 托管、跨重启、fresh clone）/ Desktop（本机、可访问本地文件）/ `/loop` 会话内（**session-scoped**）。
- `/loop` 固定间隔会被转成 cron；不写间隔则由 Claude 动态选 1 分钟~1 小时（self-paced，`ScheduleWakeup` / `Monitor`）。工具 `CronCreate` / `CronList` / `CronDelete`，8 字符 ID，单会话最多 50 个任务。
- 语义细节：按本地时区；recurring **7 天后自动过期**、最后一次触发后自删；有 **jitter**（`*/5` 提前 15 秒，其余最多迟到间隔的一半且 ≤30 分钟）；**no catch-up for missed fires**；`--resume` 只恢复未过期任务；`CLAUDE_CODE_DISABLE_CRON=1` 可整体禁用；特定场景落 `.claude/scheduled_tasks.json`。
- **文档没有 RRULE / iCalendar**；复发由 cron + recurrence flag + 7 天过期 + jitter 共同决定。

> 这两家都以「自然语言 / 表单 + 平台内部调度」为界面，**没有任何互操作接口**。跨平台的「同一条定时规则」目前只能靠人肉重配，或自己落到 OS 调度器（Windows 任务计划程序 / cron）——后者本轮未抓官方页 → `UNKNOWN`。

### 4.4 因此，「定时任务的标准」这句话该怎么改（`DESIGN`）

更准确的表述是三层，不要混用：
1. **时间规则的表达**：有标准（RFC 5545 RRULE、RFC 3339、cron 语法）。
2. **事件的封装**：有标准（CloudEvents），但它不负责「何时触发」。
3. **agent 平台的调度能力**：**无标准**，是产品功能；协议层的 `Tasks` 是异步执行，不是定时触发。

---

## 5. 模型服务商的工具调用契约

### 5.1 三家官方契约对照（全部 `FACT/A`）

| | OpenAI **Responses API** | OpenAI **Chat Completions** | Anthropic **Messages** | Gemini **Interactions API** |
|---|---|---|---|---|
| 工具声明 | 扁平 `{type:"function", name, description, parameters, strict}`；另有 `namespace` / `defer_loading` / `tool_search` | `{type:"function", function:{...}}` 嵌套（本轮官方页未展开字段表 → `UNKNOWN`） | `tools:[{name, description, input_schema}]` | `tools:[{type:"function", name, description, parameters}]` |
| 模型产出 | `response.output` 中 `type:"function_call"`，含 `call_id` / `name` / JSON 编码的 `arguments` | `message.tool_calls`（本轮未取官方字段表 → `UNKNOWN`） | `stop_reason:"tool_use"`，content block `tool_use{id,name,input}` | step `type:"function_call"`，含 `name` / `arguments` / `id` |
| 结果回传 | `function_call_output{call_id, output}`（通常是字符串；也可 image/file 数组） | `tool` message（未展开 → `UNKNOWN`） | `tool_result{tool_use_id, content}` | `function_result{name, call_id, result}`（`result` 为带 `type` 的内容块数组，可多模态） |
| 调用控制 | `tool_choice` auto / required / none / 指定函数 / `allowed_tools`；`parallel_tool_calls` | — | `tool_choice` auto + `disable_parallel_tool_use` | `tool_choice` auto / any / none / validated + `allowed_tools` |
| Schema 强度 | `strict:true` **MUST** 每个 object `additionalProperties:false`、所有 `properties` 都进 `required`、可选字段用 `null` type；Responses 省略 `strict` 会尝试规范化为 strict，Chat Completions **默认 non-strict** | 默认 non-strict | `strict:true`（Strict tool use） | 「**Only a subset of the OpenAPI schema is supported**」；`any` 模式把声明编译成约束解码状态机，会因状态数 / 分支 / 嵌套超限返回 `400 INVALID_ARGUMENT` |
| 工具规模建议 | 「Aim for fewer than 20 functions available at the start of a turn」；工具定义注入 system message，**计入上下文并按输入 token 计费** | — | 提供系统提示 token 计数表，工具定义计入输入 token | active set 建议 10–20 tools |
| 特殊约束 | 推理模型（GPT-5 / o4-mini）的 reasoning items **必须与 tool outputs 一起回传**；built-in tools 不能进并行 function-call batch；`tool_search` 仅 gpt-5.4+ 支持 | — | client tools（应用执行）与 server tools（Anthropic 执行：web_search / web_fetch / code_execution / tool_search / MCP connector）分开 | 流式下 `partial_arguments` 须聚合后再执行；`store=False` 时需每轮传完整历史 |

**共同底座（`FACT/A` 可回读）**：都用 JSON Schema（或 OpenAPI schema 子集）描述参数；**模型不执行函数，只产出调用**（Gemini 原文 "The model *doesn't* execute the function itself"）；应用执行后用 `*_id` 关联回传；支持单轮多调用 / 并行 / 多轮；工具定义都占上下文 token；执行、校验、安全、错误处理都在应用侧。

### 5.2 「事实标准」与统一尝试

- **OpenAI-compatible Chat Completions**：多家推理服务 / 网关 / SDK 兼容，是广泛引用的事实标准（`B` 级，来自行业文章与二手分析，**不作定量结论**）。注意 OpenAI 自身已把重心移向 Responses API，官方文档也提示迁移。
- **Open Responses**（`FACT/A`，AAIF 官方博客 2026-10-22）：基于 OpenAI Responses API 的开放规范，标准化 API endpoint 上交换的 request/response 格式——发送上下文、描述工具、接收 tool calls、回传结果、**streaming responses**；目标是让 endpoint 与 model identifier 变成配置项而非代码分支；允许 provider-specific 附加 streaming events（不理解的 agent 可安全忽略）；**规范作用于 API，不需要改模型或重训**；**agent 保留工具执行与权限控制**。规范 `https://www.openresponses.org/specification`，仓库 `https://github.com/openresponses/openresponses`；已有实现举例 Databricks Model Serving、Vercel AI Gateway。**版本号 / 成熟度标签 / 正式贡献组织名单未在该文给出 → `UNKNOWN`**。
- **模型商原生接入 MCP（三家均已官方支持，`FACT/A`）**：
  - OpenAI Responses API：`tools` 里 `type:"mcp"` + `server_label` + `server_url`（私网用 Secure MCP Tunnel 的 `tunnel_id`）；输出项 `mcp_list_tools` / `mcp_call` / `mcp_approval_request`；**默认每次调用都要审批**，`require_approval` 可设 `always` / `never` / 按工具名豁免；`allowed_tools` 可只导入子集；`authorization` 值不被保存、每次请求重传；官方警告恶意 server 可从模型上下文外泄数据、注入隐藏指令、变更工具行为。
  - Anthropic：Messages API 的 **MCP connector**（官方 tool use 文档列出）。
  - Gemini：`tools` 里 `type:"mcp_server"`，含 `name` / `url` / `headers` / `allowed_tools`，**仅支持 Streamable HTTP、不支持 SSE**，server 名不得含 `-`。
- **OpenAI Apps SDK 与 MCP Apps 的规范对应关系本轮未核实 → `UNKNOWN`**，不写作结论。

---

## 6. 其余各层与治理

### 6.1 A2A（`FACT/A`）

- 现行 **v1.0.0**（协商用 `A2A-Version: 1.0`，`Major.Minor`，patch 号不参与协商；空值按 `0.3` 解释）；`spec/a2a.proto` 是**唯一规范性权威定义**，JSON / SDK 须由 proto 生成。
- 核心对象：`AgentCard`（发现与元数据）、`Task`、`Message`、`Part`、`Artifact`、`Extension`；**结果必须用 Artifacts 交付，Messages 不得当作可靠结果通道**。
- 绑定：JSON-RPC 2.0 / gRPC / HTTP+JSON REST / Custom；复用 HTTP、SSE。任务状态机含 terminal 与 interrupted 两类。
- **Push Notifications**：server 向 client 提供的 webhook 发 HTTP POST（`StreamResponse`），配置 MUST 持久化到任务完成或显式删除；能力未声明时相关操作 MUST 返回 `PushNotificationNotSupportedError`。
- **规范正文未见 scheduling / cron**；`return_immediately`、`statusTimestampAfter`、polling/streaming/webhook 都容易被误读成调度，需按 4.2 区分。

### 6.2 ACP（`FACT/A`，与本项目 ADR 0002 直接相关）

|  |  |
| --- | --- |
- 官方现行页面仍是 **`protocol/v1`**；JSON-RPC 2.0；消息流 `initialize` →（`session/new` | `session/load`）→ `session/prompt` + `session/update` 通知 → stop reason。
- Client 侧基线 `session/request_permission`，可选 `fs/read_text_file`、`fs/write_text_file`、`terminal/*`、`elicitation/create`；**所有路径 MUST 为绝对路径**；扩展点 `_meta`、`_` 前缀自定义方法、初始化能力声明。
- 与 [evidence.md](evidence.md) 第 2 节已登记的 ACP 事实一致，**ADR 0002 的 ACP 依据本轮未发现失效证据**。ACP 复用 MCP 的 JSON 表示、并为 diff 等编码 UX 自定义类型，默认用户可读文本为 Markdown。
- ACP 与 MCP 是**不同层**：ACP 管编辑器↔agent 会话，MCP 管 agent↔工具；两者可并存，不互相替代。

### 6.3 AG-UI / AGENTS.md / Agent Skills

- **AG-UI**（`FACT/A`，概览页）：开放、轻量、**基于事件**的协议，标准化「用户侧应用 ↔ agentic backend」的双向连接（agent state、UI intents、user interactions）；构建在 HTTP / WebSockets 之上，协议描述的是 event stream 而非渲染目标；官方表格把它与 MCP（工具/数据）、A2A（agent 间）并列，并区分 **A2UI**（generative UI specification）。起源于 CopilotKit 与 LangChain / CrewAI 的合作；**页面未明示唯一 maintainer，也未给正式事件枚举** → `UNKNOWN`。
- **AGENTS.md**（`FACT/A`）：纯标准 Markdown、**无必填字段**；「README for agents」；可嵌套，离被编辑文件最近的优先，**用户在聊天中的显式指令优先级最高**；现由 **AAIF（Linux Foundation）** stewarding；官网口径 60k+ 开源项目、列出 20+ 兼容 agent（数字为官网自述，按 `B` 保留，不作定量结论）。
- **Agent Skills**（`FACT/A`）：核心是含 `SKILL.md` 的文件夹（至少 `name` + `description` + instructions），可带 `scripts/` / `references/` / `assets/`；**progressive disclosure 三阶段**：Discovery（启动只加载 name/description）→ Activation（匹配后读完整 SKILL.md）→ Execution（按需执行打包代码）；Anthropic 原创并以开放标准发布；AAIF 于 2026-10-22 收录为项目；`agentskills.io` 未明示唯一 maintainer → `UNKNOWN`。

### 6.4 治理：AAIF 与中国国标

- **AAIF（`FACT/A`，aaif.io 官网项目清单）**：托管 10 个项目 —— Agent Router、Agent Skills、Agent2Agent、AGENTS.md、agentgateway、Goose、Model Context Protocol、Open Responses、OpenEnv、OpenSandbox；设 8 个工作组（Accuracy & Reliability、Agentic Commerce、Governance/Risk、Identity & Trust、Observability & Traceability、Security & Privacy、Workflows & Process Integration、Taxonomy & Landscape）。
- **A2A 于 2026-08-17 转入 AAIF**（`FACT/A`，`aaif.io/blog/a2a-joins-aaif` 带日期）；官方同文给出分层表述：AGENTS.md=指令与上下文、goose=运行时、MCP=工具接入、agentgateway=流量中介、A2A=agent 间互操作；并说明 A2A v1.0 于 2026-03 发布、IBM 的 Agent Communication Protocol 于 2025-08 并入 A2A。
- **2026-10-22 AAIF 一次性新增 4 个项目**（`FACT/A`，官方博客列表）：Open Responses、OpenSandbox、Agent Skills、OpenEnv。
- AAIF 成立时间 2025-12-09、创始三项目（MCP / goose / AGENTS.md）、会员数从 49 → 250+ 等说法来自 Docker 博客与行业报道（`B` 级），**本轮未抓到 Linux Foundation 官方新闻稿，标 `UNKNOWN` 待复核，不作结论**。「AAIF 不提供一致性认证」同为 `B` 级讨论，不作结论。
- **中国国标 GB/Z 185.1~185.7—2026《人工智能 智能体互联》**：官方域名 `openstd.samr.gov.cn` 的索引片段显示 **GB/Z 185.7-2026《人工智能 智能体互联 第7部分：智能体工具调用》**（英文 `Agent tool invocation`），状态「现行」，发布日期 2026-05-22，发布单位国家市场监督管理总局 / 国家标准化管理委员会，主管部门与归口部门为国家标准委（**该官方页正文抓取失败，以上为官方域名索引片段，标 `A-`，全文条款 `UNKNOWN`**）。主管机构转载说明（`B`）称该系列为**国家标准化指导性技术文件**（即 `GB/Z`，非强制），由 SAC/TC 28 提出并归口，七部分构成「总体架构—身份标识—身份管理—智能体描述—发现—交互—工具调用」链路，其中第 7 部分「给出基于大模型的智能体调用工具的标准化架构、流程及工具描述」。
  - 这是本轮找到的**唯一以「工具调用」为标题的正式国家标准文件**，但它是**指导性技术文件**，且面向跨平台 / 跨架构智能体互联，与 MCP 等并非同一层级，也未发现二者之间的引用或兼容声明 → `UNKNOWN`。

### 6.5 明确排除在结论外的 `B` 级材料

本轮检索返回大量二手内容（CSDN / 百度百科 / 知乎 / 行业分析 / 委托式综述），其中涉及「MCP SDK 月下载量」「AAIF 会员数」「企业生产采用率」「A2A 与 MCP 下载量对比」「协议安全漏洞占比」「支付协议格局」等数字。这些数字**彼此口径不一、部分相互矛盾，且无一手可回读来源**，按 [evidence.md](evidence.md) 第 1 节全部标 `B`，**不写入本文任何结论、不作为 apiarist 的选型依据**。委托式综述给出的「四层协议栈 + 两套治理双轨」框架仅作为检索线索，未被采信为事实。

---

## 7. 对 apiarist 的适用性（代理建议，`DESIGN`；不改动既有 ADR）

> 以下是建议与待裁定项，**不是用户裁定**。按 README 的状态纪律，只有用户明确表态才能升为 `USER`。

1. **ADR 0002 的 ACP 单通道结论未失效**（`FACT/A` 支撑）：ACP 官方现行仍是 v1，本轮未发现 v2 或 stateless 改版；`fs/*`、`terminal/*` 仍属 Client 侧职责。可继续按「L1 做逻辑 Client」推进。
2. **但必须补一个协议版本裁定（`OPEN`）**：MCP 已跨到 2026-07-28，握手 / session / SSE 恢复 / 结果字段全部变化。若 apiarist 保留「MCP 作为内核可选工具接入」（ADR 0002），需明确按哪个版本实现、是否兼容 2025-11-25 生态，以及本机 `reference/goose` 快照的 `rmcp 3.4.1` / `agent-client-protocol 2.2.0` / `agent-client-protocol-schema =1.9.1` 分别对应哪个协议版本 —— **本轮未核实，全部 `UNKNOWN`**。上游快照按 [upstream.md](upstream.md) 不是事实权威，不得据其依赖版本反推 apiarist 结论。
3. **三条一手证据可直接补强 ADR 0004 的「平台侧强制、不依赖模型自觉」**（是否需要写入 evidence.md 待用户示下）：
   - MCP 官方：Authorization 是 `OPTIONAL`；「MCP itself cannot enforce these security principles at the protocol level」；工具注解 `MUST` 视为不可信。
   - MCP Security Best Practices：`MUST NOT` 把持有 state handle 当作身份认证；实现授权的 server `MUST` 校验所有入站请求；`MUST NOT` 接受非签发给自己的 token。
   - MCP Tools 设计指引：handle 只是普通字符串，server 不能靠隐式连接状态关联两次调用，每次都要校验授权。
   → 与 [evidence.md](evidence.md) 第 2 节已登记的 ACP「Permission requests are advisory」「Client 自己执行并检查」同向，构成「协议层不提供安全边界」的第三方交叉印证。
4. **「定时任务」没有标准可依（`FACT/A` + `OPEN`）**：若 apiarist 将来要提供调度，选型只能是「RFC 5545 RRULE / 5-field cron 作为规则表达 + 自研调度器 + OS 级触发」，而这会触及 README「明确不做：任务/步骤状态库」与 ADR 0002「不与 ACP 并行的领域协议」的边界。**需要单独裁定，不能当作「按行业标准实现」直接落地**。
5. **GB/Z 185 的适用性（`DESIGN`）**：系列为**指导性技术文件**、目标是跨平台智能体互联的身份 / 发现 / 交互 / 工具调用；apiarist 是单用户、本机常驻、不跨组织委派，**不构成强制适用**。若未来涉及对外分发或国内合规声明，需先取到全文再评估，当前 `UNKNOWN`。
6. **L5 指令层需要注意（`DESIGN`）**：AGENTS.md 与 Agent Skills 都是「把约定 / 专长放进上下文」的开放格式，但 upstream.md 已把上游 `AGENTS.md` / `CLAUDE.md` 列为**禁止作为 apiarist 上下文来源**。二者不矛盾：禁止的是把**上游项目的行为规范**读进 apiarist，不等于禁止 apiarist 自己定义项目约定文件。是否引入属 `OPEN`。



---

## 8. 一手来源清单（`FACT/A`）

| # | 来源 | 用于 |
|---|---|---|
| S1 | `https://modelcontextprotocol.io/specification/latest`、`/specification/2026-07-28/changelog`、raw `docs/specification/2026-07-28/changelog.mdx` | 现行版本、九项 major / minor / deprecated |
| S2 | `https://modelcontextprotocol.io/specification/2025-11-25/changelog` | 上一版 tasks / JSON Schema 2020-12 / 治理 |
| S3 | `https://modelcontextprotocol.io/extensions/overview`、`/extensions/tasks/overview`、`/extensions/apps/overview` | 扩展框架、Tasks 语义、MCP Apps |
| S4 | `https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization`、`/basic/security_best_practices`、`/server/tools` | 授权 MUST、安全 MUST、tools 契约与 state handle |
| S5 | `https://registry.modelcontextprotocol.io/`、`https://github.com/webmachinelearning/webmcp` | 官方注册表、WebMCP 草案 |
| S6 | `https://www.rfc-editor.org/rfc/rfc5545.txt`、`/rfc/rfc3339`、`https://cloudevents.io/` | RRULE、时间戳、事件信封 |
| S7 | `https://platform.openai.com/docs/guides/function-calling`、`https://developers.openai.com/api/docs/guides/tools-remote-mcp`、`https://help.openai.com/en/articles/10291617-scheduled-tasks-in-chatgpt` | OpenAI 工具契约、remote MCP、scheduled tasks |
| S8 | `https://platform.claude.com/docs/en/agents-and-tools/tool-use/overview`、`https://code.claude.com/docs/en/scheduled-tasks` | Anthropic 工具契约、Claude Code 调度 |
| S9 | `https://ai.google.dev/gemini-api/docs/function-calling` | Gemini Interactions 契约与 `mcp_server` |
| S10 | `https://aaif.io/`、`/projects/open-responses`、`/projects/agent-skills`、`/blog/a2a-joins-aaif`、`/blog/what-open-responses-changes-for-ai-developers`、`/blog` | AAIF 项目清单、时间、Open Responses |
| S11 | `https://a2a-protocol.org/latest/specification/`、`https://agentclientprotocol.com/protocol/v1/overview`、`https://docs.ag-ui.com/`、`https://agents.md/`、`https://agentskills.io/` | A2A v1.0、ACP v1、AG-UI、AGENTS.md、Agent Skills |
| S12 | `https://openstd.samr.gov.cn/bzgk/gb/newGbInfo?hcno=BD79A8E88A70EBAEAC179367A0F8778E`（**正文抓取失败，仅官方域名索引片段**） | GB/Z 185.7-2026 元数据（`A-`） |
| S13 | `https://opentelemetry.io/docs/specs/semconv/gen-ai/` | GenAI semconv 已迁出声明 |

---

## 9. UNKNOWN 汇总

| 主题 | 未核实内容 |
|---|---|
| MCP | DPoP 是否在授权扩展中定义；官方扩展 6 个中未明示的 identifier 映射；Registry `server.json` schema 与 discovery API；Security Best Practices 页未覆盖的 prompt injection / tool description trust 专章 |
| 版本对应 | `reference/goose` 快照依赖 `rmcp 3.4.1` / `agent-client-protocol 2.2.0` / `schema =1.9.1` 各自对应的协议版本；apiarist 若实现 MCP 应选哪一版 |
| 调度 | 是否存在 A2A / MCP 官方 scheduling 扩展（本次读到的规范正文均未见）；Windows 任务计划程序等 OS 调度器的一手文档；各平台调度是否对外暴露互操作接口 |
| 模型 API | Chat Completions `tool_calls` / `tool` message 的官方字段级细节（本轮官方页未展开）；OpenAI Apps SDK 与 MCP Apps 的规范对应关系；Open Responses 版本号、成熟度、正式贡献组织名单；OpenAI-compatible 兼容矩阵的一手来源 |
| 治理 | AAIF 成立精确日期与 LF 官方新闻稿；AAIF 是否提供一致性认证；A2A 加入 AAIF 的「8/17 vs 8/27」二手冲突（本文采信官方博客 **8/17**）；AG-UI 唯一 maintainer 与正式事件枚举；Agent Skills 唯一 maintainer |
| 国标 | GB/Z 185.1~185.7 全文条款、七部分确切名称与编号、与 MCP/A2A 的兼容或引用关系、是否适用于单用户本机产品 |
| 可观测 | `semantic-conventions-genai` 新仓库的 agent span / MCP span 具体条目与稳定性状态 |
| 时效 | 本次检索截止 **2026-11-08**；此后任何版本更新未覆盖 |

---

## 10. 关联

[README](../../README.md) · [evidence.md](evidence.md) · [upstream.md](upstream.md) · [goose-capability-analysis.md](goose-capability-analysis.md) · [ADR 0002](../decisions/0002-host-and-protocol.md) · [ADR 0003](../decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md)
