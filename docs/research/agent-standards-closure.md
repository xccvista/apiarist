# Agent 标准体系调研：收敛闭合与 provider 支撑裁定

日期：2026-11-09（第四轮 / 收官轮，承接 [原报告](agent-standards-landscape.md)、[UNKNOWN 追查](agent-standards-unknown-followup.md)、[vLLM 专题](vllm-function-calling.md)）· 状态：**用户裁定 `USER`** + 一手事实 `FACT/A` / `FACT/A-` + 二手材料 `B`（不作结论）+ 终局 `UNKNOWN` 分类 + 适用性建议 `DESIGN` + 待裁定 `OPEN`。
标记体系见 [README](../../README.md)，证据等级定义见 [evidence.md](evidence.md)。

> **2026-11-10 后续（本文件写就之后）**：第 7 节 **F4（MCP 版本选择）已由用户裁定为 dual-era `auto`**，见 [ADR 0010](../decisions/0010-mcp-client-integration.md)；[MCP 接入研究](mcp-integration.md) 与 [P1 实机证据](probes/2026-11-10-mcp/RESULT.md) 已落盘。下方 F4 两处已同步改写；**其余 T4 项仍 `OPEN`**，不因本轮一并视为已裁定。
>
> **本轮定位**：不再做全景调研，只做**闭合**——把前三轮全部 `UNKNOWN` 逐项给出终局类别、终止理由与「再次推进的必要条件」，使本系列不再存在「待办式 UNKNOWN」；同时登记用户本轮新增的 provider 支撑裁定。检索截止 **2026-11-09**。
> **引用基准**：本系列四轮的**最终结论以本文档为准**。既有三份报告正文按原文保留以便审计，各在开头加一条交叉引用警示；是否把更正回填正文，属文档维护动作，等用户裁定（第 7 节）。
> **文件改动**：新建本文档；仅在既有三份报告开头各加一条交叉引用警示，**未改其正文结论**；未改 evidence.md / upstream.md / ADR 0001–0004 / README 能力线。工作区中 `README.md` 现存的未提交改动来自更早的 goose 能力对照登记，与本轮无关。
> **证据纪律**：`A` = 官方规范 / 官方文档 / 官方仓库原始文件，且逐字回读；`A-` = 官方域名索引片段、官方仓库实验分支、或由复核回报而本轮未亲自逐字验证全文的一手入口；`B` 只作线索，不作结论；「官方未提及」不得写成「官方不提供」；否定命题不得写成「已证实不存在」。本轮子代理回报的关键反证（DPoP、AAIF 认证、SEP-3392、Registry 版本链、OpenAI 逐字描述）**均已由主代理另取一手入口亲自回读**，未直接采信转述。

---

## 1. 结论先行

### 1.1 四轮之后，最初问题的最终答案

用户最初的问题是「现在的 agent 功能开发是不是已经有一系列标准」。四轮核完，答案不是一张清单，而是**五种成色并存**：

| 成色 | 代表 | 能否作为 apiarist 的依赖依据 |
|---|---|---|
| **正式 / 开放规范** | MCP `2026-07-28`、A2A `v1.0.0`、ACP 协议版本 `1`、AG-UI 事件 schema、RFC 5545 / RFC 3339、CloudEvents、Open Responses（dated releases）、OpenTelemetry GenAI semconv（`development`） | 可以，但须**钉版本**；MCP 2026-07-28 与 2025-11-25 线格式不兼容 |
| **指导性技术文件** | GB/Z 185.1~185.7—2026（7 部分全部 `指导性技术文件`、`现行`） | 不构成强制适用；全文未取到，合规评估须先取全文 |
| **行业约定 / 事实标准** | AGENTS.md、Agent Skills（`SKILL.md` + progressive disclosure）、OpenAI-compatible 请求形状 | 可作形态参考，不是能力契约 |
| **厂商私有契约** | OpenAI / Anthropic / Gemini 的 tool calling 字段；vLLM 的 L1–L4 实现契约；Codex RRULE 编辑、Claude Code `/fire` | 必须**按家适配 + 能力探测**，不可假设字段全覆盖 |
| **明确无标准** | 跨厂商**定时调度协议**；跨厂商 **OpenAI-compatible 兼容认证**；**模型侧 function calling 统一格式**（靠 30+ 个 tool parser 翻译） | 只能自研，不能等标准 |

闭合后最需要记住的三条：

1. **MCP Tasks ≠ 定时任务，A2A Task ≠ 定时任务**；时间表达层有标准（RFC 5545 RRULE / RFC 3339 / cron 方言），**触发与调度层没有跨厂商协议标准**。第二轮 X1 已反证「平台没有任何互操作接口」：私有接口确实存在（RRULE 编辑、`/fire` HTTP POST、Compliance API、共享任务链接、MCP connectors），只是不构成标准。
2. **「模型服务商提供工具调用标准」在企业私有部署里最不成立**。vLLM 的 function calling 是 L1 部署配置 + L2 请求契约 + L3 解码约束 + L4 执行边界四层叠加，其中 L1/L3/L4 全在 OpenAI API 规范之外；官方逐字承认 `suffix` 不支持、`user` 忽略、`parallel_tool_calls=true` 不保证多个调用。
3. **工具执行边界不总在应用侧**。vLLM Responses + `type: "mcp"` / `--tool-server` 路径下，推理服务端作为 MCP client 执行工具（X9）；而 MCP 官方 `Local Server Security` 明写 "The protocol does not require this"（pin tool definitions）。两者同向指向：**安全强制点必须放在宿主平台侧**。

### 1.2 本轮新收口与新增更正

| 项目 | 数量 / 编号 |
|---|---|
| **本轮完全收口为 `FACT/A`** | 6 组：C1 逐字 docstring、A1 DPoP 生态、A2 阶段口径、A3/A4 Registry 生效版本、C2 反向引用、E3 GB/Z 英文名 |
| **本轮结构性闭合**（确认在已穷尽的一手入口内不存在，不再挂起） | 5 组：C3 成熟度标签/组织名单、C4 跨厂商认证、D4 AG-UI 治理主体、V3 vLLM 跑过 compliance 的痕迹、F3 goose 1.58.0 来源 |
| **本轮新增事实性更正** | **X10–X14**（见第 4 节），其中 **X10、X11 推翻前两轮结论** |
| **本轮新增 `USER` 裁定** | **2 条**（U-2026-11-09-01 / 02，见第 2 节） |

