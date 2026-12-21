# 对外 Agent 服务契约

本契约定义 `apiarist-core::agent_service` 的 10 个工具、CLI JSON 信封与错误码；MCP 与 CLI 共用同一套实现。所有工具输入均 `additionalProperties: false`，未登记字段一律 `INVALID_ARGUMENT`。

## 1. 信封与退出码

成功：

```json
{"ok": true, "result": { "...": "工具结果" }}
```

失败：

```json
{"ok": false, "error": {"code": "POLICY_DENIED", "message": "中文说明", "retryable": false}}
```

- CLI：成功退出码 0；工具/配置/参数错误输出错误信封并退出码 2；stdout 始终是单个 JSON 信封。`apiarist agent call <tool> --json -` 从 stdin 读取参数对象。
- MCP：工具结果文本内容即上述信封；`ok=false` 时 `isError=true`，连接保持可用。

### 错误码

| code | 含义 | retryable |
|---|---|---|
| `INVALID_ARGUMENT` | 参数缺失、类型/范围错误、未知字段、deps 非法/循环 | false |
| `POLICY_DENIED` | 能力未开启、项目/节点/需求未授权、human/command/worktree 未开放、显式 `model` 未获策略许可（`allowExplicitModel=false`）、取消/重试非本人提交的编排（写操作归属校验不通过） | false |
| `NOT_FOUND` | 未知工具、项目/任务/工作流在当前项目不存在 | false |
| `CONFLICT` | 同 requestId 不同请求体、活跃编排数达上限、任务已是终态 | false |
| `TASK_TERMINAL` | 取消已终态任务 | false |
| `TASK_NOT_RETRYABLE` | 只有 `failed` / `cancelled` 可以重试，其他状态重试被拒 | false |
| `MODEL_NOT_FOUND` / `MODEL_NOT_LOCAL` / `MODEL_RETIRED` | 模型/默认端点缺失；localOnly 预检失败；模型已下线（`details = {model, replacedBy[]}`，按替代清单改选，不静默回落） | false |
| `KNOWLEDGE_UNAVAILABLE` | 无当前发布、授权节点无句子、Grant/接收端绑定失败 | false |
| `IDEMPOTENCY_IN_PROGRESS` | 同 requestId 请求仍在处理且尚无回执 | true |
| `JOURNAL_ERROR` | 幂等日志读写失败 | false |
| `SERVICE_INIT` | 服务初始化失败（连接内核、打开日志目录） | false |
| `CONFIG_ERROR` | 仅 CLI：策略文件无法读取或校验失败 | false |
| `KERNEL_UNAVAILABLE` / `KERNEL_ERROR` | 内核进程不可用或 RPC 失败 | 视情况 |

> `KERNEL_ERROR` 表示内核返回了错误或回包无法解析（含非法 JSON）；适配层不再用中文文案猜测 `NOT_FOUND` / `CONFLICT`。存在性、终态与可重试性都在适配层按状态字段判定。`KERNEL_ERROR` 不能证明内核没有产生副作用：创建路径遇到它同样保留 pending 交由恢复核对。`KERNEL_UNAVAILABLE` 由客户端结构化错误类型 `client::TransportError`（连接/发送/读取/对端关闭）判定，不比对错误文案子串。
>
> 可选字段传 `null` 等同省略，工具 Schema 的可选字段显式允许 `null`（`type: [..., "null"]`，可选枚举的 `enum` 也含 `null`）；显式传空串或纯空白串（包括可选字符串）一律 `INVALID_ARGUMENT`，Schema 以 `pattern: "\\S"` 对齐；`nodeIds` 空数组运行时与 Schema（`minItems: 1`）都拒绝；`afterSeq` 等声明 `minimum: 0` 的整数字段传负数一律 `INVALID_ARGUMENT`，不做静默归零。`maxBytes` 的动态上限由策略决定，Schema 只声明下限 256。

### 候选错误类对照（需求 §9.5）

