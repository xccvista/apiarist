# MCP 接入 apiarist 的落地研究（作为内核可选工具来源）

日期：2026-11-10 · 状态：一手事实 `FACT/A` / `FACT/A-` + 本地可回读事实 `FACT/A` + 工程方案 `DESIGN` + 待用户裁定 `OPEN` + 未实测 `UNKNOWN`。
标记体系见 [README](../../README.md)，证据等级定义见 [evidence.md](evidence.md)。

> **范围**：只研究「apiarist 常驻内核作为 **MCP client**，把外部 MCP server 的工具接进现有工具循环」，对应 [ADR 0002](../decisions/0002-host-and-protocol.md)「MCP 仅作为内核可选的工具接入方式」与 [blueprint T-02](../blueprint.md)「MCP 作为可选接入方式之一」。**不**把跨宿主通用性当主目标、**不**新建第二套状态库、**不**引入与 ACP 并行的领域协议（[README 明确不做](../../README.md)）。
>
> **本轮文件改动**：只新增本报告。未改任何产品代码、未改 ADR / README / architecture.md / security.md / evidence.md，未新增 `USER` 裁定，未改动既有 `DESIGN`。工作区原有的未提交改动与本轮无关。
>
> **与既有四轮调研的关系**：[标准体系调研](agent-standards-landscape.md) → [UNKNOWN 追查](agent-standards-unknown-followup.md) → [vLLM 专题](vllm-function-calling.md) → [收敛闭合](agent-standards-closure.md) 已把规范事实层做实，并把 **F4「apiarist 若实现 MCP 选 `2026-07-28` 还是兼容 `2025-11-25`」留作 `USER` 裁定（T4）**。
>
> **2026-11-10 后续（本文件写就之后）**：用户指令「按照建议进行处理吧」＝逐条采纳第 1 节结论与第 7 节建议值，**F4 / M1–M8 已由用户裁定**。裁定记录见 [ADR 0010](../decisions/0010-mcp-client-integration.md)，实现与实测见 [P1 验证记录](probes/2026-11-10-mcp/RESULT.md)。第 7 节表格现为**裁定结果**，不再是 `OPEN`；本文件其余 `DESIGN` / `UNKNOWN` 表述保留研究当时的原样，实测收敛情况以验证记录与 ADR 0010 为准。
>
> **检索截止 2026-11-10**。本轮未做实机验证：未在本机编译 `rmcp`、未连过真实 MCP server、未验证 Windows Job Object 继承行为、未测 vLLM/Qwen3 档位对复杂 JSON Schema 的接受度，一律见第 8 节 `UNKNOWN`。

---

## 1. 结论先行

| # | 结论 | 等级 |
|---|---|---|
| 1 | **接入点在 `tools` 层，不在协议层**：MCP 只是「另一批工具定义 + 另一个执行后端」。现有 `run_prompt` 的工具循环、`record_tool_result` 落库、`context::build_messages` 回灌、`tool/update` 推视图四条链路均可原样复用，无需改 ACP 单通道或状态库表结构 | `DESIGN` |
| 2 | **现行协议已与旧版线格式不兼容**：`2026-07-28` 移除 `initialize` 握手与协议级 session，改为每请求自带 `_meta`；`server/discover` 是 server `MUST`。按哪个版本实现、是否兼容旧生态，已按建议裁定为 **dual-era（`auto`）**（ADR 0010 M1 = F4） | `FACT/A` + `USER`（2026-11-10） |
| 3 | **推荐路径：用 `rmcp 3.9.0` 做双时代（dual-era）client，先只上 stdio**。它已声明实现 `2026-07-28` 并兼容 `2025-11-25`，且提供 `ClientLifecycleMode::Auto` 正好对应规范要求的 stdio `server/discover` 探测 + 旧版回退；本机 rustc 1.99.0 满足其 `rust_version 1.88` | `FACT/A` + `DESIGN` |
| 4 | **MCP 工具必须走现有 `Broker` 授权，且不能按「整个 server」记忆**。外部 server 是独立进程，能力不受 apiarist 文件门控约束；规范只给 `SHOULD` 级人工介入，安全强制点必须在宿主侧 | `FACT/A` + `DESIGN` |
| 5 | **必须如实登记边界**：MCP server 与 `run_script` 同属「获批后可绕过文件门控」的进程内约定级能力。接入后验证的是**协议与内核行为**，**不是隔离强度**；[ADR 0006](../decisions/0006-agent-tools-and-permission.md) 的纪律偏离条款原样适用 | `DESIGN` |
| 6 | **最小可交付闭环**：配置 `[[mcp]]` → stdio 子进程 → `server/discover` 探测 → `tools/list` → 前缀化注入 `tools` → 授权 → `tools/call` → 结果文本化 → 落库回灌 → 停机清理子进程 → 端到端断言脚本 | `DESIGN` |

---

## 2. 事实基线（`FACT/A`，一手规范逐字回读）

### 2.1 版本与无状态化