> ⚠️ **两处必须改口的旧结论**：
> - **X10 / A1**：原报告「该页未出现 DPoP → UNKNOWN」、第二轮「所查官方授权页与两个官方授权扩展均未定义 DPoP；全生态仍 UNKNOWN」——**生态内确有 DPoP 定义与实现**（ext-auth 实验分支规范、typescript-sdk `dpop.ts`、SEP-1932、roadmap），只是不在 Stable 核心 / 稳定扩展、且各 SDK 支持不一。
> - **X11 / D2**：第二轮「官方页面全无 conformance / certification 字样 → 只能写未提及」——**字面上不成立**。Linux Foundation Training 官方提供 **MCPA 个人技能认证**（90 分钟在线监考选择题、5 个域、$250、Beginner、有效期 2 年）。准确说法是「官方有**人员**认证，**产品一致性认证**仍未明示」。

### 1.3 「闭合」的定义

本文档把 `UNKNOWN` 从「待办」改为**终局状态**，共五类：

| 终局 | 含义 | 是否还可靠外部检索推进 |
|---|---|---|
| **T1 已核实** | 已有可回读一手事实，写成 `FACT/A` 或 `FACT/A-` | 否（已完成） |
| **T2 结构性事实缺口** | 官方未明示、否定命题不可证伪、或依赖登录/付费/动态 JS/PDF 全文；已列明穷尽的入口 | 否（检索方法不可解，除非官方发布新材料） |
| **T3 需实机 / 非检索手段** | 必须本地运行 vLLM / goose、固定 commit 编译、或人工取全文 | 否（已移出外部调研范围，转入内部验证清单） |
| **T4 属 `USER` 裁定** | 事实层已给足，选择权不在代理 | 否（等裁定；裁定后可由代理执行后续动作） |
| **T5 时效保留** | 检索截止点之后的任何版本更新 | 是（重新开启一轮，条件是新版本发布） |

全量台账与按类计数见第 5 节。

---

## 2. 本轮新增 `USER` 裁定（2026-11-09）

用户原话逐字：

```text
1. 先以开源的vllm，作为支撑的目标吧，后续的其他模型的私有模型协议，暂时先以 goose的原生实现作为基础
2. 再次分析和调研UNKNOWN 事项，将该系列的调研收敛闭合
```

| 编号 | 裁定内容 | 状态 |
|---|---|---|
| **U-2026-11-09-01** | apiarist 未来 provider 适配的**首要支撑目标为开源 vLLM**（企业级私有部署推理服务） | `USER`，生效 2026-11-09 |
| **U-2026-11-09-02** | **其他模型的私有协议，暂以 goose 的原生实现为基础** | `USER`，生效 2026-11-09；含「暂时」限定，可后续修订 |

第 2 条是本轮的调研任务，已在本文档执行完毕。

### 2.1 裁定的边界解释（代理 `DESIGN`，不是裁定本身）

按 [ADR 0003](../decisions/0003-native-gui-and-reference-only.md) 与 [upstream.md](upstream.md) 的既有 `USER` / `DESIGN`：`reference/goose` 是**只读源码参考快照，不是 apiarist 代码、不是 fork、不是事实权威；apiarist 内核与视图自研；不整棵复用**。因此 U-2026-11-09-02 唯一不与既有裁定冲突的解读是：

> **「以 goose 的 provider 分层与协议适配形态作为参照基线」**，而不是「把 goose 源码 / `goose_providers` crate / 依赖版本搬进 apiarist」。

若用户意图是**直接复用源码**，须另行明确裁定：该行为受 [upstream.md](upstream.md) 第 5 节 Apache-2.0 §4 约束（保留 LICENSE 全文、版权声明、修改声明、逐文件记录来源与改动），且与 ADR 0003「不整棵复用」冲突。此项列为 **O5**（第 7 节），本轮按上述解读执行。

### 2.2 裁定落到技术事实上：vLLM 与 goose 的分工

结合第 3 节的本地一手事实与 [vLLM 专题](vllm-function-calling.md) 的四层结论：

- **vLLM 侧（首要目标）**：apiarist 必须覆盖 L1–L4，而不能只构造 L2 请求体。`--tool-call-parser`、`--chat-template`、`--tool-strict-level`、`--tool-server`、`VLLM_ENFORCE_STRICT_TOOL_CALLING` 都是**服务端部署配置**；同一份请求体在不同配置下行为不同。因此需要有**显式能力探测 + 回归用例**（vLLM 专题 6.2 第 1/2 条 `DESIGN`），并对 `--api-key` 只覆盖 `/v1` `/v2` `/inference` `/cohere` 前缀、`/invocations` 不受认证这一条做隔离设计。
- **goose 侧（其他私有协议的基础）**：其原生实现提供「通用 `openai_compatible` 抽象 + 少量专属格式层 + 大量 provider 定义」的三段结构（第 3 节）。可借鉴的是**分层与注册方式**，不是具体协议字段。
- **二者交叉点**：goose **没有 vLLM 专属 provider**（第 3 节）。vLLM 若只走 goose 的通用 OpenAI-compatible 抽象，会丢掉 vLLM 特有的 L1/L3 约束表达能力——这正是 U-2026-11-09-01 把 vLLM 单列为首要目标的必要性所在。

### 2.3 登记范围

本轮**只在本文档登记 `USER` 裁定**，未写入 ADR / README / architecture.md。若需把它固化为架构决策记录（例如新增 ADR 或修订 ADR 0002 的 provider 边界），属独立文档动作，见第 7 节 **O3**。本轮未改动任何既有 `DESIGN`。

---

## 3. goose 原生 provider 实现的一手事实（`FACT/A`，本地只读白名单）

全部回读自 `reference/goose/crates/goose/src/providers/**`（[upstream.md](upstream.md) 第 2 节只读白名单），路径可复核。按 `upstream.md`，这些是**实现参考，不是 apiarist 已有能力，也不是事实权威**。

### 3.1 三段结构

`providers/mod.rs:1-100` 列出 65 个 `.rs` 模块，可归为三段：

1. **通用 OpenAI-compatible 抽象**（`mod.rs:71-73` 逐字）：
```rust
pub mod openai_compatible {
    pub use goose_providers::openai_compatible::*;
}
```
   白名单内可见 **11 处**复用该抽象的导入：`avian.rs:3`、`azure.rs:7`、`bedrock.rs:9`、`chatgpt_codex.rs:8`、`gcpvertexai.rs:30`、`githubcopilot.rs:4,33`、`gondola.rs:3`、`huggingface.rs:8`、`kimicode.rs:28`、`litellm.rs:17`、`nanogpt.rs:3`，用到 `OpenAiCompatibleProvider`、`handle_status`、`stream_openai_compat`、`stream_responses_compat`、`handle_response_openai_compat`、`map_http_error_to_provider_error`、`sanitize_url`。
