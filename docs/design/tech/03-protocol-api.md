# 03 协议与 API

2026-12-17 · K02 补充。既有 knowledge/card/create 的 provenance 支持结构化引文，knowledge/verdict/list 按真实锚点计算有效态。字段、鉴权和兼容示例见 [K02 接口与判定](../../research/knowledge-k02-acceptance.md)。未增加方法。

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：集成指南与 manifest。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `FACT`（全部方法、字段、错误文本均取自 2026-11-25 源码）；演进建议标 `DESIGN` / `TARGET` |
| 代码锚点 | [endpoint/mod.rs](../../../crates/apiarist-core/src/endpoint/mod.rs) · [client/mod.rs](../../../crates/apiarist-core/src/client/mod.rs) · [server/mod.rs](../../../crates/apiarist-core/src/server/mod.rs) · [permission/mod.rs](../../../crates/apiarist-core/src/permission/mod.rs) |
| 上游依据 | [架构基线](../../architecture.md) §通信、[ADR 0003](../../decisions/0003-native-gui-and-reference-only.md)（ACP 单通道）、[ADR 0010](../../decisions/0010-mcp-client-integration.md) |
| 本文范围 | 线协议本身：传输、帧、握手、方法契约、通知、错误、事件时序 |
| 不在本文 | 轮次内部状态机与并发（04）、表结构（05）、授权判定规则（06）、工具契约（07）、视图消费方式（08） |

---

## 1. 协议定位

内核只暴露**一条** loopback WebSocket 通道，视图与 CLI 使用**同一套**方法名与同一个客户端实现（`apiarist_core::client`）。协议是「ACP 兼容子集 + `_apiarist/*` 扩展」的 JSON-RPC 2.0 变体。

```mermaid
flowchart LR
    CLI["apiarist CLI<br/>Client（请求/响应）"] -->|"ws://127.0.0.1:&lt;port&gt;/ws"| K["内核 endpoint::ws_handler"]
    VIEW["apiarist-view<br/>EventClient（多路复用）"] -->|"同一 URL / 同一协议"| K
    K --> D["dispatch（普通方法）"]
    K --> S["tokio::spawn（session/prompt、session/new）"]
    D --> R["result_frame / error_frame"]
    S --> N["notification_frame（流式 / 工具 / 授权）"]
    R --> CLI
    N --> VIEW
```

**读图要点**：`Client` 与 `EventClient` 的差异只在客户端调度，不在协议；内核不区分对端是 GUI 还是 CLI，也不读取任何 UI 信息。

### 1.1 传输与端地址

| 项 | 值 | 依据 |
|---|---|---|
| 传输 | WebSocket over TCP，仅 `127.0.0.1` | `server::run` 绑定 `("127.0.0.1", 0)` |
| 路径 | `/ws` | `Router::new().route("/ws", any(ws_handler))` |
| 端口 | 操作系统临时端口（`0`），启动后写入 `endpoint.json` | `server::run` |
| 运行信息文件 | `<data_dir>/endpoint.json`，内容 `{ port, token, pid }` | `EndpointInfo` |
| 文本帧 | UTF-8 JSON；二进制帧按 `from_utf8_lossy` 当文本处理 | `handle_socket` |
| 帧大小上限 | 未显式设置（取 axum/tungstenite 默认） | `OPEN` |
| 心跳 / ping | 未实现 | `OPEN`（长连接靠 TCP 保活） |
| TLS | 无（loopback 明文） | 设计如此，token 走首帧而非 URL |

> `endpoint.json` 是**运行期发现文件**，不是配置。文件存在但端口不可连（`probe_port` 400 ms 超时）时，启动流程视为残留并覆盖。

---

## 2. 帧格式

### 2.1 请求（客户端 → 内核）

```json
{ "jsonrpc": "2.0", "id": 1, "method": "session/list", "params": {} }
```

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `jsonrpc` | string | 否 | 内核**不校验**该字段；客户端固定发 `"2.0"` |
| `id` | number \| string \| null | 否 | 请求关联标识。缺失时按 `null` 回帧；通知不带 `id` |
| `method` | string | 是 | 方法名；缺失按 `""` 处理，落到「未知方法」 |
| `params` | object | 否 | 缺失按 `{}` 处理；**不校验类型**，非对象时各分支取不到值走默认 |

### 2.2 成功响应（内核 → 客户端）

```json
{ "jsonrpc": "2.0", "id": 1, "result": { "sessions": [] } }
```

### 2.3 错误响应

```json
{ "jsonrpc": "2.0", "id": 1, "error": { "code": -32000, "message": "会话不存在: xxx" } }
```

| 项 | 值 | 说明 |
|---|---|---|
| `error.code` | 恒为 `-32000` | **没有稳定错误码枚举**；客户端只能按 `message` 文本判定 |
| `error.message` | 中文文本 | 直接来自 `anyhow` 错误或方法内常量 |
| 是否断开 | 否（握手失败除外） | 普通方法出错仅回错误帧，连接保持 |

> `DESIGN`：新增方法时**不得**依赖客户端解析中文文本分支；如果将来需要区分错误类型，应新增 `error.data.kind`（向后兼容），而不是改 `code`。

### 2.4 通知（内核 → 客户端，无 `id`）

```json
{ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "…", "delta": { "text": "你" } } }
```

通知使用**同一连接、同一发送队列**，与响应帧竞争，因此顺序保证仅限「同一发送端入队顺序」。

### 2.5 帧解析与容错

| 情形 | 内核行为 | 客户端行为 |
|---|---|---|
| 帧不是合法 JSON | 回 `error_frame(null, "帧不是合法 JSON")`，连接继续 | — |
| 无 `id` 且有 `method` | 始终按请求处理（不存在「客户端通知」语义） | `Client`/`EventClient` 视为通知 |
| `id` 非数字（字符串 / null） | 原样回显 | 两个内置客户端只匹配 `as_u64()`，**字符串 id 的响应会被丢弃** |
| `Message::Close` | 退出连接循环 | 视为内核关闭连接 |
| 二进制帧 | 按 UTF-8 有损转换 | 不使用 |