- 现行权威版本 **`2026-07-28`**（`specification/latest` 指向该版）。〔本轮 S63；既有调研 S1〕
- [changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog) 逐字：`Make MCP stateless: remove the initialize/notifications/initialized handshake. Every request now carries its protocol version and client capabilities in _meta`；`Add server/discover: servers MUST implement this RPC`；`All results now carry a required resultType field: "complete" ... Clients MUST treat results from earlier-protocol servers that omit the field as "complete"`；`Require ttlMs and cacheScope fields on results returned by tools/list ...`。〔S63〕
- 每个请求的 `params._meta` **必带** `io.modelcontextprotocol/protocolVersion` 与 `io.modelcontextprotocol/clientCapabilities`（Required=Yes）；`clientInfo` 为 No 但 `Clients SHOULD include ... on every request`。缺必填字段 server `MUST` 回 `-32602`；缺能力回 `-32021`；版本不支持回 `-32022` `UnsupportedProtocolVersionError` 并列出 `supported`。〔S65〕
- **`clientInfo` / `serverInfo` 是自报、协议不验证**：`SHOULD NOT ... rely on them for security decisions`。因此不能用 server 自报的 `name` 做工具名消歧或信任判定。〔S65、S68〕
- 兼容模型为 **Modern（≥2026-07-28）/ Legacy（≤2025-11-25 握手制）/ Dual-era**；客户端 `SHOULD` 缓存 era 判定结果。stdio 探测：`server/discover` 返回 `DiscoverResult` → modern；返回可识别的 modern 错误 → modern 但换版本；其它错误或超时 → legacy 并回退 `initialize`。HTTP 探测：先发现代请求，`400` 时**先读响应体**是否为可识别 modern JSON-RPC 错误，再决定是否回退。〔S64、S66、S67〕

### 2.2 传输

**stdio**（`FACT/A`，〔S66〕）：

- newline-delimited UTF-8 JSON-RPC，消息内 `MUST NOT contain embedded newlines`；server `MUST NOT` 往 stdout 写非协议内容，client `MUST NOT` 往 stdin 写非协议内容；stderr 仅供日志且 `SHOULD NOT` 被当作错误信号。
- 单向性：client 只发 requests/notifications；server 只发 responses/notifications，**server 不再发起 JSON-RPC request**（服务端要输入改走 MRTR `InputRequiredResult`）。
- 取消：`notifications/cancelled`；停机顺序 = 关 stdin → 等进程退出 → 超时则用 `TerminateProcess` 或 **Job Objects**；进程意外退出 `SHOULD` 重启（无状态使得在途请求可直接重试）。
- **Backward Compatibility 的 fallback 不得绑定某个具体错误码**：旧 server 的响应是实现自定义的（常见 `-32601`/`-32602`）或干脆不回。

**Streamable HTTP**（`FACT/A`，〔S67〕）：

- 单个 endpoint，每条 JSON-RPC 消息一个 POST；`Accept` **必须**同时列 `application/json` 与 `text/event-stream`；`MCP-Protocol-Version` 必须与 body `_meta` 一致，`Mcp-Method` / `Mcp-Name` 为合规必需头；头体不一致 server `MUST` 回 `400` + `-32020 HeaderMismatch`。
- `x-mcp-header` 参数镜像头：client `MUST` 支持、非法定义 `MUST` 排除该工具；stdio 传输 `MAY` 忽略。
- 取消 = 关闭该请求的 SSE 响应流；`Last-Event-ID` 续传、GET 流、`Mcp-Session-Id` 均已移除。
- server 侧 `MUST` 校验 `Origin`（DNS rebinding），本地 `SHOULD` 只绑 `127.0.0.1`。**注意这是 server 义务**；apiarist 作为 client 只需保证不把远程 HTTP server 当成本机可信来源。
- HTTP+SSE（2024-11-05）为 Deprecated，新实现 `SHOULD NOT` 采用。

### 2.3 工具契约与安全

`FACT/A`，〔S69、S67〕：

- server `MUST` 声明 `tools` capability 才响应 `tools/list`；结果 `MAY` 为空、`MUST NOT` 随连接变化、`SHOULD` 确定性顺序（利于 prompt cache）。
- `inputSchema` `MUST` 是有效 JSON Schema object（无 `$schema` 默认 2020-12）；`outputSchema` 可选，一旦给出 server `MUST` 返回符合结构、`client SHOULD` 校验；`structuredContent` 与模型 structured outputs 无关。
- **命名**：`SHOULD` 1–128 字符、仅 `[A-Za-z0-9_.-]`；聚合多 server 时 `SHOULD` 自行加前缀消歧，且 **`serverInfo.name` 不保证唯一、`SHOULD NOT` 被用作消歧依据**。
- **信任**：`clients MUST consider tool annotations to be untrusted unless they come from trusted servers`；官方 `Local Server Security` 专章把工具名/描述列为「模型会当作指令读的不可信输入」，明确 `The protocol does not require this`（指 pin tool definitions），即「固定工具定义 / 变更再确认」是**宿主属性**而非协议保证。〔既有 A5，来源 S17〕
- **错误**：协议错误走 JSON-RPC `error`；工具执行错误走 `result.isError: true`，`Clients SHOULD provide tool execution errors to language models`；`resultType: "input_required"` 时须以**新的 JSON-RPC id** 带 `inputResponses` / `requestState` 重试原请求。
- **人工介入**：`there SHOULD always be a human in the loop with the ability to deny tool invocations`；client `SHOULD` 展示工具输入、校验结果、设超时、记录审计日志。
- **Authorization 是 `OPTIONAL`**，stdio `SHOULD NOT` 走该规范（凭据从环境取）；规范自述 `MCP itself cannot enforce these security principles at the protocol level`。〔既有标准调研 3.3、7.3，`FACT/A`〕
- **`$ref`**：`MUST NOT` 自动解引用网络 URI；opt-in 模式 `MUST` 默认关闭，`SHOULD` 拒绝 loopback / link-local / 私网。〔S65〕

