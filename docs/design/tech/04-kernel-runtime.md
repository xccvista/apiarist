# 04 内核运行时

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：ADR 0020。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `FACT`（启动、连接、轮次、工具循环、取消、超时均取自 2026-11-25 源码） |
| 代码锚点 | [server/mod.rs](../../../crates/apiarist-core/src/server/mod.rs) · [endpoint/mod.rs](../../../crates/apiarist-core/src/endpoint/mod.rs) · [provider/mod.rs](../../../crates/apiarist-core/src/provider/mod.rs) · [context.rs](/crates/apiarist-core/src/context.rs) · [permission/mod.rs](../../../crates/apiarist-core/src/permission/mod.rs) · [tools/mod.rs](/crates/apiarist-core/src/tools/mod.rs) |
| 本文范围 | 内核进程内部运行方式：生命周期、任务模型、轮次状态机、流式与工具循环、取消/超时/背压 |
| 不在本文 | 线协议字段（03）、表结构（05）、授权判定（06）、工具语义（07）、视图（08） |

---

## 1. 运行时职责

内核在运行时只做四件事：

1. **接收**：一条 WS 连接一个 `handle_socket` 循环，负责握手、分帧、分发。
2. **执行**：普通方法就地执行；`session/prompt` / `session/new` 派生独立任务。
3. **推送**：所有出站文本走连接级 `mpsc::Sender<String>`（响应与通知共用）。
4. **收尾**：`shutdown` watch 广播 → 断开连接 → axum graceful shutdown → MCP 关闭 → 删 `endpoint.json`。

```mermaid
flowchart TB
    subgraph proc["apiarist serve 进程（tokio 多线程 runtime）"]
        SRV["axum::serve<br/>graceful_shutdown(shutdown_rx)"]
        subgraph conn1["连接 A 的任务"]
            HS1["handle_socket<br/>select!{ shutdown, recv, out_rx }"]
        end
        subgraph conn2["连接 B 的任务"]
            HS2["handle_socket"]
        end
        subgraph runs["轮次任务（每会话一个）"]
            RP1["run_prompt(session=s1)"]
            RP2["run_prompt(session=s2)"]
        end
        APP["Arc<App>"]
        ST["Store{ Mutex<Connection> }"]
        BR["Broker{pending, grants}"]
        MC["McpRegistry"]
    end
    SRV --> HS1
    SRV --> HS2
    HS1 -->|spawn| RP1
    HS2 -->|spawn| RP2
    HS1 --> APP
    RP1 --> APP
    APP --> ST
    APP --> BR
    APP --> MC
```

读图要点：连接任务与轮次任务的生命周期**不对等**——连接断开不会自动终止已 spawn 的轮次；轮次继续写库、继续向已关闭的发送端 push（`send` 返回错误被忽略）。这是当前实现的既有行为，见 §10 的 `OPEN`。

---

## 2. 启动流程

### 2.1 步骤与失败分支

| 步骤 | 代码 | 失败处理 | 可观察结果 |
|---|---|---|---|
| 1 | `paths::ensure_data_dir()` | 返回错误，进程退出 | 数据目录不存在则创建 |
| 2 | 读 `endpoint.json` + `probe_port(400 ms)` | 端口活 → 返回「已有内核实例在运行」，退出 | 单实例保证 |
| 3 | `Store::open(db_path)` | 返回错误，退出 | WAL / 外键 / 5 s busy timeout / 迁移 |
| 4 | 生成 token（两个 UUID simple 拼接） | — | 64 位十六进制 |
| 5 | `apply_config(&models)` | **单个 provider 失败只打印警告**；整体失败降级为空 | 配置端点入库、拉 `/models`（8 s 超时）、设默认 |
| 6 | `McpRegistry::new` + `connect_all()` | 单个 server 失败标 `unavailable`，不阻断 | MCP 工具可发现则注入 |
| 7 | `TcpListener::bind(("127.0.0.1", 0))` | 返回错误，退出 | 临时端口 |
| 8 | 写 `endpoint.json {port, token, pid}` 与 `kernel.pid {pid, owner, view_pid}` | 返回错误，退出（此时端口已绑定但进程将退出） | 客户端发现入口；记录内核归属 |
| 9 | `axum::serve(...).with_graceful_shutdown` | 返回结果参与最终错误 | 开始接连接 |