| 需求候选类 | 本服务实际码 | 说明 |
|---|---|---|
| INVALID_ARGUMENT | INVALID_ARGUMENT | 同名 |
| ACCESS_DENIED | POLICY_DENIED | 能力未开、项目/节点未授权、显式模型未许可、写操作非归属 |
| NOT_FOUND | NOT_FOUND | caller 可见性下他人编排也按不存在返回 |
| CONFLICT | CONFLICT | 同 requestId 异体、活跃上限、任务终态（取消）等 |
| MODEL_UNAVAILABLE | MODEL_NOT_FOUND / MODEL_RETIRED / MODEL_NOT_LOCAL / KERNEL_UNAVAILABLE | 模型缺失、模型已下线、localOnly 预检失败、内核不可用分别归类 |
| QUEUE_FULL | CONFLICT | 活跃编排数达 maxOpenWorkflowsPerProject；项目准入锁忙返回 CONFLICT(retryable=true) |
| APPROVAL_REQUIRED | 状态化表达 | 不是错误码：任务非终态时 task_status 返回 waitingFor="approval" |
| KNOWLEDGE_UNAVAILABLE | KNOWLEDGE_UNAVAILABLE | 同名 |
| TASK_FAILED | 状态化表达 | 终态 status/verdict 表达，不作为调用错误码 |
| VERIFICATION_FAILED | 状态化表达 | 终态 verdict/verified=false 表达，不作为调用错误码 |
| INTERNAL_ERROR | KERNEL_ERROR / JOURNAL_ERROR / SERVICE_INIT | 内核业务/解析错、日志错、初始化错分别归类 |

内核业务错误不靠中文文案猜测语义；`KERNEL_ERROR` 表示内核返回错误或回包不可解析，不证明无副作用。

## 2. 工具清单

| 工具 | 能力开关 | 用途 |
|---|---|---|
| `apiarist_capabilities` | 始终 | 返回 callerId、能力开关、策略上限、工具清单、可引用知识授权名（不含 token/路径/密钥）、服务版本、taskVisibility、显式模型开关、任务种类 |
| `apiarist_project_list` | 始终 | 仅白名单内项目（id/name/status 等公开字段） |
| `apiarist_models` | 始终 | 可用模型目录（能力画像、推荐角色、并发上限与互斥组）、角色解析、默认路由、`catalogRevision`、`notices`、`policyWarnings`（ADR 0040） |
| `apiarist_task_submit` | `allowTaskSubmit` | 幂等提交工作流；回执不等于完成 |
| `apiarist_task_status` | 始终 | 工作流或单任务状态、`terminal`/`verified`/`verdict`/`epoch`、每任务含 metrics |
| `apiarist_task_result` | 始终 | 终态声明/证据/产物；受截断策略约束、结果内容脱敏 + metrics |
| `apiarist_events` | 始终 | 按 seq 游标增量读取编排事件，支持 `waitSeconds` 有界等待；可选 `afterRevision` 同时拉取模型目录事件（`model.added/model.retired/model.changed`） |
| `apiarist_task_control` | `allowTaskControl` | `cancel` / `retry`（带 requestId 幂等） |
| `apiarist_knowledge_query` | `allowKnowledgeQuery` | 只读已授权节点当前已发布句子 |
| `apiarist_knowledge_propose` | `allowKnowledgePropose` | 仅创建 draft 候选卡，等待本地裁定 |

### 2.1 `apiarist_task_submit` 入参

| 字段 | 必填 | 约束 |
|---|---|---|
| `requestId` | 是 | 1–128 字符，幂等键；同键同请求体返回原回执，不同请求体 `CONFLICT` |
| `projectId` | 是 | 必须在 `policy.allowedProjects` |
| `title` | 是 | 1–200 字符 |
| `tasks` | 是 | 1–5 个数组，且不超过 `maxTasksPerWorkflow`（默认 3）；每项字段见下 |
| `mode` | 否 | `fanout`（默认）/`pipeline`/`copilot`/`custom` |
| `joinSemantics` | 否 | `all`（默认）/`any`/`quorum` |
| `concurrency` | 否 | 1–策略 `maxConcurrency`（默认 1，策略上限默认 2） |
| `isolation` | 否 | `none`（默认）/`worktree`（需 `allowWorktreeIsolation`） |
| `knowledgeRef` | 否 | 本地 `knowledge.grants[].ref`；v1 只允许**全部 llm 任务**、无 `deps`、`mode` 仅 `fanout`/`copilot`、同模型同端点 |
| `localOnly` | 否 | true 或策略 `requireLocalOnly` 时强制模型/默认端点均在本地；`command`/`human` 任务的显式模型与角色绑定核对模型同样纳入校验 |
| `budgetMs` | 否 | 1000–600000 |

