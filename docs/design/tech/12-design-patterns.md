# 12 设计模式与代码落点

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：AGENTS 的仓内规则。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `FACT`（模式与符号均取自 2026-11-26 源码）+ `DESIGN`（评价与演进建议） |
| 代码锚点 | [endpoint/mod.rs](../../../crates/apiarist-core/src/endpoint/mod.rs) · [state/mod.rs](../../../crates/apiarist-core/src/state/mod.rs) · [permission/mod.rs](../../../crates/apiarist-core/src/permission/mod.rs) · [tools/](/crates/apiarist-core/src/tools/) · [mcp/](/crates/apiarist-core/src/mcp/) · [tool_profile/mod.rs](../../../crates/apiarist-core/src/tool_profile/mod.rs) · [client/mod.rs](../../../crates/apiarist-core/src/client/mod.rs) · [apiarist-view/main.rs](/crates/apiarist-view/src/main.rs) |
| 本文范围 | 分层、端口适配、仓储、状态机、观察者、命令、策略、DTO、错误分类、并发、资源生命周期与测试模式 |
| 不在本文 | 协议细节（03）、表结构（05）、安全判定（06）、目标域（11） |

---

## 1. 分层与依赖方向

```mermaid
flowchart TB
    subgraph L3["L3 视图（apiarist-view）"]
        V["ApiaristView<br/>渲染 + 输入"]
    end
    subgraph L1["L1 内核（apiarist-core）"]
        EP["endpoint<br/>协议分发"]
        APP["App<br/>组合根"]
        DOM["会话 / 工具 / 授权 / MCP / 模型"]
    end
    subgraph INFRA["基础设施"]
        DB["SQLite"]
        HTTP["上游模型 HTTP"]
        MCPP["MCP 子进程"]
        FS["文件系统 / 凭据库"]
    end
    V -->|"JSON-RPC over WS"| EP
    EP --> APP
    APP --> DOM
    DOM --> DB
    DOM --> HTTP
    DOM --> MCPP
    DOM --> FS
```

| 规则 | 事实 |
|---|---|
| 视图不依赖内核内部类型 | `apiarist-view` 只依赖 `apiarist_core::client`（协议 + 事件）与 `paths` |
| 内核不依赖 GPUI | `apiarist-core` 无 UI 依赖，协议只用 `serde_json::Value` |
| 组合根唯一 | `server::run` 构造 `App`，其余模块只接收 `Arc<App>` 或更小的借用 |
| 依赖注入靠**参数**而非 trait 容器 | `ToolEnv<'a>` 持有 `&Store` / `&Broker` / `Option<&McpRegistry>` |

> 收益：协议就是边界，视图可替换（ADR 0003/0005）；代价：内核内部没有 trait 抽象，单元测试只能对具体类型写。

---

## 2. 端口与适配器（Hexagonal 的轻量形态）

| 端口（职责） | 适配器（实现） | 调用方 |
|---|---|---|
| 状态持久化 | `Store`（SQLite） | 端点、工具、MCP、模型管理 |
| 模型推理 | `provider::stream_chat` / `list_models` | `run_prompt`、`/compact`、端点探测 |
| 权限裁定 | `Broker`（内存） | `tools::auth` |
| 外部工具 | `McpRegistry` + `mcp::transport` | `tools::mcp` |
| 视图通信 | WebSocket（`axum`） + `client::{Client, EventClient}` | CLI、视图 |
| 凭据 | 系统凭据库（`models::{set_secret,get_secret}`） | `ModelManager` |

**模式特征**：

- 端口是**具体类型的方法**，不是 trait。`Store` 既做仓储又做事务脚本，`provider` 是自由函数。
- `McpRegistry` 以 `Option<&McpRegistry>` 注入 `ToolEnv`：未接入 MCP 时传 `None`，未知工具自然报错，行为与接入前一致（零回归）。
- 测试通过「替换适配器的边界」实现：`APIARIST_DATA_DIR` 指临时目录、假 HTTP 服务、临时 MCP 配置，而不是 mock 对象。

`DESIGN` 评价：当前规模下具体类型更直接；若未来要支持第二种存储（如 Postgres）或离线模型，再抽 trait 不迟，避免过早抽象。

---

## 3. 仓储与事务脚本

`Store` 同时承担两种职责：

| 形态 | 例子 | 特点 |
|---|---|---|
| 仓储（CRUD） | `get_session` / `list_messages` / `upsert_endpoint` | 一方法一查询，返回 `Row` DTO |
| 事务脚本 | `delete_session` / `replace_with_summary` / `upsert_endpoint` | 方法内部 `conn.transaction()`，多语句原子 |

`Row` 结构（`SessionRow` / `MessageRow` / `EndpointRow`）是**数据库行 DTO**，直接 `Serialize` 成协议字段：