2. **专属格式层**：`providers/formats/` 仅 3 个文件——`mod.rs`、`bedrock.rs`、`gcpvertexai.rs`。`mod.rs` 把 `anthropic` / `databricks` / `google` / `openrouter` / `snowflake` re-export 自 `goose_providers::formats::*`，只有 `bedrock` / `gcpvertexai` 是本地实现；`google` 另有一层 `create_request` 包装（读 `GEMINI25_THINKING_BUDGET`）。
3. **provider 定义与注册**：`openai_def.rs`、`anthropic_def.rs`、`azure_foundry_def.rs`、`databricks_def.rs` / `databricks_v2_def.rs`、`google_def.rs`、`ollama_def.rs`、`openrouter_def.rs`、`snowflake_def.rs`、`muse_code_def.rs` 等，加 `inventory/registrations.rs` 与 `provider_registry.rs`。另有 ACP 类适配器（`claude_acp`、`codex_acp`、`copilot_acp`、`amp_acp`、`pi_acp`）、OAuth 类（`oauth.rs`、`oauth_device_flow.rs`、`gcpauth.rs`、`azureauth.rs`、`xai_oauth.rs`）与 `toolshim.rs`。

### 3.2 OpenAI provider 的端点解析（`openai_def.rs:60-88` 逐字注释）

```rust
    // Priority (highest first):
    //   1. OPENAI_HOST env var — session override (deprecated but still
    //      honoured so that `OPENAI_HOST=… goose` keeps working)
    //   2. OPENAI_BASE_URL (env or config) — ecosystem-standard
    //   3. OPENAI_HOST from config file — persisted by `goose configure`
    //   4. Default "https://api.openai.com"
    //
    // OPENAI_BASE_URL is parsed into host + query params + a flag
    // indicating whether the URL included a /v1 path segment.  When /v1
    // is present the default base_path is "v1/chat/completions";
    // otherwise "chat/completions" to match the OpenAI SDK convention.
```
另有 `OPENAI_BASE_PATH` 显式优先、`OPENAI_CUSTOM_HEADERS`、`AuthMethod::BearerToken` / `AuthMethod::NoAuth`、`OPENAI_TIMEOUT`。

→ **这就是「以 goose 原生实现为基础」最可直接借鉴的一点**：用可配置的 `host + base_path + custom headers + auth method` 表达「同一套请求形状对接不同私有端点」，并对 `/v1` 有无做路径归一化。

### 3.3 两条必须写清的边界（`FACT/A` + `UNKNOWN`）

- **没有 vLLM 专属 provider**：对 `providers/` 全目录检索 `vllm` / `openai_compatible` 字符串，`vllm` **零命中**；`openai_compatible` 全部命中都是上述通用抽象。故 vLLM 在 goose 里只能落在通用抽象上，不能作为「goose 已支持 vLLM」引用。
- **`custom_provider_config.rs` 不是自定义 provider 结构**：全文只有一个 `ConfigKeyResolver<'a>` 及其 `KeyResolver::resolve_key` 实现（转调 `Config::get_secret`），用于声明式 provider 的密钥解析。不得据此写成「goose 有通用自定义 provider 配置器」。
- **`goose_providers` crate 不在只读白名单**：`openai_compatible` 的真实实现、`formats::*` 的字段细节、`ProviderDef` trait 的完整契约都在该 crate 内，**本轮未读 → `UNKNOWN`**（T3）。按 `upstream.md` 不越界读取。

### 3.4 版本口径（`FACT/A`）

`api.github.com/repos/aaif-goose/goose/tags?per_page=10` 首 10 条逐字：`v2.0.0-rc-04-27-0`、`v2.0-rc-04-27-0`、`v2-rc.1`、`v1.57.0`、`v1.56.0`、`v1.55.0`、`v1.54.0`、`v1.53.0`、`v1.52.0`、`v1.51.0`。**无 `v1.58.0`**；最高稳定 tag 仍为 `v1.57.0`（与第二轮 F3 一致），另有 v2 预发布 tag。本地快照 `Cargo.toml` 的 `1.58.0` 来源仍 `UNKNOWN`，且快照无 `.git`，按 `upstream.md` **不得建立固定基线表述**。

---

## 4. 本轮换源复核：新增事实与更正 X10–X14

### X10 · MCP DPoP：**推翻「全生态仍 UNKNOWN」**（原报告 3.2、第二轮 A1）

前两轮只穷举了授权规范正文与 `ext-auth` 的两个 Stable 扩展，因而写成「全生态仍 UNKNOWN」。本轮换源，逐字回读到：

- `github.com/modelcontextprotocol/ext-auth` **实验分支** `paulc/sep3392-4-dpop-experimental` 的 `specification/experimental/dpop.mdx`，标题 `# DPoP Profile for MCP`：
```text
This extension specifies OAuth 2.0 Demonstrating Proof-of-Possession at the Application Layer (DPoP) ([RFC 9449](https://datatracker.ietf.org/doc/html/rfc9449)) as an optional extension for the Model Context Protocol (MCP) to support sender-constrained access tokens.
```
```text
This extension is OPTIONAL for MCP implementations. When supported:
```
  并要求 `Authorization: DPoP` scheme + `DPoP` header、`iat` ±5 分钟、401 + `WWW-Authenticate`、Authorization Server Metadata 的 `dpop_signing_alg_values_supported`、以及 `dpop_bound_access_tokens` 客户端注册字段。文中仍有 `**Open Question:**` 未决项。
- `github.com/modelcontextprotocol/typescript-sdk` `packages/client/src/client/dpop.ts`（**已实现**）：
```typescript
 * Implements the client half of {@link https://datatracker.ietf.org/doc/html/rfc9449 | RFC 9449},
 * adopted by MCP as the draft extension
 * {@link https://github.com/modelcontextprotocol/ext-auth/blob/main/specification/draft/dpop-extension.mdx | SEP-1932}.
```
```typescript
 * This module is opt-in — nothing here runs unless a caller creates a {@linkcode DpopSession}
 * and wires it into {@linkcode OAuthClientProvider.dpop} (see `auth.ts`) or a {@linkcode withDpop}
 * middleware (see `middleware.ts`). Existing Bearer-token flows are unaffected.
```
  含 `generateDpopKeyPair`、`accessTokenHash`、`DpopSession.buildProof`、`isDpopNonceChallenge`、`DPOP_SUPPORTED_ALGS`，以及 RFC 7638 `cnf.jkt` thumbprint。

**准确表述（`FACT/A`）**：DPoP 在 MCP 生态内**有定义、有实现**，但位于**实验/草稿层**：规范在 `ext-auth` 的实验分支（非 `main` 的 Stable 目录）、SEP-1932 PR 状态 open、typescript-sdk 已实现且 opt-in、python-sdk 仅在 ROADMAP 且 conformance expected-failures 明写未实现 proof、rust-sdk `OAUTH_SUPPORT.md` 明写不支持（`A-`，复核回报）。核心授权规范两版仍只写 `Authorization: Bearer` 且 "Access tokens **MUST NOT** be included in the URI query string"。
→ **不得**写成「MCP 已标准化 DPoP」，也**不得**再写「生态内未定义 DPoP」。