### 2.4 Rust SDK 与本机事实

| 项 | 事实 | 来源 / 等级 |
|---|---|---|
| `rmcp` 当前版本 | `3.9.0`，`created_at 2026-11-05T16:07:10Z`，`rust_version 1.88`，`edition 2024`，Apache-2.0，仓库 `github.com/modelcontextprotocol/rust-sdk` | crates.io API `FACT/A`〔S70〕 |
| 协议支持（README 逐字） | `This SDK implements the stable MCP 2026-07-28 specification while remaining fully compatible with the 2025-11-25 release and earlier versions.`；`ClientLifecycleMode::Discover` / `Auto { preferred_versions, legacy_version }`；`ProtocolVersion::V_2026_07_28` / `V_2025_11_25` | 官方 README `main` 分支，未钉 commit → `FACT/A-`〔S71〕 |
| client features | `client`、`transport-child-process`、`transport-io`、`transport-streamable-http-client-reqwest`、`client-side-sse`、`transport-worker`；README 明写**不提供** legacy HTTP+SSE transport | 〔S70、S71〕 |
| 本机工具链 | `rustc 1.99.0` / `cargo 1.99.0`（2026-11-10 本机回读） | `FACT/A`〔S73〕 |
| 上游快照依赖 | `reference/goose/Cargo.toml:21` 为 `rmcp = { version = "3.4.1", default-features = false, features = ["schemars"] }`；既有 X3 已核实 3.4.1 亦实现 2026-07-28 且源码 `LATEST` 常量滞后，**不得据常量反推协议版本** | 本地快照 `FACT/A-`，非事实权威〔S72、既有 X3〕 |

> `rmcp 3.9.0` 的 `edition 2024` / `rust_version 1.88` 与 apiarist workspace 的 `edition 2021` 不冲突（依赖可各自使用不同 edition），本机 1.99.0 ≥ 1.88。**但未实机编译验证** → `UNKNOWN`（第 8 节）。

### 2.5 上游 goose 参考实现（`FACT/A-`，只读参考，非事实权威）

按 [upstream.md](upstream.md)，以下只作工程形态参考，不是 apiarist 能力、不是结论依据：

- 配置：`ExtensionEntry { enabled, config }`；`ExtensionConfig` 用 `#[serde(tag = "type")]` 分 `Stdio{cmd,args,envs,timeout,cwd,bundled,available_tools}` / `Builtin` / `Platform` / `StreamableHttp{uri,headers,timeout,client_id,client_secret_key,scopes,available_tools}`；`available_tools` 为空表示全放行，否则按名过滤。〔`config/extensions.rs`、`agents/extension.rs`〕
- 工具前缀：`agents/extension_manager/mod.rs` 用 `format!("{}__{}", self.key, tool.name)`，并有 `normalize_input_schema`；`McpClient` 对 `list_tools` 做分页、`call_tool` 用 `tokio::select!` 接取消/超时（默认 300s）。
- stdio：`Command::new(...).args(...).envs(...)`，按需补 PATH 与 `current_dir`，`CREATE_NO_WINDOW`（Windows），stderr piped 用于初始化失败诊断；`SSE is unsupported, migrate to streamable_http`。**未见 Windows 侧显式的宿主退出 kill 子进程**（Job Object / kill_on_drop）；Unix 侧有 `PR_SET_PDEATHSIG` + 专用回收线程。
- 权限：非 MCP 专有，走通用 `ToolInspectionManager`，实机证据 F10 记录「默认 `auto` 全程无审批请求」；prompt injection 检测默认关闭；**未见**把工具描述当不可信输入的处理，也**未见** `structuredContent` / `isError` 的专门映射。
- 结论：**可借鉴的是「配置形态 + 工具前缀 + 白名单 + 超时取消」**；不可照搬的是它的默认审批策略与信任模型（与 apiarist 的 ADR 0006 相悖）。

---

## 3. apiarist 现状对照（本地源码可回读，`FACT/A`）

