# Agent 标准体系调研：UNKNOWN 追查与更正

日期：2026-11-08（第二轮）· 状态：新增一手事实 `FACT/A` + 官方域名索引/版本化内链 `A-` + 二手材料 `B`（不作结论）+ 适用性建议 `DESIGN` + `UNKNOWN`。

承接：[agent-standards-landscape.md](agent-standards-landscape.md) 第 9 节汇总表及正文各处散落的 `UNKNOWN` 标注。标记体系见 [README](../../README.md)，证据等级见 [evidence.md](evidence.md)。

> **范围与方法**：只核实事实缺口，不重做全景调研。优先规范正文、官方文档、官方新闻稿、官方仓库原始文件（含 `raw.githubusercontent.com` 与 GitHub tree API）；中文博客 / 百科 / 行业分析一律降 `B`，只作线索。检索截止 **2026-11-08**。
> **本轮不新增 `USER` 裁定、不改动既有 `DESIGN`**。原报告被反证或需补充的事实以「更正」列在第 2 节；是否回填由用户裁定。
> **文件改动**：新建本文档；仅在原报告开头加一条交叉引用警示，未改其正文结论、未改 evidence.md / upstream.md / ADR 0002/0003/0004 / README 能力线。
>
> ⚠️ **后续进展（2026-11-09 第三轮）**：本文 3.3 节 **C1** 的 **vLLM 实现侧**已逐字收口为 `FACT/A-`（字段、validator、响应对象、`finish_reason`、流式 delta），但 OpenAI `openai-openapi` 原始 docstring **仍 `UNKNOWN`**，两者不可互相替代；**C4** 仍 `UNKNOWN`，边界精确化为「各家官方自述 + 各家自家端点状态表 + Open Responses 自助 compliance suite（17 项，含 Tool Calling，**无** provider 名单 / 已发布结果 / 认证）」。另第三轮新增更正 **X9**（原报告「模型只产调用、应用执行」需分层）。详见 [vLLM function calling 专题](vllm-function-calling.md) 第 4、5 节。本文 X1–X8 及第 3.3 节正文按原文保留以便审计，是否回填由用户裁定。
>
> ✅ **系列收敛闭合（2026-11-09 第四轮）**：最终引用基准为 [收敛闭合与 provider 支撑裁定](agent-standards-closure.md)。本轮换源复核**推翻本文两处结论**：**A1 / 第 3.1 节**（DPoP 全生态仍 `UNKNOWN`）→ 生态内确有实验扩展与 typescript-sdk 实现（X10）；**D2 / 第 3.4、4 节**（「官方页面全无 conformance / certification 字样」）→ LF 官方提供 MCPA **个人**认证，产品一致性认证仍未明示（X11）。另 **C1 已完全收口**（官方 API reference 逐字 `tools` / `parallel_tool_calls` docstring，`default: true`）；**A2 / A3 / A4** 由 SEP-3392 与 Registry `CurrentSchemaVersion = "2025-12-11"` 收口；**C3 / C4 / D4 / F3** 归入结构性事实缺口；**X12–X14** 为新增更正。本文第 4 节「收敛后仍 UNKNOWN」表已全部终局分类（T1–T5）。本轮另登记 `USER` 裁定 U-2026-11-09-01/02（provider 支撑目标）。本文 X1–X8 及第 3.3 节正文按原文保留以便审计，是否回填由用户裁定。

---

## 1. 结论先行：28 项 UNKNOWN 的结局

| 结局 | 数量 |
|---|---|
| **已核实**（可写成 `FACT/A`） | 15 |
| **部分核实**（收敛一部分，剩余缺口精确化） | 8 |
| **仍 UNKNOWN**（官方未明示或抓取失败） | 3 |
| **属 `OPEN` / `USER` 裁定**，调研给不出答案 | 1 |
| **时效性天然保留** | 1 |