### X11 · AAIF 一致性认证：**推翻「官方页面无 certification 字样」**（第二轮 D2）

`training.linuxfoundation.org/certification/model-context-protocol-associate-mcpa/` 逐字：

```text
Achieve the foundational MCPA and prove you understand MCP concepts, use cases, and implementation considerations.
```
```text
Earn a vendor-neutral credential aligned with emerging AI engineering, platform engineering, and AI governance roles
```
```text
This exam is an online, proctored, multiple-choice exam.
```
域与占比：MCP Fundamentals **16%**、Architecture & Components **14%**、Interactions & Execution **26%**、Security & Governance **24%**、Use Cases & Ecosystem **20%**；`$250`、Beginner、**Duration of Exam 90 minutes**、Certification Valid for 2 Years。页面还写 "Please refer to the [latest release 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28) when preparing for the certification exam." —— 这是 MCP 2026-07-28 为现行版本的又一 A 级佐证。

**准确表述（`FACT/A`）**：Linux Foundation Training 提供 **MCPA 个人技能认证**（vendor-neutral credential、考试、2 年有效），**不是产品一致性认证**。`aaif.io/blog` 索引本轮未见该新闻稿（AAIF 侧新闻稿标题由复核回报，本轮未亲自回读 → `A-`）。产品/实现的 conformance certification program **仍未明示** → T2；`conformance suite` 字样出现在 AAIF 博客正文（`A-`，指向 `modelcontextprotocol/conformance` 与 `ojcp-org/conformance`）。不得写成「AAIF 不提供一致性认证」，也不得把 MCPA 当作产品合规依据。

### X12 · C2 反向引用：**「MCP Apps overview 未列 ChatGPT」需精确化**（第二轮 C2 剩余项）

- 仍成立：`modelcontextprotocol.io/extensions/apps/overview` 的 `## Client support` 段落列 Claude / Claude Desktop / VS Code GitHub Copilot / Microsoft 365 Copilot / Goose / Postman / MCPJam / Archestra.AI，**未列 ChatGPT**。
- **被反证的是「反向引用缺失」**：官方 `modelcontextprotocol.io/extensions/client-matrix.md`（标题 `# Extension Support Matrix`）的 Support matrix **列出 `[ChatGPT](https://chatgpt.com/)`**；`ext-apps` 仓库 README 的 `## Supported Clients` 也含 ChatGPT badge：
```html
<a href="https://developers.openai.com/apps-sdk/mcp-apps-in-chatgpt/"><img src="https://img.shields.io/badge/ChatGPT-docs-74aa9c?logo=openai&logoColor=white" alt="ChatGPT"></a>
```
- `client-matrix.md` 同时给出 4 个扩展的明示 identifier（含 MCP Apps = `io.modelcontextprotocol/ui`），并逐字声明：
```text
> This list is maintained by the community.
```
  → 该矩阵是**官方域名、社区维护**，标 `A-`；其 identifier 表仍是一手依据，但支持打勾状态不可当认证结论。
- OpenAI 官方文档（Apps SDK / Plugins / ChatGPT UI）**仍无** `io.modelcontextprotocol/ui` 字面串，用的是 `_meta.ui.resourceUri`、`"text/html;profile=mcp-app"`、`@modelcontextprotocol/ext-apps`；X8「ChatGPT implements the open MCP Apps standard」的同一规范结论不变。

### X13 · MCP 扩展阶段与 Registry 版本：**A2 / A3 / A4 剩余项完全收口**

**A2 阶段口径冲突已解释**（`modelcontextprotocol.io/seps/3392-extension-lifecycle.md`，`Status: Final`、`Created: 2026-09-25`、`Type: Process`）Transition 表逐字：

```markdown
| Repository | Stage at Final | Specification moves to |
| - | - | - |
| `ext-apps`, `ext-auth` | Stable | `specification/stable/` |
| `ext-skills`, `ext-tasks` | Beta | `specification/beta/` |
| `ext-server-card` | Beta | `specification/beta/` |
| `experimental-ext-interceptors`, `experimental-ext-variants`, `experimental-ext-triggers-events`, `experimental-ext-tool-annotations` | Experimental | No change |
```
Backward Compatibility 逐字：

```markdown
* `ext-skills`, `ext-tasks` and `ext-server-card` are classified as Beta. Their identifiers and wire behavior do not change. Their specifications move to `specification/beta/`, which breaks links to the old paths on the default branch.
* The classified extensions need no new SEP. Their existing SEPs, including SEP-2127 for `ext-server-card`, count as the SEP for the stage assigned, and they keep their identifiers and wire behavior. Their existing SEPs do not state an intended destination, so the Extension Maintainers of each Beta extension record one on the extensions page.
* An extension's identifier is fixed when the extension is created and does not change when its stage changes.
```

→ 三处冲突是**维度 + 时差**：SEP-2127 的 `Final` 是**提案状态**，仓库 README 的 `Experimental` 是 2026-08-12 前旧态，SEP-3392（2026-09-25）才是阶段终局裁定。**Server Cards 阶段 = Beta**（`FACT/A`）。但 identifier **具体串仍 UNKNOWN**：全站 `llms-full.txt` 的所有 `io.modelcontextprotocol/...` 中无 server-card，只有通用格式规则 `{vendor-prefix}/{extension-name}`；按「identifier 固定且不随阶段变化」也**不得**据 slug 推定。→ A2 拆为 T1（阶段）+ T2（identifier 专名）。

**A3/A4 生效版本已确定**（`github.com/modelcontextprotocol/registry`）：
```go
	// CurrentSchemaVersion is the current supported schema version date
	CurrentSchemaVersion = "2025-12-11"
	// CurrentSchemaURL is the full URL to the current schema
	CurrentSchemaURL = "https://static.modelcontextprotocol.io/schemas/" + CurrentSchemaVersion + "/server.schema.json"
```
`docs/reference/server-json/CHANGELOG.md` 版本链逐字：`## Draft (Unreleased)` → `## 2025-12-11` → `2025-10-17` → `2025-10-11` → `2025-09-29` → `2025-09-16` → `2025-07-09`，且 `2025-10-11` 节写 `Schema version: 2025-09-29 → 2025-10-11`（即 09-29 已被逐版取代）。`docs/reference/api/openapi.yaml` 顶部逐字：
```yaml
openapi: 3.1.0
jsonSchemaDialect: "https://json-schema.org/draft/2020-12/schema"
$id: https://modelcontextprotocol.io/schemas/draft/2025-12-01/server-registry-openapi
info:
  title: MCP Server Registry API
  version: "2025-12-01"
  summary: API for discovering and accessing MCP server metadata
  description: |
    Specification for a theoretical REST API that serves up metadata about MCP servers.
```
→ `2025-12-11` 是 **server.json schema 当前生效版**；`2025-12-01` 是**该 OpenAPI 文档自身的 `info.version`**（且 `$id` 含 `draft/`），与 README「2025-10-24 API freeze v0.1」的 `/v0.1/servers` 路径稳定性里程碑分属**三个不同对象**。第二轮「两版 schema 何者生效 / 版本关系」UNKNOWN **完全收口**。

