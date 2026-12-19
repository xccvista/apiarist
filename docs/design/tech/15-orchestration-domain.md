# 15 编排域设计

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：FR-ORCH、ADR 0019/0022。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `PARTIAL`（B8 落地账本 / 调度器 / 双时钟 / 证据门禁 / outbox / CLI / 视图编排页；已补 cron 自动 tick、进程内 worker 执行（含子会话）、任务级与合并窗口级 LLM 核对、项目级导出与混沌注入）；独立进程级上下文隔离与统一脱敏仍 `TARGET` |
| 依据 | [需求 §10](../../requirements/apiarist-requirements.md#L1244-L1448)（FR-ORCH-01~29）· [11 §4.5](11-target-domain-architecture.md) · ADR 0009（编排边界）· ADR 0014（产品语义） |
| 代码锚点 | [orchestrator/mod.rs](../../../crates/apiarist-core/src/orchestrator/mod.rs) · [state/mod.rs](../../../crates/apiarist-core/src/state/mod.rs)（v6/v7 迁移）· [endpoint/mod.rs](../../../crates/apiarist-core/src/endpoint/mod.rs)（`orchestration/*`）· [main.rs](/crates/apiarist-cli/src/main.rs)（`apiarist orch`） · [apiarist-view main.rs](/crates/apiarist-view/src/main.rs)（编排页） |
| 本文范围 | 对象与表、状态机、双时钟、调度循环、事件日志与 outbox、幂等/围栏、权限、恢复、混沌验收、UI 映射 |
| 不在本文 | 对话域（14）、项目/行业包（11）、通用存储（05）、NFR 汇总（13） |

---

## 1. 定位与边界

编排把一次目标拆成多个子任务并行或串行执行，再由**确定性代码**判定与合并；LLM 只在合并后做**一次**语义核对。

| 原则 | 含义 |
|---|---|
| 可靠性不依赖 LLM | 检测、判定、投递、恢复都由代码完成；模型挂起/撒谎不能改变终态 |
| 单写者 | 内核事务提交序即真相；worker 只能提交事件与产物 |
| 睡眠零推理 | 没有事件就不唤醒模型；事件按窗口合并后只核对一次 |
| 完成是声称不是返回值 | `final_output` 必须带证据，harness 机械验证后才可 `verified` |
| 项目隔离 | Scope / Task / 事件 / 定时 / 指标全部按项目过滤 |
| 终态吸收 | 迟到、重复、乱序事件不得改写终态 |

**与对话域的边界**：编排任务有独立 mailbox 与上下文，不污染父会话；有会话时只把 dispatch 回执与终态摘要投递到会话，不把 worker 全过程写进对话历史。

---

## 2. 对象与数据归属

```mermaid
erDiagram
    PROJECT ||--o{ SCOPE : "归属"
    SCOPE ||--o{ TASK : "拆分为"
    SCOPE ||--o{ SCHEDULE : "可被定时触发"
    TASK ||--o{ TASK_EVENT : "产生"
    TASK ||--o{ ARTIFACT : "失败也保留"
    SCOPE ||--o{ OUTBOX : "待投递事件"
    TASK ||--o{ VERDICT : "机械验证"
```

| 对象 | 职责 | 权威 |
|---|---|---|
| Scope | 一次编排：模式、并发、预算、join 语义、运行状态 | 内核状态库 |
| Task | 子任务：模型、状态、epoch、双时钟、claim/evidence、产物 | 内核状态库 |
| TaskEvent | append-only 事件：seq、类型、分类、任务、消息 | 内核状态库（只追加） |
| Schedule | 定时：cron、流程、行业包修订、启用态 | 内核状态库 |
| Outbox | 事务性待投递事件（快照 + 游标） | 内核状态库 |
| Worker | 执行子任务的运行时单元 | 内核进程内/子进程（`OPEN`） |
| Verdict | harness 机械验证结果 | 内核（不接受模型自报） |

**归属规则**：Scope 必须绑定 `project_id`；Project 删除/归档前必须无未终态 Scope；行业包修订在创建时固定，升级需显式动作（OPEN-05 已收敛为固定 + 显式升级）。

---

## 3. 目标表结构（schema v7，B8 已落地）

> 已按下列字段落地：`scopes` / `tasks` / `task_events`（只追加触发器）/ `schedules` / `outbox`；
> 迁移走 `schema_migrations` 台账 + 迁移前备份（05 §6）。`schedules` 目前只有表与查询，
> cron 自动 tick 已实现（`schedule::spawn_loop`，间隔由 `APIARIST_SCHEDULE_TICK_SECS` / `APIARIST_SCHEDULE_TICK_MS` 控制），触发时创建 Scope 与承载流程的任务；任务额外有 `watchdog`（normal/suspect/probe）与 `epoch`。

### 3.1 `scopes`

| 字段 | 类型 | 约束 | 说明 |
|---|---|---|---|
| `id` | TEXT | PK | UUID |
| `project_id` | TEXT | NOT NULL | 项目归属 |
| `name` | TEXT | NOT NULL | 展示名 |
| `mode` | TEXT | CHECK in (`fanout`,`pipeline`,`copilot`,`custom`) | 预设 |
| `join_semantics` | TEXT | CHECK in (`all`,`any`,`quorum`) | 合并语义 |
| `status` | TEXT | CHECK in (`running`,`paused`,`stopped`,`done`,`failed`,`deleted`) | 运行态 |
| `max_tasks` | INTEGER | 1–5（默认 3） | 子任务数上限 |
| `concurrency` | INTEGER | 1–5（默认 3） | 同时运行上限 |
| `budget_json` | TEXT | NOT NULL | 租约/预算/窗口等参数 |
| `source` | TEXT | CHECK in (`manual`,`session`,`schedule`) | 来源 |
| `created_at` / `updated_at` | INTEGER | NOT NULL | Unix ms |

索引：`(project_id, status)`、`(project_id, created_at)`。

### 3.2 `tasks`

| 字段 | 类型 | 约束 | 说明 |
|---|---|---|---|
| `id` | TEXT | PK | UUID |
| `scope_id` | TEXT | FK → scopes，CASCADE | 所属编排 |
| `project_id` | TEXT | NOT NULL | 冗余过滤，避免联表 |
| `epoch` | INTEGER | NOT NULL，默认 1 | 重试递增；旧 epoch 不得覆盖 |
| `title` | TEXT | NOT NULL | 标题 |
| `model` | TEXT | — | 模型标识；为空时 worker `resolve_for` 按 角色绑定 → 父会话 → 默认端点 解析（ADR 0022 / ADR 0033 D1） |
| `status` | TEXT | CHECK in 状态机全集 | 见 §4 |
| `lease_until` | INTEGER? | — | 存活租约到期（ms）；终态置 NULL |
| `budget_remaining_ms` | INTEGER? | — | 进度预算；等待授权时 NULL = ∞ |
| `claim_json` | TEXT? | — | 完成声明 |
| `evidence_json` | TEXT? | — | 证据列表 |
| `verdict` | TEXT? | CHECK in (`verified`,`failed`,`pending`) | 机械验证 |
| `artifacts_json` | TEXT? | — | 失败也保留的产物引用 |
| `parent_session_id` | TEXT? | — | 来源会话（可空） |
| `created_at` / `updated_at` | INTEGER | NOT NULL | Unix ms |

索引：`(scope_id, status)`、`(project_id, status)`、`(status, lease_until)`。

### 3.3 `task_events`

| 字段 | 类型 | 约束 | 说明 |
|---|---|---|---|
| `seq` | INTEGER | PK AUTOINCREMENT | **全局单调**；界面按项目过滤展示 |
| `project_id` | TEXT | NOT NULL | 过滤 |
| `scope_id` / `task_id` | TEXT? | — | 可空（调度器事件） |
| `type` | TEXT | NOT NULL | 见 §7.1 |
| `category` | TEXT | CHECK in (`terminal`,`control`,`suspect`,`fence`,`scheduler`) | 界面过滤 |
| `message` | TEXT | NOT NULL | 一行摘要（脱敏） |
| `payload_json` | TEXT? | — | 结构化详情 |
| `dedupe_key` | TEXT? | UNIQUE | 幂等键 |
| `at` | INTEGER | NOT NULL | Unix ms |

触发器：拒绝 `UPDATE` / `DELETE`（与 `audit_events` 同策略）。

### 3.4 `schedules`

| 字段 | 类型 | 约束 |
|---|---|---|
| `id` | TEXT | PK |
| `project_id` | TEXT | NOT NULL |
| `pack_rev` | TEXT | NOT NULL（创建时固定的行业包修订号；编辑不改变；项目开启自动跟随后按包当前修订运行，触发记录 `usedRev`） |
| `flow` | TEXT | NOT NULL |
| `name` | TEXT | NOT NULL |
| `cron` | TEXT | NOT NULL；保存前校验 5 段 |
| `output` | TEXT? | 预期产物 |
| `enabled` | INTEGER | NOT NULL 默认 1 |
| `next_run_at` | INTEGER? | 下次触发（ms） |

> 展示用的 `pack_id` 从 `projects.industry` 派生（不落库）；创建 / 编辑时校验流程属于该修订。

### 3.5 `outbox`

| 字段 | 类型 | 约束 |
|---|---|---|
| `id` | TEXT | PK |
| `project_id` | TEXT | NOT NULL |
| `topic` | TEXT | NOT NULL（如 `task.terminal`） |
| `payload_json` | TEXT | NOT NULL |
| `attempts` | INTEGER | NOT NULL 默认 0 |
| `next_attempt_at` | INTEGER | NOT NULL |
| `delivered_at` | INTEGER? | NULL = 待投递 |
| `created_at` | INTEGER | NOT NULL |

索引：`(delivered_at, next_attempt_at)`。

---

## 4. 状态机

### 4.1 Task

```mermaid
stateDiagram-v2
    [*] --> pending
    pending --> running : dispatch
    running --> awaiting : 等待授权
    awaiting --> running : 批准
    running --> paused : 人工暂停
    paused --> running : 恢复
    running --> verifying : claim + evidence
    verifying --> verified : harness 通过
    verifying --> failed : 证据不足 / 超预算
    pending --> cancelled : 终止
    running --> cancelled : 终止
    awaiting --> cancelled : 终止
    paused --> cancelled : 终止
    verified --> [*]
    failed --> [*]
    cancelled --> [*]
```

| 迁移 | 守卫 | 事件 |
|---|---|---|
| `pending → running` | 并发未超限、工期未停止 | `task.started` |
| `running → awaiting` | 收到授权请求 | `task.awaiting_permission`（预算挂起） |
| `awaiting → running` | 批准；拒绝则回 `running` 并由模型换方案 | `task.permission_resolved` |
| `running → verifying` | claim 与 evidence 齐备 | `task.verify_started` |
| `verifying → verified` | harness 机械通过 | `task.verified` |
| `verifying → failed` | 证据不足 / 预算耗尽 / 工具失败 | `task.failed` |
| 任意非终态 → `cancelled` | 用户终止 / 看门狗阶梯到 cancel / Scope 停止 | `task.cancelled` |
| 终态 → 任何 | **禁止**；迟到事件只写 `task.late_artifact` | `task.late_artifact` |

### 4.2 Scope

`running` ⇄ `paused`；`running/paused` → `stopped`；全部任务终态 → `done`；任一不可恢复失败且 join 不满足 → `failed`；`deleted` 为软删除。

### 4.3 调度器

```mermaid
stateDiagram-v2
    [*] --> sleep
    sleep --> coalescing : 收到事件
    coalescing --> verifying : 合并窗口结束
    verifying --> sleep : 一次核对完成
```

- `sleep`：零推理，只等事件或定时器。
- `coalescing`：窗口内事件累积；窗口长度 0–3000 ms，默认 1500 ms（原型值 `DEMO`）。
- `verifying`：**一次** LLM 语义核对，覆盖窗口内全部事件；不得逐条唤醒。
- 核对只产出「建议/摘要」，不直接改写任务终态；终态由确定性规则与 harness 决定。

**实现口径（`FACT`，orchestrator.rs）**：窗口结束时按 `project_id` 分组，每个项目只调用一次 `WorkerBackend::verify_window`，
结果写入 `scheduler.verified`（`mode=llm`、`modelCalls=1`、`summary`）；未注入 worker、无异步运行时或调用失败时降级为
`mode=deterministic` / `deterministic_fallback`（`modelCalls=0`）。`scheduler.state` 在核对飞行期间返回 `verifying`；
界面 `scheduler.modelCalls` 为进程启动以来的窗口模型调用次数。窗口核对**不写任务状态**，任务终态仍只经 `finish_task`。

---

## 5. 双时钟与阶梯

```mermaid
sequenceDiagram
    participant T as Task
    participant W as 看门狗
    participant B as 进度预算
    T->>W: 启动，lease=30s, budget=18s
    Note over T,B: 正常运行
    T->>B: 等待授权
    Note over B: budget 挂起为 ∞<br/>lease 继续续期
    W-->>T: lease 未续 → suspect
    W-->>T: probe（发探针，不唤醒 LLM）
    W-->>T: 仍无响应 → cancel
```

| 时钟 | 语义 | 终态 |
|---|---|---|
| 租约 `lease_until` | worker 存活；需持续续期 | 终止，`dead` |
| 进度预算 `budget_remaining_ms` | 有进展才扣减；等待授权时挂起 | 耗尽 → 阶梯升级 |

**阶梯**：`normal → suspect → probe → cancel`。全部由系统判定，worker 不能自报「我还活着」来跳过。

| 参数 | 范围 | 默认（`DEMO`） |
|---|---|---|
| 租约 TTL | 5–60 s | 30 s |
| 进度预算 | 5–60 s | 18 s |
| 合并窗口 | 0–3000 ms | 1500 ms |
| 扇出子任务数 | 1–5 | 3 |
| 并发上限 | 1–5 | 3 |

`FR-ORCH-15` 要求参数实时生效但不改已终态任务；实现上参数只影响新调度决策，不回收已发任务。

---

## 6. 调度循环（确定性）

```text
loop {
  wait_event_or_timer()
  if event: append_event(dedupe_key)          // 幂等
  if now >= next_schedule_tick: enqueue due schedules
  if terminal_events_attained: advance scopes
  if window_open && now >= window_end: run_one_verification()  // 单次
  enforce_concurrency()                        // 只启动不超过上限
  expire_leases() -> suspect/probe/cancel      // 阶梯
  drain_outbox()                               // 事务后投递
}
```

约束：

1. **单写者**：循环只在内核内运行；worker 通过事件提交，不直接改表。
2. **幂等**：`task_events.dedupe_key` 唯一；重复事件丢弃但计数。
3. **重试**：生成新 `epoch`；旧 epoch 的完成事件只记录，不覆盖新状态。
4. **睡眠**：无事件时不调用模型；定时与租约检查属于纯代码。
5. **磁盘满**：事件写入失败必须显式失败并告警，不得静默丢弃（混沌验收）。
6. **模型波次闸门**：scope 的 `concurrency` 只约束本 scope 内 `running` 任务数，不等于全局模型并发上限；所有流式 chat completion 经 `provider::stream_checked` 的进程级 fleet 闸门（ADR 0035，修订 ADR 0033 D3）：按 `base_url` 分组，同一网关任意时刻只允许一个 active 模型，同模型最多 8 并发；不同模型等待当前模型在途归零才放行。派发层按 DAG 同一级（波次）确保同波只用同一模型、波次内可并发；元数据探测 `/props`、`/models` 不经过该闸门。

---

## 7. 事件日志与投递

### 7.1 事件类型

| 类型 | 分类 | 触发 |
|---|---|---|
| `scope.created` / `scope.paused` / `scope.stopped` | `control` | 人工或定时 |
| `task.dispatch.accepted` | `control` | 回执，仅表示「已受理 · 非完成」 |
| `task.started` | `control` | 真正开始执行 |
| `task.awaiting_permission` / `task.permission_resolved` | `control` | 授权 |
| `task.suspect` / `task.probe` / `task.cancel` | `suspect` | 看门狗阶梯 |
| `task.verified` / `task.failed` / `task.cancelled` | `terminal` | 终态 |
| `task.late_artifact` | `fence` | 迟到产物 |
| `task.epoch_advanced` | `fence` | 重试 |
| `scheduler.fire` / `scheduler.fire_failed` | `scheduler` | 定时触发成功 / 失败（带 schedule / scope / task） |
| `scheduler.sleep` / `scheduler.coalesced` / `scheduler.verified` | `scheduler` | 调度器 |

### 7.2 日志规则

- 只追加；界面按项目过滤，导出只含当前项目（FR-ORCH-17/29）。
- 每行展示 `#seq`、类型、`任务 · 消息`；分类着色。
- 敏感值脱敏：不得记录密钥、令牌、完整环境变量（FR-ORCH-18）。
- 重置只清当前项目的 scope/task/log；无日志时才重置 seq（FR-ORCH-28）。

### 7.3 Outbox 投递

```mermaid
sequenceDiagram
    participant K as 内核事务
    participant O as outbox
    participant C as 客户端
    K->>K: 同事务提交 task 终态 + event + outbox
    K->>O: commit
    O-->>C: 推送快照（含 event seq）
    C-->>O: 客户端游标 ack（可选）
    O->>O: delivered_at 置位
```

- 回执与完成分离：dispatch 回执先到，终态事件经 outbox 后到（FR-ORCH-06）。
- 至少一次投递；客户端按 `event id / seq` 去重。
- 投递失败重试，`attempts` 递增；不阻塞写入事务。

---

## 8. 权限与等待授权

| 场景 | 规则 |
|---|---|
| worker 越界访问 | 与对话域同一套 `Broker`，但授权归属该 task 的会话或 scope |
| 等待授权 | 任务转 `awaiting`；进度预算挂起为 `∞`；租约继续续期，看门狗不得误杀（FR-ORCH-09） |
| 拒绝 | 回到 `running`，模型换方案；连续拒绝由预算耗尽收敛 |
| 跨会话写入 | 仍硬拒绝，不因编排而放宽 |
| 破坏性操作 | 进决策收件箱，不得在编排面板一键执行 |

`OPEN`：worker 授权面板归属（父会话 / 独立 drawer）、批量批准是否允许。

---

## 9. 失败、恢复与混沌

| 注入 | 期望 |
|---|---|
| 挂起（假死） | 租约到期 → `suspect` → `probe` → `cancel` |
| `kill -9` | 任务 `failed`，产物保留（fail-with-artifacts） |
| 迟到完成 | 终态不变，写 `late_artifact` |
| 重复 / 乱序 | 去重；不重复计数 |
| 仓鼠轮（无进展） | 进度预算耗尽 → 阶梯升级 |
| 等授权 | 预算 `∞`，租约续，不误杀 |
| 谎报完成 | 无证据的 claim 不进入 `verified` |
| 睡眠 / 唤醒 | 合并窗口内只核对一次 |
| 内核重启 | 事件回放，任务续接或标 `failed`；不依赖模型记忆 |
| amnesia（上下文丢失） | 从账本恢复，不依赖模型记忆 |
| 磁盘满 | 显式失败，不静默丢数据 |

**恢复语义**：

- 内核重启后，从 `scopes` / `tasks` / `task_events` 重建在途集合；
- 未终态任务：能续接则续接，否则标 `failed` 并保留产物；
- 待授权项不恢复（授权只在内存），重启后任务应转 `failed` 或重新询问；
- 已终态任务不重放，迟到事件只记录。

---

## 10. 项目隔离与安全

| 要求 | 实现要点 |
|---|---|
| 列表/日志/定时/指标按项目过滤 | 所有查询带 `project_id`；界面切换项目刷新全部区域 |
| 无会话也可编排 | Scope 只依赖 project，不依赖 session |
| 跨项目不可见 | 服务端过滤，不依赖前端隐藏 |
| worker 上下文隔离 | 独立 mailbox；不写入父会话历史 |
| 事件脱敏 | 入队前统一脱敏函数 |
| 重置/导出限定项目 | 事务带 `project_id` 条件 |

---

## 11. 界面映射（需求 §10）

| 界面 | 数据来源 | 关键约束 |
|---|---|---|
| 顶部状态条 | 调度状态、在途数、累计核对/节省、最新 seq | 睡眠必须显示「零推理成本」 |
| Scope 卡 | scopes + 计数 | 暂停/停止/删除；删除是软删除 |
| Task 行 | tasks | 双时钟同时可见；终态停止计时 |
| Worker 抽屉 | task 事件 + claim/evidence/verdict + artifacts | 显示「完成是声称不是返回值」 |
| 事件日志 | task_events | append-only；过滤与导出 |
| 定时列表 | schedules | cron 校验；跨行业拦截；暂停不触发；编辑重算下一次；包删除 / 解绑 / 切包自动暂停并写 `notice`；触发时创建 Scope + 任务并写 `scheduler.fire` 事件 |
| 参数坞 | scope 参数 | 实时生效但不改终态 |

---

## 12. 验收映射（FR-ORCH）

| 编号 | 验收点 | 状态 |
|---|---|---|
| FR-ORCH-01~03 | 项目过滤、切换刷新、无会话可编排 | `PARTIAL`（projects + 服务端 `project_id` 过滤；视图切换已接） |
| FR-ORCH-04 | 睡眠/合并/核对三态 | `FACT`（`sleep`→`coalescing`→`verifying` 三态；窗口内每个项目一次 LLM 核对；无 worker 时确定性降级） |
| FR-ORCH-05~07 | 绑定项目、回执语义、参数上限 | `FACT`（Scope 必须绑项目；`task.dispatch.accepted` 与终态分离；1–5 校验） |
| FR-ORCH-08~11 | 双时钟、授权挂起、阶梯、epoch | `PARTIAL`（租约/预算/awaiting 挂起/阶梯/epoch 重试已实现；进程内 worker 已接，授权挂起与真实工具预算仍待补） |
| FR-ORCH-12~14 | 终态吸收、单次合并、append-only 事件 | `FACT`（终态更新带守卫；合并窗口；触发器拒绝 UPDATE/DELETE） |
| FR-ORCH-15~16 | 参数实时生效、并发上限 | `FACT`（预算参数读自 scope；每次只启动到 concurrency） |
| FR-ORCH-17~18 | 项目导出、脱敏 | `FACT`（`orchestration/export` + `apiarist orch export` 按项目导出 scopes/tasks/events 并审计；统一 `redact::json` 掩蔽敏感字段、命令只留摘要） |
| FR-ORCH-19~22 | 定时归属、修订、cron、暂停 | `FACT`（`schedules` 表 + cron 校验 + 自动 tick + 手动 `schedule.tick`；触发时创建 Scope 与承载流程的任务；创建时固定修订并拒绝跨行业流程；项目级 `industry/auto_follow` 可切换为跟随当前修订，事件记录 `fixedRev` / `usedRev`；编辑重算下一次；暂停不触发；行业包软删除 / 解绑 / 切包自动暂停并写 `notice`） |
| FR-ORCH-23~24 | 混沌只作用当前项目、可观察 | `FACT`（`expire_leases` / `fail_open_tasks` 只改当前项目并写审计 + `scheduler.chaos`；`orchestration/chaos/replay` 按项目记录重放） |
| FR-ORCH-25~27 | 上下文隔离、证据门禁、失败留产物 | `PARTIAL`（无证据不 verified；产物终态后仍保留并记 `late_artifact`；每次执行创建独立 worker 子会话并记录 `parent_session_id`，prompt 只含任务与 Scope；独立进程隔离仍缺） |
| FR-ORCH-28~29 | 重置确认、导出隔离 | `FACT`（重置需 `confirm` 且按项目清空；导出按项目并统一脱敏） |

> `PARTIAL` 的口径：账本、调度、门禁、投递、cron、worker 执行、任务级 LLM 核对、合并窗口单次 LLM 核对、CLI/视图已可运行并有测试；
> 仍缺独立进程级上下文隔离、统一脱敏与故障回放，不得声称 FR-ORCH 全部满足。

---

## 13. 实施顺序与依赖

```mermaid
flowchart LR
    P["项目化<br/>projects + project_id"] --> S["Scope/Task 表<br/>+ 事件日志"]
    S --> D["调度器<br/>睡眠/合并/核对"]
    D --> W["worker 执行（进程内）<br/>+ 双时钟/阶梯"]
    W --> H["harness 与证据门禁"]
    H --> O["outbox 投递<br/>+ 界面"]
    O --> C["混沌与恢复验收"]
```

| 阶段 | 前置 | 完成判据 |
|---|---|---|
| 1 项目化 | 05 迁移纪律 | `projects` 与归属可用 |
| 2 编排账本 | 项目化 | Scope/Task/Event 表与只追加触发器 |
| 3 调度器 | 账本 | 睡眠零推理、窗口合并、单次核对 |
| 4 worker | 调度器 | 租约/预算/阶梯、进程内执行（上下文隔离待补） |
| 5 证据门禁 | worker | 无证据不 `verified`、失败留产物 |
| 6 投递与界面 | 账本 | 回执/终态分离、项目过滤、导出 |
| 7 可靠性验收 | 全部 | §9 混沌矩阵逐项通过 |

---

## 14. 待补齐与未决

| 编号 | 类型 | 内容 |
|---|---|---|
| O1 | `FACT` | Scope/Task/Event/Schedule/Outbox 表与 v7 迁移已落地 |
| O2 | `FACT` | 调度器三态（睡眠/窗口合并/单次核对）已实现；窗口级一次 LLM 概要核对，失败或无 worker 降级确定性 |
| O3 | `PARTIAL` | 进程内 worker 执行已接（`LlmWorker`）；每次执行创建独立 worker 子会话并记录 `parent_session_id`，prompt 不继承用户会话；独立进程隔离仍 `TARGET` |
| O4 | `PARTIAL` | harness 机械验证与证据门禁已实现（确定性规则） |
| O5 | `PARTIAL` | 事务性 outbox + 进程内广播已实现；客户端游标 ack 未实现 |
| O6 | `PARTIAL` | 视图编排页（项目选择器 / Scope / Task / 事件）已接；参数坞未接；导出走 RPC / CLI |
| O7 | `FACT` | 项目级混沌注入（`expire_leases` / `fail_open_tasks`）已接并审计，支持按项目记录故障回放；重启恢复已在启动时处理 awaiting/verifying |
| O8 | `OPEN` | worker 进程模型：当前为进程内 `LlmWorker`；独立子进程、崩溃隔离与资源上限仍未定 |
| O9 | `OPEN` | 预算口径：墙钟时间还是 token / 工具调用次数 |
| O10 | `OPEN` | 合并核对的模型选择与成本计入方式 |
| O11 | `OPEN` | 事件日志保留期与冷归档衔接 |
| O12 | `OPEN` | worker 授权面板归属与批量批准边界 |
| O13 | `OPEN` | `join_semantics` 的 quorum 阈值如何配置 |