**实现约束（`FACT`）**：内置客户端的 `next_id` 为 `u64` 自增。第三方客户端可以发字符串 id，但无法用内置客户端复用。

---

## 3. 连接与握手

### 3.1 握手规则

| 规则 | 行为 | 违反后果 |
|---|---|---|
| 连接后第一条方法必须是 `initialize` | 否则回 `握手失败：先调用 initialize` | **回帧后立即断开** |
| `params.token` 必须等于本次进程的 token | 否则回 `握手失败：token 无效` | **回帧后立即断开** |
| 握手成功 | 回 `{ protocolVersion: 1, agentCapabilities: {} }` | 连接进入已认证态 |
| 重复 `initialize` | 已认证后按普通方法处理 → `未知方法: initialize` | 连接保持 |
| token 生成 | `Uuid::new_v4().simple()` 两次拼接，64 位小写十六进制 | 进程重启即更换 |

```mermaid
stateDiagram-v2
    [*] --> Unauthed: TCP 升级为 WS
    Unauthed --> Authed: initialize + token 匹配
    Unauthed --> Closed: 首帧不是 initialize / token 不匹配 / 非法 JSON 后仍未握手
    Authed --> Authed: 任意已注册方法 / 通知发送
    Authed --> Closed: Close 帧 / 读错误 / 停机信号
    Closed --> [*]
```

读图要点：`Unauthed` 态**只允许**一次机会；非法 JSON 不会断开（回错误帧后仍是 `Unauthed`），但下一次非 `initialize` 会断开。停机信号（`shutdown` watch）会让所有连接直接跳出循环，不发送 Close 帧。

### 3.2 握手时序

```mermaid
sequenceDiagram
    autonumber
    participant C as 客户端
    participant K as handle_socket
    C->>K: WS 连接 /ws
    C->>K: {"id":0,"method":"initialize","params":{"token":"<64hex>"}}
    alt token 正确
        K-->>C: {"id":0,"result":{"protocolVersion":1,"agentCapabilities":{}}}
        Note over K: authed = true
        C->>K: session/list
        K-->>C: {"result":{"sessions":[…]}}
    else token 错误
        K-->>C: {"id":0,"error":{"code":-32000,"message":"握手失败：token 无效"}}
        K--xC: 断开
    end
```

---

## 4. 方法总表

「长任务」= 在 `tokio::spawn` 中执行，收帧循环继续服务其它请求；「普通」= 在收帧循环内 `await dispatch` 完成后回帧（会短暂阻塞同连接的后续帧，但实现上都是快速 DB / 内存操作，MCP reload 等少数例外见 04）。

| # | 方法 | 族 | 调度 | 主要副作用 | 实现位置 |
|---|---|---|---|---|---|
| 1 | `initialize` | 握手 | 普通（特判） | 置 `authed` | `handle_socket` |
| 2 | `session/prompt` | 会话 | **长任务** | 落库、调用模型、执行工具、推通知 | `run_prompt` |
| 3 | `session/new` | 会话 | **长任务** | 建会话 + 工作目录；后台在线校验 | `new_session` |
| 4 | `session/list` | 会话 | 普通 | 无（只读） | `dispatch` |
| 5 | `session/load` | 会话 | 普通 | 无（只读） | `dispatch` |
| 6 | `session/close` | 会话 | 普通 | `status='ended'` | `Store::close_session` |
| 7 | `session/delete` | 会话 | 普通 | 删除会话与消息、撤销授权记忆 | `Store::delete_session` + `Broker::revoke_session` |
| 8 | `session/cancel` | 会话 | 普通 | 置取消信号 | `App::runs` |
| 9 | `set_config_option` | 配置 | 普通 | 会话级模型 / 温度 / 思考强度 | `dispatch` + `SessionOverride` |
| 10 | `session/profile` | 配置 | 普通（可能触发档位探测） | 首次可能发 `/props` 探测并缓存 | `resolve_profile` |
| 11 | `_apiarist/model/list` | 模型 | 普通 | 无 | `ModelManager::list` |
| 12 | `_apiarist/model/add` | 模型 | 普通 | 写端点、可能写系统凭据库、可能改默认 | `ModelManager::upsert` |
| 13 | `_apiarist/model/use` | 模型 | 普通 | 会话绑定端点 + 模型 | `use_for_session` |
| 14 | `_apiarist/model/default` | 模型 | 普通 | 改默认端点 | `set_default` |
| 15 | `_apiarist/model/check` | 模型 | 普通（网络，最长约 120 s） | 刷新模型清单缓存 | `ModelManager::check` |
| 16 | `_apiarist/session/rename` | 工作区 | 普通 | 改名 | `Store::rename_session` |
| 17 | `_apiarist/session/workspace` | 工作区 | 普通 | 改绑工作目录 | `assign_working_dir` |
| 18 | `_apiarist/mcp/list` | MCP | 普通 | 无 | `McpRegistry::status_json` |
| 19 | `_apiarist/mcp/reload` | MCP | 普通（可能阻塞收帧，见 04） | 重连 server、撤销该 server 授权 | `McpRegistry::reload` |
| 20 | `_apiarist/mcp/enable` | MCP | 普通（同上） | 启停 server、撤销授权 | `McpRegistry::enable` |
| 21 | `permission/reply` | 授权 | 普通 | 投递裁定、可能写会话授权记忆 | `Broker::reply` |
| 22 | `kernel/shutdown` | 运维 | 普通 | 120 ms 后触发优雅停机 | `dispatch` |

> 长任务回帧顺序不保证：两个并发 `session/prompt` 谁先结束谁先回帧；客户端必须按 `id` 关联。

> 本表是 2026-11-25 的基线快照。此后新增的方法（`events/since`、`permission/requests`、`draft/*`、`session/mark_read` 等）**不回填本表**，统一在 §5.x 逐方法列出。

---

