# 01 系统架构总览

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：架构 §1。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `FACT` + `DESIGN`（已实现部分逐条带代码锚点；未实现部分标 `TARGET`） |
| 适用版本 | 代码事实 2026-11-25，workspace `0.1.0` |
| 上游依据 | [需求文档](../../requirements/apiarist-requirements.md) §1–§5、[架构基线](../../architecture.md)、ADR 0002/0003/0005/0007/0012 |

---

## 1. 目的与范围

本文给出系统的**总体技术骨架**：进程与分层、外部依赖、并发模型、核心数据流、不可破坏的约束，以及「哪些已实现、哪些只是目标」。

**本文覆盖**：内核、原生视图、CLI、状态库、模型出站、MCP 子进程、文件系统边界。

**本文不覆盖**（见其他分册）：逐方法协议表（03）、轮次级实现（04）、表结构（05）、授权判定细节（06）、工具契约（07）、视图组件树（08）、目标业务域（11）。

---

## 2. 系统上下文

```mermaid
flowchart LR
    U["单人用户"] -->|操作| V["apiarist-view<br/>GPUI 原生视图"]
    U -->|命令| C["apiarist CLI"]
    V -->|"WS / JSON-RPC<br/>127.0.0.1"| K["apiarist 内核<br/>L1 唯一有状态方"]
    C -->|"WS / JSON-RPC<br/>同一协议与客户端"| K

    K -->|"SQLite WAL<br/>schema v5"| DB[("data_dir/apiarist.db")]
    K -->|"读/写/软删除"| WS[("data_dir/workspaces/&lt;session&gt;")]
    K -->|"HTTPS 流式<br/>OpenAI 兼容"| M["远端模型服务"]
    K -->|"stdio JSON-RPC"| MCP["MCP server 子进程"]
    V -->|"只写 UI 元数据"| VS[("data_dir/view-state.json")]

    subgraph Trust["信任边界"]
        K
        DB
        WS
    end
```

读图要点：

- **只有内核**接触状态库、工作目录、模型凭据与 MCP 子进程；视图和 CLI 只提交 JSON-RPC 请求。
- 模型只由内核出站调用（`FACT`）；视图不持 token、不直连模型。
- MCP server 是独立子进程，属于**工具来源**，不是权限层（ADR 0010）。
- `view-state.json` 只存 tab/窗口几何等 UI 元数据，不是业务状态（R9/R12）。

外部依赖与信任级别：

| 依赖 | 方向 | 信任级别 | 约束 |
|---|---|---|---|
| 远端模型服务 | 内核出站 | 不可信输出 | 只信结构化字段；文本一律净化后展示 |
| MCP server | 内核出站（stdio） | 半可信工具 | 白名单工具、逐工具授权、结果文本化 |
| 工具执行进程 / shell | 内核派生 | 不可信副作用 | 路径门控 + 授权；获批后可越界（残余风险，见 06） |
| 本地文件系统 | 内核读写 | 受控 | 会话目录边界、写前快照、审计 |
| 视图 / CLI | 入站 | 不可信输入 | 只认协议，不认界面类型；握手 token |

---

## 3. 分层架构

| 层 | 形态 | 进程 / 状态 | 职责 | 禁止 | 代码 |
|---|---|---|---|---|---|
| L1 内核 | Rust + tokio + axum | 单进程、随视图启停、唯一有状态方 | 会话、模型调用、工具循环、授权判定、审计、MCP、状态库、工作目录 | 不渲染 UI；不信视图/模型自报；不把状态复制给视图 | `crates/apiarist-core` |
| L2 托盘宿主 | Rust（`tray-icon` 等） | 常驻、极轻 | 自启、托盘、通知、单实例、唤醒视图 | 不承载业务逻辑 | **未实现（`TARGET`）**，仓库无对应 crate |
| L3 视图 | Rust + GPUI / gpui-kit | 独立进程、按需启停、无业务状态 | 渲染快照、提交输入事件、展示授权/工具进度 | 不常驻；不自建业务状态；不碰真实路径；不持凭据 | `crates/apiarist-view` |
| 运维客户端 | Rust + clap | 临时进程 | 调试、应急、脚本化操作 | 不成为第二套状态机 | `crates/apiarist-cli`（bin `apiarist`） |