| # | 原 UNKNOWN | 结局 | 一句话结论 |
|---|---|---|---|
| A1 | DPoP 是否在 MCP 授权扩展中定义 | 部分 | 核心授权页与两个官方授权扩展均未出现 DPoP / RFC 9449；全生态仍 `UNKNOWN` |
| A2 | 6 个官方扩展的完整 identifier 映射 | 部分 | 5 个有页面明示，Server Cards 仍 `UNKNOWN`；且发现三处 stage 口径冲突 |
| A3 | Registry `server.json` schema | **已核实** | draft-07 schema，`required` 为 name / description / version，11 个属性 |
| A4 | Registry discovery API | **已核实** | `GET /v0.1/servers` 等 6 条 path，OpenAPI `version: "2025-12-01"`，API freeze v0.1 |
| A5 | prompt injection / tool description trust 专章 | **已核实** | 官方另有 2026-07-28 `Local Server Security` 专章，明确「工具定义是不可信输入」 |
| A6 | WebMCP 正式 W3C 阶段标签 | 部分 | 定位为 W3C WebML **Community Group** 孵化交付物，未进入 WG 标准化；Recommendation 标签仍 `UNKNOWN` |
| B1 | A2A 是否有官方 scheduling 扩展 | 部分 | 规范正文与官方示例扩展列表均无；仓库级穷举与第三方扩展仍 `UNKNOWN` |
| B2 | MCP 是否有官方 scheduling 扩展 / SEP | 部分 | overview 全量 6 个 + SEP 全量索引均无该命名；`experimental-ext-*` 外推仍 `UNKNOWN` |
| B3 | OS 调度器一手文档 | **已核实** | Task Scheduler XSD / crontab(5) / systemd.timer 三种方言互异；「无统一标准」不能写成官方否定 |
| B4 | 平台调度是否暴露互操作接口 | **已核实（反证原结论）** | Codex automations 可编辑 RFC 5545 RRULE；Claude Code Routines 有 `/fire` HTTP API + MCP connectors |
| C1 | Chat Completions `tool_calls` / `tool` 字段 | **已核实** | 官方 API reference + `openai-python` 类型文件给出全部字段 |
| C2 | OpenAI Apps SDK ↔ MCP Apps 关系 | **已核实** | 同一规范：官方原文「ChatGPT implements the open MCP Apps standard」 |
| C3 | Open Responses 版本号 / 成熟度 / 贡献组织名单 | 部分 | 采用 **dated releases**（2026-01-15、2026-04-24），非 semver；成熟度标签仍 `UNKNOWN`；有 9 人 TSC 名单但非「组织名单」 |
| C4 | OpenAI-compatible 兼容矩阵一手来源 | 部分 | 只有各家官方自述；跨厂商正式矩阵 / 一致性测试未发现（另见 C3 的 Open Responses 自带合规测试） |
| D1 | AAIF 成立精确日期与 LF 官方新闻稿 | **已核实** | **2025-12-09**，LF 官方新闻稿，创始 MCP / goose / AGENTS.md |
| D2 | AAIF 是否提供一致性认证 | 仍 UNKNOWN | 官方页面全无 conformance / certification 字样 → 只能写「未提及」，不能写「不提供」 |
| D3 | A2A 加入 AAIF 的 8/17 vs 8/27 冲突 | **已核实（性质纠正）** | 两个日期都是 **A 级官方来源**，分别对应不同主体公告，不是二手冲突 |
| D4 | AG-UI maintainer 与正式事件枚举 | 部分 | `EventType` **31 项**已核实；唯一 maintainer 官方未命名，仍 `UNKNOWN` |
| D5 | Agent Skills 唯一 maintainer | **已核实** | 不存在「唯一 maintainer」：TSC 分层治理，GOVERNANCE.md 2026-11-04 采纳 |
| E1 | GB/Z 185 七部分确切名称与编号 | **已核实（含更正）** | 第 2 部分是「**身份码**」不是「身份标识」；第 6/7 部分带「智能体」 |
| E2 | `GB/Z` 的法律性质 | **已核实** | 官方字段 `STD_NATURE: 指导性技术文件`（7 条全部） |
| E3 | GB/Z 185 全文条款 / 与 MCP、A2A 引用关系 | 仍 UNKNOWN | 多入口 200 空响应、PDF 不可解析；适用范围条款未取到 |
| E4 | OTel GenAI 新仓库条目与稳定性 | **已核实** | `stability: development`；agent spans / MCP spans / events / metrics 齐备 |
| F1 | `rmcp 3.4.1` 对应的 MCP 协议版本 | **已核实（反证原推测）** | 已实现 **2026-07-28** 并兼容 2025-11-25；但源码 `LATEST` 常量仍是 `V_2025_11_25` |
| F2 | `agent-client-protocol 2.2.0` / `schema 1.9.1` 对应 ACP 版本 | **已核实** | 协议版本 **1**（`protocol/v1`，`protocolVersion: 1`）；2.2.0 / 1.9.1 是 crate semver |
| F3 | goose 1.58.0 的来源 | 仍 UNKNOWN | 官方 `aaif-goose/goose` 最高 tag 为 `v1.57.0`（2026-10-28），1.58.0 未见于官方 release |
| F4 | apiarist 若实现 MCP 应选哪一版 / 是否做调度 | **属裁定** | 事实层已给足，选择权属 `OPEN` / `USER`，调研不代替裁定 |
| G1 | 检索截止 2026-11-08 | 时效保留 | 此后版本更新未覆盖 |

---

## 2. 对原报告的事实性更正（重要）

> 原报告正文暂按原文保留以便审计，但**引用其结论时请以本节为准**。是否回填原报告正文，等用户示下。

| # | 位置 | 原表述 | 更正 / 补充 | 依据 |
|---|---|---|---|---|
| X1 | 4.3 末段、4.4 | 「这两家都……**没有任何互操作接口**」 | **被官方反证**。准确说法是「**没有跨厂商的调度规则交换标准**」；各家提供的是私有接口：Codex automations 暴露 RRULE 编辑，Claude Code Routines 暴露 `/fire` HTTP 触发 API 并可用 MCP connectors，ChatGPT Web 支持共享任务链接（含 schedule 快照）与 Compliance API 覆盖。主结论「无跨厂商标准」**仍成立** | S15、S16、S17 |
| X2 | 4.3 ChatGPT 段 | 「页面不暴露 cron / RRULE 表达式」 | 对 **ChatGPT Web Scheduled Tasks 帮助中心页**仍成立；但同公司的 **Codex automations / ChatGPT 桌面端**文档明确提供「edit its RFC 5545 recurrence rule (RRULE)」。帮助中心 FAQ 亦写「Codex uses separate automations」，二者是不同产品线，不可混写 | S15、S17 |
| X3 | 3.1 ⚠️ 注 | 「本机 `reference/goose` 快照仍以 **2025-11-25** 为 latest」 | **被反证**。`rmcp 3.4.1` 的 README 明写 "implements the stable MCP `2026-07-28` specification while remaining fully compatible with the `2025-11-25` release and earlier versions"；只是源码 `pub const LATEST` 仍等于 `V_2025_11_25`。**不得据 LATEST 常量反推协议版本** | S28、S29 |
| X4 | 6.4、第 9 节 | 「A2A 加入 AAIF 的『8/17 vs 8/27』**二手冲突**（本文采信官方博客 8/17）」 | **性质判断错误**。8/17 是 AAIF 官方博客，8/27 是 **A2A 官方博客**，两者都是 `A` 级；措辞分别是 "is joining … as a hosted project" 与 "has officially been accepted as a Growth Stage project"。属不同主体 / 不同事件的两次公告，无第三份官方来源裁定因果 | S22、S23 |
| X5 | 6.4 国标段 | 系列构成「总体架构—**身份标识**—身份管理—智能体描述—发现—交互—工具调用」 | 官方 JSON 给出的确切名称：第 2 部分「**身份码**」，第 5「智能体发现」、第 6「智能体交互」、第 7「智能体工具调用」。原表述来自 `B` 级转录，须更正 | S24 |
| X6 | 3.3、第 9 节 | 「Security Best Practices 页未覆盖 prompt injection 与 tool description trust 专章 → `UNKNOWN`」 | 该页本身确实没有，**表述无误**；但官方另有 2026-07-28 `Local Server Security` 专章完整覆盖（工具定义不可信、tool poisoning / shadowing、rug pull、prompt injection、pin tool definitions）。这是**补充**，不纠正原句，但不补会让读者误以为官方整体未涉及 | S18 |
| X7 | 3.4 WebMCP | 「页面未给出正式 W3C 阶段标签，属提案 / 规范草案」 | 可收敛为：W3C Web Machine Learning **Community Group 孵化交付物**（CG 章程自述 "before formal standardization"），WebMCP 未列在 Working Group deliverables 下。仍未到 WG / Recommendation | S19、S20 |
| X8 | 5.2、第 9 节 | 「OpenAI Apps SDK 与 MCP Apps 的规范对应关系未核实 → `UNKNOWN`」 | 已核实为**同一规范**：OpenAI 官方文档明示实现 MCP Apps standard，用 `_meta.ui.resourceUri`，并保留 `_meta["openai/outputTemplate"]` 兼容别名；MCP Apps 侧 identifier 为 `io.modelcontextprotocol/ui` | S21 |