**顺序约束（`FACT`）**：配置与 MCP 都在**绑定端口之前**完成。若先开放端口，客户端可能在端点尚未写入状态库时连上，看到空模型列表。

**残留识别（`FACT`，P0-3）**：`kernel.pid` 记录内核 pid、拥有者（`view` / `external`）与拉起它的视图 pid。视图启动时按「端口是否可连 + 记录分类」决策：外部或所属视图仍活 → 复用；所属视图已死的 `view` 记录 → 终止进程组后重拉；记录存在但进程已死 → 视为陈旧文件清掉；进程活着却端口不可达 → 拒绝自动接管并提示人工处理。手动 `apiarist serve` 不带 `APIARIST_KERNEL_OWNER`，只会被复用，不会被回收。

### 2.2 启动时序

```mermaid
sequenceDiagram
    autonumber
    participant M as main / apiarist serve
    participant P as paths
    participant S as Store
    participant C as config/ModelManager
    participant X as McpRegistry
    participant L as TcpListener
    participant F as endpoint.json

    M->>P: ensure_data_dir()
    M->>F: read_endpoint_info()
    M->>M: probe_port(400ms)
    alt 端口仍活
        M-->>M: Err("已有内核实例在运行…")
    else 端口不可连
        M->>S: Store::open + 迁移
        M->>M: random_token()
        M->>C: apply_config()
        C->>C: upsert provider（逐个）
        C->>C: list_models（8s 超时，可失败）
        M->>X: new + connect_all()
        M->>L: bind 127.0.0.1:0
        M->>F: write {port, token, pid}
        M->>M: axum::serve + graceful_shutdown
    end
```

### 2.3 配置加载的运行时影响

| 配置 | 运行时效果 | 失败降级 |
|---|---|---|
| `[[provider]]` | 端点入库；`models` 为空则拉 `/models` | 保留库内旧清单；拉取失败不覆盖 |
| `tool_profile` | 写入 `App::profile_overrides`（按端点） | 无法识别则回退自动探测 |
| `[[mcp]]` | 传给 `McpRegistry`，启动时连接 | 单 server 失败标 `unavailable` |
| 未找到 `apiarist.toml` | 打印候选路径；可用 `apiarist model add` 补 | 正常启动 |

> `apply_config` 的 `/models` 超时为 **8 s**，与 `online_model_check` 的 **5 s** 不同；两者互不影响。

---

## 3. 停机流程

### 3.1 信号来源

| 来源 | 触发 | 说明 |
|---|---|---|
| Ctrl-C | `tokio::signal::ctrl_c` | 交互式运行 |
| SIGTERM | unix signal | 父进程 / 系统终止 |
| `kernel/shutdown` | 方法调用 → `watch::Sender<bool>` | 视图关窗、`KernelGuard` 收尾 |
| 发送端被释放 | `shutdown.changed()` 返回 `Err` | 也视为停机（注释明确） |

### 3.2 收尾顺序

```mermaid
sequenceDiagram
    autonumber
    participant T as 触发方
    participant W as shutdown watch
    participant H as 所有 handle_socket
    participant A as axum serve
    participant X as McpRegistry
    participant F as endpoint.json

    T->>W: send(true)
    W-->>H: changed() → break
    H->>H: 关闭 out_tx（连接任务结束）
    A->>A: graceful shutdown 完成
    A->>X: shutdown()（关 stdin → 限时等待 → kill）
    A->>F: remove_file
    A-->>T: run() 返回
```

延迟设计：`kernel/shutdown` 先回帧，`tokio::spawn` 睡 **120 ms** 再置位，确保响应先入队发出（见 03 §5.22）。

### 3.3 客户端侧的生命周期绑定（`FACT`）

| 平台 | 机制 | 行为 |
|---|---|---|
| Linux | `pre_exec` 中 `setpgid(0,0)` + `PR_SET_PDEATHSIG(SIGTERM)` | 创建线程消失即内核收 SIGTERM；内核自成进程组 |
| Linux（收尾） | `kill(-pid, SIGKILL)` | 清理 `run_script` / MCP 子孙 |
| Windows | Job Object `KILL_ON_JOB_CLOSE` | 父进程任何方式退出都会带走内核 |
| 通用 | 优雅停机 1.5 s 超时后 `child.kill()` | 保留 `Child` 句柄，避免 pid 复用误杀 |