## 5. 逐方法契约

### 5.1 `initialize`

| 项 | 内容 |
|---|---|
| 方向 | C → K |
| 入参 | `token: string`（必填，64 位十六进制；缺失按 `""`，必失败） |
| 出参 | `protocolVersion: number`（当前恒为 `1`）；`agentCapabilities: object`（当前恒为 `{}`） |
| 错误 | `握手失败：先调用 initialize`、`握手失败：token 无效` |
| 幂等性 | 否；第二次调用返回「未知方法」 |
| 权限 | 不需要前置认证（这是唯一免认证方法） |
| 实现 | `endpoint.rs L152-L167`（旧稿；[模块入口](../../../crates/apiarist-core/src/endpoint/mod.rs)） |

### 5.2 `session/prompt`

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string`（必填）；`text: string`（必填） |
| 出参（对话） | `stopReason: string`；`usage: object \| null`；`chars: number`；`reasoningChars: number`；`toolRounds: number`；`workingDir: string` |
| 出参（命令） | `stopReason: "command"`；`command: string`；`newSessionId: string \| null`；`output: string`；`chars: number` |
| 错误 | `缺少 sessionId` / `缺少 text` / `会话不存在: <id>` / `该会话未绑定模型端点；请先执行 apiarist model add，再 apiarist model use` / `模型调用中断：<原因>` / 模型与工具层错误文本 |
| 幂等性 | 否；每次调用都追加消息并可能触发工具副作用 |
| 权限 | 需握手；会话归属由 `sessionId` 决定（当前无多用户概念） |
| 实现 | `run_prompt L725-L1020`（旧稿；[模块入口](../../../crates/apiarist-core/src/endpoint/mod.rs)） |

`stopReason` 取值（`FACT`）：

| 值 | 含义 | 触发点 |
|---|---|---|
| `end_turn` | 模型正常收尾、无工具调用 | 默认值 |
| `cancelled` | 用户取消（流式中断或工具执行中取消） | `session/cancel` 或授权被取消 |
| `max_tokens` | 无工具调用且上游 `finish_reason=length` | 输出被截断 |
| `empty` | 无工具调用且正文为空 | 常见于思考耗尽预算 |
| `tool_limit` | 工具回合达到 8 上限 | `MAX_TOOL_ROUNDS` |
| `command` | 输入以 `/` 开头，走内置命令分支 | `run_command` |

> 命令分支**不落库**命令原文，只把命令输出作为 `assistant` 消息落库（`/new` 例外，不落库）。
> 命令出错通过 `Err` 返回错误帧（例如 `/temperature 3`），此时**没有** `output` 字段。

### 5.3 `session/new`

| 项 | 内容 |
|---|---|
| 入参 | `providerRef?: string`（指定端点，空串视为未指定）；`workingDir?: string`（绝对路径，须已存在） |
| 出参 | `sessionId: string`；`session: SessionRow`；`checks: { model: object, context: ContextCheck }` |
| 错误 | `模型端点不存在: <id>`、工作目录相关校验错误（见 5.16）、建目录 / 写库错误 |
| 幂等性 | 否；每次调用新建会话 |
| 备注 | **不发网络请求**；在线模型校验在后台以 `session/checks` 通知推送 |
| 实现 | `new_session L487-L544`（旧稿；[模块入口](../../../crates/apiarist-core/src/endpoint/mod.rs)） |

`ContextCheck` 结构（`FACT`）：

```json
{
  "ok": true,
  "limit": 40,
  "used": 0,
  "max_tokens": 32768,
  "system_prompt_chars": 205,
  "detail": "上下文装配参数正常（保留最近 40 条，系统提示 205 字）"
}
```

### 5.4 `session/list`

| 项 | 内容 |
|---|---|
| 入参 | 无（`params` 被忽略） |
| 出参 | `sessions: SessionRow[]`，按 `updated_at DESC, id DESC` 排序 |
| 字段口径 | `unread_count: number`（v22）＝ `last_read_at` 游标之后落库的**非 user** 消息条数，即 `role != 'user' AND created_at > last_read_at`；游标为 `NULL` 表示从未打开，全部计入。游标由 `session/mark_read` 推进，视图不自行计数（见 5.26） |
| 错误 | 仅数据库错误 |
| 实现 | `dispatch` → `Store::list_sessions` |

### 5.5 `session/load`

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string` |
| 出参 | `session: SessionRow`；`messages: MessageRow[]`（按 `id ASC`，**不分页**） |
| 错误 | `会话不存在: <id>` |
| 备注 | 视图刷新权威历史的唯一入口；消息全量返回，`usage` / `tool_json` 已解析为对象 |
| 实现 | `dispatch` → `Store::get_session` + `Store::list_messages(sid, None)` |

### 5.6 `session/close`

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string` |
| 出参 | `ok: true` |
| 错误 | `会话不存在: <id>` |
| 语义 | 只标记 `status='ended'` 并写 `ended_at`，**不删除任何消息**；可再次 `session/load` |
| 幂等性 | 近似幂等（重复调用成功，刷新时间戳） |

### 5.7 `session/delete`

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string` |
| 出参 | `ok: true` |
| 错误 | `会话不存在: <id>` / 数据库错误 |
| 语义 | 事务内删除该会话全部消息与会话行；成功后清空 `Broker` 中该会话授权记忆（ADR 0013 D2） |
| 幂等性 | 否；第二次返回「会话不存在」 |
| 危险级别 | 不可恢复（无回收区，回收区为 `TARGET`） |