| 现有能力 | 位置 | 现状 | 接入 MCP 需要的改动 |
|---|---|---|---|
| 工具定义 | `crates/apiarist-core/src/tools.rs:71` `definitions()` | 同步、无参、返回 6 个 `Value` | 保持纯函数不变；在 `run_prompt` 里追加 MCP 定义（`DESIGN`） |
| 工具执行 | `tools.rs:148` `execute()` | `match name` 分发，未知工具报「未知工具」 | 未知分支转查 `McpRegistry`；`ToolEnv` 增 `mcp` 引用 |
| 工具循环 | `endpoint.rs:776–981`，`tools: Some(tools::definitions())` 在 `:792` | 最多 8 回合（`:25`），串行执行，取消补结果 | 只改 `:792` 一行 + 工具结果文本化，循环骨架不动 |
| 结果落库 / 回灌 | `endpoint.rs:993` `record_tool_result`；`context.rs:95–137`；`state.rs:40` `tool_json` | tool 消息存 `{toolCallId,name,arguments,ok}` | 不动表结构；可选在 `tool_json` 加 `mcpServer`/`mcpTool` 便于审计 |
| 授权 | `permission.rs:49` `Need{Fs,Exec,Env}`、`:40` `Grant`、`:102 covers`、`:130 ask` | `permission/request` 通知 + `permission/reply`，允许 `allow_once`/`allow_session`/`deny` | 新增 `Need::Mcp{server,tool}` 与 `Grant::Mcp`；`kind` 增 `"mcp"` |
| 配置 | `config.rs:38` `ApiaristConfig{ provider: Vec<...> }`、`:87` `resolved_api_key` | `apiarist.toml` 的 `[[provider]]`；`env:VAR` 密钥 | 增 `mcp: Vec<McpServerConfig>`（serde default），密钥复用 `env:` 解析 |
| 内核启动 / 停机 | `server.rs:74` `App`、`:112` `apply_config`、`:101–106` 停机 | provider 在开放端口前加载；停机只删 `endpoint.json` | `App` 加 `mcp: Arc<McpRegistry>`；停机时显式关 stdin / 等退出 / 强杀 |
| 进程生命周期 | `crates/apiarist-core/Cargo.toml:25` `windows-sys` Job Objects；ADR 0007 | 视图↔内核父子绑定、`KILL_ON_JOB_CLOSE` | MCP 子进程继承 Job；按 [blueprint T-04](../blueprint.md) **禁 BREAKAWAY**，且 Job **非安全边界** |
| 模型档位 | `tool_profile.rs:113` `shape_messages` | Qwen3/Strata 合并连续 tool 消息，靠 `name` 加前缀区分 | 前缀化工具名必须能被该函数取到（沿用 `tool_json.name`） |

**不改的部分（`DESIGN`）**：loopback WS 的 `initialize` / `session/prompt` 等 ACP 兼容方法、`messages` 表结构、`session/update` / `tool/update` 通知形状、CLI 与 GUI 共用同一通道的格局。MCP 管理端点沿用 `_apiarist/*` 命名空间，不构成「与 ACP 并行的领域协议」。

---

## 4. 接入设计（`DESIGN`，非用户裁定）

### 4.1 三种选型

| 方案 | 内容 | 优点 | 代价 / 风险 | 建议 |
|---|---|---|---|---|
| **A. `rmcp 3.9.0`（推荐）** | 依赖 `client` + `transport-child-process`（+后继 HTTP features），用 `ClientLifecycleMode::Auto` 做双时代 | 线格式、版本回退、HTTP 标准头、SSE 解析、MRTR 都由 SDK 承担；官方 SDK 声明双版本 | 新增较大依赖（3.9.0 约 45.9k Rust 行、`crate_size` 677 KB）；需接受其 `rust_version 1.88` / edition 2024；SDK API 需实机验证 | **首选** |
| **B. 自研最小 client** | 只写 stdio newline JSON-RPC + `server/discover`/`tools/list`/`tools/call` 三个方法 | 零新依赖、完全可控、契合「自研内核」 | 新旧版本探测、`$ref`、`x-mcp-header`、MRTR、HTTP 头体校验都得自己扛；规范演进时长期维护成本高 | 备选（仅在拒绝新依赖时） |
| **C. 暂不接入** | 只保留配置占位与文档 | 零风险 | 无能力增量 | 若 F4 等裁定长期未定，可先保持现状 |

> 选 A 与 [ADR 0003](../decisions/0003-native-gui-and-reference-only.md)「不整棵复用上游 goose」不冲突：引入的是**官方协议 SDK 依赖**，不是复制上游源码，不触发 Apache-2.0 §4 的逐文件来源义务（[upstream.md](upstream.md) 第 5 节）。

### 4.2 模块划分

新增 `crates/apiarist-core/src/mcp/`：`config.rs`（TOML 结构 + `env:` 解析）、`transport.rs`（stdio 子进程 / HTTP client 的构建与收尾）、`registry.rs`（`McpRegistry`：server 状态、`tools/list` 缓存、工具定义快照、`call` 分发、`shutdown`）、`schema.rs`（`normalize_input_schema`、白名单与冲突检测）、`convert.rs`（`content` / `structuredContent` / `isError` → `ToolOutcome`）。`lib.rs` 加 `pub mod mcp;`。

### 4.3 配置形态（示意，`DESIGN`）