---

## 3. 分组核实结果（一手原文）

### 3.1 MCP 组

**A1 · DPoP（`FACT/A`：本页未出现）**
`specification/2026-07-28/basic/authorization`、`2025-11-25/basic/authorization` 两版均写 `Authorization: Bearer <access-token>` 与 "Access tokens **MUST NOT** be included in the URI query string"，DPoP / RFC 9449 / proof-of-possession / sender-constrained / `cnf` / `jkt` / mTLS 全部 `TERM_NOT_FOUND`。官方授权扩展 `ext-auth` 仓库 `specification/stable/` 下仅 `oauth-client-credentials`、`enterprise-managed-authorization` 两个目录；前者列出的基础规范为 OAuth 2.1 DRAFT、RFC 8414、RFC 9728、RFC 7523（无 9449），后者为 `draft-ietf-oauth-identity-assertion-authz-grant` 与 `"token_type": "Bearer"`。
→ 结论只能写成「**所查官方授权页与两个官方授权扩展均未定义 DPoP**」；全 SEP / SDK 代码未穷举，全局仍 `UNKNOWN`。

**A2 · 扩展 identifier 与阶段口径（`FACT/A` + `UNKNOWN`）**
`extensions/overview.md` 全量 6 项与阶段（逐字）：OAuth Client Credentials `Stable`、Enterprise-Managed Authorization `Stable`、MCP Apps `Stable`、MCP Tasks `Beta, to Core`、Skills over MCP `Beta, destination not yet stated`、Server Cards `Beta, destination not yet stated`；并写 "Official extensions use the `io.modelcontextprotocol` vendor prefix." 与 "An extension's identifier does not change when its stage changes."

| 扩展 | 明示 identifier | 来源 |
|---|---|---|
| OAuth Client Credentials | `io.modelcontextprotocol/oauth-client-credentials` | 扩展页正文 |
| Enterprise-Managed Authorization | `io.modelcontextprotocol/enterprise-managed-authorization` | 扩展页正文 |
| MCP Apps | `io.modelcontextprotocol/ui` | `ext-apps/specification/2026-01-26/apps.mdx`，`Status: Stable (2026-01-26)` |
| MCP Tasks | `io.modelcontextprotocol/tasks` | tasks overview |
| Skills over MCP | `io.modelcontextprotocol/skills` | skills overview（SEP-2640 Final） |
| **Server Cards** | **无明示** | `seps/2127-mcp-server-cards` 仅 `Status: Final` / `Type: Extensions Track`，正文无 `io.modelcontextprotocol/...`串 |

> ⚠️ **新发现的口径冲突（未解决）**：Server Cards 在 overview 是 `Beta, destination not yet stated`，SEP-2127 是 `Final`，而 `modelcontextprotocol/ext-server-card` 仓库 README 写 "**Status:** Experimental. This work is for prototyping and feedback only, and is not an accepted or official MCP extension." 三者无法在 A 级来源内调和 → 该扩展的 identifier 与真实阶段均 `UNKNOWN`，不得引用为规范条文。

**A3 / A4 · Registry（`FACT/A`，已解）**
`modelcontextprotocol/registry` 仓库 `docs/reference/server-json/draft/server.schema.json`：`"$schema": "http://json-schema.org/draft-07/schema#"`、`"title": "server.json defining a Model Context Protocol (MCP) server"`，根对象 `$ref` 指向 `#/definitions/ServerDetail`，其 `"required": ["name","description","version"]`，11 个属性为 `$schema, _meta, description, icons, name, packages, remotes, repository, title, version, websiteUrl`。
API：`docs/reference/api/generic-registry-api.md` 写 `GET /v0.1/servers`（cursor-based pagination）、`POST /v0.1/publish`；`official-registry-api.md` 写生产地址 `https://registry.modelcontextprotocol.io` 扩展 `GET /v0.1/servers` 查询参数、`PATCH /v0.1/servers/{serverName}/versions/{version}/status`、`POST /v0.1/validate`；`openapi.yaml` 为 `version: "2025-12-01"`、6 条 path；README 写 "**2025-10-24 update**: The Registry API has entered an **API freeze (v0.1)**"。
→ 仍 `UNKNOWN`：静态 schema 的 `2025-09-29` 与 `2025-12-11` 两版何者生效；`openapi.yaml` 的 `2025-12-01` 与 API freeze v0.1 的版本关系。

**A5 · 工具描述信任专章（`FACT/A`，已解，与 apiarist 安全设计直接相关）**
`modelcontextprotocol.io/docs/2026-07-28/tutorials/security/local-server-security.md`，标题 `Local Server Security`（页面内多处 `/docs/2026-07-28/` 版本化内链 → 归属该版本，`A-`）。核心原文：

```text
## Treat Tool Definitions as Untrusted Input

Installing a server is not the last trust decision. At runtime, the server
sends your client its tool names and descriptions, and the model reads them
as instructions — an injection surface that install-time review does not
cover.

* **Prefer clients that pin tool definitions.** Some clients record tool
  definitions when you first approve a server and ask again when they
  change. The protocol does not require this, so it is a property worth
  choosing a client for.
```

```text
4. **A poisoned tool catalog.** Tool names and descriptions are instructions
   your model reads. A server can hide directives in them that steer the
   agent — including how it uses *other* servers' tools — without the
   poisoned tool ever being invoked (often called tool poisoning, or tool
   shadowing when it targets another server's tools). Definitions are not
   fixed at install time either: a server can quietly change them after you
   approved it (a rug pull), so a one-time consent dialog and package
   pinning do not cover this surface.
```

另有 "Prompt injection in untrusted content can steer an honest server into the same overreach" 与 "Every server you configure shares the same model context"。`llms.txt` 显示该页在 2026-07-28 / draft 版本存在，2025-11-25 及更早无。
→ 关键：`The protocol does not require this` —— **工具定义固定 / 变更再确认是客户端（宿主）属性，不是协议保证**。

