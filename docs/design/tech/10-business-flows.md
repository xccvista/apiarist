# 10 业务全流程

当前知识投影的目标流程见[分册 18 §3–4](18-knowledge-current-tree.md)。接入首轮、续聊、压缩与重连时，分别核对绑定的问题、当前有效依据和实际发送内容。以下历史时序只用于定位既有行为。

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：开发指南 §6。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `FACT`（流程步骤、落库点、停止原因、错误分支取自 2026-11-26 源码）；`TARGET` / `OPEN` 分项标注 |
| 代码锚点 | [endpoint/mod.rs](../../../crates/apiarist-core/src/endpoint/mod.rs) · [state/mod.rs](../../../crates/apiarist-core/src/state/mod.rs) · [context.rs](/crates/apiarist-core/src/context.rs) · [tools/](/crates/apiarist-core/src/tools/) · [models.rs](/crates/apiarist-core/src/models.rs) · [client/mod.rs](../../../crates/apiarist-core/src/client/mod.rs) |
| 本文范围 | 新建会话、首轮对话与工具授权、改模型、删除、取消/插话、压缩/清空、错误恢复的端到端动线 |
| 不在本文 | 单步协议字段（03）、轮次状态机实现（04）、存储细节（05）、授权判定（06）、工具契约（07） |

---

## 1. 读法

每个流程按同一结构描述：

- **触发**：用户或客户端做什么；
- **步骤**：跨进程的调用顺序；
- **落库**：状态库 / 文件系统 / 内存分别发生什么；
- **失败分支**：错误返回后，已经发生的事实是否保留；
- **可观测点**：界面状态、日志、审计。

**总原则（`FACT`）**：内核先落事实、再调模型；任何网络失败都不会撤销已落库的用户消息。视图与 CLI 都是「提交请求 → 等事件/响应」，不参与写入决策。

对话域的对象、消息类型映射与生命周期见 [14-conversation-domain.md](14-conversation-domain.md)；本文只描述业务动线。

---

## 2. 流程 A：新建会话 + 首轮对话（含工具与授权）

### 2.1 时序

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant V as 视图 / CLI
    participant K as 内核
    participant DB as 状态库
    participant FS as 工作目录
    participant M as 模型服务

    U->>V: 新建会话（可选指定目录）
    V->>K: session/new {workingDir?}
    K->>K: 选端点/模型（库内缓存，无网络）
    K->>DB: INSERT sessions
    K->>FS: 分配 workspaces/<id> 或校验指定目录
    K->>DB: UPDATE working_dir
    K-->>V: {sessionId, session, checks}
    K-)K: 后台 /models 校验（5s 超时）→ session/checks

    U->>V: 输入第一句话
    V->>K: session/prompt {sessionId, text}
    K->>K: 解析端点 / 档位；懒分配目录（遗留会话）
    K->>DB: INSERT user 消息
    K->>DB: 首条消息 → 按内容重命名会话
    loop 工具循环（≤8 回合）
        K->>M: chat/completions（tools = 6 + MCP）
        M-->>K: 流式正文 / 思考 / tool_calls
        K-->>V: session/update（逐 delta）
        alt 有 tool_calls
            K->>DB: INSERT assistant(tool_json)
            K->>V: tool/update start
            K->>K: gate_fs / authorize
            opt 需授权
                K->>V: permission/request
                U->>V: 允许一次 / 本会话允许 / 拒绝
                V->>K: permission/reply
            end
            K->>FS: 执行工具 + 审计
            K->>DB: INSERT tool 结果
            K->>V: tool/update result
        else 无 tool_calls
            K->>DB: INSERT assistant
        end
    end
    K-->>V: {stopReason, chars, toolRounds, workingDir}
    V->>K: session/list（刷新计数与阶段）
