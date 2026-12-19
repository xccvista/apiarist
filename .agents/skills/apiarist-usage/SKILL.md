---
name: apiarist-usage
description: 外部 Agent 通过 apiarist 的本地 MCP 工具或 CLI JSON 使用 apiarist 的项目、模型、任务编排与知识能力。当要调用 apiarist_capabilities / apiarist_task_submit / apiarist_task_status / apiarist_events / apiarist_task_result / apiarist_task_control / apiarist_knowledge_query / apiarist_knowledge_propose，或排查 POLICY_DENIED / MODEL_NOT_LOCAL / IDEMPOTENCY_IN_PROGRESS / 事件游标 / 人工等待时按需加载；不用于修改 apiarist 仓库本身（仓内开发看 AGENTS.md 与对应 skill），不用于远端大模型的一般问答。
---

# apiarist 外部调用守则

> 适用：外部 Agent 通过**本地 MCP 或 CLI JSON** 使用 apiarist。
> 权威依据：[使用说明](../../../docs/design/agent-service-usage.md)、
> [契约](../../../docs/design/agent-service-contract.md)、
> [MCP 接入](../../../docs/design/agent-service-mcp.md)、
> [ADR 0032](../../../docs/decisions/0032-external-agent-service.md)。

## 专项 skill 索引

每个对外工具都有独立专项 skill，按当前任务加载；所有 skill 共用本页的入口、信封与安全红线：

| 功能 | 专项 skill |
|---|---|
| 服务能力、策略与工具清单 | [apiarist-capabilities](../apiarist-capabilities/SKILL.md) |
| 已授权项目列表 | [apiarist-project-list](../apiarist-project-list/SKILL.md) |
| 可见模型与本地端点 | [apiarist-models](../apiarist-models/SKILL.md) |
| 提交任务编排 | [apiarist-task-submit](../apiarist-task-submit/SKILL.md) |
| 查询任务/工作流状态 | [apiarist-task-status](../apiarist-task-status/SKILL.md) |
| 读取终态结果 | [apiarist-task-result](../apiarist-task-result/SKILL.md) |
| 增量事件与游标 | [apiarist-events](../apiarist-events/SKILL.md) |
| 取消与重试 | [apiarist-task-control](../apiarist-task-control/SKILL.md) |
| 查询知识投影 | [apiarist-knowledge-query](../apiarist-knowledge-query/SKILL.md) |
| 提交知识候选 | [apiarist-knowledge-propose](../apiarist-knowledge-propose/SKILL.md) |

## 0. 什么时候用 / 不用

**用**：需要查看 apiarist 的授权项目/模型、提交并跟踪本地工作流、读取任务结果或事件、取消/重试任务、查询授权知识投影或提交知识候选。

**不用**：修改 apiarist 仓库的 Rust/GPUI/文档与测试（读仓内 `AGENTS.md` 和对应开发 skill）；需要任意内核 RPC 透传或直接读内核 token/数据库（服务不提供，且不要尝试）。

## 1. 接入前提

- 内核必须已运行：`apiarist serve` 或桌面版内置内核；不要手工读取/传递 `endpoint.json` 或内核 token。
- 策略文件位于**仓库外**，由本地用户维护；默认拒绝，写能力与知识能力须显式开启。不要伪造 `callerId`、改策略或绕过 `allowedProjects`。
- 两条入口共用同一套工具与 JSON 信封：
  - **MCP stdio**：`apiarist mcp serve --config <仓库外策略.toml>`（stdio 只输出 MCP 帧，日志走 stderr）。
  - **CLI JSON**：`apiarist agent tools --config <策略.toml>` 查允许工具与 schema；`apiarist agent call <工具> --json '<JSON>' --config <策略.toml>` 调用，`--json -` 从 stdin 读；成功退出码 0，工具/参数/配置错误退出码 2，stdout 始终是单个 JSON 信封。
- MCP 客户端按 `command/args/env` 配置（Trae / Claude Code / Cursor 等相同）：
  ```json
  {
    "mcpServers": {
      "apiarist": {
        "command": "apiarist",
        "args": ["mcp", "serve", "--config", "<仓库外策略.toml>"],
        "env": { "APIARIST_DATA_DIR": "<与内核一致的数据目录>" }
      }
    }
  }
  ```
  策略修改后必须重启 MCP 进程（工具清单启动时固定）。每次工具调用独立连内核，事件长等待不阻塞其他工具。

## 2. 标准闭环（每次照做）