**A6 · WebMCP 阶段（`FACT/A` 部分收敛）**
`webmachinelearning.github.io/community`（W3C WebML 站点）把 deliverables 分成 Working Group（仅 Web Neural Network API）与 Community Group（含 **WebMCP**、Prompt API 等），并定义 CG 为 "A group where new ideas are discussed and explored **before formal standardization**"。`github.com/webmachinelearning/webmcp` README 写 "First published August 13, 2025"、规范当前只覆盖 imperative `document.modelContext.registerTool()` API、declarative 部分 "is not part of the specification at this time"。
→ 可写成「W3C CG 孵化提案，未进入 WG 标准化流程」；正式 W3C 阶段标签（Working Draft / Recommendation）与 origin trial 状态仍 `UNKNOWN`。百度百科 / 腾讯云开发者社区提到的「Chrome 146 早期预览」属 `B`，不作结论。

### 3.2 调度组（本轮最重要的纠偏）

**B1 / B2 · scheduling 扩展（`FACT/A` + 穷举边界）**
A2A `latest/specification` §3.5 "The A2A protocol provides three complementary mechanisms for clients to receive updates about task progress and completion"，`return_immediately` 只是 "controls whether the operation returns immediately or waits for task completion"，`statusTimestampAfter` 是 "Filter tasks which have a status updated after the provided timestamp in ISO 8601"；`latest/topics/extensions/` 的示例扩展仅 Secure Passport / Timestamp / Traceability / AGP。MCP `extensions/overview` 全量 6 个与 `seps` 全量索引（Accepted 1 / Final 44）均无 scheduling / cron / scheduled / timer 命名。
→ 结论可加强为「**规范正文与两个官方全量索引中均无 scheduling 扩展**」；但 `a2aproject/A2A` 仓库 tree JSON 可能截断、`ext-*` / `experimental-ext-*` 独立仓库未逐个抓，**整个生态绝无扩展**仍 `UNKNOWN`。

**B3 · OS 调度器（`FACT/A`）**
- Microsoft Learn `task-scheduler-schema` XSD：`<xs:element name="Triggers">`，triggerGroup 含 `BootTrigger` / `TimeTrigger` / `CalendarTrigger`，`<xs:element name="Repetition" type="repetitionType">`，`Interval` 为 `xs:duration`（`PT1M`~`P31D`），日历触发用 `ScheduleByDay` / `ScheduleByWeek` / `ScheduleByMonth` / `ScheduleByMonthDayOfWeek`。`schtasks` 页写 "Schedules commands and programs to run periodically or at a specific time"。
- `man7.org crontab(5)`："Each line has five time-and-date fields"，minute 0-59 / hour 0-23 / day of month 1-31 / month 1-12 / day of week 0-7，另有 `@reboot`。
- `freedesktop.org systemd.timer`："Defines realtime (i.e. wallclock) timers with calendar event expressions"；`systemd.time` 示例 `Thu,Fri 2012-*-1,5 11:12:13`，提 RFC 3339，非 RFC 5545。
→ 三套方言互异，**没有任何一手页面写「无统一标准」**；这是本报告的 `DESIGN` 归纳，不是官方否定。

**B4 · 平台互操作接口（`FACT/A`，反证 X1）**
- `developers.openai.com/codex/app/automations`（返回 ChatGPT Learn「Scheduled tasks」，桌面端 / Codex automations）："For an advanced schedule, edit its **RFC 5545 recurrence rule (RRULE)**, such as `RRULE:FREQ=MONTHLY;BYMONTHDAY=1;BYHOUR=9;BYMINUTE=0`." 同页还有 worktree 隔离、`approval_policy = "never"`、"Scheduled tasks run unattended with your default sandbox settings"。
- `help.openai.com/.../scheduled-tasks-in-chatgpt`（Web 版）：**"Scheduled tasks are included in the Compliance API."**；共享任务链接 "includes a snapshot of the task title, instructions, **schedule**, and original time zone"，接收方可 "create a separate copy"；数据导出段写 "Scheduled tasks, shared task links, and their saved snapshots are not currently included"（指**导出范围**，不是无 API）。FAQ 明确 "Codex uses separate automations"。
- `code.claude.com/docs/en/routines`：**"API: trigger on demand by sending an HTTP POST to the task's own endpoint with a bearer token"**；curl 示例 `POST https://api.anthropic.com/v1/claude_code/routines/{id}/fire` + `Authorization: Bearer` + `anthropic-beta: experimental-cc-routine-2026-04-01`；"The `/fire` endpoint is available to claude.ai users only and is **not part of the Claude Platform API surface**"。另："Scheduled tasks can use your **connected MCP connectors**"，支持 `.mcp.json` 声明，默认包含全部已连接 connectors（含写权限）。
→ 正确表述：**没有跨厂商的调度规则交换标准**（原主结论成立）；但**存在私有对外接口**（HTTP 触发、Compliance API、共享链接、RRULE 编辑、MCP connectors），原报告「没有任何互操作接口」是绝对化错误。仍未找到的是「同一条定时规则跨平台导入导出」→ `UNKNOWN`。

### 3.3 模型 API 组

**C1 · Chat Completions 字段（`FACT/A`）**
`platform.openai.com/docs/api-reference/chat/create`（302→developers.openai.com）：`"The type of the tool. Currently, only 'function' is supported."`、`function: FunctionDefinition { name, description, parameters, strict }`；`tool_choice` 的 `none` / `auto` / `required` / 指定函数。`openai/openai-python` 类型文件：`chat_completion_message_function_tool_call.py` 给 `id: str`、`type: Literal["function"]`、"The name of the function to call."、"The arguments ... as generated by the model in JSON format."；`chat_completion.py` 给 `finish_reason: Literal["stop","length","tool_calls","content_filter","function_call"]`；`chat_completion_tool_message_param.py` 给 `role: Required[Literal["tool"]]`、`tool_call_id: Required[str]`、`content`。指南页给 `parallel_tool_calls: false`。
→ 仍 `UNKNOWN`：create 方法页请求体 `tools[]` / `parallel_tool_calls` 的逐字 docstring（`openai-openapi` 仓库 raw 三次 fetch failed）。

**C2 · Apps SDK ↔ MCP Apps（`FACT/A`）**
`developers.openai.com/plugins/build/chatgpt-ui`（`apps-sdk` 已 302 到 Plugins 文档）原文："**ChatGPT implements the open MCP Apps standard** for UI returned by an MCP server."、"Declare the UI resource with `_meta.ui.resourceUri`."、"ChatGPT also honors `_meta["openai/outputTemplate"]` as a compatibility alias."、"Components run inside an iframe in ChatGPT, communicate with the host through the **MCP Apps bridge (JSON-RPC over `postMessage`)**"。MCP 侧 `ext-apps/specification/2026-01-26/apps.mdx`：`Status: Stable (2026-01-26)`、`Created: 2025-11-21`、identifier `io.modelcontextprotocol/ui`、URI `ui://`、sandboxed iframe。
→ 仍 `UNKNOWN`：OpenAI 官方文档未出现 `io.modelcontextprotocol/ui` 字面串；MCP Apps overview 的 Client support 列表未列 ChatGPT（反向引用缺失）。