> 策略默认值：`maxTasksPerWorkflow=3`、`maxConcurrency=2`、`maxOpenWorkflowsPerProject=4`、`maxResultBytes=200000`、`maxProposeBytes=16384`、`knowledge.maxBytes=32000`、`maxEventWaitSeconds=30`、`taskVisibility=project`、`allowExplicitModel=false`、`taskKinds: llm|command|human`；均可在策略文件中收紧/调整（受校验范围约束）。

### 2.1.1 可见性相关开关

| 字段 | 默认 | 作用 |
|---|---|---|
| `policy.taskVisibility` | `project` | `project`：同项目内所有编排的**读**（status/result/events）对策略持有者可见（单用户本机语义）；但写操作（cancel/retry）仅允许提交者 callerId 执行，其他调用方返回 `POLICY_DENIED`。`caller`：只暴露本策略（本 callerId）提交过的编排，其余读写一律 `NOT_FOUND`。归属按幂等日志已完成提交记录里的 `caller`+`projectId`+`workflowId` 判定，多个调用方共用日志目录同样成立；无法证明归属的记录按拒绝处理 |
| `policy.allowExplicitModel` | `false` | true 才允许 `tasks[].model` 显式指定模型；false 时任一任务带 `model` 返回 `POLICY_DENIED`（在 scope 创建前拒绝） |
| `models.visibleEndpoints` | 空 | 空 = 不额外过滤；填写后 `apiarist_models` 只返回这些端点及其模型、通知；默认路由落在不可见端点时为 `null` |
| `models.localEndpoints` | 空 | 操作员显式判定为「本地」的端点；未列入的一律按远端对待 |

任务项：`title`（必填，≤200 字符）、`description`（≤20000 字符）、`kind`（`llm`/`command`/`human`，默认 `llm`）、`model`（human 节点也会原样落库到任务 model；仅当 `policy.allowExplicitModel=true` 才允许调用方指定 `model`；默认 false，未许可时任一任务带 `model` 返回 `POLICY_DENIED`（不创建任何内核数据），只能用 `role` 绑定模型）、`role`、`command`（仅 command）、`deps`（数组下标，0 起，不能自依赖/越界/成环）、`ask`（仅 human，对象；适配层做嵌套字段白名单，未知字段返回 `INVALID_ARGUMENT`。顶层仅允许 `question`/`options`/`multi`/`default_choice`/`human_timeout_ms`/`branches`，其中 `branches` 每个分支的任务模板仅允许 `title`/`kind`/`command`/`model`；语义校验仍由内核完成）。

回执（节选）：

```json
{
  "requestId": "req-1", "projectId": "p1",
  "workflowId": "scope-uuid", "state": "accepted", "accepted": true,
  "recovered": false, "localOnly": true,
  "tasks": [
    {"title": "A", "taskId": "t1", "status": "pending", "model": "qwen-local"},
    {"title": "B", "taskId": "t2", "status": "pending", "model": "qwen-local"}
  ]
}
```

> `knowledgeRef` 只在提交时携带了该字段才出现在回执里；`title` 不回显。

> 任务依赖用**数组下标**表达 DAG（0 起）；ticket 输入里的字符串 `dependsOn` 不在 v1 契约中，外部调用方按 tasks 顺序映射为 `deps: [0,1]`。

### 2.2 查询类

