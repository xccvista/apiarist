# 14 对话域设计

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：FR-SESS、ADR 0014/0020。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `FACT`（会话 / 消息 / 轮次 / 授权现状）+ `REQ`（需求 §6 的产品语义）+ `PARTIAL`（B8 已落地 `messages.kind`、归档拒绝与恢复）+ `TARGET`（授权模式、四层上下文、归档清单） |
| 代码锚点 | [endpoint/mod.rs](../../../crates/apiarist-core/src/endpoint/mod.rs) · [state/mod.rs](../../../crates/apiarist-core/src/state/mod.rs) · [permission/mod.rs](../../../crates/apiarist-core/src/permission/mod.rs) · [context.rs](/crates/apiarist-core/src/context.rs) · [08-view-architecture.md](08-view-architecture.md) · [10-business-flows.md](10-business-flows.md) |
| 本文范围 | 对话域的对象、消息模型、会话生命周期、轮次与上下文装配、授权模式映射、并发与恢复、验收映射 |
| 不在本文 | 协议字段（03）、运行时细节（04）、存储表结构（05）、授权判定（06）、工具契约（07）、端到端动线（10） |

---

## 1. 定位

对话域是**当前唯一完整闭环**的业务域：新建会话 → 输入 → 模型 → 工具 → 授权 → 落库 → 展示。

它与产品需求 §6 的差距不在「能不能聊」，而在：

- 产品定义了 **11 类消息**，代码只有 4 种 `role` 加工具元数据；
- 产品定义了 `idle / working / input / archived` 四态生命周期，代码只有 `active / ended` 与视图派生阶段；
- 产品定义了**三档授权模式**，代码只有逐次裁定 + 路径/类别记忆；
- 产品要求四层上下文装配与超限提示，代码是固定条数窗口 + 手动压缩。

本文把这些差距集中说明，避免在 03 / 04 / 08 / 10 之间来回拼。

---

## 2. 领域对象

```mermaid
erDiagram
    SESSION ||--o{ MESSAGE : "按 id 排序"
    SESSION ||--o{ TURN : "串行，一次一个"
    TURN ||--o{ TOOL_CALL : "assistant 发起"
    TOOL_CALL ||--o{ PERMISSION_REQUEST : "越权时产生"
    TOOL_CALL ||--|| TOOL_RESULT : "必须配对"
    SESSION ||--o{ DRAFT : "视图本地，不落库"
```

| 对象 | 含义 | 当前落点 | 状态 |
|---|---|---|---|
| Session | 一次长期对话容器 | `sessions` | `FACT` |
| Message | 一条可回放的消息 | `messages` | `FACT` |
| Turn | 一次 `session/prompt` 从开始到收尾 | `RunHandle` + 异步任务，不落库 | `FACT`（无独立表） |
| ToolCall | 模型请求的一次工具调用 | assistant 的 `tool_json.toolCalls` | `FACT` |
| ToolResult | 工具执行结果 | `role=tool` 的消息 | `FACT` |
| PermissionRequest | 一次待裁定授权 | `Broker.pending` + 通知 | `FACT`（不持久） |
| Draft | 未发送的输入 | 视图内存 | `FACT`（视图侧） |

**关键口径**：Turn 不是持久实体。历史里只有消息；「这一轮做了什么」由消息序列 + `stopReason` 推断，内核重启后无法恢复「进行中的轮次」。

---

## 3. 消息模型

### 3.1 存储字段

| 字段 | 类型 | 语义 | 约束 |
|---|---|---|---|
| `id` | INTEGER | 全局自增，排序键 | 主键；跨会话唯一 |
| `session_id` | TEXT | 所属会话 | 外键，删除级联 |
| `role` | TEXT | `system` / `user` / `assistant` / `tool` | 无枚举约束 |
| `content` | TEXT | 正文 | 可空串 |
| `reasoning` | TEXT? | 思考内容，与正文分存 | v2 新增 |
| `usage_json` | TEXT? | 上游 usage | JSON |
| `tool_json` | TEXT? | 工具元数据 | v3 新增 |
| `created_at` | TEXT | RFC3339 UTC | 写入时生成 |