- 字段名用 snake_case（与库列一致），协议层不做 camelCase 转换（03 的约定）。
- 派生字段（`message_count` / `last_snippet`）在查询时用子查询补齐，不落库。
- JSON 列（`usage_json` / `tool_json` / `models_json`）在 Row 里是 `Option<Value>` / `Vec<String>`，转换在 `Store` 内完成。

**边界纪律**：端点层不拼 SQL，`Store` 不感知协议；但 `Store` 也承担了业务判断（如默认端点唯一性），属于务实的事务脚本，不强行拆 Repository + UnitOfWork。

---

## 4. 状态机

### 4.1 轮次：循环 + 停止原因（隐式状态机）

`run_prompt` 不是显式 FSM，而是「while + `stop_reason`」：

| 迁移 | 条件 |
|---|---|
| 请求模型 → 收流 | 每轮循环开始 |
| 收流 → 落 assistant | 流结束 / 中断 |
| 落 assistant → 执行工具 | `calls` 非空且未中断 |
| 执行工具 → 下一轮 | 未取消、未达 8 回合 |
| 任意 → 退出 | `end_turn` / `cancelled` / `max_tokens` / `empty` / `tool_limit` |

写作建议：新增分支时先问「它属于哪个停止原因」，不要引入第二套布尔标志。

### 4.2 授权：显式 pending 表

`Broker` 是**显式状态表**：

- `pending: HashMap<requestId, Pending>` 表示「等待裁定」；
- 进入：`ask` 先插入再发帧；
- 离开：`reply` 取走、超时移除、取消移除，三条路径幂等；
- 状态转换与 06 §7.2 的状态机一一对应。

### 4.3 视图：派生阶段而非存储状态

`SessionPhase`（`NeedsInput` / `Working` / `Idle`）由「选中 id + `busy` + `permissions`」**派生**，不落库、不单独维护。

**模式价值**：派生状态不会与事实不一致；视图刷新只需重算，不需要迁移。

### 4.4 目标域：显式 FSM（`TARGET`）

编排 Task / 调度器（11 §4.5）将是真正的显式状态机：终态吸收、迟到事件不改写、epoch 围栏。现有代码没有对应实现，**不得用会话轮次循环类比**。

---

## 5. 观察者与事件驱动

| 通道 | 类型 | 生产者 → 消费者 | 背压 |
|---|---|---|---|
| 连接出站 | `mpsc::Sender<String>`（容量 256） | 端点 / 工具 / 授权 → `handle_socket` | 有界；满时 `send` 等待 |
| 内核事件 | `KernelEvent`（无界通道） | 后台客户端线程 → 视图 | 无界；视图必须及时消费 |
| 取消 | `watch::Receiver<bool>` | `session/cancel` → 流 / 工具 / 授权 | 最新值语义，天然合并 |
| 停机 | `watch::Receiver<bool>` | 信号 / `kernel/shutdown` → 所有连接 | 同上 |
| 授权回复 | `oneshot::Sender<Decision>` | `Broker::reply` → `ask` | 一次性 |
| 视图重绘 | `cx.notify()` | 事件处理 → GPUI | 合并到下一帧 |

**设计要点**：

- 通知用「无 id 帧」，回复用「新请求」，避免与请求 id 空间冲突（03 §握手）。
- `out_tx` 容量 256 是**第一道背压**：客户端不读时，内核推送最终会阻塞在 `send`，而不是无限占内存。
- 视图侧无界通道是已知取舍：客户端线程不能因 UI 卡顿而阻塞内核读取；代价是 UI 长时间卡死会积压事件（`OPEN`，13 §6）。

---

## 6. 命令模式

| 层 | 命令形态 | 分发点 |
|---|---|---|
| 协议 | 字符串方法名 + `Value` 参数 | `dispatch` 的 `match method` |
| 内置命令 | `/new` `/workspace` `/compact` `/clear` `/model` `/temperature` `/effort` `/mcp` `/help` | `run_command` 的 `match cmd` |
| CLI | clap 子命令 | `main` 的 `match command` |
| 工具 | 函数名 + JSON 参数 | `tools::execute` 的 `match name`，未知名交给 MCP |

四层命令都是**显式枚举 + 兜底分支**，没有注册表或动态发现（MCP 工具除外）。好处是可读、可搜索；代价是新增命令要改 `match` 与文档两处（`TARGET`：命令表可由定义生成）。

---

## 7. 策略模式

| 策略 | 实现 | 选择时机 |
|---|---|---|
| 工具调用契约档位 | `ToolCallProfile::{Generic, Qwen3Strata}` | 配置显式指定，或启动/首轮探测 `/props` |
| Shell 调用 | `exec::shell_invocation`（bash / powershell） | 编译期 `cfg` + `APIARIST_SHELL` |
| 文件门控档位 | `tools::auth`（目录内 / 目录外 / 跨会话） | 每次调用按路径判定 |
| MCP 协议协商 | `ClientLifecycleMode`（Auto / Discover / Initialize） | 配置 `protocol_version` |
| MCP 结果转换 | `convert::to_outcome` | 按结果类型分支 |
| 视图筛选 | `visible_session_groups` | 每次 render 纯函数计算 |