> `KernelGuard` 只在「本次启动拉起了内核」时生效；复用手动 `apiarist serve` 时 `owns() == false`，`stop()` 不干涉。

---

## 4. 连接循环

### 4.1 `select!` 三臂

```mermaid
stateDiagram-v2
    [*] --> Unauthed
    Unauthed --> Unauthed: 非法 JSON → 回错误帧
    Unauthed --> Authed: initialize + token 正确
    Unauthed --> Closed: 非 initialize / token 错误
    Authed --> Authed: 普通方法 → dispatch → 回帧
    Authed --> Authed: session/prompt / session/new → spawn
    Authed --> Authed: out_rx 有帧 → socket.send
    Authed --> Closed: Close / recv Err / shutdown.changed()
    Closed --> [*]
```

| 分支 | 条件 | 动作 | 阻塞风险 |
|---|---|---|---|
| `shutting.changed()` | 停机信号 | `break`，不发 Close | — |
| `socket.recv()` | 有入帧 | 解析 → 握手 / spawn / dispatch | **`dispatch` 内的网络调用会阻塞该连接收帧**（`_apiarist/model/check`、`_apiarist/mcp/reload`、`_apiarist/mcp/enable`） |
| `out_rx.recv()` | 有出帧 | `socket.send` | 慢客户端导致通道满 → 生产者 `send().await` 阻塞 |

### 4.2 为什么长任务必须 spawn

`session/prompt` 可能持续数分钟（模型 + 工具 + 授权等待）。若在收帧循环里 `await`：

- 同连接的 `session/cancel` 永远排在后面 → **停止失效**；
- `permission/reply` 也无法送达 → **授权死锁**（等 300 s 超时）。

因此 `session/prompt` 与 `session/new` 被特判 spawn（`endpoint.rs L169-L190`（旧稿；[模块入口](../../../crates/apiarist-core/src/endpoint/mod.rs)））。代价是同会话可以并发发起多个轮次（协议层不阻止），见 03 §9.3。

### 4.3 出站队列与背压

| 项 | 值 | 影响 |
|---|---|---|
| `out_tx` 容量 | 256 帧 | 满时轮次任务在 `send().await` 处等待 |
| 响应与通知 | 共用一个 `Sender` | 大量 `session/update` 会挤占响应帧；顺序按入队 |
| 消费端 | 单连接单任务 `socket.send` | 网络慢 → 队列满 → 轮次暂停（自然背压） |
| 丢弃策略 | 无丢弃 | 不会静默丢事件；代价是可能拖慢落库 |

`DESIGN`：流式增量应按帧合并（例如 16 ms 或 64 字符合并）再入队，降低低速链路下的队列压力。当前未实现，登记 `TARGET`。

---

## 5. 轮次状态机

### 5.1 总览

```mermaid
stateDiagram-v2
    [*] --> Validate
    Validate --> Rejected: 缺 sessionId / text 或会话不存在
    Validate --> Command: text 以 "/" 开头
    Validate --> Prepare: 普通对话

    Command --> Done: 命令执行完成 / 命令报错
    Prepare --> Stream: 上下文装配 + 请求发出
    Stream --> Interrupted: cancel / 上游错误
    Stream --> PersistAssistant: 流结束
    PersistAssistant --> Done: 无 tool_calls
    PersistAssistant --> ToolExec: 有 tool_calls
    ToolExec --> Stream: 回合 +1 且 < 8
    ToolExec --> Done: 取消 / 回合达上限
    Interrupted --> Done: cancelled（已落库部分文本）
    Interrupted --> Rejected: 上游错误（返回 Err）
    Done --> [*]
```

### 5.2 状态职责