```toml
# 与 [[provider]] 并列，走同一套 apiarist.toml 查找顺序
[[mcp]]
name = "fs"                       # apiarist 侧 id：工具前缀与授权粒度都用它，不用 serverInfo.name
enabled = true
transport = "stdio"               # V1 只支持 stdio；"http" 留待 P2
command = "npx"
args = ["-y", "@modelcontextprotocol/server-filesystem", "D:/work"]
# env = { TOKEN = "env:MCP_FS_TOKEN" }   # 复用 config::resolved_api_key 的 env: 规则
# cwd = "D:/work"                       # 可选；缺省用内核当前目录
available_tools = ["read_file", "list_directory"]  # 白名单；空 = 全部（不建议）
timeout_secs = 120
# protocol_version = "auto"      # auto（默认，双时代探测）/ 2026-07-28 / 2025-11-25

# [[mcp]]
# name = "remote"
# transport = "http"
# url = "http://127.0.0.1:8931/mcp"
# headers = { Authorization = "env:MCP_REMOTE_TOKEN" }
```

**默认白名单非空**：官方 `Local Server Security` 指出工具目录本身是注入面、且 server 可在批准后悄悄改定义（rug pull）。V1 用「配置里显式列名 + 启动后对 `tools/list` 结果做名称/schema 快照，变化即标记 server 为 `changed` 并要求重新确认」来落地 pin，快照放**内存**，不新增表（数据契约 ADR 仍 `OPEN`）。

### 4.4 启动、探测与停机

1. `server::run` 在 `apply_config` 同阶段、开放端口**之前**构建 `McpRegistry`；单个 server 连接失败只告警不阻断启动（与 provider 一致，`server.rs:66–72`）。
2. 连接走 `ClientLifecycleMode::Auto { preferred_versions: [V_2026_07_28], legacy_version: Some(V_2025_11_25) }`；era 判定结果缓存在 registry 内。若用户把 `protocol_version` 钉成单值，则改用 `Discover` 或 legacy `initialize` 单一路径（**F4 裁定后定**）。
3. 启动后 `tools/list`（分页合并），按 4.5 归一化，缓存定义；不订阅 `subscriptions/listen`（V1 只在启动与 `_apiarist/mcp/reload` 时刷新）。
4. 停机：`axum::serve(...).await` 之后、删 `endpoint.json` 之前，显式 `registry.shutdown()` → 关 stdin → 限时等待 → Windows `TerminateProcess`。GUI 关窗路径下，MCP 子进程作为内核子进程应一并被现有 `KILL_ON_JOB_CLOSE` Job 带走；**这是推断，须实机验证**（`UNKNOWN`，第 8 节）。
5. 进程意外退出：V1 标记 `unavailable` 并提示 `/mcp reload`；规范 `SHOULD` 自动重启留到 P2。

### 4.5 工具注入与命名

- `run_prompt` 把 `tools::definitions()` 与 `app.mcp.definitions()` 拼接后放进 `provider::ChatRequest.tools`，`tools::definitions()` 保持零改动。
- 对外名字 = `<mcp.name>__<tool.name>`，前缀取 **apiarist 配置的 `name`**（不用自报 `serverInfo.name`）。与内置 6 个工具或彼此同名 → 硬拒绝该工具并告警，不静默覆盖。
- `schema.rs` 做 `normalize_input_schema`：去掉 `$schema` / `title` 等非参数关键字；**含解析到网络 URI 的 `$ref` 直接排除该工具**（规范 `MUST NOT` 自动解引用）；`anyOf`/`oneOf`/`allOf` 等组合关键字按当前模型档位能力决定是否放行，档位不支持则排除并给出可诊断原因。**vLLM / Qwen3 档位对复杂 schema 的实际接受度未实测 → `UNKNOWN`**，先按最保守策略（只允许 `type: object` + 一层 `properties`/`required`）。
- 工具总量控制：既有标准调研 §5.1 记录的一手建议包括 OpenAI「Aim for fewer than 20 functions available at the start of a turn」与 Gemini「active set 建议 10–20 tools」（`FACT/A`）。超阈值时在 `_apiarist/mcp/list` 与启动日志里提示收紧 `available_tools`，不自动偷偷截断。
- `annotations` 一律不参与信任/授权判定；`description` 原样透传给模型，但作为不可信文本（可在日志中留存原文哈希用于 pin 比对）。

### 4.6 执行与结果转换

`ToolEnv` 增 `mcp: &'a McpRegistry`；`tools::execute` 的 `other =>` 分支改为「查 registry → `call(server, tool, args)`」，内建工具路径零改动。

| MCP 返回 | apiarist 侧处理 |
|---|---|
| `resultType` 缺省 | 按 `complete` 处理（兼容旧版，规范 `MUST`） |
| `content[].type == "text"` | 依序拼接为 `ToolOutcome.output`（受 `MAX_OUTPUT = 24000` 截断） |
| `image` / `audio` / `resource_link` / `resource` | 降级为一行占位说明（含类型与 URI/名称），**不把二进制塞进模型上下文**；V1 不接多模态 |
| `structuredContent` | 序列化成 JSON 文本追加在 content 之后；若 `outputSchema` 存在，V1 只做形状记录，不做严格校验（`UNKNOWN`） |
| `isError: true` | `ToolOutcome::err(...)`，让模型按规范 `SHOULD` 自纠正 |
| JSON-RPC `error`（含 `-32022`） | `ToolOutcome::err`，附 code / message；`-32022` 时触发重新探测并提示用户 |
| `resultType: "input_required"`（MRTR） | V1 返回明确错误「该 server 需要额外输入，当前版本不支持」，**不**伪造 `inputResponses`；支持 elicitation 表单列为 `OPEN` |
| 超时 / 取消 | 接现有 `cancel_rx`；stdio 发 `notifications/cancelled`，HTTP 关响应流；超时默认 120s（可配），取消时按 `ToolOutcome::cancelled()` 走现有补结果逻辑 |