工具元数据两种形态（`FACT`）：

- assistant 行：`{"toolCalls":[{"id","name","arguments"}]}`；
- tool 行：`{"toolCallId","name","arguments","ok"}`。

**配对不变量**：每个 `toolCalls[].id` 必须有一条对应的 `role=tool` 消息。流中断或取消时，内核为未执行的调用补一条「工具未执行 / 已取消」结果（04 §5）。

### 3.2 产品消息类型 → 代码映射

| 产品类型（需求 §6.5） | 代码表示 | 状态 | 差距 |
|---|---|---|---|
| `user` | `role=user` | `FACT` | — |
| `assistant` | `role=assistant` + `reasoning` | `FACT` | 富文本渲染有限 |
| `tool` | assistant `toolCalls` + `role=tool` | `FACT` | 工具卡已有，diff 审阅未实现 |
| `approval` | `permission/request` 通知 | `PARTIAL` | 不落库，历史不可回看 |
| `system` | 错误帧 / 通知 | `PARTIAL` | 无 `role=system` 的持久系统条 |
| `summary` | `/compact` 结果以 assistant 文本落库 | `PARTIAL` | 无摘要卡结构 |
| `plan` | 无 | `TARGET` | 清单卡与实时勾选 |
| `skill` | 无 | `TARGET` | Skill 未实现 |
| `spec` | 无 | `TARGET` | Spec 进度卡 |
| `dispatch` | 无 | `TARGET` | 编排回执卡 |
| `verify` | 无 | `TARGET` | 合并核对卡 |

> 13 §7.3 C5 记录的「11 类 vs 4 role」就是这张表。B8 已落地 `messages.kind` 列（schema v8）：普通对话为 `text`，命令输出与模型失败落为 `system`，`/compact` 摘要落为 `summary`；`plan` / `spec` / `dispatch` / `verify` / `approval` 的**结构与渲染**仍是 `TARGET`，视图暂按普通文本展示。

### 3.3 消息不可变性与清理

| 操作 | 行为 |
|---|---|
| 编辑 | 不支持 |
| 单条删除 | 不支持 |
| `/clear` | 删除全部消息，然后写入一条 assistant 输出 |
| `/compact` | 删除全部消息，写入一条 `role=user` 的摘要 |
| 删除会话 | 事务删除全部消息 |
| 审计 | 消息写入不写审计（只有工具副作用写） |

---

## 4. 会话生命周期

### 4.1 产品四态与代码现状

```mermaid
stateDiagram-v2
    [*] --> idle
    idle --> working : 发送
    working --> input : 需要授权 / 输入
    input --> working : 裁定 / 提交
    working --> idle : 回合结束
    input --> idle : 取消
    idle --> archived : 结束会话
    working --> archived : 结束会话（应先停止）
    input --> archived : 结束会话（应先拒绝）
    archived --> idle : 恢复（TARGET）
    archived --> [*] : 删除
```

| 产品状态 | 代码事实 | 判定方式 |
|---|---|---|
| `idle` | `sessions.status=active` 且无活跃轮 | `!run_active` |
| `working` | 有活跃轮且无待授权 | `run_active && permissions.empty()` |
| `input` | 有活跃轮且有待授权 | `run_active && !permissions.empty()` |
| `archived` | `sessions.status=ended`（`session/close`） | 无归档清单；`session/reopen` 可恢复为 active |

**当前实现要点（B8）**：

- `working` / `input` / `idle` 是**视图派生**，不落库（12 §4.3）。
- `session/close` 只改状态与 `ended_at`，消息与目录都保留；不迁移资产、不生成清单。
- 归档不可变已强制：`session/prompt` 对 `status=ended` 直接拒绝，需先 `session/reopen`；`session/close` 在活跃轮时拒绝（FR-SESS-26~28 的最小闭环）。
- `delete` 与 `close` 是两条路径：前者删数据，后者只标记。