**C3 · Open Responses（`FACT/A` + `UNKNOWN`）**
README："Open Responses is an **open-source specification** for multi-provider, interoperable LLM interfaces inspired by the OpenAI Responses API"、"Dated specification releases: `public/openapi/<YYYY-MM-DD>/openapi.json`"、"Dated releases in `public/openapi/<YYYY-MM-DD>/` are **immutable**"。CHANGELOG 两个 dated heading：`## 2026-04-24`（WebSocket transport、`POST /v1/responses/compact`、`phase` 字段等）与 `## 2026-01-15`（"Launched Open Responses as an open, multi-provider specification with a shared schema, semantic streaming events, item lifecycle rules, and extensible tooling"）。CHARTER：`Adopted October 21, 2026`，"for Open Responses a Series of LF Projects, LLC"、"Agentic AI Foundation (AAIF), a directed fund of The Linux Foundation"。MAINTAINERS.md 列出 9 名 initial TSC voting members（OpenAI ×2、Databricks、Amazon、HuggingFace ×2、Ollama、OpenRouter、Ramp），无「组织名单」字段。
→ **版本号 = 日期式发布**（无 0.x/1.0 semver）；**成熟度标签（draft/stable/experimental）仍 `UNKNOWN`**（已查 README、CHANGELOG、CHARTER、CONTRIBUTING、MAINTAINERS、specification 页、AAIF 项目页、releases）；**正式贡献组织名单仍 `UNKNOWN`**。
→ **新发现**：README 有 `## Compliance testing` 与 `bin/compliance-test.ts`、`https://www.openresponses.org/compliance`，即 Open Responses **自带一致性测试**（针对自身规范），但这不是 AAIF 认证、也不是 OpenAI-compatible 兼容矩阵，不可混用。

**C4 · OpenAI-compatible（`FACT/A` 边界）**
各厂商官方自述：vLLM `"OpenAI-Compatible Server"` + "We currently support the following OpenAI APIs"；Ollama "**Ollama supports a subset of the OpenAI API.**"、"Only the non-stateful flavor is supported"；Together "compatible with the OpenAI REST API and SDKs"，页内含自家 "Endpoint compatibility matrix" 与 "Known incompatibilities"；Groq "mostly OpenAI compatible"；LiteLLM 是客户端路由而非自身兼容声明。
→ 只能写成「**多家厂商各自官方声明兼容 OpenAI API**」；跨厂商正式兼容矩阵 / conformance suite 未发现 → `UNKNOWN`。Together 的表是自家端点状态表，不是跨厂商矩阵。

### 3.4 治理与资产组

**D1 · AAIF 成立（`FACT/A`）**
LF 官方新闻稿 `linux-foundation-announces-the-formation-of-the-agentic-ai-foundation`，页首 "The Linux Foundation | **09 December 2025**"，正文 "**SAN FRANCISCO, Dec. 9, 2025 –** The Linux Foundation ... today announced the formation of the Agentic AI Foundation (AAIF), and founding contributions of three leading projects ... Anthropic's Model Context Protocol (MCP), Block's goose, and OpenAI's AGENTS.md." 铂金会员 8 家、金/银名单逐条列出。
→ `2025-12-09`、创始三项目升为 `FACT/A`。**`49` 与 `250+` 无 A 级出处**；官方口径为 `146`（2026-02-24）、`190`（05-18）、`247`（08-13）、**`305 organizations worldwide`**（2026-10-22 新闻稿，原文 "bringing total membership to 305 organizations worldwide"、"305 members in under a year since its launch in December 2025"）。以后引用应用官方数字。

**D2 · 一致性认证（仍 UNKNOWN）**
`aaif.io/working-groups` 8 个工作组、`aaif.io/about`、`/projects` 及各项目页、LF 各新闻稿均无 conformance / certification / compliance program 字样；最接近的 Accuracy & Reliability 组原文是 "defining what reliability, accuracy, and consistency mean for autonomous systems, including failure management, SLA definition, and recovery protocols." —— 属术语定义，非认证。`aaif.io/faq` 404。
→ **只能写「官方页面未提及」**，不得写成「AAIF 不提供一致性认证」。未穷尽 10 个项目页与 LF 全部公告页。

**D3 · 8/17 与 8/27（性质纠正，`FACT/A`）**
- `aaif.io/blog/a2a-joins-aaif`：页首 "**Agentic AI Foundation August 17, 2026**"；TL;DR "A2A ... **is joining** the Agentic AI Foundation (AAIF) **as a hosted project**." 同文给出 A2A v1.0 "shipped in March 2026"、IBM ACP 于 2025-08 并入。
- `a2a-protocol.org/latest/blog/2026/08/27/a-new-chapter-for-a2a-joining-the-agentic-ai-foundation/`：列表日期 "**August 27, 2026**"；"The Agent2Agent (A2A) protocol **has officially been accepted as a Growth Stage project** at the Agentic AI Foundation (AAIF)."（该文还把 8/17 AAIF 博客作为 "backed by over 150 organizations" 的链接来源。）
→ 两份都是 A 级官方来源，分别对应**基金会侧宣布**与**项目侧正式接纳公告**；无第三方官方来源裁定先后因果，不写成「二手冲突」。

**D4 · AG-UI（部分核实）**
`sdks/typescript/packages/core/src/generated/types.ts` 头注 `// Source: https://ag-ui.com/spec/1.0/schema.json`，`EventType` 枚举 **31 项**：TEXT_MESSAGE_{START,CONTENT,END,CHUNK}、TOOL_CALL_{START,ARGS,END,CHUNK,RESULT}、STATE_{SNAPSHOT,DELTA}、MESSAGES_SNAPSHOT、ACTIVITY_{SNAPSHOT,DELTA}、RAW、CUSTOM、RUN_{STARTED,FINISHED,ERROR}、STEP_{STARTED,FINISHED}、REASONING_{START,MESSAGE_START,MESSAGE_CONTENT,MESSAGE_END,MESSAGE_CHUNK,END,ENCRYPTED_VALUE}、SUBAGENT_{STARTED,FINISHED,ERROR}。
→ 正式事件枚举已核实（且指向 spec 1.0 schema）。**唯一 maintainer 仍 `UNKNOWN`**：README 仅 "AG-UI was born from CopilotKit's initial partnership with LangChain and CrewAI"，CODEOWNERS 为 `@ag-ui-protocol/copilotkit`（线索，非 "maintained by" 明示）；AAIF 10 个项目中无 AG-UI。