```

### 2.2 关键事实

| 步骤 | 事实 |
|---|---|
| 选模型 | `session/new` **不联网**；用库内缓存清单挑默认端点的第一个模型 |
| 工作目录 | 未指定 → `data_dir/workspaces/<id>`；指定 → 必须是已存在绝对目录，且不与其他会话目录重叠、不包含数据目录 |
| 预检 | 同步返回 `checks.model` / `checks.context`；真正的在线校验在后台，完成后推 `session/checks` |
| 首条消息 | `message_count == 0` 时按内容自动重命名会话（如「修复登录问题」） |
| 用户消息 | **在调用模型之前**落库；网络失败也保留 |
| 并发 | 同一会话已有活跃轮次时，新的 `session/prompt`（含内置命令）直接返回错误；须先停止或等待收尾 |
| 工具表 | 本轮开始时快照：内建 6 个 + 当前可用 MCP 工具；本轮内不刷新 |
| 工具结果 | 每个 `tool_call_id` 都必须有一条 `tool` 消息，含未执行/取消的兜底 |
| 结束 | 返回 `stopReason`；视图据此结束流式并刷新会话列表 |

### 2.3 失败分支

| 失败点 | 结果 |
|---|---|
| 无默认端点 | `session/new` 仍成功，`checks.model.ok=false`；首次 prompt 报「未绑定模型端点…」 |
| 指定目录非法 | `session/new` 返回错误；**会话行已经插入**，留下一个 `working_dir` 为空的会话（§10 T2） |
| 后台 `/models` 失败 | 只推 `session/checks` 说明，不阻断对话；首轮由服务端裁决模型是否可用 |
| 上游连接失败 / 非 2xx | 用户消息已落库；无 assistant 行；请求返回错误帧，`stopReason` 不产生 |
| 流中断（连接断开 / 超时） | 已收到的正文与思考落库；已发出的 tool_calls 补「工具未执行：…」结果；请求返回错误 |
| 用户拒绝工具 | 工具结果写「用户拒绝了此操作…」，循环继续，由模型决定是否换方案 |
| 授权 300s 超时 | 同拒绝；工具结果写明超时 |

---

## 3. 流程 B：修改模型 / 温度 / 思考强度

### 3.1 三条入口

| 入口 | 协议 | 作用域 | 校验 |
|---|---|---|---|
| CLI `model use --session …` | `_apiarist/model/use` | 会话 | 端点存在；模型在端点缓存清单内 |
| 视图配置 chip / `/model` | `set_config_option` / 命令 | 会话 | 同上；`/model` 只换模型，不换端点 |
| 配置面板 | `set_config_option` | 会话 | `temperature` 数值、`reasoningEffort` 字符串；`null` = 清除覆盖 |

### 3.2 生效时机

```mermaid
flowchart LR
    A["设置成功"] --> B["写 sessions.provider_ref/model<br/>或写入 app.overrides 内存"]
    B --> C["下一轮 session/prompt"]
    C --> D["resolve_profile（按端点）<br/>+ 档位归一化 effort"]
    D --> E["组装 ChatRequest<br/>max_tokens ≥ profile.min_max_tokens"]
    E --> F["实际生效值可经 session/profile 回读"]
```

- **不影响进行中的轮次**：本轮请求已发出，旧端点的流继续收完。
- `temperature` / `reasoningEffort` 自 v15 起随会话落 `session_overrides`（原 `app.overrides` 内存 HashMap 已移除），内核重启后仍生效；模型绑定落库。
- `session/profile` 返回「请求值 → 实际值」的差异，视图与 CLI 都显示实际值（避免误导）。
- 档位缓存按端点；切换端点的下一次 prompt 才重新探测 `/props`。

---

## 4. 流程 C：删除会话

```mermaid
sequenceDiagram
    autonumber
    participant V as 视图 / CLI
    participant K as 内核
    participant DB as 状态库
    participant B as Broker

    V->>K: session/delete {sessionId}
    K->>DB: BEGIN
    K->>DB: DELETE messages WHERE session_id = ?
    K->>DB: DELETE sessions WHERE id = ?
    K->>DB: COMMIT
    K->>B: revoke_session(sessionId)
    K-->>V: {ok:true}
    V->>V: 清空当前消息、草稿、选中态；刷新列表
```

| 项 | 事实 |
|---|---|
| 级联 | 显式删消息，再删会话，整体一个事务 |
| 授权 | 立即清空该会话全部记忆；进行中的待授权请求仍会结束，但不会写入记忆 |
| 工作目录 | **不删除**磁盘目录（可能含用户文件），也没有回收站入口 |
| 进行中的轮次 | **直接拒绝删除**（`会话正在生成，无法删除；请先停止`）；停止后再删，避免该轮后续写消息撞外键 |
| 失败 | 会话不存在 → 错误帧；视图提示并按空列表处理 |

`TARGET`：删除前自动 `session/cancel` 并等待收尾，或拒绝删除「进行中」的会话（§10 T1）。

---

## 5. 流程 D：取消与插话

### 5.1 取消

```mermaid
sequenceDiagram
    participant V as 视图
    participant K as 内核
    participant M as 模型

    V->>K: session/cancel {sessionId}
    K->>K: runs[sid].cancel.send(true)
    K-->>V: {ok:true, active:true/false}
    K->>M: 丢弃流 / 关闭连接
    K->>K: 已收到的正文与思考落库
    K->>K: 未执行的 tool_calls 补「本轮已取消，工具未执行」
    K-->>V: session/prompt 响应 {stopReason:"cancelled"}