| 状态 | 前置 | 动作 | 后置 |
|---|---|---|---|
| `Validate` | 收到 `session/prompt` | 取 `sessionId` / `text`；读 `SessionRow`；登记 `RunHandle` | 有会话行 + 取消句柄 |
| `Command` | `text` 以 `/` | `run_command`：命令不落库，输出落一条 assistant | 返回 `stopReason=command` |
| `Prepare` | 普通文本 | 未绑定端点则自动绑定默认；解析档位；取覆盖参数；确保工作目录；构建 sandbox | 有端点、模型、工作目录 |
| 落库 user | 同上 | `add_message(user)`；首条消息时按内容命名会话 | user 行已提交 |
| `Stream` | 请求体就绪 | `stream_chat` → `select!` 收增量 / 取消 | 本回合文本、思考、tool_calls、usage、finish |
| `PersistAssistant` | 流结束 | 有正文 / 思考 / 工具调用时才落库 assistant | assistant 行（可选） |
| `ToolExec` | 有 tool_calls | 逐个执行；每个都落 tool 行并推 `tool/update` | 工具结果配对完整 |
| `Done` | — | 组装统计结果 | 返回 JSON |

### 5.3 取消句柄的登记与失效

```text
runs: Mutex<HashMap<sessionId, RunHandle>>
RunHandle { cancel: watch::Sender<bool> }

run_prompt 开始：
  let (cancel_tx, mut cancel_rx) = watch::channel(false);
  runs.insert(session_id, RunHandle { cancel: cancel_tx });

run_prompt 结束（正常/错误/取消）：
  cancel_tx 随作用域 drop → 接收端仍持有？不，接收端在本任务内；
  任务结束后 cancel_rx 也被 drop → 之后 session/cancel 的 send 返回 Err
  → active = false
```

注意：`runs` 中的条目**不会显式移除**（无 `remove` 调用），依赖「接收端 drop 后 `send` 失败」判定失效。这避免了删除与新轮次插入之间的竞态，但 `HashMap` 会随会话数缓慢增长（每个会话最多一条），见 §10。

---

## 6. 流式解析

### 6.1 增量类型

`provider::stream_chat` 在内部 spawn 一个解析任务（通道容量 64），向上游暴露 `Delta`：

> **进程级 fleet 闸门（ADR 0035，修订 ADR 0033 D3）**：`provider::stream_checked` 在发 HTTP 请求前调用 `provider::inference_gate::acquire(base_url, &req.model)`，按 `base_url` 分组进入进程级模型波次闸门：同一网关任意时刻只允许一个 `active_model`，同模型最多 8 并发（`FLEET_MAX_CONCURRENCY = 8`，对应 radiance fleet 服务能力）；不同模型或第 9 条同模型请求异步排队，当前模型在途归零后才允许另一模型进入。permit 移入 SSE 解析任务持有到流结束/任务退出才释放。主会话与 worker 回合、单次补全/任务核对/窗口核对、意图识别/压缩等所有流式 chat completion 共用该闸门；`/props`（`tool_profile::detect`）与 `/models`（`provider::list_models`）元数据探测不经过闸门。排队发生在创建请求与 `UPSTREAM_TIMEOUT_SECS` 总超时之前，不计入上游 120 s。

| 变体 | 字段 | 内核处理 |
|---|---|---|
| `Content` | `text` | 累积到 `assistant`；立即推 `session/update.delta.text` |
| `Reasoning` | `text` | 累积到 `reasoning`；立即推 `session/update.delta.reasoning` |
| `ToolCall` | `index: usize`、`id?`、`name?`、`arguments: String` | 按 `index` 累积到 `BTreeMap<usize, ToolCall>` |
| `FinishReason` | `reason: String` | 记录 `round_finish`（用于 `length` 判定） |
| `Usage` | `usage: Value` | 记录 `round_usage`（最后一帧覆盖） |
| `Done` | — | 结束本回合读取 |

补充：`provider` 内置 `ThinkFilter`，会把正文里的 `<think>…</think>` 拆成 `Reasoning` 增量；不支持该标签的服务端不受影响。

### 6.2 tool_calls 拼装规则

1. 以 `index` 为键；缺 id / name / arguments 均可分片到达，**逐片追加**。
2. 回合结束后，过滤掉 `function.name` 为空的条目。
3. 缺失 `id` 时补 `call_{rounds}_{i}`（`rounds` 从 0 开始，`i` 为该回合内序号）。
4. 该回合若 assistant 正文为空但存在调用，仍必须落 assistant 行，否则 tool 结果悬空。

### 6.3 流结束判定

| 情形 | 判定 | 后果 |
|---|---|---|
| 收到 `Done`（上游 `[DONE]`） | 正常结束 | 进入落库分支 |
| 收到带 `finish_reason` 的帧 | 正常结束 | `round_finish` 记录原因 |
| 上游断开且两个终止标记都没出现 | `Delta::Err` 或流结束无 Done | 视为中断，返回错误（不按 `end_turn` 收尾） |
| 用户取消 | `cancel_rx.changed()` | `interrupted = Some("cancelled")` |