### 5.8 `session/cancel`

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string` |
| 出参 | `ok: true`（恒真）；`active: boolean`（是否存在可通知的活跃轮） |
| 语义 | 向该会话的 `watch::Sender<bool>` 发 `true`；轮内 `select!` 立即收尾，已产生文本仍落库 |
| 幂等性 | 是；无活跃轮时返回 `active:false`，不报错 |
| 实现 | `endpoint.rs L254-L264`（旧稿；[模块入口](../../../crates/apiarist-core/src/endpoint/mod.rs)） |

> `active` 的判定方式：`runs` 中存在该会话的 `RunHandle` 且 `send(true).is_ok()`。轮结束后接收端被 drop，`send` 返回 `Err`，因此残留句柄不会误报活跃。

### 5.9 `set_config_option`

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string`；`value: { providerRef?: string, model?: string, temperature?: number \| null, reasoningEffort?: string \| null }` |
| 出参 | `ok: true`；`config: string`（人读摘要，如 `模型已切换为 qwen3；温度=0.7；思考=high`） |
| 错误 | 模型切换失败（端点不存在 / 模型不在清单）时返回错误，**且此前的 temperature 尚未写入**（分支顺序决定） |
| 语义 | `providerRef` 与 `model` **同时存在**才触发模型切换；`temperature: null` 清除覆盖；非数字 / 非字符串值被静默忽略 |
| 幂等性 | 是（同值覆盖） |
| 实现 | `endpoint.rs L265-L309`（旧稿；[模块入口](../../../crates/apiarist-core/src/endpoint/mod.rs)） |

约束与风险：

- **不做范围校验**：直接调 `set_config_option` 传 `temperature: 99` 会被接受；只有 `/temperature` 命令校验 `0.0..=2.0`。见 13 的 `OPEN`。
- 覆盖值自 v15 起随会话落 `session_overrides`（SQLite 为唯一权威，内存 HashMap 已移除），内核重启后经 `session/profile` 回读仍是用户设定值。

### 5.10 `session/profile`

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string` |
| 出参 | `ok: true`；`endpoint: string`；`model: string`；`profile: string`（`generic` / `qwen3` / `strata` 等标签）；`effortRequested: string \| null`；`effortEffective: string \| null`；`maxTokens: number`；`note: string` |
| 出参（未绑定） | `{ "ok": false, "detail": "该会话未绑定模型端点" }`（**不是错误帧**） |
| 错误 | `会话不存在: <id>` |
| 语义 | 展示「用户请求值」与「实际生效值」的差异；`maxTokens` 为 `max(1024, profile.min_max_tokens())` |
| 实现 | `endpoint.rs L314-L366`（旧稿；[模块入口](../../../crates/apiarist-core/src/endpoint/mod.rs)） |

### 5.11 `_apiarist/model/list`

| 项 | 内容 |
|---|---|
| 入参 | 无 |
| 出参 | `endpoints: EndpointRow[]` |
| 备注 | `api_key_ref` 只暴露引用名（通常等于端点 id），**不返回密钥明文** |

### 5.12 `_apiarist/model/add`

| 项 | 内容 |
|---|---|
| 入参 | `id?: string`（默认 `"default"`）；`name?: string`（默认 = `id`）；`baseUrl: string`（必填非空）；`apiKey?: string`；`models?: string[]`；`makeDefault?: boolean`（默认 `false`） |
| 出参 | `endpoint: EndpointRow` |
| 错误 | `baseUrl 不能为空`；凭据库不可用；写库错误 |
| 语义 | 按 `id` upsert；`baseUrl` 去尾部 `/`；`apiKey` 非空时写入系统凭据库，`api_key_ref = id` |
| 幂等性 | 是（同参数覆盖）；但**不会清除**已存在的密钥（`apiKey` 为空时保持原值） |

### 5.13 `_apiarist/model/use`

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string`；`endpointId: string`；`model: string` |
| 出参 | `ok: true`；`endpoint: string`；`model: string` |
| 错误 | `模型端点不存在: <id>`；`模型 <m> 不在端点 <name> 的清单内（可用：…）`；`会话不存在` |
| 语义 | 端点清单为空时**放行**，交由服务端裁决 |
| 幂等性 | 是 |

### 5.14 `_apiarist/model/default`

| 项 | 内容 |
|---|---|
| 入参 | `endpointId: string` |
| 出参 | `ok: true` |
| 错误 | 端点不存在 / 写库错误 |

### 5.15 `_apiarist/model/check`

| 项 | 内容 |
|---|---|
| 入参 | `endpointId: string` |
| 出参 | `endpoint_id: string`；`reachable: boolean`；`models: string[]`；`detail: string`（注意：**蛇形字段**，与其它方法的驼峰不一致） |
| 错误 | 端点不存在 / 凭据读取失败 |
| 语义 | 优先 `GET {base_url}/models`；失败则用配置的默认模型发一次最小 chat 探测；成功会刷新库内清单 |
| 超时 | 上游客户端总超时 120 s（`UPSTREAM_TIMEOUT_SECS`） |

> 字段命名不一致是既有事实（`CheckReport` 直接 `Serialize`）。`DESIGN`：新增接口统一驼峰；修 `CheckReport` 需评估视图/CLI 兼容。

### 5.16 `_apiarist/session/rename`

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string`；`name: string` |
| 出参 | `ok: true` |
| 错误 | `会话不存在: <id>` |
| 备注 | 不校验空名；空串会被写入数据库（视图侧需自行兜底） |

### 5.17 `_apiarist/session/workspace`

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string`；`workingDir: string`（空串 = 分配自动目录？见下） |
| 出参 | `ok: true`；`workingDir: string` |
| 错误 | 见下表 |
| 实现 | `assign_working_dir L551-L605`（旧稿；[模块入口](../../../crates/apiarist-core/src/endpoint/mod.rs)） |

注意：该分支把 `workingDir` 一律作为 `Some(dir)` 传给 `assign_working_dir`，而后者对 `Some("")` 会 trim 成空并**回落到自动目录**。即传空串等价于「重新分配 `data_dir/workspaces/<session>`」。

工作目录校验规则（`FACT`）：

| 规则 | 错误文本 |
|---|---|
| 必须是绝对路径 | `工作目录必须是绝对路径：<p>` |
| 必须已存在且是目录 | `工作目录不存在或不是目录：<p>` |
| 不得与任何其他会话目录互相包含 | `工作目录与会话 <id> 的目录重叠（ADR 0004 D2 硬边界）：<p>` |
| 不得是内核数据目录或其祖先，也不得被数据目录包含 | `禁止把内核数据目录（或其上级）绑定为会话工作目录：<p>` |