- `apiarist_task_status`：`projectId` 必填，且必须给出 `workflowId` 或 `taskId`。返回 `workflowId`（可能为 null）、`allTerminal`、`tasks[]`（含 `taskId,status,verdict,verified,terminal,epoch,model,role,updatedAt`）；**只有传入 `workflowId` 时**才附带 `workflowStatus`、`workflowTerminal`，仅传 `taskId` 时不查编排摘要。非终态且需要本地人工介入时额外带 `waitingFor`（`approval` / `human_input` / `local_resume`）与提示语，外部 Agent 应停止轮询并转告用户。每个任务项另含 `metrics` 对象。
- `apiarist_task_result`：`projectId` + `taskId`（或 `workflowId`；两者至少提供一个，Schema 以 `anyOf` 声明）。结果大小上限由策略 `policy.maxResultBytes` 控制（默认 200000 字节）；按 workflowId 查询时该上限是**整体预算**，以最终响应的序列化体积判定并迭代收缩，收缩到下限仍装不下时返回 `results:{omitted:true,count}` 与 `truncated=true`。未终态返回 `terminal=false`。单任务结果超限时先省略 artifacts，再降级到最小元数据并标记 `truncated=true`；追加 `note` / `workflowStatus` / `workflowTerminal` 后对最终对象再复验一次预算（`clamp_result`），仍超则继续降级 `artifacts → evidence → claim → verdict → title → note`。

  成本与资源观测：`task_status` 的每任务项与 `task_result` 的单任务/工作流结果都附带 `metrics`：`inputTokens`、`outputTokens`、`totalTokens`、`modelCalls`、`localModelCalls`、`attempts`、`retries`、`elapsedMs`、`verificationTokens`。数值由任务 evidence 的 `data.usage`（prompt_tokens/input_tokens、completion_tokens/output_tokens、total_tokens）聚合，`data.endpoint` 命中 `models.localEndpoints` 计入 localModelCalls；取不到或无法判定的字段一律为字符串 `"unknown"`（不伪造 0）。

  内容脱敏：`claim`、`evidence`、`artifacts` 递归删除 `workerSessionId`、`sessionId`、`parentSessionId`、`endpoint` 字段，并把字符串中的本地绝对路径 token（`X:\` 或 `X:/` 盘符路径、`/Users/`、`/home/`、`/root/`、`/tmp/`、`/var/`、`/etc/`、`\\` 开头）替换为 `<redacted-path>`；截断与预算仍按脱敏后的对象计算。

- `apiarist_models`（可选入参 `sinceRevision`，非负整数）：返回兼容旧字段 `endpoints[]`（endpointId/name/models/isDefault/local）、`defaultEndpointId`、`localOnlyReady`、`filtered`，并新增：
  - `catalogRevision`：模型目录修订号，单调递增；`sinceRevision` 只过滤 `notices[]`（`revision > sinceRevision`）。
  - `models[]`：仅当前 active 模型。字段：`endpointId, model, local, state(cold|resident|null), contextWindow, vision, toolCalling, reasoning, reasoningEfforts[], maxConcurrency, exclusiveModel, concurrencyGroup, capabilities{tags[], useCases[], strengths[], limits[]}, recommendedRoles[]`。**已下线模型不进入 `models[]`**。
  - `roles[]`：`role, model, resolved, reason?`（`unbound` / `model_retired` / `model_not_found`），悬空且因下线时附 `replacedBy[]`。
  - `defaultRoute`：`{endpointId, model}` 或 `null`；调用方未显式指定模型且角色未绑定时解析到此路由。
  - `notices[]`：`revision, kind(model_added|model_retired|model_changed), endpointId, model`，退役通知另带 `replacedBy[]`；**通知只带名称与替代指针，不带任何能力/画像字段**。
  - `policyWarnings[]`：默认路由缺失、默认端点非本地、角色绑定悬空等策略提示。
  - 解析规则（ADR 0040）：`tasks[].model` → 角色绑定模型 → `defaultRoute`。指定或绑定的模型已下线返回 `MODEL_RETIRED`（`details.replacedBy[]`），未知返回 `MODEL_NOT_FOUND`，均不静默回落。
- `apiarist_events`：`projectId` 必填，可选 `workflowId/taskId`、`limit`（1–200，默认 50）、`waitSeconds`（0–60）、`afterSeq`（默认 0，负数拒绝）、`afterRevision`（可选，非负整数；负数拒绝）。按 seq 升序返回 `events`、`cursor`、`hasMore`、`payloadsOmitted`、`resyncRequired`。
  - **模型目录事件通道**（传入 `afterRevision` 时启用，独立于项目事件 `seq`）：额外返回 `catalogRevision`、`modelEvents[]`、`modelCursor`、`modelHasMore`。事件为 `{revision, type, endpointId, model, replacedBy?}`：`type` 为 `model.added` / `model.retired` / `model.changed`；退役事件只带这五个白名单字段（无 `replacedBy` 时省略），**绝不携带画像、上下文窗口、视觉或任何观测字段**。`models.visibleEndpoints` 同样过滤模型事件；隐藏端点通知只推进游标不泄露名称。`limit` 或 `maxResultBytes` 裁剪时 `modelCursor` 只推进到真正交付的事件，按 `modelCursor` 续拉不跳事件；`waitSeconds` 长轮询期间项目事件或模型事件任一就绪即返回。未传 `afterRevision` 时响应保持旧形状（无上述四个字段）。
  - **交付语义是「连续前缀」**：从 `afterSeq` 之后最早的事件开始装，装不下就停；`cursor` 只推进到**真正返回的最后一**条，`hasMore=true` 表示还有未交付的匹配事件。调用方按 `cursor` 续拉不会跳过任何已存在的事件。
  - 超限先置 `payload=null` 与 `payloadOmitted=true`；单条事件仍超限时退化为最小表示（消息按 200/80/32/8/0 字符逐级截断、`truncated=true`），并对最终响应对象复验体积，保证游标能前进。
  - 预算按整个响应对象的序列化体积计量（含外层字段与真实布尔值）：JSON 中 `true` 4 字节、`false` 5 字节，探测取更长的 `false` 占位，最终再按实际 `payloadsOmitted` 复验。
  - `resyncRequired=true` 的判定：交付窗口上限 5000 条，适配层探测时向内核请求 **5001 条**以区分「恰好 5000 条完整历史」与「确实超过 5000 条」。只有内核实返满 5001 条、且最早可见事件晚于 `afterSeq + 1` 时才置 `true`：这表示游标之后可能还有事件落在窗口外，需要重新同步。恰好 5000 条的完整历史返回 5000 < 5001，不再误报；`first <= afterSeq + 1` 也确定没有漏掉游标之后的项目事件（`seq` 是内核全表自增键，序号空隙仍可能使 `first > afterSeq + 1` 时偏保守）。
  - **窗口边界**：内核 `orchestration/event/list` 取项目最新 N 条（`ORDER BY seq DESC LIMIT`）后适配层再按 `workflowId/taskId`/caller 归属过滤。因此「连续前缀」只保证在本次可见窗口内；高频项目里目标工作流更早的事件可能已被窗口挤掉，表现为目标过滤后 `events` 为空而 `resyncRequired=true`，当前不提供跨窗口的历史事件查询。

### 2.3 `apiarist_task_control`

入参：`requestId`（1–128 字符）、`projectId`、`taskId`、`action`（`cancel` | `retry`）。取消成功返回 `status:"cancelled"`；已终态取消返回 `TASK_TERMINAL`；重试仅对 failed/cancelled 任务有效，返回 `epoch` 递增后的任务。同 requestId 重放返回同一回执，不重复 RPC。

- **失败的控制请求不会被重放洗成成功**：业务拒绝（`TASK_TERMINAL` / `TASK_NOT_RETRYABLE`）以及执行前的查询/归属校验失败都会清掉本次 pending 记录，同键重放重新按当前状态判定，仍返回同样的错误码。
- 「取消已生效」的判据是任务状态为 `cancelled`/`stopped`，不是「任意终态」——任务自己跑完的 `verified` 不算取消成功。
- 实际控制 RPC 的连接层失败（结果未知）保留 pending 供同键重放复验；内核明确拒绝（业务错误）才放弃 pending。
- **历史回执重放按当前策略复验，复验失败即拒绝**：`taskVisibility=caller` 时重放历史控制回执会重新查询任务并复验归属；任务不存在、查询失败或归属不再成立一律返回错误（不存在为 `NOT_FOUND`），不会因为查询出错而放行旧回执。
- 提交期要求 `localOnly` 的编排（`localOnly:true` 或 `policy.requireLocalOnly`），`retry` 前会重新做一次本地端点预检；期间端点被改成远端时返回 `MODEL_NOT_LOCAL` 且不发起重试。
- **原提交记录不可读取时不把约束当成 false**：策略未全局要求本地、日志中又读不到该编排的 `localOnly` 回执（记录缺失/损坏/缺字段）时，视为「约束未知」——调用与提交期**同一份** `ensure_local_only`：任务解析出的模型**和默认核对端点**都必须被策略标记为本地，任一不满足即返回 `POLICY_DENIED`（要求换新 requestId 重新提交，重新走完整预检）；两者都为本地才放行。
- 写操作归属：`cancel` / `retry` 仅允许提交该编排的 callerId 执行（归属证据：幂等日志里已完成的提交记录 caller+projectId+workflowId）。`taskVisibility=project` 时同项目其他调用方的控制请求返回 `POLICY_DENIED`；`taskVisibility=caller` 时返回 `NOT_FOUND`。归属校验在 pending 恢复分支、fresh 分支、历史回执重放分支都执行；归属不通过时清掉本次 pending，同键重放不会洗成成功。

### 2.4 `apiarist_knowledge_query`

入参：`projectId`、`specId`、可选 `nodeIds`（须为 externalSpecs 节点子集）、可选 `maxBytes`（256 至策略 `knowledge.maxBytes`）。返回：

```json
{
  "projectId": "p1", "specId": "s1", "state": "current",
  "sentences": [{"id": "s1", "node": "n1", "aspect": "format", "value": "format",
                 "text": "接口必须返回 JSON", "limits": "仅限已授权项目", "kind": "fact"}],
  "gaps": ["n1"], "truncated": false, "returnedBytes": 123
}
```

不返回 origins/proof/sources/hash/材料路径。`returnedBytes` 是**含该字段本身在内**的整个响应序列化体积，`maxBytes` 约束的也是整个响应（不是句子数组）。

### 2.5 `apiarist_knowledge_propose`

入参：`requestId`（1–128 字符）、`projectId`、`specId`、`title`（≤200 字符）、`body`（≤策略 `maxProposeBytes`，默认 16384）、可选 `snapshotId`（省略时取**本项目**最新快照）。返回 `candidateId, status, requiresReview, note`；同 requestId 重放返回同候选，不同 body 冲突。绝不会修改发布、快照或裁决。

掉电恢复**不经过 `knowledge/pending/list`**（该查询 SQL 带 `status != 'finalized'` 过滤，候选定稿后就查不到）：恢复按 provenance（`source == "external-agent"` + `callerId` + `requestId` + 标题 + 正文）读取本项目该需求下相关快照的全部卡片（`knowledge/snapshot/list` + `knowledge/snapshot/get`，后者返回快照下所有状态的卡）；显式传了 `snapshotId` 时只查该快照。候选被本地用户裁定为 `finalized`/`conflict`/`unknown` 后同样能找回，不会重复建卡；`requiresReview` 按实际状态给出（已非 `draft` 即 `false`）。匹配到 **0 张**按未建卡重来，**恰好 1 张**恢复回执，**多张**返回 `CONFLICT` 要求人工核对（不静默取第一张）。建卡 RPC 若结果未知（连接断/超时，`KERNEL_UNAVAILABLE`/`KERNEL_ERROR`），pending 记录会保留供下次同键重放恢复，而不是直接放弃。同一 requestId 的提交/恢复全过程持有操作系统文件锁（见 §3），并发请求只会等待，不会互相删除 pending 或重复建卡。局限：内核没有单卡删除/归档接口；若候选随项目数据被整体清除，恢复查不到且超过陈旧期后会重新建卡（无法与「从未建卡」区分）；若项目/需求/快照本身已不可写，则提交会先因快照不存在返回 `NOT_FOUND`，不会「重建」。

## 3. 与内核契约的关系

适配层只调用既有 RPC：`project/list`、`_apiarist/model/list`、`orchestration/roles/get`、`orchestration/scope/{create,list,pause,resume,stop}`、`orchestration/task/{create,list,cancel,retry}`、`orchestration/event/list`、`knowledge/reader/get`、`knowledge/scope/{get,set}`、`knowledge/pending/list`（仅用于知识查询侧未决口径）、`knowledge/snapshot/list`、`knowledge/snapshot/get`、`knowledge/card/create`。不新增内核 SQLite schema；`Client::connect_endpoint(port, token)` 仅为客户端复用能力；`client::TransportError` 是客户端内部的结构化错误类型，不改变线协议。

> 面向本地运维的内核 RPC `_apiarist/config/reload`（ADR 0040 D3）不开放给外部 Agent 适配层：热重载 `apiarist.toml` 的模型端点/目录/并发规则/`default_model`/显式覆盖，并在同一响应中返回对账摘要与告警；`mcp`、`browser`、`compactThresholdPct` 仍需重启生效。

**提交恢复语义**：同一 requestId 从登记到执行/恢复结束全程持有 `<sha256(key)>.lock` 的操作系统独占文件锁（`std::fs::File::try_lock`）。锁随进程退出由操作系统自动释放：原持有者存活（即使某次 RPC 慢于 15 秒）时，并发同键请求拿不到锁，只能等待并返回 `IDEMPOTENCY_IN_PROGRESS`，不会停止其正在建造的编排，也不存在「租约过期互相抢占」或「迟到释放误删占位」问题。拿到该键的操作系统独占锁即证明原持有者已退出，立即进入恢复判定（不再按记录新旧等待 15 秒）：先重读记录（原持有者可能已完成），再按 `scopeId` 或名称后缀 ` [ext:<tag>]` 找存活编排；任务数与提交时的期望一致才算已受理，缺少期望任务数的历史记录只能在任务非空时接受并带 `recoveredWithoutExpectedTasks:true`。**残缺编排（任务数不足）只有 `scope/stop` 明确成功才允许重来**；stop 失败时保留 pending 并返回错误，等下次重放再试。`scope/create` 或逐条建任务返回 `KERNEL_UNAVAILABLE`/`KERNEL_ERROR` 且 `scopeId` 未落日志时保留 pending（内核可能已创建部分对象），靠名称后缀找回；只有参数/策略/模型等明确拒绝才放弃 pending。正常提交路径与恢复路径都校验实际任务数，不足时不以 `accepted:true` 返回。知识路径在 pause、读目录、读指纹、写授权、每个任务创建、resume 成功后都刷新 pending 并写 `phase`（`paused_for_grant`/`tasks_created`/`running`）；自动 `resume` 只发生在「知识路径且 `phase == paused_for_grant`」的确定内部暂停上——`tasks_created` 之后 resume 是否已执行成功无法从日志区分，此时发现 paused 可能是用户主动暂停，保留暂停不自动恢复。恢复回执与原回执同形：带 `localOnly`，提交时带了 `knowledgeRef` 也会带回来。日志写入先写临时文件并 `sync_all` 落盘，再 `rename` 替换（Windows 短暂占用时短重试），避免半截文件；Windows 故障注入实测：目标记录被外部进程以独占共享模式占用时，保存失败会返回权限错误、清理本轮临时文件并保持旧记录完整；持有 `.lock` 的进程被强制终止后，操作系统自动释放锁，同键请求可立即重领恢复。掉电/磁盘持久性不在本契约保证范围；日志目录读取仍为每次扫描，无跨调用索引缓存。**活跃编排上限**：`maxOpenWorkflowsPerProject` 的「列活跃数 → 创建 scope」现在包在一把项目级操作系统独占锁（`admission` 键，短暂等待重试）中，锁文件位于本机当前用户的临时目录 `apiarist-agent-service-locks/`：同一台机器、同一 OS 用户下的多个服务实例/进程即使 `journalDir` 不同也会串行通过预检与创建，后到者复查时能看到先到者已创建的 scope 并返回 `CONFLICT`。局限：不同机器或不同 OS 用户之间无法靠该锁互斥（内核 scope/create 仍非事务、无容量预留）；等待超过约 2 秒返回 `CONFLICT`（`retryable=true`）。

**内核 `orchestration/scope/create` 响应计数（2026-12-19）**：创建 scope、逐条建任务与补记事件后，内核重新读取该 scope 再返回，`scope.task_total`/`task_running`/`task_terminal` 反映落库后的真实计数（不再固定为创建前的 0）；scope 与任务创建仍非事务，中途部分失败需由调用方按既有恢复语义处理。真实 Store SQLite 触发器令第二个任务插入失败的故障注入已验证：适配层保留 pending（`scopeId=null`），同键重放先 `stop` 仅含 1 个任务的残骸再重建完整工作流。