`provider` 的 HTTP 客户端总超时 **120 s**（`UPSTREAM_TIMEOUT_SECS`），覆盖连接与响应体读取；长回答超过 120 s 会被中断。`OPEN`：是否需要按「首字节超时 + 空闲超时」替代总超时。

---

## 7. 上下文装配

每次进入 `Stream` 前都重新装配，因此工具结果能被下一回合看到。

```text
build_messages(store, sessionId, max_context_messages=40, system_prompt, working_dir, profile)
  ├─ 读全部消息（当前无 SQL 级 LIMIT，先全量再在内存裁剪）
  ├─ 只保留 user / assistant / tool
  ├─ 分块：assistant(toolCalls) + 紧随的 tool 结果 = 不可分割块
  ├─ 从尾部按「消息条数」预算取块（宁可略超预算，也不切断配对）
  ├─ 首条：system（基础人设 + 工具能力 + 工作目录 + 权限边界）
  └─ 按 profile 整形（`shape_messages`：Qwen3/Strata 的并行结果加标签）
```

要点：

- **预算单位是消息条数**，不是 token；`max_context_messages=40`。
- 全量读取意味着超长会话每回合都做一次 O(n) 查询与内存分配。`OPEN`：改为「先取最近 N 条再向前补齐块」的 SQL 分页。
- `system_text` 把**工作目录绝对路径**写进提示词，这是模型判断权限边界的唯一线索；路径变更后下一回合生效。

---

## 8. 工具循环与授权

### 8.1 单回合执行

```mermaid
sequenceDiagram
    autonumber
    participant R as run_prompt
    participant T as tools::execute
    participant B as Broker
    participant O as out_tx
    participant S as Store

    R->>O: tool/update{phase:"start", callId, name, arguments}
    R->>T: execute(env, cancel_rx, name, args)
    alt 需授权且未记忆
        T->>B: ask(PermissionRequest, Need, out_tx, cancel_rx)
        B->>O: permission/request{requestId, kind, summary, detail, scope}
        Note over B: 等 reply / cancel / 300s
        B-->>T: Decision 或 Cancelled
    end
    T-->>R: ToolOutcome{ok, output, cancelled}
    R->>S: add_message_full(role="tool", tool_json={toolCallId,…})
    R->>O: tool/update{phase:"result", ok, output: 预览}
```

### 8.2 循环控制

| 控制点 | 规则 | 结果 |
|---|---|---|
| 回合上限 | `rounds >= 8` | `stopReason=tool_limit` |
| 取消检查 | 每个工具执行前 `*cancel_rx.borrow()` | 跳过剩余调用，补「本轮已取消，工具未执行」 |
| 单个工具取消 | `ToolOutcome.cancelled` | 立即停止后续工具，补结果，`stopReason=cancelled` |
| 参数解析 | 非 JSON / 非对象 | 不执行，落一条失败 tool 结果 |
| 输出预览 | `TOOL_NOTIFY_CHARS = 2000` | 超出追加「预览已截断」 |
| 工具定义 | 内建 6 个 + 已放行 MCP | 本轮开始时快照一次 |

### 8.3 为什么必须补结果

OpenAI 兼容协议要求每个 `tool_calls[i].id` 都有对应 `tool` 消息。中断 / 取消 / 跳过时若缺行，下一回合 `build_messages` 会生成非法序列，上游可能直接 400。因此三条路径都补：

1. 流式中断时，为已解析出的调用补「工具未执行：<原因>」；
2. 单个工具取消后，为剩余调用补「本轮已取消，工具未执行」；
3. 参数非法的调用也落一条失败结果。

---

## 9. 取消、超时与中断

### 9.1 取消语义矩阵