### X14 · Open Responses 与 C1 / C4：**逐字 docstring 到手，认证类问题结构性闭合**

**C1 完全收口**（`developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create.md` 逐字）：

```text
- `tools: optional array of ChatCompletionTool`

  A list of tools the model may call. You can provide either
  [custom tools](/api/docs/guides/function-calling#custom-tools) or
  [function tools](/api/docs/guides/function-calling).
```
```text
- `parallel_tool_calls: optional boolean (default: true)`

  Whether to enable [parallel function calling](/api/docs/guides/function-calling#parallel-function-calling) during tool use.
```
官方 `openai-openapi` 仓库默认分支是 **`main`（不是 `master`）**，文件 `openapi.yaml` 约 4.3 MB / 12.5 万行，可通过 GitHub **git blob API**（`api.github.com/repos/openai/openai-openapi/git/blobs/{sha}`，base64 全文）取回；`raw.githubusercontent.com` / jsdelivr / GitHub blob 网页 / `platform.openai.com` 均失败（4.3 MB 超限 / Cloudflare 拦截）。该 blob 全文由复核回报，本轮主代理的 WebFetch 只回读到开头片段，**故本文以官方 markdown 页为亲自逐字回读依据，blob 仅标 `A-` 路径证据**，不把转述冒充逐字引用。→ **C1 从「仍 UNKNOWN」改为 `FACT/A` 已核实**；vLLM 实现侧的 `FACT/A-` 与规范原文不再互相替代。

**C3 / C4 结构性闭合**（限定已穷尽的一手入口）：

- Open Responses 的 **dated releases**（`2026-01-15`、`2026-04-24`）已核实；但 README / CHANGELOG / CHARTER / GOVERNANCE 页 / CONTRIBUTING / MAINTAINERS / releases / specification / 首页 / LF 新闻稿中**无 draft / stable / experimental / release stage 成熟度标签**，**无「正式贡献组织名单」字段**（只有 9 名 TSC voting members 的个人 affiliation），`releases` 页逐字 `"There aren't any releases here"`，`GOVERNANCE.md` 不存在（只有无扩展名 `CONTRIBUTING` 与 `/governance` 页）。→ T2：在已穷尽的一手文件内**不存在**。
- `openresponses.org/compliance` 源 `src/pages/compliance.mdx` 逐字只有 `<h1 class="page-title">Acceptance Tests</h1>`、`Test any API endpoint for Open Responses specification compliance...` 与 `<ComplianceTester client:load ... />`；**无 provider 清单、无已发布结果、无 certified 标识**。`bin/compliance-test.ts` 亲自回读：默认 `model: "gpt-4o-mini"`，示例 `--base-url http://localhost:8000/v1`，全文**无 `vllm` / `vLLM`**，输出只打印到终端或 `--json` 写本地，**不向任何 provider 列表发布结果**；`.github/workflows/pr-acceptance.yml` 不跑该脚本（`A-`，复核回报）。官网 Community logo 含 `alt="vLLM"`（`A-`），但那是社区标识，**不是**「跑过测试」的证据；issues 中第三方自述（如 #20）为 `B` 级，不作结论。→ **V3「vLLM 是否跑过该套件」闭合为 T2：官方渠道结构性不可得，且该脚本本身不产生可发布结果。**
- 跨厂商 OpenAI-compatible 正式兼容矩阵 / conformance certification / 认证名单：多轮换源仅命中各厂商自述兼容、Together 自家端点状态表、Open Responses 自助测试器、OpenAI Help Center 的「OpenAI Certified 應用程式」（ChatGPT 应用认证，非 API 兼容认证）与 `B` 级中文材料。→ **C4 闭合为 T2**：否定命题无法靠有限抓取证伪，写成「在已穷尽的一手入口内未发现」，**不写成「不存在」**。

### 4.6 版本号与国标元数据的补强（`FACT/A`）

- `api.github.com/repos/vllm-project/vllm/releases/latest`：`tag_name: "v0.33.0rc3"`、`name: "v0.33.0"`、`published_at: "2026-11-02T10:10:05Z"`、`prerelease: false`、`draft: false`。→ vLLM **最新已发布数字版本 = 0.33.0**（tag 带 `rc3` 后缀）。但 `latest` docs 通道与 `main` 分支 raw **具体对应哪个 commit / tag 仍 UNKNOWN**（T2 V1b），引用源码结论仍须固定 commit / tag（vLLM 专题第 6.2 条第 5 条不变）。
- `openstd.samr.gov.cn/bzgk/gb/newGbInfo?hcno=BD79A8E88A70EBAEAC179367A0F8778E` 本轮成功回读，逐字：`标准号：GB/Z 185.7-2026`、`中文标准名称：人工智能 智能体互联 第7部分：智能体工具调用`、`英文标准名称：Artificial intelligence—Agent interconnection—Part 7：Agent tool invocation`、`标准状态：现行`、`发布日期 2026-05-22`、`CCS L79`、`ICS 35.100`，页面含「在线预览」「下载标准」按钮。→ **第 7 部分英文名已核实（E3 部分收口）**；全文条款、与 MCP/A2A 引用关系、其余部分英文名仍 T2。页面含 `noFullText`: `'该标准暂无全文，请等待更新'` i18n 模板串但同时存在预览/下载按钮（`A-`，复核回报），**不得**写成「官方不提供全文」。

---

## 5. 全量终局台账

每行一项；「再次推进条件」为 **—** 表示该项已闭合、不再作为待办。编号沿用 [追查报告](agent-standards-unknown-followup.md) 的 A1–G1，本轮新增以 `V`（vLLM 专题）与 `O`（裁定）标注。