```mermaid
flowchart TB
    subgraph L3["L3 视图进程 apiarist-view"]
        UI["GPUI 渲染 / 输入"]
        EC["EventClient<br/>后台连接线程"]
        UI --> EC
    end

    subgraph L1["L1 内核进程 apiarist serve"]
        SRV["server::run<br/>axum WS"]
        EP["endpoint::dispatch<br/>方法分发"]
        RP["run_prompt<br/>轮次 + 工具循环"]
        ST["state::Store<br/>SQLite WAL"]
        PM["permission::Broker<br/>待决 + 记忆"]
        TL["tools::execute<br/>fs/exec/env/auth/mcp"]
        MD["models::ModelManager<br/>provider::stream_chat"]
        MC["mcp::McpRegistry<br/>stdio client"]
        AU["audit<br/>只追加事件"]

        SRV --> EP
        EP --> RP
        RP --> ST
        RP --> PM
        RP --> TL
        RP --> MD
        EP --> MC
        TL --> PM
        TL --> ST
        PM --> AU
        ST --> AU
    end

    EC -->|"WS"| SRV
    MD -->|"HTTPS"| MODEL["远端模型"]
    MC -->|"stdio"| MP["MCP server"]
    ST --> DB[("apiarist.db")]
    TL --> FS[("workspaces/")]
```

> L2 托盘在当前仓库中**没有代码**。`architecture.md` 中的 L2 是目标形态；当前实际交付为「打开视图即拉起内核、关窗即停内核」。

---

## 4. 进程与生命周期

### 4.1 启动与连接

内核启动顺序（`FACT`，`server::run`）：

1. `paths::ensure_data_dir()`。
2. 读 `endpoint.json`；若端口仍可连接（`probe_port`，400 ms 超时）则拒绝启动（单实例）。
3. 打开状态库 `Store::open`（WAL、外键、5 s busy timeout、执行迁移）。
4. 在**开放端口之前**加载 `apiarist.toml` 的 provider 与 MCP 配置；单个失败只告警。
5. 连接 MCP server（失败不阻断启动）。
6. 绑定 `127.0.0.1:0`（临时端口），写 `endpoint.json { port, token, pid }`。
7. 进入 axum 服务，等待 Ctrl-C / SIGTERM / `kernel/shutdown`。

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant V as apiarist-view
    participant K as apiarist serve
    participant S as SQLite
    participant M as MCP

    U->>V: 启动 apiarist-view
    V->>V: view_state::load()（窗口几何 / tabs）
    V->>K: client::ensure_kernel()（同目录子进程 + 等端口）
    K->>S: Store::open + 迁移
    K->>M: connect_all
    K->>K: bind 127.0.0.1:0 + 写 endpoint.json
    K-->>V: 端口就绪
    V->>K: WS /ws
    V->>K: initialize { token }
    K-->>V: { protocolVersion: 1, agentCapabilities: {} }
    K-->>V: KernelEvent::Ready
    V->>K: session/list
    K-->>V: sessions[]
    V-->>U: 首帧渲染
```

握手规则（`FACT`，`handle_socket`）：

- 连接后的**第一条**方法必须是 `initialize`，参数携带 `token`；不匹配立即回错误并断开。
- 握手成功后同一连接可发任意已注册方法；通知无 `id`。
- `session/prompt` 与 `session/new` 被 `tokio::spawn` 到独立任务，收帧循环不被长任务阻塞（这也是 `session/cancel` 与授权回复能及时处理的前提）。

### 4.2 停机

```mermaid
sequenceDiagram
    autonumber
    participant V as apiarist-view
    participant K as apiarist serve
    participant S as SQLite
    participant M as MCP

    V->>K: kernel/shutdown
    K-->>V: { ok: true }（先回帧）
    K->>K: shutdown watch 置位
    K->>K: 主动断开所有 WS
    K->>M: shutdown（关 stdin → 限时等待 → kill）
    K->>S: 连接随进程释放（WAL）
    K->>K: 删除 endpoint.json
    V->>V: 退出进程