路径比较前会做 canonicalize（解析符号链接）；历史自动目录 `data_dir/workspaces/<other-id>` 也纳入保护集。

### 5.18 `_apiarist/mcp/list`

| 项 | 内容 |
|---|---|
| 入参 | 无 |
| 出参 | `servers: McpServerStatus[]`；`mcpToolCount: number`；`builtinToolCount: number`；`totalToolCount: number`；`toolCountWarning: boolean`（`total > 20`） |
| 实现 | `McpRegistry::status_json` |

`McpServerStatus` 关键字段（以 `status_json` 输出为准）：`name`、`status`（`connected` / `unavailable` / `disabled` 等）、`era`、`version`、`toolCount`、`excluded`（被白名单排除的工具）、`enabled`。该结构由注册表内部构造，字段随 MCP 实现演进，视图应**按需读取、忽略未知字段**。

### 5.19 `_apiarist/mcp/reload`

| 项 | 内容 |
|---|---|
| 入参 | `name?: string`（缺省 = 全部） |
| 出参 | `reloaded: { name, ok, status? , error? }[]`；`list: StatusJson` |
| 语义 | 逐个重连；成功后**撤销该 server 在所有会话的 MCP 授权**（工具定义 pin 变化，ADR 0010 M4/M5）；失败标记 `unavailable` 但仍回 `result`（不抛错误帧） |
| 幂等性 | 是 |

### 5.20 `_apiarist/mcp/enable`

| 项 | 内容 |
|---|---|
| 入参 | `name: string`；`enabled: boolean`（**缺省为 `false`**） |
| 出参 | 完整 `StatusJson` |
| 错误 | `MCP server 不存在: <name>`；启用时连接失败会先标 `unavailable` 再返回错误 |
| 语义 | 运行时启停，不写回 `apiarist.toml`；停用时关闭子进程并撤销授权 |
| 风险 | 漏传 `enabled` 会**停用**该 server。`DESIGN`：客户端必须显式传布尔值；如后续放宽，应改默认值为「不改」 |

### 5.21 `permission/reply`

| 项 | 内容 |
|---|---|
| 入参 | `requestId: string`；`decision: "allow_once" \| "allow_session" \| "deny"` |
| 出参 | `ok: true` |
| 错误 | `decision 取值：allow_once \| allow_session \| deny`；`权限请求不存在或已结束: <id>` |
| 语义 | 按 `requestId` 唤醒等待中的 `Broker::ask`；`allow_session` 会写会话级授权记忆 |
| 幂等性 | 否；同一 `requestId` 只能回复一次 |
| 并发 | 与 `session/prompt` 并行（长任务已 spawn） |

### 5.22 `kernel/shutdown`

| 项 | 内容 |
|---|---|
| 入参 | 无 |
| 出参 | `ok: true`（**先回帧**，120 ms 后置停机信号） |
| 语义 | 触发 `shutdown` watch → 所有 WS 连接断开 → axum graceful shutdown → MCP 收尾 → 删除 `endpoint.json` |
| 幂等性 | 是（第二次可能连接已断） |

### 5.23 `events/since`

| 项 | 内容 |
|---|---|
| 入参 | `after: number`（默认 0，负数按 0）；`clientId: string`（默认 `default`，视图用 `apiarist-view`）；`limit: number`（默认 200，钳制到 1–1000） |
| 出参 | `events: Array<{ seq, at, sessionId?, projectId?, kind, payload }>`；`cursor: number`；`maxSeq: number`；`clientId: string` |
| 语义 | 按 `(after, after + limit]` 拉取 `replayable=1` 的事件；批准事件 `replayable=0` 只入库不返回。响应成功即把 `client_cursors[clientId]` 写为 `cursor`。 |
| 错误 | 游标回写失败返回错误帧 |
| 幂等性 | 读取侧幂等（同样 `after` 返回同一批）；游标回写为单调推进 |
| 消费方 | 视图 P2-6：首次 `Ready` 拉平游标，重连 `Reconnected` 后按本地 `eventCursor` 增量刷新；`maxSeq` 小于本地游标时回退全量快照 |

### 5.24 `permission/requests`（v15）

| 项 | 内容 |
|---|---|
| 入参 | `state?: string`（`pending` / `resolved` / `cancelled` / `timeout`，省略返回全部） |
| 出参 | `requests: Array<{ requestId, sessionId, kind, summary, detail, scope, grant, state, decision, createdAt, resolvedAt }>` |
| 语义 | 从 `permission_requests` 表查询待审批项事实；内核重启时遗留 pending 已统一标 `timeout`，因此视图只按 `state="pending"` 恢复仍可操作的卡片 |
| 幂等性 | 是（只读） |

### 5.25 `draft/list` / `draft/set`（v15）

| 项 | 内容 |
|---|---|
| `draft/list` 入参 | 无 |
| `draft/list` 出参 | `drafts: { [sessionId: string]: string }`（全部未发送草稿） |
| `draft/set` 入参 | `sessionId: string`；`text: string`（空 / 纯空白 = 删除该行） |
| `draft/set` 出参 | `ok: true` |
| 语义 | 未发送文本是用户数据，随会话落 `session_drafts`；视图内存 HashMap 只是快路径，内核重启 / 重连后经 `draft/list` 回灌。会话删除级联清理。 |
| 幂等性 | `draft/list` 是；`draft/set` 同参数重复写结果一致 |

### 5.26 `session/mark_read`（v22）