### 4.7 授权门控（关键）

- `permission.rs` 增 `Need::Mcp { server: String, tool: String }` 与 `Grant::Mcp(HashSet<(String,String)>)`；`Broker::covers` 只按**精确 `<server>__<tool>`** 命中，**不按 server 整体记忆**。
- 默认 `allow_once`；`allow_session` 只记住该工具；`deny` 走现有 `denied()` 文案并提示模型换内建工具。
- `permission/request` 的 `detail` 必须展示 **server id + 工具名 + 完整参数 JSON**（规范 `SHOULD` 展示输入，防外泄），`scope` 写清「本会话允许只记住此工具」。
- 工具定义变更（pin 比对不一致）→ 清除该 server 已记忆的 `Grant::Mcp`，重新确认。
- 与 [ADR 0006](../decisions/0006-agent-tools-and-permission.md) 的分级记忆保持一致：内建工具「目录内免确认」不适用于任何 MCP 工具。

### 4.8 管理通道（`_apiarist/*`，不新开协议）

| 端点 / 命令 | 作用 |
|---|---|
| `_apiarist/mcp/list` | 列出 server（配置 id、传输、era、版本、工具数、状态 `ready`/`changed`/`unavailable`、白名单命中情况） |
| `_apiarist/mcp/reload` | 重连 + 重新 `tools/list` + 重算 pin；变更时撤授权 |
| `_apiarist/mcp/enable` | 启用/停用某个 server（运行时，不写回 apiarist.toml） |
| CLI `apiarist mcp list|reload` | 复用 `client` 层，与 `model` 子命令同构 |
| `/mcp` 内置命令 | 会话内查看当前可用 MCP 工具（命令本身不落库，沿用 `run_command`） |
| GUI | V1 不改视图布局，只在授权面板显示 `kind=mcp` 的完整参数；工具来源展示列为 P2 |

### 4.9 安全边界的如实登记（`DESIGN`，必须写进实现说明）

1. MCP server 是独立进程，能力不受 `tools.rs` 的 `gate_fs` / `working_dir` 约束；与 `run_script` 一样，**获批后可读写工作目录之外、读环境变量、发起网络请求**。
2. 因此接入后能宣称的只有「协议行为与内核行为已验证」，**不能**宣称「隔离已生效」；[security.md](../security.md) 第 8 节「Job Object 非安全边界」、第 2 节残余风险条款原样适用。
3. 授权回答的是「这次要不要问」，不是「进程能做什么」；OS 级沙箱机制与档位仍 `OPEN`。
4. 「不把 MCP 跨宿主通用性当作主目标」「不新建第二套状态库 / 与 ACP 并行的领域协议」两条 [README 明确不做](../../README.md) 未被触碰：配置在 `apiarist.toml`、结果在既有 `messages` 表、管理端点在既有 `_apiarist/*` 命名空间。

---

## 5. 分阶段路线与验收（`DESIGN`）

| 阶段 | 内容 | 验收口径（沿用项目「N/N 断言」风格） |
|---|---|---|
| **P0 裁定** | 第 7 节 `OPEN` 项逐条表态；F4 协议版本写入 ADR 0002 或新增 ADR | 裁定记录可回读；未裁定不进入实现 |
| **P1 最小闭环** | `rmcp` 依赖 + `[[mcp]]` 配置 + stdio + `Auto` 探测 + `tools/list` + 前缀化注入 + `Broker` 授权 + `tools/call` 文本化 + 停机清理 + `_apiarist/mcp/*` / CLI / `/mcp` | 新增 `scripts/verify-mcp.mjs`：mock 模型服务 + 一个 Node 写的 stdio mock MCP server + 真实内核。断言覆盖：发现与版本、白名单、名称冲突、schema 排除、`allow_once`/`allow_session`/`deny`、结果回灌、`isError`、超时与取消、停机无残留进程、**通用档零回归**（复用 `verify-tool-profile.mjs`） |
| **P2 扩展** | Streamable HTTP（标准头 + SSE）、旧版 server 实机兼容、进程意外退出自动重启、`subscriptions/listen` 刷新、GUI 工具来源展示 | 每类传输/era 至少一条实机断言；Windows Job 继承与强杀兜底实机验证 |
| **P3 治理深化** | MRTR / elicitation 表单、Resources / Prompts、结构化审计、pin 落库（须先定型数据契约 ADR）、`outputSchema` 校验 | 与 ADR 0004 资产治理一并设计，不单独提前宣称治理完成 |

---

## 6. 与既有裁定 / 编号的对应