```

平台差异（`FACT` + `TARGET`）：

| 平台 | 关窗 | 强杀 | 状态 |
|---|---|---|---|
| Windows | 优雅停机 + Job Object（`KILL_ON_JOB_CLOSE`） | 内核随 Job 结束 | 历史实机验证；当前目标平台为 Linux |
| Linux | 优雅停机（`kernel/shutdown`） | **内核可能残留** | 目标平台现状；`PR_SET_PDEATHSIG` / 进程组方案仍 `TARGET`（R2） |

### 4.3 并发与线程模型

| 组件 | 执行模型 | 共享状态与同步 | 关键约束 |
|---|---|---|---|
| 内核 | tokio 多线程 runtime（`apiarist serve`） | `Arc<App>`；`Store { Mutex<Connection> }` | 单连接串行写库；长任务 spawn，不阻塞收帧 |
| WS 连接 | 每连接一个 `select!` 循环 | `out_tx` 有界通道（容量 256） | 反向通知与响应共用同一发送端 |
| 轮次 | 每会话一个 prompt 任务 | `runs: Mutex<HashMap<sessionId, RunHandle>>` | 取消用 `watch`；轮结束发送端 drop |
| 授权 | 异步等待 | `Broker` 内部待决表 + 唤醒 | `permission/reply` 是普通请求，可与 prompt 并行 |
| MCP | 注册表 + 每 server 子进程 | 连接与工具表在 `McpRegistry` | 重载 / 停用时撤销该 server 授权 |
| 视图 | GPUI 主线程 | `ApiaristView` 内存态 | 网络在独立后台线程（current-thread runtime），按请求 id 多路复用 |
| CLI | tokio 主线程 | 单连接 `Client` | `call_with` 支持等待响应期间回发授权请求 |

**关键点**：`EventClient` 之所以单独开线程，是 GPUI 即时模式渲染与 tokio reactor 的执行模型不能混用；UI 线程只通过通道发命令、收事件，流式期间仍能并发发 `session/cancel`。

---

## 5. 核心数据流

### 5.1 一轮对话（含工具与授权）

```mermaid
sequenceDiagram
    autonumber
    participant V as 视图
    participant K as 内核
    participant DB as SQLite
    participant M as 模型
    participant T as 工具

    V->>K: session/prompt { sessionId, text }
    K->>DB: 落库 user 消息（命令除外）
    K->>K: context::build_messages（裁剪 / 配对）
    loop 工具循环，最多 8 回合
        K->>M: POST /chat/completions（stream）
        M-->>K: delta text / reasoning / tool_calls
        K-->>V: session/update { delta }
        alt 模型返回 tool_calls
            K->>DB: 落库 assistant（toolCalls）
            K-->>V: tool/update（开始）
            opt 需要授权
                K-->>V: permission/request
                V->>K: permission/reply { requestId, decision }
                K-->>V: permission/resolved
            end
            K->>T: tools::execute
            T-->>K: ToolOutcome
            K-->>V: tool/update（结果预览）
            K->>DB: 落库 tool 结果（toolCallId）
        else 无工具调用
            K->>K: 结束循环
        end
    end
    K->>DB: 落库最终 assistant（含 reasoning）
    K-->>V: session/prompt 结果（stopReason/chars/usage/rounds）
    V->>K: session/load（刷新权威历史）