1. **发现**：先调 `apiarist_capabilities`，再按需调 `apiarist_project_list`、`apiarist_models`。确认 `callerId`、已开启能力、项目白名单、策略上限、`localOnlyReady`、可引用知识授权名与模型端点。不要请求或泄露 token、绝对路径、base URL。
2. **提交**：`apiarist_task_submit` 必须带调用方生成的稳定 `requestId`；同一业务意图重试时复用**同一 requestId 与完全相同请求体**。`accepted=true` 只表示受理，不是完成。
   - 若目标是本机本地模型（`qwen3.8-27b` / `qwen4-35b-a3b-iq8r`），先加载 [apiarist-local-model-delegation](../apiarist-local-model-delegation/SKILL.md)：先做难度识别与 G1–G7 粒度闸门，并把 DAG 按同一级分层为波次；**同一波次所有 LLM 卡显式同一模型**，波次内可并发（`concurrency` ≤ min(8, 本波任务数, 5, 策略 `maxConcurrency`)；单层并行可用 `fanout`，线性链用 `pipeline`，多层用 `custom` + 显式 `deps`）；**两个本地模型不能在同一波次混用或同时派发**，换模型放到下一层并用 deps barrier 放行。
3. **跟踪**：用 `apiarist_task_status`（按 `projectId` + `workflowId`/`taskId`）或 `apiarist_events`（`afterSeq` 游标 + 有界 `waitSeconds`）。
   - 只有 `terminal=true` 且 `verified=true` 才代表完成并通过语义核对；`verified=true` 也不代表内容一定正确。
   - 出现 `waitingFor`（`approval` / `human_input` / `local_resume`）时**立即停止轮询并转告本地用户**，不要重试或自行批准。
   - `apiarist_task_status` 只有传 `workflowId` 才返回 `workflowStatus` / `workflowTerminal`；只传 `taskId` 不查编排摘要。
4. **取结果**：终态后调 `apiarist_task_result`（`projectId` + `workflowId` 或 `taskId`）；未终态返回 `terminal=false`。结果可能被 `policy.maxResultBytes` 截断：看到 `truncated=true`、`results` 中 `omitted: true` 或 `note` 时不要臆测未返回内容，改查单任务/少量任务或向用户报告不完整。
5. **控制**：`apiarist_task_control` 传 `requestId`、`projectId`、`taskId`、`action`（`cancel` | `retry`）。仅 `failed`/`cancelled` 可重试；取消成功判据是任务状态为 `cancelled`/`stopped`；取消已终态返回 `TASK_TERMINAL`，不要重复调用或盲目重试。回执含 `taskId`/`action`/`status`/`epoch`/`recovered`。
6. **知识**：查询用 `apiarist_knowledge_query`；要模型带知识执行时只能用策略登记的 `knowledgeRef`；外部结论只能通过 `apiarist_knowledge_propose` 创建草稿，由本地用户裁定发布，不能声称已发布。
7. **收尾**：向用户汇报 `workflowId`/`taskId`、终态、是否 `verified`、结果摘要与截断/等待/错误情况；不要只说「已提交」。

## 3. 十个工具速查

所有工具拒绝未知字段（`additionalProperties: false`），可选字段传 `null` 等同省略；空串/空白串、越界值会返回 `INVALID_ARGUMENT`。

| 工具 | 能力开关 | 用途与硬约束 |
|---|---|---|
| `apiarist_capabilities` | 始终 | 返回 `callerId`/`service`、`policy.allowedProjects`、`policy.capabilities`、`policy.limits`、`tools`、`knowledgeRefs`、`notes`；不含 token/路径/密钥，也不含 `knowledge.maxBytes`/`taskVisibility` |
| `apiarist_project_list` | 始终 | 白名单内项目 `projects[]`（`projectId`/`name`/`status`/`industry`/`industryRev`）与 `activeProjectId`（不在白名单时为 null） |
| `apiarist_models` | 始终 | `endpoints[]`（`endpointId`/`name`/`models`/`isDefault`/`local`）、`defaultEndpointId`、`localOnlyReady`（仅默认端点本地）、`filtered` |
| `apiarist_task_submit` | `allowTaskSubmit` | 幂等提交工作流；回执不等于完成；`tasks` 1–5 项且不超过 `maxTasksPerWorkflow`（默认 3）；`localOnly` 要求任务解析模型与默认核对端点都在本地 |
| `apiarist_task_status` | 始终 | 查 `allTerminal` 与任务字段（`taskId`/`status`/`verdict`/`verified`/`terminal`/`epoch`/`model`/`role`/`updatedAt` 等）、`waitingFor`；不含大段产物 |
| `apiarist_task_result` | 始终 | 取 claim/evidence/artifacts 及状态字段；受 `maxResultBytes` 整体预算截断 |
| `apiarist_events` | 始终 | 按 seq 增量读事件，`limit` 1–200、`waitSeconds` 0–60 且不得超过策略 `maxEventWaitSeconds`（默认 30，超过返回 `INVALID_ARGUMENT`） |
| `apiarist_task_control` | `allowTaskControl` | `cancel` / `retry`，带 `requestId` 幂等，回执含 `status`/`epoch`/`recovered` |
| `apiarist_knowledge_query` | `allowKnowledgeQuery` | 只读 `externalSpecs` 允许节点的当前已发布投影，返回含 `nodes`/`sentences`/`gaps`/`maxBytes`，受字节上限裁剪 |
| `apiarist_knowledge_propose` | `allowKnowledgePropose` | 只建 `draft` 候选卡，返回 `candidateId`/`snapshotId`/`status`/`requiresReview`/`note`，等本地用户裁定 |