| 项 | 内容 |
|---|---|
| 入参 | `sessionId: string`（必填） |
| 出参 | `ok: true` |
| 错误 | `缺少 sessionId` / `会话不存在: <id>` |
| 语义 | 把 `sessions.last_read_at` 写成当前时刻（RFC 3339）。**只写游标，不碰 `updated_at`**——否则每点一次会话都把它顶到列表最前 |
| 幂等性 | 近似幂等：重复调用刷新游标，未读仍为 0（同一秒内重复落库的消息因严格 `>` 不算未读） |
| 未读口径 | `role != 'user'` 且 `created_at > last_read_at`。取严格大于是刻意取舍：同一秒落库的回复算已读，宁可少一个红点，也不要在用户刚打开的会话上凭空多一个 |
| 消费方 | 视图在「选开会话」与「当前会话本轮跑完」两处上报；选中会话不显示徽标，切走的会话保留未读（清单 #130，W24） |
| 领域事件 | `domain_area_for_method` 归入 `sessions` 区，多端刷新时其它窗口会重拉 `session/list` |
| 实现 | [session_lifecycle.rs](/crates/apiarist-core/src/endpoint/dispatch/session_lifecycle.rs) → `Store::mark_session_read` |

### 5.27 `worktree/*`（ADR 0019）

worktree 隔离的五个方法；路径与分支名全部由内核生成，调用方只能传 `projectId` 与
`worktreePath`。错误一律 `error_frame` 中文文案。

| 方法 | 入参 | 出参 | 说明 |
|---|---|---|---|
| `worktree/probe` | `projectId` | `{ available, rootDir, branch?, head?, dirty, dirtyCount, reason?, message? }` | 项目不存在 → `项目不存在: <id>`；未配根目录 → `该项目未配置根目录，无法探测 git` |
| `worktree/list` | `projectId` | `{ worktrees: [...] }` | git 不可用 → `{ worktrees: [], message }`，**不报错** |
| `worktree/add` | `projectId`、`taskId?` | `{ worktree, warnings }` | 脏基线允许创建，`warnings` 非空 |
| `worktree/remove` | `projectId`、`worktreePath` | `{ ok, branchKept, message }` | 脏工作区拒绝；越权路径 → `只能移除内核创建的 worktree`；**分支一律保留** |
| `worktree/merge` | `projectId`、`worktreePath` | `{ ok, pending, item }` | **只登记审批，不执行合并**；同 worktree 待决申请复用 |

- `worktree/merge` 的 `domain_area_for_method` 归入 `inbox`（登记的是收件箱风险条目）。
- 合并执行发生在 `inbox/decide` 批准之后（`approval::apply` → `worktree::merge_request::execute_merge`）；
  冲突回 `{ ok: false, error: "合并冲突：<文件列表>" }`，工作区与分支原样保留。
- 实现：[worktree.rs](/crates/apiarist-core/src/endpoint/dispatch/worktree.rs) → [worktree/](/crates/apiarist-core/src/worktree/mod.rs)

---

## 6. 通知表

| 通知 | 触发 | 参数 | 消费方 |
|---|---|---|---|
| `session/update` | 流式增量 | `sessionId: string`；`delta: { text?: string, reasoning?: string }`（二者互斥出现） | 视图渲染气泡 / 思考区 |
| `tool/update` | 工具开始与结束 | `sessionId`；`phase: "start" \| "result"`；`callId`；`name`；`arguments`（JSON 字符串）；`ok: boolean \| null`；`output: string \| null`（截断到 2000 字） | 视图工具卡片 |
| `permission/request` | 工具需授权 | `requestId`；`sessionId`；`kind: "fs" \| "exec" \| "env" \| "mcp"`；`summary`；`detail`；`scope` | 视图授权面板 / CLI 提示 |
| `permission/resolved` | 授权已裁定 / 超时 / 取消 | `requestId`；`reason: "resolved" \| "timeout" \| "cancelled"` | 清除授权面板与会话流 approval 卡 |
| `session/checks` | `session/new` 的后台在线校验完成 | `sessionId`；`model: { ok, endpoint?, source?, detail }` | 视图状态提示 |

要点：

- `permission/*` 是**通知 + 普通请求**，不是反向 RPC，因此不会与客户端请求 `id` 空间冲突（permission.rs 模块注释明确此设计）。
- `permission/resolved` 走**进程内广播**：`Broker` 持一条 `tokio::sync::broadcast` 总线，每条 WS 连接各订阅一个接收端（形状与编排 outbox 相同）。`permission/request` 仍是连接级的（只推给发起本轮 prompt 的连接），但裁定/超时/取消会推给**所有**已连窗口，避免别端的授权卡停在「等待确认」变僵尸（清单 #139）。无订阅者时通知丢弃——终态已落库，重连时 `permission/requests` 会重新拉齐。
- `tool/update` 的 `output` 只是预览；完整结果在消息库与模型上下文中，视图不得据此做权威判断。
- 通知帧本身仍不带序号；断线期间的**领域事件**可通过 `events/since`（schema v14）按 seq 增量拉取，批准事件入库但不重放。视图已实现自动重连与按游标刷新（P2-6）：首次 `Ready` 拉全量快照，`Reconnected` 只拉增量；`events/since` 响应带 `maxSeq` 供客户端识别数据目录重置。

---

## 7. 一轮对话的完整帧序列

```mermaid
sequenceDiagram
    autonumber
    participant C as 客户端
    participant K as 内核
    C->>K: {"id":7,"method":"session/prompt","params":{"sessionId":"s1","text":"读一下 a.txt"}}
    K-->>C: {"method":"session/update","params":{"sessionId":"s1","delta":{"reasoning":"…"}}}
    K-->>C: {"method":"session/update","params":{"sessionId":"s1","delta":{"text":"我先看看"}}}
    K-->>C: {"method":"tool/update","params":{"phase":"start","callId":"call_0_0","name":"read_file",…}}
    K-->>C: {"method":"permission/request","params":{"requestId":"p1","kind":"fs",…}}
    C->>K: {"id":8,"method":"permission/reply","params":{"requestId":"p1","decision":"allow_once"}}
    K-->>C: {"id":8,"result":{"ok":true}}
    K-->>C: {"method":"tool/update","params":{"phase":"result","ok":true,"output":"…"}}
    K-->>C: {"method":"session/update","params":{"sessionId":"s1","delta":{"text":"文件内容是…"}}}
    K-->>C: {"id":7,"result":{"stopReason":"end_turn","chars":42,"toolRounds":1,…}}
    C->>K: {"id":9,"method":"session/load","params":{"sessionId":"s1"}}
    K-->>C: {"id":9,"result":{"session":{…},"messages":[…]}}
```