| 取消发生在 | 检测点 | 已产生内容 | 返回 |
|---|---|---|---|
| 流式输出中 | `select!` 的 `cancel_rx.changed()` | 部分 assistant 文本落库 | `stopReason=cancelled` |
| 工具执行中 | `tools::execute` 的 `cancel_rx` | 当前工具结果标 `cancelled`，剩余补「未执行」 | `stopReason=cancelled` |
| 授权等待中 | `Broker::ask` 的 `cancel_rx.changed()` | 推 `permission/resolved{reason:"cancelled"}` | `AskResult::Cancelled` → 工具取消 |
| `/compact` 压缩中 | `run_compact` 的 `cancel_rx` | 不替换历史 | 返回错误「已停止：压缩未完成」 |
| 命令执行中 | 命令本身不响应取消 | 无 | 正常完成 |

### 9.2 超时总表

| 位置 | 超时 | 行为 |
|---|---|---|
| 端口探测（启动单实例 / 客户端复用） | 400 ms | 不可连视为无实例 |
| `ensure_kernel` 等待就绪 | 15 s | 超时强杀刚拉起的子进程并报错 |
| `KernelGuard` 优雅停机等待 | 1.5 s | 超时 `kill()`，再清 `endpoint.json`（仅当 pid 匹配） |
| 残留内核回收（Linux） | 1 s | 先 `SIGTERM` 进程组，超时后 `SIGKILL` |
| `kernel/shutdown` 置位延迟 | 120 ms | 保证响应先发 |
| `request_graceful_shutdown` 客户端等待 | 1.2 s | 超时放弃，走强杀 |
| 上游模型请求 | 120 s（总） | 报「上游超时」并中断本轮 |
| 配置加载 `/models` | 8 s | 警告，保留旧清单 |
| 新会话后台在线校验 | 5 s | 通知 `source="在线校验超时"` |
| 授权等待 | 300 s | 按拒绝处理，推 `permission/resolved{reason:"timeout"}` |
| 脚本执行 | 默认 120 s，最大 600 s | 杀子进程，返回超时输出 |
| MCP `tools/call` | 默认 120 s，钳制 1–600 s | 依赖 SDK 在 drop 时发 `notifications/cancelled` |

### 9.3 中断的落库保证

| 场景 | 已落库内容 | 说明 |
|---|---|---|
| 模型调用失败（非取消） | user 消息 + 之前的 assistant/tool | 返回错误帧；不生成最终 assistant |
| 取消 | user + 部分 assistant（如有正文/思考/调用） | 补 tool 结果 |
| `max_tokens` | 完整 assistant（被截断） | `stopReason=max_tokens` |
| 空输出 | 不落 assistant（`!assistant.is_empty()` 为假） | `stopReason=empty` |

---

## 10. 并发、锁与已知风险

### 10.1 共享状态清单

| 状态 | 类型 | 访问点 | 持锁跨 await？ |
|---|---|---|---|
| `Store.conn` | `std::sync::Mutex<Connection>` | 所有仓储方法 | 否 |
| `App.runs` | `std::sync::Mutex<HashMap<..>>` | prompt 登记、cancel | 否 |
| `App.overrides` | `std::sync::Mutex<HashMap<..>>` | prompt 读、set_config_option 写 | 否 |
| `App.profiles` / `profile_overrides` | `std::sync::Mutex<HashMap<..>>` | `resolve_profile` | 否（读后释放再 await） |
| `Broker.pending` | `std::sync::Mutex<HashMap<..>>` | ask / reply | 否 |
| `Broker.grants` | `std::sync::Mutex<HashMap<..>>` | covers / 写入 / revoke | 否 |
| `McpRegistry` | `RwLock` + 每 slot `tokio::Mutex<Client>` | 定义快照、调用、reload | **是**（slot 客户端锁跨 `call_tool` await） |
| `provider::inference_gate` | `OnceLock<Mutex<HashMap<base_url, Arc<FleetGate>>>>`（每网关 `active_model` + `in_flight` + `Notify`，同模型上限 8） | `stream_checked` 按 `base_url`/模型取 permit；permit 移入 SSE 解析任务持有 | **是**（有意跨整条流持有，属模型波次闸门：不同模型互斥、同模型最多 8 并发） |

### 10.2 已知风险