### `apiarist_task_submit` 关键字段

必填：`requestId`（1–128 字符）、`projectId`、`title`（1–200 字符）、`tasks`（每项至少 `title`）。

常用可选字段：`description`（≤20000 字符）、`kind`（`llm`/`command`/`human`，默认 `llm`）、`model`、`role`、`deps`（**0 起的数组下标**，不能自依赖/越界/成环）、`mode`（`fanout`/`pipeline`/`copilot`/`custom`，默认 `fanout`）、`joinSemantics`（`all`/`any`/`quorum`）、`concurrency`（默认 1，受策略上限约束）、`isolation`（`none`/`worktree`）、`knowledgeRef`、`localOnly`、`budgetMs`（1000–600000）。

最小示例：
```json
{
  "requestId": "req-readonly-001",
  "projectId": "<已授权项目 id>",
  "title": "接口一致性只读分析",
  "localOnly": true,
  "tasks": [{ "title": "分析模块 A 接口" }]
}
```

注意：
- `command` / `human` / `worktree` 默认关闭，需策略明确开放；不要假设可用。
- 只读分析优先 `localOnly: true`（或遵守策略 `requireLocalOnly`）：解析链为 `tasks[].model → 角色绑定 → 默认端点首模型`（外部服务无父会话一级），预检要求每个 `llm` 解析模型与默认核对端点都在 `models.localEndpoints`，`command`/`human` 显式模型/角色绑定也纳入；不满足返回 `MODEL_NOT_LOCAL`，不要绕过。
- `knowledgeRef` v1 仅支持全部 `llm` 任务、无 `deps`、`mode` 为 `fanout`/`copilot`、同模型同端点；带知识任务需端点的 `context_window` 足够（不足会在内核失败，不会截断知识或回退云端）。

## 4. 事件、幂等与错误处理

**事件游标**（`apiarist_events`）返回 `projectId`、`events`、`cursor`、`hasMore`、`payloadsOmitted`、`resyncRequired`：
- 交付语义是「连续前缀」：`cursor` 只推进到实际返回的最后一条；`hasMore=true` 时按 `cursor` 继续拉，不要跳号。
- 顶层 `payloadsOmitted=true` 表示部分事件 payload 被省略；单条事件可另带 `payloadOmitted: true`、`truncated: true`。不要臆测被省略内容。
- `resyncRequired=true` 是保守信号：探测最新 5001 条且内核实返满 5001、首条晚于 `afterSeq + 1` 才置 true（恰好 5000 条完整历史不误报）；表示 `afterSeq` 之后可能有事件落在窗口外，空结果不等于「没有事件」。窗口外历史不可达。
- `waitSeconds` 超过策略 `maxEventWaitSeconds` 时返回 `INVALID_ARGUMENT`，不会被静默截断到上限。
- 事件列表是项目最新窗口再过滤；高频项目里更早的目标事件可能落在窗口外。

**信封**：成功 `{"ok":true,"result":{...}}`；失败 `{"ok":false,"error":{"code":"...","message":"中文说明","retryable":true|false}}`。MCP 失败时 `isError=true` 但连接不断，不要因此断开或重启服务。