读图要点：

1. `permission/reply` 使用**新 id**（8），与长任务请求 id（7）不同；只有这样才能在轮次进行中送达。
2. 响应帧（id=7）**最后**到达，且其顺序相对于通知是确定的：所有通知在同一个发送队列中先入队。
3. 视图在收到 id=7 后仍应 `session/load` 一次，用库内消息替换本地流式拼接结果。

取消路径：

```mermaid
sequenceDiagram
    autonumber
    participant C as 客户端
    participant K as 内核
    C->>K: {"id":10,"method":"session/prompt",…}
    K-->>C: {"method":"session/update",…}
    C->>K: {"id":11,"method":"session/cancel","params":{"sessionId":"s1"}}
    K-->>C: {"id":11,"result":{"ok":true,"active":true}}
    Note over K: 流式 select! 命中 cancel_rx.changed()
    K->>K: 落库部分 assistant 文本
    K-->>C: {"id":10,"result":{"stopReason":"cancelled",…}}
```

若取消发生在工具循环中：当前工具收到 `cancel_rx`，返回 `ToolOutcome::cancelled`；未执行完的调用补 `工具未执行` 结果，保证 `tool_calls` 与 `tool` 消息一一对应，`stopReason = cancelled`。

---

## 8. 数据结构（线格式）

### 8.1 `SessionRow`

```json
{
  "id": "3f0c…-…",
  "name": "新会话",
  "provider_ref": "default",
  "model": "qwen3",
  "created_at": "2026-11-25T06:12:33.123456+00:00",
  "updated_at": "2026-11-25T06:13:02.987654+00:00",
  "ended_at": null,
  "status": "active",
  "message_count": 6,
  "last_snippet": "文件内容是…",
  "working_dir": "/home/u/.local/share/apiarist/workspaces/3f0c…"
}
```

| 字段 | 类型 | 约束 / 范围 |
|---|---|---|
| `id` | string | UUID v4 带连字符，36 字符；主键 |
| `name` | string | 任意；首轮后自动取用户首句前若干字 |
| `provider_ref` | string \| null | 端点 id；null = 未绑定（遗留会话） |
| `model` | string \| null | 端点内的模型名；null 按 `"default"` 处理 |
| `created_at` / `updated_at` | string | RFC3339（UTC，含小数秒） |
| `ended_at` | string \| null | `session/close` 后写入 |
| `status` | string | 当前取值：`active` / `ended` |
| `message_count` | number | ≥ 0；由子查询实时统计 |
| `last_snippet` | string \| null | 最后一条消息内容（不截断） |
| `working_dir` | string \| null | 绝对路径；null = 遗留会话，首次 prompt 懒分配 |

> 线格式是 **snake_case**：`SessionRow` 直接 `Serialize`，没有 `rename_all`。视图/CLI 的解析必须按 snake_case（视图 `parse_sessions` 已如此）。

### 8.2 `MessageRow`

```json
{
  "id": 42,
  "session_id": "3f0c…",
  "role": "assistant",
  "content": "我先看看",
  "reasoning": "用户想读文件…",
  "usage": { "prompt_tokens": 900, "completion_tokens": 120, "total_tokens": 1020 },
  "created_at": "2026-11-25T06:12:40.000000+00:00",
  "tool_json": { "toolCalls": [ { "id": "call_0_0", "name": "read_file", "arguments": "{\"path\":\"a.txt\"}" } ] }
}
```

| 字段 | 类型 | 说明 |
|---|---|---|
| `id` | number | 全局自增主键；跨会话唯一 |
| `role` | string | `system` / `user` / `assistant` / `tool`（当前落库只用后三者与命令输出 `assistant`） |
| `content` | string | 正文；tool 行为工具输出全文 |
| `reasoning` | string \| null | 思考过程；与正文分存 |
| `usage` | object \| null | 上游 usage 原样 JSON；仅 assistant 行可能有 |
| `tool_json` | object \| null | assistant 行 `{toolCalls:[{id,name,arguments}]}`；tool 行 `{toolCallId,name,arguments,ok}` |
| `created_at` | string | RFC3339 |

### 8.3 `EndpointRow`

```json
{
  "id": "default",
  "name": "default",
  "base_url": "https://api.example.com/v1",
  "api_kind": "openai_compatible",
  "api_key_ref": "default",
  "models": ["qwen3", "gpt-4o-mini"],
  "is_default": true,
  "created_at": "2026-11-25T06:00:00.000000+00:00"
}
```

| 字段 | 类型 | 说明 |
|---|---|---|
| `api_kind` | string | 当前恒为 `openai_compatible` |
| `api_key_ref` | string \| null | 系统凭据库条目的引用名；`null` = 无密钥 |
| `models` | string[] | 缓存清单；可能为空（未拉取成功） |
| `is_default` | boolean | 是否默认端点；至多一个 |

### 8.4 `tool_json` 配对约束

| 行 | `tool_json` | 配对键 |
|---|---|---|
| assistant（有调用） | `{ "toolCalls": [ {id, name, arguments} ] }` | `id` |
| tool（结果） | `{ "toolCallId", "name", "arguments", "ok" }` | `toolCallId` = 上一行 `id` |

`arguments` 始终是**字符串化的 JSON**（与 OpenAI 兼容格式一致），不是对象。视图展示前需二次解析。

---

## 9. 错误与容错

### 9.1 错误分类（按来源）