| 终局 | # | 主题 | 结论 / 终止理由 | 再次推进条件 |
|---|---|---|---|---|
| T1 | A1 | MCP DPoP 全生态 | **X10 更正**：生态内有定义（ext-auth 实验分支 `dpop.mdx`、SEP-1932）与实现（typescript-sdk `dpop.ts`）；不在 Stable 核心/稳定扩展，各 SDK 支持不一 | — |
| T1 | A2a | 官方扩展 identifier 映射 | 5 个明示；`client-matrix.md` 再证 `io.modelcontextprotocol/ui`；通用格式 `{vendor-prefix}/{extension-name}` | — |
| T1 | A2b | Server Cards 阶段口径冲突 | **X13**：SEP-3392（Final / 2026-09-25）裁定 `ext-server-card` = Beta、迁 `specification/beta/`；三处冲突属维度+时差 | — |
| T1 | A3 | Registry `server.json` schema | draft-07、`required` name/description/version；**X13**：`CurrentSchemaVersion = "2025-12-11"` 生效，09-29 已被版本链逐版取代 | — |
| T1 | A4 | Registry discovery API | `GET /v0.1/servers` 等 6 条 path；**X13**：`openapi.yaml` 的 `2025-12-01` 是该 OpenAPI 文档 `info.version`，与 API freeze v0.1 分属不同对象 | — |
| T1 | A5 | tool description trust 专章 | 2026-07-28 `Local Server Security`；"The protocol does not require this"（pin tool definitions） | — |
| T1 | B3 | OS 调度器一手文档 | Task Scheduler XSD / `crontab(5)` / `systemd.timer` 三套方言互异 | — |
| T1 | B4 | 平台调度互操作接口 | **X1 反证**：RRULE 编辑、`/fire` HTTP POST、Compliance API、共享任务链接、MCP connectors | — |
| T1 | C1 | Chat Completions 字段级契约 | **X14 完全收口**：`tools` / `parallel_tool_calls` 官方逐字 docstring + `default: true`；vLLM 实现侧另有 `FACT/A-` | — |
| T1 | C2 | Apps SDK ↔ MCP Apps | **X8 同一规范**；**X12 精确化**：`apps/overview` 未列 ChatGPT，但 `client-matrix` 与 `ext-apps` README 已列 | — |
| T1 | C3a | Open Responses 版本机制 | dated releases（`2026-01-15` / `2026-04-24`），非 semver；immutable | — |
| T1 | D1 | AAIF 成立 | **2025-12-09**，LF 官方新闻稿；会员数官方口径 305（2026-10-22） | — |
| T1 | D3 | A2A 加入 AAIF 两日期 | 8/17 AAIF 官方博客、8/27 A2A 官方博客，均为 `A` 级不同主体公告 | — |
| T1 | D4a | AG-UI 事件枚举 | `EventType` 31 项，源 `ag-ui.com/spec/1.0/schema.json` | — |
| T1 | D5 | Agent Skills 治理 | 四层 TSC；无唯一 maintainer；Anthropic 是原创/捐赠方，AAIF 是托管方 | — |
| T1 | E1/E2 | GB/Z 185 名称与性质 | 7 部分官方 JSON；第 2 部分「身份码」（X5）；全部 `指导性技术文件`、`现行`、`2026-05-22` | — |
| T1 | E3a | GB/Z 185.7 英文名 | **本轮**：`Artificial intelligence—Agent interconnection—Part 7：Agent tool invocation` | — |
| T1 | E4 | OTel GenAI 新仓库 | `stability: development`、`schema_url .../gen-ai-dev/1.42.0-dev`；agent spans / MCP spans / events / metrics | — |
| T1 | F1 | `rmcp 3.4.1` → MCP 版本 | **X3**：实现 2026-07-28 且兼容 2025-11-25；`LATEST` 常量滞后，不得据其反推 | — |
| T1 | F2 | ACP 版本 | 协议版本 **1**；`2.2.0` / `1.9.1` 是 crate semver，不是协议版本 | — |
| T1 | V1a | vLLM 最新已发布版本 | **本轮**：`v0.33.0`（tag `v0.33.0rc3`，2026-11-02） | — |
| T1 | U1/U2 | provider 支撑目标 | **本轮 `USER` 裁定**（第 2 节） | 用户后续修订 |
| T2 | A2c | Server Cards identifier 专名 | 全站 `llms-full.txt` 无该串；只有格式规则，且「identifier 固定」禁止据 slug 推定 | 官方明示 identifier |
| T2 | A6 | WebMCP 正式 W3C 阶段标签 | W3C WebML **Community Group** 孵化交付物、未进 WG；Recommendation / Working Draft 标签官方未给 | W3C 正式立项 |
| T2 | A7 | MCP 核心 `server/tools` 正文的 tool description trust 条款 / SEP-1024 | 本轮未逐字读；A5 已由专章覆盖，**不影响既有结论** | 需要时单独深挖 |
| T2 | B1/B2 | 整个生态绝无 scheduling 扩展 | 规范正文 + 两个官方全量索引均无；**否定命题不可证伪**，`ext-*` / 仓库 tree 未穷举 | 官方发布调度扩展 |
| T2 | B5 | 同一条定时规则跨平台导入导出 | 官方文档未提 ≠ 不支持；无一手依据 | 厂商公开导入导出格式 |
| T2 | C3b | Open Responses 成熟度标签 / 正式贡献组织名单 | 已穷尽 README/CHANGELOG/CHARTER/GOVERNANCE/CONTRIBUTING/MAINTAINERS/releases/spec/首页/LF 稿，均无该字段 | 官方新增 status 字段或名单 |
| T2 | C4 | 跨厂商 OpenAI-compatible 正式矩阵 / 认证 | 已穷尽入口仅见各家自述、自家状态表、自助测试器；**写成「未发现」，不写「不存在」** | 跨厂商组织发布 conformance program |
| T2 | D2b | 产品一致性认证 | **X11**：官方有 MCPA **个人**认证；产品/实现 conformance certification 仍未明示 | 官方发布产品认证计划 |
| T2 | D4b | AG-UI 唯一 maintainer / 治理主体 | 官方无 `maintained by` 逐字句、无 GOVERNANCE.md / TSC 文件；CODEOWNERS 仅线索 | 官方发布治理文件 |
| T2 | D5b | Agent Skills `independent` 措辞 / TSC Representative | 官方未用 `independent`；MAINTAINERS 写 `Not yet designated` | 官方更新措辞 / 指定代表 |
| T2 | E3b | GB/Z 185 全文条款、与 MCP/A2A 引用关系、其余英文名 | `newGbInfo` 200 空响应 / `showGb` 返回同一详情 HTML / PDF 不可解析；页面同时有预览与下载按钮及 `noFullText` 模板串，**不得写「官方不提供」** | 人工浏览器取全文 / 正式出版 |
| T2 | E4b | OTel `model/a2a/*` 与 `mcp/metrics.yaml` 逐字属性 / 最新 tag | 本轮未逐文件读；README `## Schema URL` 仍 `TODO`；不影响 E4 稳定性结论 | 需要时逐文件读 |
| T2 | F3 | 本地快照 goose `1.58.0` 来源 | 官方 tags 无 `v1.58.0`（最高稳定 `v1.57.0`，另有 v2 rc）；快照无 `.git`，按 upstream.md 不建立基线 | 快照取得 commit 元数据 |
| T2 | V1b | `latest` docs / `main` raw 与已发布版本对应关系 | 版本数字已核实，但文档通道与源码分支的 commit 对应关系官方未标注 | 官方在 docs 标注版本 |
| T2 | V2 | vLLM 依赖的 MCP SDK 版本 / 多版本兼容策略 | 观察到 `initialize()` + SSE 与 2026-07-28 无状态化形态差异，但缺 SDK 版本证据；**禁止写「仅支持旧版」或「不合规」** | 固定版本后读依赖清单 |
| T2 | V3 | vLLM 是否跑过 Open Responses compliance suite | **X14**：官方仓库无一手痕迹；脚本不产生可发布结果；Community logo 不是测试证据 | provider 自行公布结果 |
| T2 | C1n | `openai-openapi` blob 全文逐字 | 已由官方 markdown 页等价收口；blob 4.3 MB 本轮只回读开头片段，标 `A-` 路径证据，不再列为缺口 | — |
| T3 | P1 | apiarist 侧 vLLM 实测 | parser 选择 / strict 三档 / `parallel_tool_calls` / `--api-key` 边界 / server-side MCP 执行，须本地部署 | 已移出外部调研，转入实现阶段回归用例 |
| T3 | P2 | goose `openai_compatible` 抽象真实能力 | 实现在 `goose_providers` crate，**不在只读白名单**，本轮未读 | 需放宽白名单或实机运行；按 upstream.md 不擅自读 |
| T3 | P3 | vLLM `--tool-server` 的 MCP SDK 版本与传输行为 | 须固定 vLLM tag 后读 requirements / 实机抓包 | 实现阶段固定版本 |
| T3 | P4 | Windows 构建链 / Slint 中文 IME / wgpu adapter | 沿用 [upstream.md](upstream.md) 第 6 节 UNKNOWN，需目标 Windows 实测 | 实现阶段 |
| T3 | P5 | GB/Z 185 全文获取 | 需浏览器 / 人工下载，非检索工具可解 | 人工取得后重开合规评估 |
| T4 | F4 | apiarist 若实现 MCP 选 `2026-07-28` 还是兼容 `2025-11-25` | 事实层已给足（两版线格式不兼容、`rmcp 3.4.1` 已实现新版、生态仍大量旧版） | **已裁定（`USER` 2026-11-10）：dual-era `auto`**，见 [ADR 0010](../decisions/0010-mcp-client-integration.md)；modern / legacy 两端均实机跑通（[证据](probes/2026-11-10-mcp/RESULT.md)） |
| T4 | F4b | apiarist 是否提供定时任务 / 调度能力 | 涉及 README「明确不做：任务/步骤状态库」与 ADR 0002「不与 ACP 并行的领域协议」 | **等 `USER` 裁定** |
| T4 | O1 | 工具执行边界是否覆盖「推理服务端发起的调用」 | X9 后新增；与 evidence.md「Permission requests are advisory」、ADR 0004「平台侧强制」形成新边界 | **等 `USER` 裁定** |
| T4 | O2 | 是否把 X1–X14 回填三份既有报告正文 | 本轮只加交叉引用警示，正文按原文保留以便审计 | **等 `USER` 裁定**（文档维护动作） |
| T4 | O3 | 是否把 U1/U2 固化进 ADR / README / architecture.md | 本轮只在本文档登记 `USER` | **等 `USER` 裁定** |
| T4 | O4 | 是否更新 evidence.md / upstream.md / ADR 0004 证据链 | 前三轮均列为待裁定，本轮仍未改 | **等 `USER` 裁定** |
| T4 | O5 | 「以 goose 原生实现为基础」是否允许直接复用源码 | 当前按 `DESIGN` 解读为「参照基线」；直接复用受 Apache-2.0 §4 约束且与 ADR 0003 冲突 | **等 `USER` 明确** |
| T4 | O6 | GB/Z 185 是否纳入对外分发 / 国内合规评估 | 须先取到全文（P5） | **等 `USER` 裁定 + P5** |
| T5 | G1 | 检索截止 **2026-11-09** | 此后任何版本更新未覆盖 | 新版本发布后重开一轮 |