策略的共性是**输入决定分支、分支不共享可变状态**；`ToolCallProfile::generic` 还承担「零回归」基线：所有特殊行为只在另一个分支生效。

---

## 8. DTO 与序列化边界

| 边界 | 形态 | 约定 |
|---|---|---|
| 库 ↔ 内核 | `Row` structs + `serde_json::Value` | 列名 snake_case；JSON 列手工转换 |
| 内核 ↔ 客户端 | `serde_json::Value` / `json!` | 方法名与字段 camelCase（`sessionId`、`toolRounds`） |
| 工具参数 | `Value` + `arg_str` | 缺失 / 空串 / 非字符串统一视为缺失 |
| 工具元数据 | `tool_json` 两种形态 | assistant 存 `toolCalls`；tool 存 `toolCallId/name/arguments/ok` |
| MCP | `rmcp` 类型 → 自有 `Value` | 只保留白名单 schema 关键字 |
| 视图态 | 自定义 `view-state.json` | `version=1`，坏数据整份忽略 |

**反模式提醒（`FACT` + `DESIGN`）**：协议层大量使用无类型 `Value`，字段错了只能运行期发现。短期靠 `json!` 与文档对齐；中期值得为 22 个方法定义请求/响应 struct（`TARGET`，13 T4）。

---

## 9. 错误分类

| 层 | 形态 | 去向 |
|---|---|---|
| 库 / 文件 | `anyhow::Result<T>` + 中文上下文 | 端点转 `error_frame`（code `-32000`） |
| 上游 HTTP | `classify_status`：401/403、404、429、400（上下文/模型）、5xx | 同上；错误文本直接给用户 |
| 工具 | `ToolOutcome { ok, output, cancelled }` | 不抛错；`ok=false` 的结果照样进模型上下文 |
| 授权 | `AskResult::{Decision, Cancelled}` | 拒绝是正常业务结果，不是错误 |
| 审计 | 尽力而为，失败只 `eprintln!` | 不影响主流程 |
| 视图 | `status` 字符串 + `notice` | 展示，不参与判定 |

**分层原则**：只有「调用方无法继续」才冒泡成 RPC 错误；「模型可以自行纠正」一律变成工具结果文本。这是工具循环能自愈的关键。

`DESIGN` 缺口：错误没有类型枚举，客户端无法按 `code` 分支（全部 `-32000`）；`TARGET`：为可重试 / 需用户操作 / 永久失败引入稳定错误码。

---

## 10. 并发模式

| 模式 | 落点 | 说明 |
|---|---|---|
| 组合根共享 | `Arc<App>` | 所有请求共享同一份 store / broker / mcp |
| 粗粒度锁 | `Mutex<Connection>`、`Mutex<HashMap>` | 临界区短；数据库本身串行 |
| 读写锁 | `McpRegistry` 的 `RwLock` | 定义/查找读多写少 |
| 每连接串行 | `handle_socket` 的 `select!` | 收帧与出站同一循环 |
| 长任务 spawn | `session/prompt`、`session/new` 后台校验 | 不阻塞收帧，授权回复才能进来 |
| 每 server 串行 | MCP 的 `AsyncMutex<Option<Client>>` | 同 server 调用串行，跨 server 并发 |
| 取消广播 | `watch` | 一个会话一个取消通道 |
| 一次性回复 | `oneshot` | 授权裁定 |
| 有序累积 | `BTreeMap<usize, ToolCall>` | 流式 tool_calls 按 index 合并 |

**并发不变量**：

1. 同一会话的写库顺序由单连接 Mutex 保证。
2. 同一 MCP server 的调用不并发，避免协议流混乱。
3. 取消是「协作式」：所有长循环必须在 `select!` 里监听 `cancel_rx`。
4. 没有全局请求限流；并发上限实际由客户端数量与工具自身超时决定（`OPEN`）。

---

## 11. 资源生命周期

| 资源 | 获取 | 释放 |
|---|---|---|
| 内核子进程 | 视图 `ensure_kernel` | `KernelGuard::stop`（优雅 → 1.5s → kill）；Windows Job Object 兜底 |
| MCP 子进程 | `connect_one` | `McpRegistry::shutdown`（关 stdin → 等待 → kill）；禁用 / 重连时替换旧 client |
| 数据库连接 | `Store::open` | 进程退出；WAL 由 SQLite 管理 |
| 迁移备份 | `VACUUM INTO` | `cleanup_old_backups` 保留 2 份 |
| 视图文件 | 原子临时文件 | `rename` 覆盖；失败留 `.tmp.<pid>`（`TARGET`：启动清理） |
| 文本句柄 | 视图 `text_handles` | 每帧回收未出现的 key |