### 4.2 会话字段与工作目录

`sessions` 的关键字段（05 §4.1）：`id`、`name`、`provider_ref`、`model`、`status`、`working_dir`、时间戳。

- `working_dir` 在 `session/new` 时确定；遗留会话首次 prompt 懒分配。
- 目录是**沙箱边界**：目录内免确认，目录外授权，其他会话目录写入硬拒绝。
- 首条消息会自动重命名会话（`message_count=0` 时）。

### 4.3 删除与归档的语义差异

| 动作 | 数据 | 目录 | 授权记忆 | 可恢复 |
|---|---|---|---|---|
| `close` | 保留 | 保留 | 保留 | `session/reopen` 改回 `active` |
| `delete` | 删除会话/消息 | **保留** | 撤销 | 否（无回收站入口） |
| 产品「归档」 | 迁入冷归档 + 清单 | 保留 | 保留历史、不复活过期授权 | 是（FR-SESS-27） |

---

## 5. 轮次与上下文装配

### 5.1 轮次内的消息视图

```mermaid
flowchart LR
    H["历史消息<br/>按 id 升序"] --> W["窗口裁剪<br/>max_context_messages=40"]
    W --> S["system 提示"]
    S --> R["ChatRequest"]
    R --> M["模型流"]
    M --> A["assistant 落库"]
    A --> T["工具执行"]
    T --> H
```

- `system` 提示由平台拼装，不在历史里重复存储。
- 窗口口径：默认保留最近 40 条（README §5.2）；**按条数，不按 token**。
- 常规 `max_tokens` 预算 32768，例外按 AGENTS §3。
- 工具结果作为普通 `role=tool` 消息进入下一轮请求。

### 5.2 产品四层装配（`TARGET`）

需求 §6.10 要求固定四层：

| 层 | 内容 | 代码现状 |
|---|---|---|
| 1 内核基座 | 会话/安全/写入边界 | 部分：沙箱规则在工具层，不在提示中显式声明 |
| 2 行业包语义 | 实体/阶段/证据/产物契约 | 未实现（无行业包） |
| 3 项目约束 | 目录/需求/知识投影 | 未实现（无项目） |
| 4 会话目标 | 历史/记忆/输出格式 | 已实现（历史 + 窗口） |

规则：下层不得覆盖上层硬约束；超出上限进入「超限」状态并提示压缩或裁剪；检查器显示四层占比与 token 估算（FR-SESS-29）。

**当前缺口**：

- 没有按层拆分的上下文，也没有 token 估算展示；
- 只有手动 `/compact`，没有超限自动提示；
- 压缩丢失原始消息与工具配对（10 §6.1）。

### 5.3 命令与轮次的关系

| 命令 | 是否占用活跃轮 | 是否写消息 |
|---|---|---|
| `/new` | 是（先经过并发检查） | 否（响应带新会话 id） |
| `/workspace` | 是 | 是（有参时） |
| `/compact` | 是 | 是（摘要 + 命令输出） |
| `/clear` | 是 | 是（命令输出） |
| `/model` `/temperature` `/effort` | 是 | 是（命令输出） |
| `/mcp` `/help` 未知命令 | 是 | 是 |

同一会话已有活跃轮时，任何新 prompt（含命令）都会被拒绝（10 §2.2），因此命令不会与流式输出交错写库。

---

## 6. 授权模式映射

产品定义三档模式（需求 §6.7），代码实现的是**固定策略 + 逐次裁定**：

| 产品模式 | 期望 | 代码现状 | 状态 |
|---|---|---|---|
| 每次确认 | 所有写与越界逐次确认 | ❌ 目录内仍自动放行 | `TARGET` |
| 记忆代批 | 已记忆路径/类别自动放行 | ✅ 默认行为 | `FACT` |
| 授权内自动 | 已授权前缀内常规写入自动执行 | ❌ 与「记忆代批」无区别 | `TARGET` |