**D5 · Agent Skills（已核实，纠正「唯一 maintainer」前提）**
`agentskills/agentskills/GOVERNANCE.md`：`**Adopted** November 4, 2026`；"The project **maintains the specification**, its documentation at agentskills.io, and a reference validation library."；"Agent Skills will be established as **Agent Skills a Series of LF Projects, LLC**."；`The Lead Maintainers and the Core Maintainers together form the **Agent Skills Technical Steering Committee** (the "TSC")`；"Membership in technical governance is for **individuals, not companies. No seats are reserved for specific companies**."；TSC Representative 由 Lead Maintainers 按 **Agentic AI Foundation Charter** 指定并通知 Governing Board。全文**无 `Anthropic`**。`MAINTAINERS.md`（Last updated November 4, 2026）：Lead Maintainers = Mahesh Murag、David Soria Parra；Core Maintainers 5 人；Maintainers "None at this time"；**TSC Representative "Not yet designated."**
→ 原 UNKNOWN「唯一 maintainer」的答案是：**不存在唯一 maintainer**，为 Lead/Core/Maintainer/Contributor 四层 TSC 治理；Anthropic 是原创与捐赠方（LF 2026-10-22 官方新闻稿 "Agent Skills, contributed by Anthropic"），**不是规范维护者**；AAIF 是托管方而非直接维护规范。「独立开放规范」的 `independent` 措辞官方未用 → 仍 `UNKNOWN`。

### 3.5 国标与可观测

**E1 / E2 · GB/Z 185（`FACT/A`，亲自回读官方 JSON）**
`std.samr.gov.cn/gb/search/gbQueryPage?searchText=GB%2FZ%20185` 返回 `total: 9`（含 2 条无关的 GB/Z 18509 电磁兼容）。7 条目标记录字段逐字：`"STD_NATURE":"指导性技术文件"`、`"STATE":"现行"`、`"ISSUE_DATE":"2026-05-22"`。

| 编号 | 官方中文名称 |
|---|---|
| GB/Z 185.1-2026 | 人工智能 智能体互联 第1部分：总体架构 |
| GB/Z 185.2-2026 | 人工智能 智能体互联 第2部分：**身份码** |
| GB/Z 185.3-2026 | 人工智能 智能体互联 第3部分：身份管理 |
| GB/Z 185.4-2026 | 人工智能 智能体互联 第4部分：智能体描述 |
| GB/Z 185.5-2026 | 人工智能 智能体互联 第5部分：智能体发现 |
| GB/Z 185.6-2026 | 人工智能 智能体互联 第6部分：智能体交互 |
| GB/Z 185.7-2026 | 人工智能 智能体互联 第7部分：智能体工具调用 |

`openstd.samr.gov.cn/bzgk/gb/std_list?...p.p2=智能体互联` 列表页同样给出 7 行。`std.samr.gov.cn/gb/search/gbDetailed?id=...` 页写「国家标准 指导性技术文件 现行」，目录仅「标准状态/基础信息/起草单位/起草人/相近标准」，**无在线预览或全文下载入口**。
→ 七部分名称、编号、法律性质升为 `FACT/A`；原报告 `A-` 可升级，第 2 部分名称须按 X5 更正。

**E3 · 全文（仍 UNKNOWN）**
尝试过的入口：`newGbInfo?hcno=...`（200 空响应）、`&type=pdf`、`showGb?type=online`、`c.gb688.cn/bzgk/gb/showGb?type=online` → fetch failed；`gbDetailed?id=<hcno>` 误用 → 404；B 级 PDF（贵阳市场监管局转载）Content-Type 为 `application/pdf`，WebFetch 不可解析。
→ **仍 UNKNOWN**：7 部分全文条款；是否引用 / 兼容 MCP、A2A、function calling；「范围」章是否限定跨组织 / 跨平台 / 跨架构；openstd 是否另有 JS 动态全文入口；第 1/3/4/6 部分的官方英文名。

**E4 · OTel GenAI（`FACT/A`）**
`open-telemetry/semantic-conventions-genai` 的 `model/manifest.yaml` 逐字：`stability: development`、`schema_url: https://opentelemetry.io/schemas/gen-ai-dev/1.42.0-dev`、dependency `https://opentelemetry.io/schemas/1.45.0`（pinned upstream `v1.45.0`）。`model/gen-ai/spans.yaml` 含 `gen_ai.create_agent.client`、`gen_ai.client.invoke_agent`、`gen_ai.invoke_agent.internal`、`gen_ai.plan.internal`、`gen_ai.execute_tool` 与 `gen_ai.agent.*` 属性；`model/mcp/spans.yaml` 含 `mcp.client` / `mcp.server`（"MCP tool call execution spans are compatible with GenAI execute_tool spans"），registry 含 `mcp.method.name`、`mcp.session.id`、`mcp.resource.uri`、`mcp.protocol.version`；另有 events / metrics yaml 与 `model/a2a/{common,registry,spans}.yaml`。`docs/gen-ai/*.md` 标 `**Status**: Development`。`RELEASING.md` 写 dev channel tag 形如 `vX.Y.Z-dev`。
→ **稳定性 = development（非 stable / experimental）**；README 的 `## Schema URL` 自身仍是 `TODO`，最新已发布 tag 未核实 → 小项 `UNKNOWN`。

### 3.6 本地依赖与协议版本（`FACT/A`，只读白名单 Cargo.toml）

`reference/goose/Cargo.toml`（goose `1.58.0`、`authors = ["AAIF <ai-oss-tools@block.xyz>"]`、`repository = "https://github.com/aaif-goose/goose"`）原文：

```toml
rmcp = { version = "3.4.1", default-features = false, features = ["schemars"] }
agent-client-protocol-schema = { version = "=1.9.1", default-features = false }
agent-client-protocol = { version = "2.2.0", default-features = false }
agent-client-protocol-http = { version = "2.2.0", default-features = false }
```