| 来源 | 典型文本 | 连接影响 | 客户端建议 |
|---|---|---|---|
| 握手 | `握手失败：…` | 断开 | 重新读 `endpoint.json` 后重连 |
| 参数缺失 | `缺少 sessionId` / `缺少 text` | 保持 | 修正请求 |
| 资源不存在 | `会话不存在: <id>` / `模型端点不存在: <id>` | 保持 | 刷新列表 |
| 工作目录校验 | 见 5.17 表 | 保持 | 提示用户改选目录 |
| 上游模型 | `连接失败（上游超时 120s）：…` / `模型调用中断：…` / `401 Unauthorized…`（经 `classify_status`） | 保持 | 展示并在下一轮重试；不自动重放 |
| 工具 | `工具参数不是合法 JSON：…` / 执行超时 / MCP 不可用 | 保持 | 工具结果文本回灌模型 |
| 授权 | `权限请求不存在或已结束: <id>` | 保持 | 移除面板项 |

### 9.2 重试与重放

- 内核**不做**模型请求自动重试；一次 `session/prompt` 内任一上游错误会终止本轮（已产生的消息已落库）。
- 客户端重试 = 重新发 `session/prompt`，会**追加**一条 user 消息。`DESIGN`：视图应把「重试」实现为显式的用户动作，不自动重发。
- 断线重连后，客户端应重新握手并 `session/list` + `session/load`；不存在增量续传。

### 9.3 并发请求

| 场景 | 是否允许 | 说明 |
|---|---|---|
| 两个 `session/prompt` 同会话并发 | 协议允许，语义不安全 | `runs` 表按会话覆盖 `RunHandle`，后一轮会替换前一轮的取消句柄；`DESIGN`：客户端须串行化同会话轮次 |
| 不同会话并发 prompt | 允许 | 各自 spawn、各自 `runs` 条目 |
| prompt 期间发 `permission/reply` | 允许且必须 | 长任务已 spawn |
| prompt 期间发 `session/load` | 允许 | 读到的是当前已落库消息（可能不完整） |
| 同连接多个普通方法并发 | 不支持 | 收帧循环串行 `await dispatch`；客户端应等待响应 |

> `DESIGN`：同会话并发轮次应由内核拒绝（返回 `该会话已有进行中的轮次`）。当前未实现，登记为 `TARGET`（见 13）。

---

## 10. 版本与演进约束

| 项 | 当前 | 约束 |
|---|---|---|
| 协议版本 | `initialize` 返回 `protocolVersion: 1` | 破坏性变更必须升版本；客户端应校验并拒绝未知大版本 |
| 能力声明 | `agentCapabilities: {}` | 预留；新增可选能力应放这里，客户端按存在性判断 |
| 方法命名 | ACP 子集 + `_apiarist/*` | 新扩展一律 `_apiarist/<域>/<动作>`，不得占用 ACP 命名空间 |
| 字段命名 | 以既有代码为准（多数驼峰，`CheckReport` 蛇形，行对象蛇形） | 新增字段用驼峰；已发布字段不改名 |
| 未知通知 | 客户端应忽略 | 保证内核可先发新通知 |
| 未知方法 | 内核回 `未知方法: <m>` | 不崩溃、不断连 |

---

## 11. 客户端实现对照

| 能力 | `Client`（CLI） | `EventClient`（视图） |
|---|---|---|
| 线程模型 | 调用方 tokio 任务 | 独立后台线程 + current-thread runtime |
| 连接寿命 | 一次命令 | 进程生命周期 |
| 握手 | `connect()` 内完成 | 后台线程内完成，首发 `KernelEvent::Ready`，重连发 `KernelEvent::Reconnected` |
| 请求并发 | 一次一个（`call` 独占 `&mut self`） | 按 id 多路复用（`pending: HashMap<u64, oneshot>`） |
| 通知处理 | 回调 `on_notify`；可返回 `(method, params)` 在同连接回发请求（用于授权回复） | 转发为 `KernelEvent::Notification`，UI 线程另发 `call` |
| 断线 | 返回 `连接已关闭` 错误 | `KernelEvent::Disconnected { reason }`，pending 全部失败；后台线程退避重连并按需发 `Reconnected` |
| 适用 | 调试、脚本、应急 | GUI |

```mermaid
flowchart LR
    subgraph CLI["Client::call_with"]
        S1["send req(id=n)"] --> L1["loop recv"]
        L1 -->|通知| H1["on_notify(v)"]
        H1 -->|Some(m,p)| S2["send 新 id 请求"]
        L1 -->|响应 id=n| R1["返回 result / Err"]
    end
    subgraph GUI["EventClient 后台线程"]
        S3["cmd_rx.recv()"] --> S4["send req, pending[id]=oneshot"]
        S5["stream.next()"] -->|通知| E1["ev_tx.send(Notification)"]
        S5 -->|响应| E2["pending.remove(id).send(result)"]
    end
```

读图要点：两者都不缓存业务状态；`EventClient` 的 `pending` 只保存「尚未回帧的请求」，不是业务状态。

---

## 12. 待补齐（`TARGET` / `OPEN`）

| 编号 | 项 | 状态 | 说明 |
|---|---|---|---|
| P-1 | 稳定错误码（`error.data.kind`） | `TARGET` | 当前只有 `-32000` + 中文文本 |
| P-2 | 事件游标 / 断线重放 | `FACT` | schema v14 `client_events` / `client_cursors` + `events/since`，视图按游标增量恢复；批准事件不重放 |
| P-3 | 分页加载消息 | `OPEN` | 当前 `session/load` 全量返回 |
| P-4 | 会话级参数持久化 | `TARGET` | `SessionOverride` 仅内存 |
| P-5 | 同会话并发轮次拒绝 | `TARGET` | 见 9.3 |
| P-6 | WS 心跳 / 空闲超时 / 帧大小上限 | `OPEN` | 当前依赖 TCP 与默认值 |
| P-7 | `_apiarist/model/delete` | `OPEN` | `ModelManager::delete` 存在但未暴露方法 |
| P-8 | `session/close` 与未结束轮次的交互 | `OPEN` | 当前 close 不取消进行中的轮次 |