固定不变的硬规则（任何模式都生效）：

1. 工作目录内读写免确认；
2. 写其他会话目录**硬拒绝**，不进批准流程；
3. 写授权范围只按具体路径前缀记忆，磁盘根 / 共享根不作为前缀；
4. MCP 只记忆单个 `<server>__<tool>`；
5. 授权记忆只在本会话、仅进程内存。

**产品待补**：授权模式开关、模式说明入口、撤销授权列表（检查器「授权」页签）、破坏性操作进收件箱。对应 06 §13 的授权类 P 项。

---

## 7. 并发与多客户端

| 场景 | 行为 |
|---|---|
| 同一会话两个客户端同时 prompt | 第二个被拒绝（`run_active`）；需先取消或等待 |
| 取消 | `watch` 广播；流、工具、授权三处响应 |
| 插话 | 视图先存草稿 → 取消 → 收尾后自动发送 |
| 切换会话 | 不影响后台轮次；切回后拉历史与状态 |
| 关视图 | 内核随视图退出；进行中的轮次丢失（未落库部分） |
| 内核重启 | 历史可恢复；活跃轮、待授权、草稿上下文不可恢复 |

草稿只在视图内存；切换会话保留，退出视图丢失（FR-SESS-19 的跨重启部分 `OPEN`）。

---

## 8. 失败与恢复

| 失败 | 已落库 | 未落库 | 恢复方式 |
|---|---|---|---|
| 上游连接失败 / 非 2xx | user 消息 | 无 assistant | 重发（会产生重复 user 消息） |
| 流中断 | user + 部分 assistant + 补齐的 tool 结果 | 剩余输出 | 重新提问 / 继续 |
| 工具执行失败 | assistant + `ok=false` 的 tool 结果 | — | 模型自行纠正 |
| 授权拒绝 / 超时 | 工具结果文本 | — | 继续循环 |
| 用户取消 | 部分 assistant + 取消占位 | — | 继续对话 |
| 内核崩溃 | 已提交消息 | 本轮剩余输出 | 重启后从历史继续 |
| 删除活跃会话 | 无 | — | 被拒绝，需先停止 |

**没有断点续跑**，也没有增量落库；流式文本只在收尾时落库（04 §6）。13 §7.3 的 T7 仍是 `OPEN`。

---

## 9. 待补齐（`TARGET` / `OPEN`）

| 编号 | 类型 | 内容 | 依据 |
|---|---|---|---|
| C1 | `PARTIAL` | `messages.kind`（v8）已落库；11 类卡片的结构化渲染仍待补 | 需求 §6.5、13 C5 |
| C2 | `PARTIAL` | `close` 后拒绝新消息、`session/reopen` 已实现；归档迁移与清单仍 `TARGET` | FR-SESS-26~28 |
| C3 | `TARGET` | 会话结束迁移资产 + 生成清单 | FR-SESS-26 |
| C4 | `TARGET` | 三档授权模式与撤销面板 | 需求 §6.7、FR-SESS-17/21 |
| C5 | `TARGET` | 四层上下文装配、按层占比、超限提示 | 需求 §6.10、FR-SESS-29/30 |
| C6 | `TARGET` | 发送前模型在线校验（当前仅创建时预检 + 后台校验） | FR-SESS-16 |
| C7 | `TARGET` | 授权卡倒计时与范围展示的持久历史 | FR-SESS-12 |
| C8 | `PARTIAL` | 已选 `kind` 列（保留 `role` 兼容上游）；卡片 schema 仍 `OPEN` | 本文 §3.2 |
| C9 | `OPEN` | 草稿是否跨重启 | FR-SESS-19 |
| C10 | `OPEN` | 流式文本增量落库 / 断点续跑 | 13 T7 |
| C11 | `OPEN` | 归档恢复时授权记录的保留粒度 | FR-SESS-27、06 P4 |