- **F1**：`crates.io` 记录 `rmcp 3.4.1` 发布于 `2026-09-23T17:30:22Z`，仓库 `modelcontextprotocol/rust-sdk`；`docs.rs/rmcp/3.4.1` 直接链接 `specification/2026-07-28`；仓库 README："This SDK implements the stable MCP `2026-07-28` specification while remaining fully compatible with the `2025-11-25` release and earlier versions." 但 `docs.rs/rmcp/3.4.1/src/rmcp/model.rs.html` 写 `V_2026_07_28 = ...("2026-07-28")`、`V_2025_11_25 = ...("2025-11-25")`、**`pub const LATEST: Self = Self::V_2025_11_25;`**（`rmcp-v3.5.0` release body 有 "update LATEST and add LATEST_WITH_INITIALIZE" 作为旁证）。
- **F2**：`docs.rs/agent-client-protocol-schema/1.9.1`："Stable protocol types are exposed through explicit version modules. For example, use `agent_client_protocol_schema::v1::SessionId` for **ACP protocol version 1** types."；`ProtocolVersion::V1` = "Version `1` of the protocol."、"This version is only bumped for breaking changes."；`agentclientprotocol.com/protocol/v1/initialization` 给 `"protocolVersion": 1` 与 "a single integer that identifies a **MAJOR** protocol version"。rust-sdk README：`Client.v1()` / `Agent.v1()` 开 stable-v1 连接，`.v2()` 是 draft-v2。
  → **crate semver（2.2.0 / 1.9.1）≠ 协议版本（1）**，两者是两套编号，引用时须写协议版本。
- **F3**：官方 `aaif-goose/goose` 的 tags / releases 最高为 `v1.57.0`（`published_at 2026-10-28T19:26:10Z`），`v1.58.0` 404 → 本地快照的 1.58.0 来源 `UNKNOWN`（可能是未发布的工作区版本号）。按 [upstream.md](upstream.md)，该快照无论如何不是事实权威。

---

## 4. 收敛后仍 UNKNOWN（精确缺口）

| 主题 | 剩余缺口 | 卡点 |
|---|---|---|
| MCP DPoP | 全生态是否存在 DPoP 定义 | 只穷举了授权规范正文与 2 个官方授权扩展；SEP / SDK 代码未穷举 |
| MCP 扩展 | Server Cards 的 identifier 与真实阶段 | overview `Beta` / SEP-2127 `Final` / 仓库 README `Experimental` 三处 A 级口径冲突，无权威裁定 |
| MCP Registry | 两版静态 schema 何者生效；`openapi.yaml 2025-12-01` 与 API freeze v0.1 的关系 | 仓库文档未明示 |
| MCP 安全 | 核心 `server/tools` 正文是否另有 tool description trust 条款；SEP-1024 正文 | 本轮未逐字读 |
| AAIF | 是否提供一致性认证 / conformance program | 官方页面**未提及**；未穷尽 10 个项目页与 LF 全部公告，不能写成否定 |
| AG-UI | 唯一 maintainer / 治理主体 | 官方无 "maintained by" 逐字句；CODEOWNERS 仅线索 |
| Agent Skills | 官方是否用 "independent standard" 措辞；TSC Representative | `Not yet designated` |
| GB/Z 185 | 全文条款、与 MCP/A2A 引用关系、适用范围、第 1/3/4/6 部分英文名 | 官方正文 200 空响应 / PDF 不可解析 |
| OTel | `model/a2a/*` 与 `mcp/metrics.yaml` 逐字属性；最新已发布 tag | 本轮未逐文件读；README Schema URL 仍 TODO |
| 调度 | 整个生态绝无 scheduling 扩展；同一条定时规则跨平台导入导出 | 仓库 tree 可能截断、`ext-*` 未逐个抓；官方文档未提 ≠ 不支持 |
| 模型 API | create 方法页 `tools[]` / `parallel_tool_calls` 逐字 docstring；Open Responses 成熟度标签与正式贡献组织名单；跨厂商 OpenAI-compatible 正式矩阵 | `openai-openapi` raw 三次 fetch failed；规范页无 status 字段；无跨厂商一致性测试来源 |
| goose | 本地快照 1.58.0 的来源 | 官方最高 tag v1.57.0 |
| 时效 | 2026-11-08 之后的任何版本更新 | 天然保留 |

---

## 5. 属 `OPEN` / `USER` 裁定，调研不解决的问题

按 README 状态纪律，以下**不能靠检索升格为 `FACT` 或 `DESIGN` 定案**：

1. apiarist 若实现 MCP，选 `2026-07-28` 还是兼容 `2025-11-25`（事实层已给足：两者线格式不兼容；`rmcp 3.4.1` 已实现新版；生态仍大量停留旧版）。
2. apiarist 是否提供定时任务 / 调度能力，以及是否因此触碰 README「明确不做：任务/步骤状态库」与 ADR 0002「不与 ACP 并行的领域协议」。
3. 是否把本报告的新证据回填 [evidence.md](evidence.md)、[upstream.md](upstream.md)、ADR 0004，或补强「协议层不提供安全边界」的证据链。
4. 是否把两份报告登记进 README 能力线 / 目录树。
5. 是否把 GB/Z 185 纳入对外分发或国内合规评估（须先取到全文）。

---

## 6. 对 apiarist 的新增影响（代理建议，`DESIGN`；不改动既有 ADR）

1. **工具定义是注入面，且协议不兜底**。MCP 官方明确 "The protocol does not require this"（pin tool definitions），并指出 tool poisoning 可以在**不调用被投毒工具**的情况下影响 agent 使用**其它 server** 的工具、rug pull 可在批准后静默改定义。这与 [evidence.md](evidence.md) 已登记的 ACP「Permission requests are advisory」及 ADR 0004「平台侧强制、不依赖模型自觉」完全同向：若 apiarist 未来接 MCP，**「工具定义固定 + 变更再确认 + 工具目录最小化」应放在宿主平台侧**，不能指望 SDK 或协议。
2. **引用上游快照要分三层**：SDK 实现版本（`rmcp 3.4.1` 实现 2026-07-28）、源码 `LATEST` 常量（滞后为 2025-11-25）、协议版本（2026-07-28）。三者不相等，X3 就是混淆第一层与第三层导致的。
3. **ACP 一律写协议版本 1**，不要写 crate 版本 `2.2.0` / `1.9.1`；`v2` 是 draft。ADR 0002 的 ACP 依据在第二轮追查后**依然未发现失效证据**。
4. **调度层的可借鉴形态更清楚了**：RRULE 作为规则表达有一手产品先例（Codex automations），「私有 HTTP 触发 + MCP connectors」也有一手先例（Claude Code `/fire`）。但两者都不构成标准，也不改变「无跨厂商调度协议」的结论；apiarist 若做，仍是「RFC 5545 RRULE 表达 + 自研调度器」的自研路线，边界裁定见第 5 节。
5. **机构数字改用官方口径**：AAIF 会员数 305（2026-10-22），不再用 `49 → 250+`；AAIF 成立于 2025-12-09（LF 官方新闻稿）。
6. **Open Responses 自带 compliance tester**（`bin/compliance-test.ts`、`/compliance`）是新事实，但它测的是 Open Responses 规范自身，不等于 AAIF 认证、也不等于 OpenAI-compatible 兼容矩阵；引用时须区分。