| 既有项 | 本轮处理 |
|---|---|
| [ADR 0002](../decisions/0002-host-and-protocol.md)「MCP 仅作为内核可选的工具接入方式」 | **对齐**，方案完全落在 L1 工具层 |
| [blueprint T-02](../blueprint.md) | **对齐**（可选接入方式之一） |
| [blueprint T-04](../blueprint.md) / [security.md](../security.md) §8「Job Object 管生命周期、禁 BREAKAWAY、非安全边界」 | **对齐**，且明确不把 Job 当隔离证据 |
| [ADR 0006](../decisions/0006-agent-tools-and-permission.md) 纪律偏离 | **继承**，MCP 同属「工具已上线 ≠ 治理已上线」 |
| [闭合报告 F4 / O1 / O3](agent-standards-closure.md) | F4 仍 `OPEN`；O1「工具执行边界是否覆盖推理服务端发起的调用」本轮**未处理**（vLLM `--tool-server` 路径是另一条链），保持 `OPEN` |
| README「明确不做」 | 未触碰，见 4.9 第 4 条 |

---

## 7. 裁定结果（`USER` 2026-11-10，见 [ADR 0010](../decisions/0010-mcp-client-integration.md)）

用户指令：「按照建议进行处理吧」＝逐条采纳本表每行的**推荐值**。原 `OPEN` 状态至此结束；**代理建议不再作为待引用项**，引用请一律用 ADR 0010。

| # | 裁定（`USER` 2026-11-10） | 落实情况 |
|---|---|---|
| M1（= **F4**） | **dual-era**：默认 `protocol_version = "auto"`，优先 `2026-07-28`，探测失败回退 `2025-11-25` | `mcp/transport.rs::lifecycle` 用 `ClientLifecycleMode::Auto`；modern / legacy 两条路径均实机跑通（[验证记录](probes/2026-11-10-mcp/RESULT.md)） |
| M2 | 接受引入官方 SDK **`rmcp 3.9.0`**（方案 A） | workspace + `apiarist-core` 依赖已加，`default-features = false` + `client` + `transport-child-process`；`cargo check -p apiarist-core` / `cargo build -p apiarist-cli` 零警告通过 |
| M3 | **V1 只做 stdio**；HTTP / OAuth 留到 P2 | `mcp/config.rs::validate` 对 `transport != "stdio"` 明确报错，不静默忽略 |
| M4 | 默认**每次询问**；`allow_session` 只按**单个 `<server>__<tool>`** 记忆；不做白名单免确认 | `permission.rs` 增 `Need::Mcp` / `Grant::Mcp` / `revoke_mcp`；`tools::mcp_call` 授权详情展示 server id + 工具名 + 完整参数 JSON |
| M5 | pin 自 v15 起落 `mcp_pins` 表（早期裁定「只放内存」已被用户 2026-11-30 裁定推翻）；数据契约 ADR 仍 `OPEN` | `mcp/registry.rs` 的 `pins: HashMap` 作为快路径、库为权威；定义变化 `revoke_mcp` 并标 `changed`；`messages` 表结构未动 |
| M6 | **V1 不支持** MRTR / `input_required` / elicitation / Resources / Prompts | `mcp/convert.rs` 给明确错误，不伪造 `inputResponses`；授权面板三态未扩展 |
| M7 | **新增 ADR 0010**（不修订 ADR 0002），并登记进 README 能力线 | ADR 0010 已落盘；README 能力线、目录、决策索引已同步 |
| M8 | 同步补强证据链 | 本节状态改写、闭合报告 F4 状态改写、`scripts/verify-mcp.mjs` + `probes/2026-11-10-mcp/RESULT.md` 实机证据；`UNKNOWN` 逐条按实测收敛，未测项继续保留 |

---

## 8. 一手来源、UNKNOWN 与时效

**本轮新增一手来源（编号延续既有 S62）**

| # | 来源 | 用于 | 等级 |
|---|---|---|---|
| S63 | `modelcontextprotocol.io/specification/2026-07-28/changelog` | 无状态化、`server/discover`、`resultType`、`ttlMs/cacheScope`、错误码、弃用项 | `A` |
| S64 | `.../basic/versioning`（`/basic/lifecycle` 实际重定向到此页） | Modern/Legacy/Dual-era、兼容矩阵、版本协商 `-32022` | `A` |
| S65 | `.../basic/index` | `_meta` 必带字段表、`$ref` 解析 `MUST NOT`、clientInfo/serverInfo 不可用于安全决策 | `A` |
| S66 | `.../basic/transports` + `.../transports/stdio` | 传输总览、stdio 分帧 / stdout / 取消 / 停机 / 探测回退 | `A` |
| S67 | `.../basic/transports/streamable-http` | POST / 标准头 / `HeaderMismatch -32020` / SSE / Origin / 旧版探测 | `A` |
| S68 | `.../server/discover` | 请求响应结构、`supportedVersions`、`instructions`、serverInfo 自报 | `A` |
| S69 | `.../server/tools` | `tools/list`/`call`、`inputSchema` MUST、命名消歧、annotations 不可信、错误分类、human in the loop | `A` |
| S70 | `crates.io/api/v1/crates/rmcp` 与 `/3.9.0` | 版本、发布时间、`rust_version 1.88`、features、仓库、许可 | `A` |
| S71 | `github.com/modelcontextprotocol/rust-sdk` 默认分支 README | 双版本声明、`ClientLifecycleMode`、feature 名称、无 legacy HTTP+SSE | `A-`（未钉 commit，检索日 2026-11-10） |
| S72 | `reference/goose/**`（只读白名单内）+ `docs/research/probes/2026-11-08-goose/INDEX.md` | 配置形态、`key__name` 前缀、白名单、超时、Windows 处理、F10 审批观察 | `A-`（参考快照，非事实权威） |
| S73 | 本机 `rustc --version` / `cargo --version`（2026-11-10） | 工具链 1.99.0 | `A` |