### 5.1 按终局计数

| 终局 | 项数 | 性质 |
|---|---|---|
| **T1 已核实** | 22 | 含本轮新增 A1 / A2a / A2b / C1 / E3a / V1a / U1 / U2 等 |
| **T2 结构性事实缺口** | 17 | 已列明穷尽入口与终止理由，不再是「待办」 |
| **T3 需实机 / 非检索手段** | 5 | 已移出外部调研范围 |
| **T4 属 `USER` 裁定** | 8 | 事实层已给足，等用户裁定；本轮另已裁定 U1/U2（归 T1） |
| **T5 时效保留** | 1 | 截止 2026-11-09 |
| **合计** | **53** | 全部有终局，无「待办式 UNKNOWN」 |

---

## 6. UNKNOWN 的闭合规则与内部验证清单

本轮之所以能把 17 项从 `UNKNOWN` 闭合为 T2，依据的是四条方法规则，后续引用本系列时同样适用：

1. **否定命题不可证伪**：「整个生态绝无 X」「官方不提供 Y」不能靠有限抓取成立。只能写「在已穷尽的一手入口内未发现」，并列出穷尽了什么。
2. **「未提及」≠「不提供」**：第二轮 D2 的教训（X11），以及 E3b 的 `noFullText` 模板串与预览/下载按钮并存，都说明这一点。
3. **官方域名不等于官方认证**：`client-matrix.md` 逐字 "This list is maintained by the community"；Open Responses `/compliance` 是自助测试器、无 certified 标识；Community logo 含 vLLM 不是测试结果。这类一律 `A-`。
4. **实现 ≠ 规范**：vLLM 源码是「一家实现如何对齐 OpenAI」，`openai-openapi` / 官方 API reference 才是规范原文；`rmcp` 的 SDK README 与源码 `LATEST` 常量、crate semver 与协议版本都是三层不同对象（X3 / F2）。

**转入实现阶段的验证清单（P1–P5，不再属于调研）**：

| 项 | 触发条件 | 期望产出 |
|---|---|---|
| P1 | 固定 vLLM tag 并部署 | 能力探测表 + 回归用例（覆盖 `tool_choice` 四值、`strict` 三档、parser、`parallel_tool_calls`、`--api-key` 边界） |
| P2 | 决定借鉴 goose 分层 | 若需读 `goose_providers` crate，须先由用户放宽 [upstream.md](upstream.md) 白名单 |
| P3 | 启用 `--tool-server` / `type: "mcp"` | 抓包确认 MCP SDK 版本与传输形态，再判断与 2026-07-28 的关系 |
| P4 | Windows 实现环境落地 | 构建链 / IME / adapter 实测记录 |
| P5 | 需要合规结论 | 人工取得 GB/Z 185 全文后重开 O6 |