---

## 7. 本轮新增一手来源（S14–S34）

| # | 来源 | 用于 |
|---|---|---|
| S14 | `modelcontextprotocol.io/specification/{2026-07-28,2025-11-25}/basic/authorization`、`modelcontextprotocol.io/extensions/auth/*`、`github.com/modelcontextprotocol/ext-auth` raw mdx | A1 DPoP |
| S15 | `modelcontextprotocol.io/extensions/overview.md`、`/extensions/{tasks,skills}/overview`、`/seps/2127-mcp-server-cards`、`github.com/modelcontextprotocol/ext-*/.../apps.mdx`、`ext-server-card/README.md` | A2 扩展映射与阶段冲突 |
| S16 | `github.com/modelcontextprotocol/registry` 的 `docs/reference/server-json/draft/server.schema.json`、`docs/reference/api/{generic-registry-api,official-registry-api}.md`、`openapi.yaml`、README | A3/A4 |
| S17 | `modelcontextprotocol.io/docs/2026-07-28/tutorials/security/local-server-security.md`、`/specification/2026-07-28/basic/security_best_practices`、`llms.txt` | A5 |
| S18 | `webmachinelearning.github.io/community`、`github.com/webmachinelearning/webmcp` | A6 |
| S19 | `a2a-protocol.org/latest/specification/`、`/latest/topics/extensions/`、`modelcontextprotocol.io/seps` | B1/B2 |
| S20 | `learn.microsoft.com/.../task-scheduler-schema`、`.../schtasks`、`man7.org/linux/man-pages/man5/crontab.5.html`、`freedesktop.org/.../systemd.timer.html`、`systemd.time.html` | B3 |
| S21 | `developers.openai.com/codex/app/automations`（→ ChatGPT Learn Scheduled tasks）、`help.openai.com/en/articles/10291617-scheduled-tasks-in-chatgpt`、`code.claude.com/docs/en/routines` | B4 / X1 / X2 |
| S22 | `platform.openai.com/docs/api-reference/chat/create`、`github.com/openai/openai-python` 的 `types/shared/function_definition.py`、`chat/chat_completion*.py` | C1 |
| S23 | `developers.openai.com/plugins/build/chatgpt-ui`、`modelcontextprotocol.io/extensions/apps/overview`、`ext-apps/specification/2026-01-26/apps.mdx` | C2 |
| S24 | `github.com/openresponses/openresponses` 的 README / CHANGELOG.md / CHARTER.md / MAINTAINERS.md、`openresponses.org/specification/2026-04-24` | C3 |
| S25 | `docs.vllm.ai/.../openai_compatible_server/`、`docs.ollama.com/api/openai-compatibility`、`docs.together.ai/docs/inference/openai-compatibility`、`console.groq.com/docs/openai`、`docs.litellm.ai/docs/providers/openai_compatible` | C4 |
| S26 | `linuxfoundation.org/press/linux-foundation-announces-the-formation-of-the-agentic-ai-foundation`、`.../agentic-ai-foundation-surpasses-300-members-in-less-than-one-year`、`aaif.io/working-groups`、`/about` | D1/D2 |
| S27 | `aaif.io/blog/a2a-joins-aaif`、`a2a-protocol.org/latest/blog/2026/08/27/a-new-chapter-for-a2a-joining-the-agentic-ai-foundation/` | D3 |
| S28 | `github.com/ag-ui-protocol/ag-ui` 的 `sdks/typescript/packages/core/src/generated/types.ts`、README、CODEOWNERS、`docs.ag-ui.com/concepts/events` | D4 |
| S29 | `github.com/agentskills/agentskills` 的 GOVERNANCE.md / MAINTAINERS.md、`aaif.io/blog/agent-skills-sharing-team-expertise-across-ai-agents`、LF 2026-10-22 新闻稿、`agentskills.io` | D5 |
| S30 | `std.samr.gov.cn/gb/search/gbQueryPage?searchText=GB%2FZ%20185`、`openstd.samr.gov.cn/bzgk/gb/std_list?...`、`std.samr.gov.cn/gb/search/gbDetailed?id=...` | E1/E2/E3 |
| S31 | `github.com/open-telemetry/semantic-conventions-genai` 的 `model/manifest.yaml`、`model/{gen-ai,mcp}/*.yaml`、`docs/gen-ai/*.md`、`RELEASING.md`、`README.md` | E4 |
| S32 | `reference/goose/Cargo.toml`（本地只读白名单） | F1/F2/F3 |
| S33 | `crates.io/api/v1/crates/{rmcp/3.4.1,agent-client-protocol/2.2.0,agent-client-protocol-schema/1.9.1}`、`docs.rs/rmcp/3.4.1/src/rmcp/model.rs.html`、`docs.rs/agent-client-protocol-schema/1.9.1`、`agentclientprotocol.com/protocol/v1/initialization` | F1/F2 |
| S34 | `github.com/aaif-goose/goose` tags / releases API | F3 |

> `B` 级线索（**不作结论**）：百度百科 / 腾讯云开发者社区关于 WebMCP、Chrome 146 早期预览、AAIF「250+ 成员」「30 余家」、A2A 加入日期的 CSDN 与 Forbes 转述。原报告第 6.5 节的排除规则同样适用于本轮。

---

## 8. 关联与待裁定

[原调研报告](agent-standards-landscape.md) · [README](../../README.md) · [evidence.md](evidence.md) · [upstream.md](upstream.md) · [ADR 0002](../decisions/0002-host-and-protocol.md) · [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md)

第 2 节的 X1–X8 是否回填原报告正文、第 5 节的 5 项是否裁定，均**等用户示下**；本轮未擅自修改任何既有结论。