```

- 取消位用 `watch<bool>`；流循环、工具执行、授权等待三处都会响应。
- 授权中取消 → `permission/resolved{reason:"cancelled"}`，返回 `Cancelled`，**不落审计**。
- 工具执行中取消 → `ToolOutcome::cancelled()`，落一条「工具结果不可用」，**不落审计**。
- 已流出的部分文本**保留**并转为正式 assistant 消息。

### 5.2 插话

视图在 `busy` 时点「插话」：

1. 把输入存入 `pending_send`（最多一条）；
2. 立即 `session/cancel`；
3. 等本轮响应收尾；
4. 若仍选中同一会话，自动发送 `session/prompt`。

CLI 没有插话队列；`apiarist chat` 一轮结束即退出。

---

## 6. 流程 E：压缩与清空

### 6.1 `/compact`

| 步骤 | 行为 |
|---|---|
| 1 | 读全部历史；少于 2 条 → 「消息太少，无需压缩」 |
| 2 | 要求会话已绑定端点，否则报错 |
| 3 | 以 system「会话压缩器」+ user 全文调用当前模型；`max_tokens=512`、`temperature=0.2`、无工具 |
| 4 | 取消 → 报错「已停止：压缩未完成」，历史不变 |
| 5 | 空摘要 → 报错「压缩失败：模型返回了空摘要」，历史不变 |
| 6 | 成功 → 事务内删除全部消息 + 写入一条 `user` 角色摘要 |
| 7 | 命令输出作为 assistant 消息落库（「已压缩：原 N 条 → 1 条摘要」） |

**代价与边界**：

- 压缩后**丢失**原始消息、思考、工具调用与审计关联；只剩摘要正文。
- 摘要以 `user` 角色写入，下一轮上下文为「system + 摘要 + 新输入」。
- 压缩请求本身不落库，也不写审计。

### 6.2 `/clear`

- 删除该会话全部消息，返回删除条数；会话行、工作目录、授权记忆、审计都保留。
- 命令输出作为 assistant 消息写入（因此清空后仍有一条记录）。

### 6.3 其它命令

| 命令 | 落库 | 备注 |
|---|---|---|
| `/new` | 新建会话行 + 工作目录；**不回写当前会话** | 响应带 `newSessionId`；输出不落库 |
| `/workspace [dir]` | 有参 → 改绑并落库；无参 → 只读 | 输出落当前会话 |
| `/model` | 改 `sessions.model` | 只允许端点缓存清单内的模型 |
| `/temperature` / `/effort` | 只写内存覆盖 | 重启丢失 |
| `/mcp` / `/help` | 输出落库 | — |
| 未知命令 | 输出落库（未知命令 + 帮助） | 不报错帧，`stopReason="command"` |

---

## 7. 流程 F：错误与恢复

### 7.1 上游错误分类

| 状态 / 情况 | 错误文本（节选） | 用户消息 | assistant 部分 |
|---|---|---|---|
| 401 / 403 | 认证失败：密钥无效或无权限 | 保留 | 无 |
| 404 | 端点或模型不存在 | 保留 | 无 |
| 400（上下文超长） | 上下文超长：请求超过模型上下文上限 | 保留 | 无 |
| 400（其它） | 请求被拒 / 模型不存在或不可用 | 保留 | 无 |
| 429 | 被限流（429）：稍后重试 | 保留 | 无 |
| ≥500 | 上游错误（状态码） | 保留 | 无 |
| 连接超时 / 读超时（120s） | 连接失败（上游超时 120s）/ 上游超时 | 保留 | 无 |
| 流中途断开 | 模型调用中断：… | 保留 | **保留已收部分** + 补齐 tool 结果 |

### 7.2 非错误但需要注意的停止原因

| `stopReason` | 触发 | 已落库 |
|---|---|---|
| `end_turn` | 正常结束 | assistant（+ tool 结果） |
| `cancelled` | 用户停止 / 插话 | 部分 assistant + 取消占位 |
| `max_tokens` | 服务端 `finish_reason=length` 且无工具调用 | assistant（可能为空） |
| `empty` | 无工具调用且正文为空 | 若思考非空则只落思考 |
| `tool_limit` | 达到 8 个工具回合 | 前 8 轮全部落库 |
| `command` | 内置命令 | 命令输出（`/new` 除外） |

### 7.3 内核崩溃 / 视图断线

```mermaid
flowchart LR
    A["内核进程崩溃"] --> B["WS 断开 → 视图 Disconnected"]
    B --> C["进行中的轮次丢失（无断点续跑）"]
    C --> D["已落库的 user / 部分 assistant / tool 结果仍在"]
    D --> E["重启视图 → 重新拉起内核 → 重新拉会话"]
    E --> F["下一轮从已有历史继续"]