---

## 7. 剩余 `USER` 裁定项

本轮已裁定 **U-2026-11-09-01 / 02**（provider 支撑目标）。其余仍按 README 状态纪律挂 `OPEN`，**代理不代为决定**：

| # | 待裁定 | 裁定后可由代理执行的动作 |
|---|---|---|
| F4 | MCP 版本选择 | **已完成（2026-11-10）**：新增 [ADR 0010](../decisions/0010-mcp-client-integration.md)（不修订 ADR 0002），钉 `protocol_version = "auto"` dual-era；`server/discover` 与 `initialize` 两条路径均实机跑通 |
| F4b | 是否做定时/调度 | 若做，按 RFC 5545 RRULE + 自研调度器，并复核 README「明确不做」边界 |
| O1 | 工具执行边界是否覆盖推理服务端调用 | 补强 ADR 0004 / evidence.md 的强制点定义 |
| O2 | X1–X14 是否回填三份报告正文 | 外科式回填并保留审计说明 |
| O3 | U1/U2 是否固化进 ADR / README | 新增或修订架构文档 |
| O4 | 是否更新 evidence.md / upstream.md / ADR 0004 | 证据链登记 |
| O5 | 是否允许直接复用 goose 源码 | 若允许，按 Apache-2.0 §4 建立逐文件来源与改动记录 |
| O6 | GB/Z 185 合规评估 | 须先完成 P5 |

> 本轮**未新增除 U1/U2 以外的任何 `USER` 裁定，未改动既有 `DESIGN`**；第 2.1 / 2.2 / 6 节均为代理建议。

---

## 8. 本轮新增一手来源（S46–S62）

| # | 来源 | 用于 | 等级 |
|---|---|---|---|
| S46 | `developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create.md` | C1 逐字 docstring | `A` |
| S47 | `api.github.com/repos/openai/openai-openapi/git/blobs/fc7ba2d8…`（`openapi.yaml@main`，4.3 MB / ~125812 行） | C1 路径证据（本轮只回读开头，全文由复核回报） | `A-` |
| S48 | `modelcontextprotocol.io/seps/3392-extension-lifecycle.md` | A2b / X13 阶段裁定 | `A` |
| S49 | `github.com/modelcontextprotocol/registry` 的 `pkg/model/constants.go`、`docs/reference/server-json/CHANGELOG.md`、`docs/reference/api/openapi.yaml` | A3/A4 / X13 版本链 | `A` |
| S50 | `modelcontextprotocol.io/extensions/client-matrix.md` | X12 identifier 与 ChatGPT | `A-`（官方域名，社区维护） |
| S51 | `github.com/modelcontextprotocol/ext-apps` README `## Supported Clients` | X12 ChatGPT 反向引用 | `A` |
| S52 | `github.com/modelcontextprotocol/ext-auth` 实验分支 `specification/experimental/dpop.mdx` | X10 DPoP 规范 | `A-`（实验分支） |
| S53 | `github.com/modelcontextprotocol/typescript-sdk` `packages/client/src/client/dpop.ts` | X10 DPoP 实现 | `A` |
| S54 | python-sdk `ROADMAP.md` / `expected-failures.yml`、rust-sdk `OAUTH_SUPPORT.md`、规范仓库 `docs/development/roadmap.mdx` | X10 各 SDK 支持差异（复核回报） | `A-` |
| S55 | `training.linuxfoundation.org/certification/model-context-protocol-associate-mcpa/` | X11 MCPA 认证 | `A` |
| S56 | `training.linuxfoundation.org/emerging-technologies/` | X11 认证分类与价格 | `A` |
| S57 | `aaif.io/blog` 索引 | D2b（本轮未见 MCPA 新闻稿；AAIF 侧标题由复核回报 `A-`） | `A` |
| S58 | `openstd.samr.gov.cn/bzgk/gb/newGbInfo?hcno=BD79A8E88A70EBAEAC179367A0F8778E` | E3a 英文名与元数据 | `A` |
| S59 | `api.github.com/repos/aaif-goose/goose/tags?per_page=10` | F3 / 3.4 版本口径 | `A` |
| S60 | `api.github.com/repos/vllm-project/vllm/releases/latest` | V1a 最新发布版本 | `A` |
| S61 | `github.com/openresponses/openresponses` 的 `bin/compliance-test.ts`、`src/pages/compliance.mdx`、`.github/workflows/pr-acceptance.yml`、README / CHANGELOG / CHARTER / MAINTAINERS / releases、`openresponses.org/compliance` | C3b / C4 / V3 / X14 | `A`（脚本与页面亲自回读）/ `A-`（其余复核回报） |
| S62 | `reference/goose/crates/goose/src/providers/**`（本地只读白名单：`mod.rs`、`openai_def.rs`、`custom_provider_config.rs`、`formats/mod.rs`、`litellm.rs`、`huggingface.rs`、`inventory/registrations.rs` 等） | 第 3 节 goose provider 三段结构 | `A` |

> `B` 级线索（**不作结论**）：第三方 vLLM 评测、中文博客对 OpenAI-compatible 的转述、Open Responses issues 中第三方自述 compliance、各类「MCP 与 function calling 区别」综述、GB/Z 185 主管机构转载说明。前三份报告第 6.5 / 7 / 7 节的排除规则同样适用于本轮。
> **版本口径**：S46 / S48–S60 为官方页面或仓库默认分支，均未钉版本；引用时须固定 commit / tag 或注明检索日期 2026-11-09。
> **链接校验说明**：第 4 节 X14 的 OpenAI 逐字摘录内含官方原文自带的站内相对链接（`/api/docs/guides/function-calling`），属**引用原文**而非本文档链接；本地链接校验时应排除以 `/` 开头的站内路径。为保留逐字，不改写这些链接。

---

## 9. 关联与系列闭合声明

[原调研报告](agent-standards-landscape.md) · [UNKNOWN 追查与更正](agent-standards-unknown-followup.md) · [vLLM function calling 专题](vllm-function-calling.md) · [README](../../README.md) · [evidence.md](evidence.md) · [upstream.md](upstream.md) · [ADR 0002](../decisions/0002-host-and-protocol.md) · [ADR 0003](../decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md)

**本系列调研至此闭合**：全部 `UNKNOWN` 已归入 T1–T5 并给出终止理由，不再有待办式缺口；provider 支撑目标已登记为 `USER` 裁定。后续重新开启调研的条件只有两类——(a) 官方发布新版本 / 新材料（T5 与新 T2 项）；(b) 用户裁定 O1–O6 或完成 P1–P5 后需要新的事实核实。