| 编号 | 风险 | 现状 | 建议 |
|---|---|---|---|
| K-1 | 同会话并发轮次会互相覆盖 `runs` 句柄，旧轮次无法取消 | 协议层不阻止 | 内核侧拒绝第二个轮次（`TARGET`） |
| K-2 | `runs` 条目只增不减 | 每会话最多 1 条，量级可控 | 轮结束时显式 `remove`（需处理插入竞态） |
| K-3 | 连接断开不中止轮次 | 轮次继续跑完并写库 | 在 `handle_socket` 结束时对所有 `runs` 置位取消（`OPEN`：是否期望继续后台完成） |
| K-4 | `_apiarist/model/check` / `_apiarist/mcp/reload` 在收帧循环内 `await`，同连接其它请求被阻塞 | 最长约 120 s | 归入长任务 spawn 白名单（`TARGET`） |
| K-5 | 出站队列满时轮次暂停 | 自然背压 | 合并流式增量（`TARGET`） |
| K-6 | `build_messages` 每回合全量读消息 | 超长会话 O(n) | SQL 分页 + 向前补齐块（`OPEN`） |
| K-7 | 上游总超时 120 s 会截断长回答 | 硬编码常量 | 可配置 / 改为空闲超时（`OPEN`） |
| K-8 | MCP 客户端锁跨 await，同一 server 的并发调用串行 | 设计使然 | 若需并发，改为连接池（`OPEN`） |

### 10.3 死锁边界

- **不会**在持有 `std::sync::Mutex` 时 `await`：所有 `Store` / `Broker` / `App` 锁均为短临界区。
- **会**在持有 `tokio::Mutex<McpClient>` 时 `await` 协议调用；但该锁只被 MCP 调用路径获取，不与 DB / Broker 锁嵌套，因此不构成环。
- 推理 fleet permit 跨整条 SSE 流持有（含请求阶段重试等待）；它不嵌套 Store / Broker / MCP 锁，流任务退出即释放。排队等待不计入上游 120 s 超时，调用方若需上限须在更外层设超时。
- `out_tx.send().await` 可能在任意路径上阻塞；它不持有任何锁。

---

## 11. 可观测性

| 手段 | 内容 | 位置 |
|---|---|---|
| stdout 日志 | 启动信息、端点加载、档位判定、各种警告 | `server.rs` / `endpoint.rs` 的 `println!` |
| 审计表 | 工具执行、覆盖写、授权裁定等结构化事件（只追加） | `audit.rs`，见 05/06 |
| `tool/update` | 工具开始/结束的可视化流 | 视图消费 |
| `session/checks` | 在线校验结果 | 视图消费 |
| 日志目录 | `paths::log_dir()`（当前未接入滚动日志） | `paths.rs` |

`TARGET`：内核日志改为文件 + 级别过滤；当前 `println!` 在无控制台子进程下落入 `null`（见 `ensure_kernel` 的 stdio 设置），排障需手动 `apiarist serve`。

---

## 12. 运行时不变量

| 编号 | 不变量 | 落地 |
|---|---|---|
| R-1 | 同一会话同一时刻最多一个「有效」轮次句柄 | 后写覆盖前写；有效性由 `send` 结果判定 |
| R-2 | 每个 assistant `toolCalls[i].id` 必有对应 tool 行 | 正常、取消、中断三路径均补齐 |
| R-3 | 上下文裁剪不切断工具配对 | `build_messages` 按块裁剪 |
| R-4 | 长任务不阻塞收帧 | `session/prompt` / `session/new` spawn |
| R-5 | 授权回复可在轮次中送达 | `permission/reply` 走普通请求 + 客户端 id 多路复用 |
| R-6 | 停机先回帧再置位 | 120 ms 延迟 |
| R-7 | 状态库单写者 | `Mutex<Connection>` + WAL |

---

## 13. 待补齐清单

| 编号 | 项 | 状态 |
|---|---|---|
| RT-1 | 同会话并发轮次拒绝 | `TARGET` |
| RT-2 | 连接断开时的轮次处置策略 | `OPEN` |
| RT-3 | 检查 / MCP 管理方法移出收帧循环 | `TARGET` |
| RT-4 | 流式增量合并与限速 | `TARGET` |
| RT-5 | 上下文档位改 token 预算 | `OPEN` |
| RT-6 | 上游超时可配置 / 空闲超时 | `OPEN` |
| RT-7 | 内核文件日志与级别 | `TARGET` |
| RT-8 | 运行中 provider 热更新（当前需重启） | `OPEN` |

> 以上条目与 [03 协议与 API](03-protocol-api.md) 的协议级缺口互补，最终汇总到 13 的 OPEN 总表。