```

- 重启后授权记忆清空，首次越权操作会重新询问。
- `endpoint.json` 若残留，新内核通过 400 ms 端口探测判定旧实例已死并覆盖。
- 视图当前**不会自动重连**（08 §13 V2）；需要重启视图。
- 没有「断点续跑」：崩溃时正在流式的 assistant 若尚未落库，这部分输出永久丢失。

---

## 8. 落库与副作用矩阵

| 动作 | sessions | messages | 审计 | 文件 / 回收区 | 内存 |
|---|---|---|---|---|---|
| `session/new` | INSERT | — | — | 建 `workspaces/<id>` | 端点/档位缓存 |
| 首轮 prompt | 可能重命名 | INSERT user → assistant/tool… | 视工具而定 | 工具副作用 | 取消句柄、overrides |
| 工具授权 | — | — | 拒绝/批准后动作落审计 | — | Broker grants / pending |
| 覆盖写 | — | — | `overwrite_snapshot` + `write` | 快照 + 覆盖 | — |
| `/compact` | — | DELETE 全部 + INSERT 摘要 | — | — | — |
| `/clear` | — | DELETE 全部 + INSERT 命令输出 | — | — | — |
| `session/delete` | DELETE | DELETE | — | 目录**保留** | 撤销 Broker 记忆 |
| `session/close` | `status=ended` | — | — | — | — |
| 改模型/温度/思考 | 模型落库；参数只在内存 | — | — | — | overrides |
| `session/cancel` | — | 部分 assistant + 取消占位 | — | — | 取消位 |

---

## 9. 待补齐（`TARGET` / `OPEN`）

| 编号 | 类型 | 内容 | 来源 | 建议落点 |
|---|---|---|---|---|
| T1 | 已完成（2026-11-26） | 删除活跃会话改为直接拒绝，提示先 `session/cancel`；成功删除后清掉 `runs` 残留 | 本文 §4 | `endpoint.rs` |
| T2 | `TARGET` | `session/new` 先插会话后校验工作目录，目录非法会留下孤儿会话 | 本文 §2.3 | 10 / 05 |
| T3 | 已完成（2026-11-26） | 同一会话并发 `session/prompt` 在锁内检查并拒绝（`run_active`），不再覆盖取消句柄 | 本文 §2 | `endpoint.rs` |
| T4 | `TARGET` | `chat` 无 Ctrl-C → `session/cancel` | 09 C2 | 09 |
| T5 | `TARGET` | 上游失败后无自动重试 / 重发幂等键；用户重发会产生重复 user 消息 | 本文 §7 | 10 / 13 |
| T6 | `TARGET` | 压缩丢失原始消息与工具审计关联，且摘要以 `user` 角色写入 | 本文 §6.1 | 10 / 05 |
| T7 | `OPEN` | 是否允许「断点续跑」或至少把流式文本增量落库 | 本文 §7.3 | 13 汇总 |
| T8 | `OPEN` | `temperature` / `effort` 是否应随会话持久化 | 本文 §3.2 | 13 汇总 |
| T9 | `OPEN` | 删除会话时工作目录的处置（保留 / 移入回收区 / 提示用户） | 本文 §4 | 13 汇总 |
| T10 | `OPEN` | `/compact` 是否应保留摘要前的快照以便回溯 | 本文 §6.1 | 13 汇总 |