| 情况 | 处理 |
|---|---|
| `retryable=true`（如 `IDEMPOTENCY_IN_PROGRESS`、`KERNEL_UNAVAILABLE`） | 退避后用**同 requestId**重试；`IDEMPOTENCY_IN_PROGRESS` 不要换新键并发抢跑 |
| `CONFLICT`（同 requestId 异请求体） | 生成**新 requestId** 重新提交；不要修改旧请求体复用旧键 |
| `CONFLICT`（活跃编排数达 `maxOpenWorkflowsPerProject` 上限） | 等待既有工作流结束或向用户报告，不要刷请求 |
| `CONFLICT`（项目准入锁被其它创建请求占用，约 2 秒超时，`retryable=true`） | 按 message 退避后用**新 requestId** 重新提交，不要并发抢跑 |
| `POLICY_DENIED` / `INVALID_ARGUMENT` | 不重试；按策略/message 修正请求或转告本地用户，不要伪造权限字段 |
| `MODEL_NOT_LOCAL` / `MODEL_NOT_FOUND` | 不绕过；换符合策略的本地模型/端点，或报告用户调整配置后重新提交（旧请求未产生任务） |
| `TASK_TERMINAL` / `TASK_NOT_RETRYABLE` | 不重试；按当前状态汇报 |
| `KNOWLEDGE_UNAVAILABLE` | 重新查询当前投影或让业务方更新发布/grant，不伪造节点 |
| `KERNEL_ERROR` | 不循环重试；不证明无副作用，保留原 requestId 同请求体重放核对；读 message 与本地内核日志定位，必要时报告用户 |
| `KERNEL_UNAVAILABLE` | 提交/控制可能已受理：保留原 requestId 退避重试，不要换新键并发重复提交 |
| `NOT_FOUND` | 项目/任务/工作流或权限不可见；不要推断其存在或跨项目探测 |

## 5. 知识能力边界

- `apiarist_knowledge_query`：入参 `projectId`、`specId`，可选 `nodeIds`（必须是策略授权节点子集）与 `maxBytes`（≥256 且不超过策略上限）。只返回 `projectId`、`specId`、`state`、`nodes[]`（`id`/`title`）、`sentences`、`gaps`、`maxBytes`、`truncated`、`returnedBytes`，不含 origins/proof/sources/hash/路径；`state` 非 `current` 时列表为空，不代表节点没有知识。
- `apiarist_knowledge_propose`：入参 `requestId`、`projectId`、`specId`、`title`、`body`，可选 `snapshotId`。只建草稿候选；返回 `projectId`、`specId`、`snapshotId`、`candidateId`、`status`、`requiresReview`（仅 `status == draft` 为 true）、`note`；同 requestId 同体重放返回同候选，不同 body 返回 `CONFLICT`。`requiresReview=false` 只表示卡已非草稿，不代表已发布。不能修改已发布结论/快照/裁决。
- `knowledgeRef` 任务提交需操作员在策略中登记 grant；撤回发布后旧句不再进入查询和后续授权。

## 6. 安全红线

- 默认拒绝是产品设计：策略开关与 `allowedProjects` 是权限边界；需要额外能力时请本地用户修改策略并重启服务，不要尝试绕过、伪造参数或直连内核 RPC。
- `localOnly` 是适配层模型/端点预检（llm 解析模型与默认核对端点、command/human 显式模型/角色绑定核对模型都须在 `localEndpoints`），不是 OS 或网络隔离；不能把它当作数据不会离开本机的绝对保证。
- `taskVisibility=project` 时同项目编排互相可见；`caller` 模式按 callerId 与幂等日志判定归属，跨归属返回 `NOT_FOUND`。不要依赖或探测未授权资源。
- 不要向工具结果、日志或汇报中写入 token、密钥、内核路径；不要把 MCP stdout 当日志输出。
- 任务通过模型核对不代表内容正确，审批通过也不代表动作成功；需要人工介入时停下交给本地用户。

## 7. 参考文档

- [外部 Agent 使用说明](../../../docs/design/agent-service-usage.md)
- [对外 Agent 服务契约（10 工具 / 信封 / 错误码）](../../../docs/design/agent-service-contract.md)
- [MCP stdio 接入说明](../../../docs/design/agent-service-mcp.md)
- [Agent 服务架构与安全边界](../../../docs/design/agent-service-architecture.md)
- [交接包与快速启动](../../../docs/handoff/agent-service/README.md)
- [外部 Agent 系统提示模板](../../../docs/handoff/agent-service/external-agent-prompt.md)
- [集成指南与 manifest](../../../docs/integration/README.md)
- [本地模型委派与 DAG 波次并发](../apiarist-local-model-delegation/SKILL.md)