```

读图要点：

- 视图收到的流式文本是**增量**；最终以 `session/load` 的库内历史为准，避免视图成为第二状态源。
- 工具结果与对应 assistant `toolCalls` 按 id 配对；上下文裁剪按「不可分割块」处理，避免悬空（`context::build_messages`）。
- 工具回合上限 `MAX_TOOL_ROUNDS = 8`；超限收尾并返回已产生的文本。

### 5.2 命令与配置流

- 以 `/` 开头的输入走内置命令分支（`/new`、`/workspace`、`/clear`、`/compact`、`/model`、`/temperature`、`/effort`、`/mcp`、`/help`）。命令不落库为普通用户消息。
- 模型端点由 `_apiarist/model/*` 管理；会话级参数覆盖存内存（`SessionOverride`），重启即恢复默认（`FACT`，后续是否入库为 `OPEN`）。
- 工具调用契约档位按端点解析：显式配置 > 探测 `/props` 缓存 > `generic`。`generic` 档请求体与引入前一致。

### 5.3 视图重连与状态恢复

- 业务状态：视图启动后 `session/list` + `session/load` 从内核取权威快照；视图不缓存跨进程业务状态。
- UI 状态：`data_dir/view-state.json` 保存 tabs、激活会话、窗口几何与 `eventCursor`；启动时先用于建窗，拿到会话列表后校验剔除失效 id。
- 「快照 + 事件游标」重连协议已落地（P2-6）：首次 `Ready` 拉全量快照，断线后 `EventClient` 自动重连，`Reconnected` 按 `events/since` 增量刷新；批准事件不重放，视图不持批准状态。

---

## 6. 关键不变量

下列约束在实现中不可破坏；破坏即视为架构缺陷，而不是普通 bug。

| 编号 | 不变量 | 落地方式 | 状态 |
|---|---|---|---|
| I-1 | 内核是唯一状态写入方 | 视图/CLI 只发 RPC；SQLite 单连接；工作目录只由内核工具层写 | `FACT` |
| I-2 | 除 `initialize` 外，所有方法必须先通过 token 握手 | `handle_socket` 的 `authed` 闸门 | `FACT` |
| I-3 | 长任务不得阻塞收帧 | `session/prompt` / `session/new` 独立 spawn | `FACT` |
| I-4 | 授权回复必须能在轮次进行中送达 | `permission/reply` 走普通请求；客户端按 id 多路复用 | `FACT` |
| I-5 | 工具结果与工具调用必须配对 | `tool_json` 记录 `toolCallId`；上下文按块裁剪 | `FACT` |
| I-6 | 审计只追加 | SQLite 触发器拒绝 `UPDATE/DELETE` | `FACT`（表与触发器已建） |
| I-7 | 会话目录互不越界 | 工具门控硬拒绝其他会话目录 | `FACT`（进程内约定级，非 OS 沙箱） |
| I-8 | 模型凭据只在核内使用 | keyring / 配置读取发生在内核；视图无凭据 | `FACT` |
| I-9 | 视图不持有真实绝对路径 | 协议提交会话 id / 相对名；路径由内核按 root set 拼接 | `DESIGN`（当前视图展示工作目录，属只读展示） |
| I-10 | 破坏性操作可回溯 | 覆盖前快照 + 审计 hash；软删除进回收区 | 部分 `FACT`（覆盖快照/审计已实现）；回收区逻辑 `TARGET` |

---

## 7. 技术栈与版本

| 项 | 值 | 备注 |
|---|---|---|
| 语言 / edition | Rust 2021 | workspace 统一 |
| 异步运行时 | tokio 1（full） | 内核与 CLI |
| HTTP / WS | axum 0.8（`ws`）、tokio-tungstenite 0.24 | 仅 loopback |
| 状态库 | rusqlite（bundled SQLite）、WAL | schema v5 |
| 模型客户端 | reqwest 0.12（rustls、stream） | OpenAI 兼容 |
| MCP | rmcp 3.9.0（client + child-process） | stdio |
| 凭据 | keyring 3（vendored） | 不落明文 |
| 视图 | gpui-kit 0.9.0；gpui-pre 0.3.11（测试用 `test-support`） | 版本 pin |
| CLI | clap 4（derive） | bin `apiarist` |
| 其他 | serde/serde_json、uuid v4、sha2、chrono、thiserror/anyhow | — |

默认参数（`FACT`，`endpoint::AppConfig::default`）：

| 参数 | 默认值 | 范围 / 说明 |
|---|---|---|
| `max_context_messages` | 40 条 | 装配上下文时保留的近期消息上限 |
| `max_tokens` | 32768 | 常规单轮预算，例外仅按 AGENTS §3 |
| `system_prompt` | `context::DEFAULT_SYSTEM_PROMPT` | 内核统一注入 |
| `MAX_TOOL_ROUNDS` | 8 | 工具循环硬上限 |
| WS 发送队列 | 256 帧 | 满时阻塞发送，形成背压 |

---

## 8. 质量属性与设计取舍

| 质量属性 | 设计手段 | 代价 / 残余风险 |
|---|---|---|
| 状态一致性 | 单写者 + SQLite 事务 + 视图只读快照 | 视图切换需重新拉取；离线无本地业务缓存 |
| 低占用 | 视图按需启停；内核无 UI；流式增量渲染 | 内核随视图启停，不支持多视图长期共享 |
| 可审计 | 结构化审计、只追加、hash 前后 | 审计容量无保留期（ADR 0016），需导出/告警 |
| 隔离 | 会话工作目录、路径门控、工具授权 | 进程内约定级；`run_script` / MCP 获批后可越界 |
| 可移植 | Linux 优先；平台差异集中在 paths / 进程回收 / shell | Linux 强杀残留内核待解（R2） |
| 可测试 | 无头 GPUI 测试、协议客户端复用、纯函数拆分 | 真实模型 function calling 仍需端到端证据 |
| 可替换视图 | 协议与客户端独立于 GPUI | 协议演进需同步 CLI 与视图 |

主要取舍：

1. **不做本地多写者**：牺牲离线多端能力，换取无合并冲突与单一审计账本。
2. **不做 WebView**：牺牲 Web 生态复用，换取进程隔离、低占用与原生输入法/可访问性路径。
3. **不把工具沙箱外包给 OS**：当前用逻辑门控快速落地；OS 级隔离仍 `OPEN`。

---

## 9. 实现边界（重要）

| 能力域 | 状态 | 说明 |
|---|---|---|
| 会话 / 消息 / 流式 / 取消 | `FACT` | 内核 + 视图 + CLI 全链路 |
| 模型端点管理 / 档位探测 | `FACT` | `_apiarist/model/*`、`session/profile` |
| 工具循环 / 六个内置工具 | `FACT` | 进程内门控；覆盖前快照 |
| 分级授权记忆 | `FACT` | 仅内核内存、仅本会话、重启失效 |
| MCP client | `FACT` | stdio、白名单、单工具授权 |
| 审计表 / 治理表 | `FACT`（表）；`TARGET`（业务流） | v4/v5 表与触发器已建；回收区/配额/仲裁逻辑未实现 |
| 原生视图外壳 / 会话视图 | `FACT` | rail、会话列、消息区、授权面板、检查器只读 |
| 行业 / 项目 / 资产 / 知识 / 编排 / 治理页面 | `TARGET` | 需求已定，代码未实现 |
| 托盘宿主（L2） | `TARGET` | 无 crate |
| 快照 + 事件游标重连 | `FACT` | `EventClient` 自动重连 + `events/since` 增量刷新；批准事件不重放 |

---

## 10. 风险与 OPEN（摘要）

| 项 | 类型 | 影响 | 去向 |
|---|---|---|---|
| Linux 强杀残留内核 | 风险 | 孤儿进程、端口占用 | R2；13 汇总 |
| `run_script` / MCP 绕过文件门控 | 风险 | 隔离强度被高估 | 06 安全边界 |
| 真实模型 function calling 兼容 | 未验证 | 工具循环只在 mock 下验证 | 07 / 13 |
| 审计容量与导出策略 | `OPEN` | 长期运行膨胀 | ADR 0016 / 13 |
| 会话参数覆盖是否入库 | `OPEN` | 重启丢失 temperature/effort | 05 / 13 |
| 共享路径锁粒度 / lease 时长 | `OPEN` | 并发写仲裁无法实现 | ADR 0004 / 13 |

---

## 11. 关联

- 下一册：[02-code-structure.md](02-code-structure.md)
- 协议细节：[03-protocol-api.md](03-protocol-api.md)（待交付）
- 数据与授权：[05-data-model-storage.md](05-data-model-storage.md) / [06-permission-security.md](06-permission-security.md)（待交付）
- 基线：[architecture.md](../../architecture.md) · [security.md](../../security.md) · ADR 0007 / 0012