**RAII 优先**：能用 `Drop` 的（`KernelGuard`、临时文件）不依赖显式收尾；必须显式收尾的（MCP shutdown、endpoint.json 删除）放在 `run` 的返回路径上，确保正常退出也执行。

---

## 12. 配置与能力注入

| 机制 | 落点 | 语义 |
|---|---|---|
| 文件配置 | `apiarist.toml` → `apply_config` | 启动时写入端点、拉模型清单、加载 MCP |
| 环境引用 | `env:VAR` | 密钥 / MCP env 不落配置文件 |
| 运行期覆盖 | `app.overrides` | 会话级 temperature / effort，仅内存 |
| 档位覆盖 | `app.profile_overrides` | 配置显式指定 > 探测 |
| 会话配置 | `set_config_option` | 模型落库，参数只写内存 |
| 视图启动态 | `view-state.json` / `APIARIST_VIEW_START` | 视图自己的状态，内核不读 |

**原则**：配置只在启动时读一次；运行期修改走 RPC，不重新读文件。避免「文件改了但进程没变」的错觉，也让权限与审计只面对一条写入路径。

---

## 13. 测试模式

| 模式 | 例子 | 适用 |
|---|---|---|
| 纯函数优先 | `visible_session_groups`、`covers_path`、`is_root_like`、`sanitize_view_state` | 可完全脱离 IO 的逻辑 |
| 临时数据目录 | `APIARIST_DATA_DIR` + `tempfile` | 存储、迁移、备份 |
| 假上游 | 本地 HTTP 服务模拟 `/models`、流式 SSE、错误码 | provider / 端点 |
| 无头 UI | `gpui::test` + `debug_selector` | rail、占位页、断点 |
| 契约测试 | 工具参数缺失、非法 JSON、超长输出 | tools |
| 触发器测试 | 审计 `UPDATE` / `DELETE` 必须失败 | state / audit |

**测试缺口（`TARGET`）**：跨目录 `gate_fs`、跨会话硬拒绝、`revoke_mcp`、工具循环中断配对、视图会话交互都没有专项回归测试（06 §12、08 §13 V11）。

---

## 14. 模式落点总表

| 模式 | 代码落点 | 目标域复用方式 |
|---|---|---|
| 分层 / 端口适配 | `server::run`、`client`、`provider` | 新域只加 Store 方法与端点，不碰视图 |
| 仓储 + 事务脚本 | `Store` | 项目 / 资产 / 编排表沿用同一连接与事务风格 |
| 显式状态表 | `Broker.pending` | 收件箱项、编排 Task 可复用「显式行 + 幂等收尾」 |
| 派生状态 | `SessionPhase`、`visible_session_groups` | 视图计数一律从账本派生 |
| 观察者 | `out_tx`、`KernelEvent` | 改动汇总 / 事件日志推送 |
| 命令 | `dispatch`、`run_command`、clap | 新域命令继续「显式枚举 + 兜底」 |
| 策略 | `ToolCallProfile`、`shell_invocation` | 行业包检查工具、能力启用策略 |
| DTO | `Row`、`json!`、`tool_json` | 目标域响应沿用 camelCase 协议 DTO |
| 错误分类 | `ToolOutcome`、`classify_status` | 新工具沿用 ok/err/cancelled 三分 |
| 并发 | `Arc`、`Mutex`、`watch`、`spawn` | 编排 worker 沿用取消广播 + 单写者 |
| 生命周期 | `KernelGuard`、`McpRegistry::shutdown` | 归档 / 回收区清理任务 |

---

## 15. 已知债务（`TARGET` / `OPEN`）

| 编号 | 类型 | 内容 | 影响 |
|---|---|---|---|
| P1 | `TARGET` | 错误无类型码，全部 `-32000` | 客户端无法区分可重试与永久失败 |
| P2 | `TARGET` | `endpoint.rs` 同时承担分发、会话、轮次、命令，单文件过大 | 修改风险高，难并行开发 |
| P3 | `TARGET` | 协议层无请求/响应 struct，字段错只能运行期暴露 | 契约漂移 |
| P4 | `TARGET` | `plain_text`（CLI）与 `safe_text`（视图）两份净化实现 | 规则漂移 |
| P5 | `TARGET` | `add_message_full` 非事务（05 §7） | 部分写 |
| P6 | `OPEN` | 内核无全局请求限流 / 队列上限 | 客户端异常时资源占用 |
| P7 | `OPEN` | 视图事件通道无界 | UI 卡死时积压 |
| P8 | `OPEN` | 是否为核心端口引入 trait 以便替换存储 / 模型 | 可测试性与扩展性权衡 |