**UNKNOWN（未实测，不得写成能力）**

1. `rmcp 3.9.0` 在本 workspace（含 `windows-sys 0.61`、GPUI Kit 依赖树）能否零冲突编译；Windows 下 `transport-child-process` 的 `process-wrap` 行为。
2. 真实 MCP server 在 Windows + 中文路径 + UTF-8 stdio 下的表现（规范只要求 UTF-8，实际实现常受控制台代码页影响；`tools.rs:471` 已有 PowerShell 编码坑的先例）。
3. MCP 子进程继承现有 `KILL_ON_JOB_CLOSE` Job 的实际行为（含嵌套 Job 的目标 Windows 版本要求）；规范建议的关 stdin → 等待 → `TerminateProcess` 与 Job 硬杀的先后竞态。
4. `qwen3_strata` / vLLM 档位对 MCP 工具复杂 `inputSchema`（`$ref`/组合关键字）与长工具列表的接受度。
5. `outputSchema` 严格校验、`subscriptions/listen` 长连接、MRTR / elicitation、HTTP OAuth 的实际线格式与 SDK 行为。
6. `resultType` / `ttlMs` / `cacheScope` 在真实生态 server（多为旧版）中的缺省情况，以及 dual-era 回退的实际命中率。
7. **T5 时效**：检索截止 2026-11-10；此后规范或 SDK 新版本未覆盖。

**2026-11-10 实测收敛（用户裁定后，证据见 [RESULT.md](probes/2026-11-10-mcp/RESULT.md)）**

| 原 UNKNOWN | 收敛情况 |
|---|---|
| 1 编译 / `process-wrap` | **基本收敛**：`cargo check -p apiarist-core`、`cargo build -p apiarist-cli`、`cargo check --workspace`（含 `apiarist-view` / GPUI Kit 全树）均零警告通过；Windows 下 `transport-child-process` 能拉起并回收 Node 子进程（启动 4 个、停机残留 0 个）。**仍 `UNKNOWN`**：完整 `cargo build --workspace` 的链接产物未跑，非 Windows 平台未编译 |
| 2 真实 server / 中文路径 / UTF-8 | **仍 `UNKNOWN`**：验证用的是 Node 写的 mock，未接真实第三方 server，未测中文路径与控制台代码页 |
| 3 Job Object 继承 | **部分收敛**：`kernel/shutdown` 优雅停机路径下 SDK 的关 stdin → 等待 → kill 序列实机无残留。**仍 `UNKNOWN`**：GUI 关窗 / 强杀视图时 Job 硬杀路径、与显式收尾的竞态 |
| 4 档位对复杂 schema 的接受度 | **部分收敛**：通用档（Generic）注入 10 个工具的请求体已实测；V1 保守排除 `$ref` / 组合关键字。**仍 `UNKNOWN`**：`qwen3_strata` 档位与真实模型对长工具列表 / 复杂 schema 的接受度 |
| 5 `outputSchema` / 订阅 / MRTR / OAuth | **部分收敛**：modern mock 的 `resultType` / `ttlMs` / `cacheScope` 已被 SDK 正确解析。**仍 `UNKNOWN`**：`outputSchema` 严格校验、`subscriptions/listen`、MRTR / elicitation、HTTP OAuth |
| 6 `resultType` 缺省 / dual-era 命中率 | **部分收敛**：legacy mock 缺省 `resultType` 实测按 `complete` 处理；`auto` 对 modern / legacy mock 的探测与回退各 1/1 命中。**仍 `UNKNOWN`**：真实生态 server（多为旧版）的缺省情况与回退命中率 |
| 7 时效 | **仍 `UNKNOWN`**：检索截止 2026-11-10，此后规范或 SDK 新版本未覆盖 |

> **不得越界表述**：以上只证明「协议与内核行为已验证」，**不证明隔离强度**。MCP server 是独立进程，获批后可绕过 `gate_fs` / 工作目录门控；ADR 0006 纪律偏离条款与 security.md §8 原样适用。

---

## 9. 关联

[README](../../README.md) · [ADR 0002](../decisions/0002-host-and-protocol.md) · [ADR 0003](../decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md) · [ADR 0006](../decisions/0006-agent-tools-and-permission.md) · [blueprint](../blueprint.md) · [security](../security.md) · [标准体系调研](agent-standards-landscape.md) · [UNKNOWN 追查](agent-standards-unknown-followup.md) · [vLLM 专题](vllm-function-calling.md) · [收敛闭合](agent-standards-closure.md) · [evidence](evidence.md) · [upstream](upstream.md)
