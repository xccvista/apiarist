---
name: apiarist-task-submit
description: 通过 apiarist_task_submit 向 apiarist 幂等提交一组子任务/工作流。当需要调用 apiarist_task_submit、设计 tasks/deps/mode/concurrency/localOnly/knowledgeRef、处理 accepted 回执、requestId 重放、CONFLICT 或 MODEL_NOT_LOCAL 时按需加载；本地模型单模型波次派发还须加载 apiarist-local-model-delegation；不用于查询状态、取结果或控制任务。
---

# apiarist_task_submit · 幂等提交任务编排

> 工具名：`apiarist_task_submit`；需策略开启 `allowTaskSubmit`。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 提交前检查

1. 先调 `apiarist_capabilities`（能力开关与上限）→ `apiarist_project_list`（合法 `projectId`）→ `apiarist_models`（模型端点与 `localOnlyReady`）。
2. 每次新业务意图生成稳定 `requestId`（1–128 字符）；同一意图重试必须复用**同一 requestId 与完全相同请求体**。
3. 目标是本机本地模型（`qwen3.8-27b` / `qwen4-35b-a3b-iq8r`）时，先加载 [apiarist-local-model-delegation](../apiarist-local-model-delegation/SKILL.md)：先做难度识别与 G1–G7 粒度闸门，并按 **DAG 同一级=波次** 分层；同一波次所有 LLM 卡显式同一 `model`，波次内可并发（`concurrency` ≤ min(8, 本波任务数, 5, 策略 `maxConcurrency`)；单层并行可用 `fanout`，线性链用 `pipeline`，多层用 `custom` + 显式 `deps`）；**两个本地模型不得在同一波次混用或同时派发**，换模型必须放到下一层并用 deps barrier 串行放行。

## 入参

必填：`requestId`（1–128 字符）、`projectId`（白名单内）、`title`（1–200 字符）、`tasks`（1–5 项且不超过 `maxTasksPerWorkflow`，默认上限 3）。

可选：`mode`（`fanout` 默认 / `pipeline` / `copilot` / `custom`）、`joinSemantics`（`all` 默认 / `any` / `quorum`）、`concurrency`（1 至策略 `maxConcurrency`，默认 1）、`isolation`（`none` 默认 / `worktree`，需 `allowWorktreeIsolation`）、`knowledgeRef`、`localOnly`、`budgetMs`（1000–600000）。

`tasks[]` 每项：`title` 必填（≤200 字符）；可选 `description`（≤20000 字符）、`kind`（`llm` 默认 / `command` / `human`）、`model`、`role`、`command`（仅 `command`）、`deps`（**tasks 数组的 0 起下标**，不能自依赖、越界或成环）、`ask`（仅 `human`，嵌套白名单字段：`question`/`options`/`multi`/`default_choice`/`human_timeout_ms`/`branches`，分支模板仅 `title`/`kind`/`command`/`model`）。

约束：

- 所有工具拒绝未知字段；空串/空白串、越界值返回 `INVALID_ARGUMENT`。
- `command` / `human` / `worktree` 默认关闭，必须策略显式开放；不要假设可用。
- 模型解析链（外部 Agent 服务，ADR 0032）：`tasks[].model → 角色绑定（orch.roleBindings）→ 默认端点首模型`；没有父会话模型一级（内核 worker 才含父会话链，ADR 0022/0033）。解析结果会显式写回内核任务，避免内核静默回落。
- 只读分析优先 `localOnly: true`（或遵守策略 `requireLocalOnly`）：预检要求每个 `llm` 任务解析出的模型所在端点都在策略 `models.localEndpoints`，且**默认端点也在本地**；`command` / `human` 任务的显式模型或角色绑定核对模型同样纳入校验。任一不满足在创建 scope 前返回 `MODEL_NOT_LOCAL`；这是适配层预检，不是 OS/网络隔离，不要绕过。
- `knowledgeRef` v1 仅允许全部 `llm` 任务、无 `deps`、`mode` 仅 `fanout`/`copilot`、同模型同端点；知识任务要求端点 `context_window` 足够（例如 131072）。

## 最小示例

```json
{
  "requestId": "req-readonly-001",
  "projectId": "<已授权项目 id>",
  "title": "接口一致性只读分析",
  "localOnly": true,
  "tasks": [{ "title": "分析模块 A 接口" }]
}
```

线性依赖示例（第二项依赖第一项）：

```json
{
  "requestId": "req-pipeline-001",
  "projectId": "<已授权项目 id>",
  "title": "先分析再校对",
  "localOnly": true,
  "mode": "pipeline",
  "concurrency": 1,
  "tasks": [
    { "title": "分析模块 A 接口" },
    { "title": "校对分析结论", "deps": [0] }
  ]
}
```

CLI：`apiarist agent call apiarist_task_submit --json - --config <仓库外策略.toml>`（JSON 从 stdin 读取，便于避免 shell 引号问题）。

## 回执解读

- 返回 `accepted: true` 只表示**已受理**，不是完成。回执包含 `requestId`、`projectId`、`workflowId`、`state`、`accepted`、`recovered`、`localOnly`、`note` 与 `tasks[]`（`taskId`、`title`、`kind`、`status`、`model`）；`knowledgeRef` 仅在提交时携带才回显。
- 保存 `workflowId` 与各 `taskId`，进入跟踪：[apiarist-task-status](../apiarist-task-status/SKILL.md)、[apiarist-events](../apiarist-events/SKILL.md)，终态后 [apiarist-task-result](../apiarist-task-result/SKILL.md)。
- `recovered: true` 表示从幂等日志/内核恢复出的既有受理，不要再次提交同一意图。

## 错误与重试

| 情况 | 处理 |
|---|---|
| `CONFLICT`（同 requestId 异请求体） | 生成**新 requestId** 重新提交；不要修改旧请求体复用旧键 |
| `CONFLICT`（活跃编排数达 `maxOpenWorkflowsPerProject` 上限） | 等待既有工作流结束或向用户报告，不要刷请求 |
| `CONFLICT`（项目准入锁等待约 2 秒超时，`retryable=true`，message 提示用新 requestId 重试） | 按 message 退避后用**新 requestId** 重新提交，不要并发抢跑 |
| `IDEMPOTENCY_IN_PROGRESS` | `retryable=true`：退避后用**同 requestId 同请求体**重试，不要换新键并发抢跑 |
| `POLICY_DENIED` / `INVALID_ARGUMENT` | 不重试；按 message 修正请求或请本地用户调整策略/重启 MCP，不要伪造权限字段 |
| `MODEL_NOT_LOCAL` / `MODEL_NOT_FOUND` | 不绕过；改选符合策略的本地模型/端点或报告用户；失败提交不产生任务 |
| `KERNEL_ERROR` | 不能证明内核无副作用：不要换 requestId 重建，按原 requestId 同请求体重放核对恢复 |
| `KERNEL_UNAVAILABLE` | 可能已受理：保留 requestId 同请求体退避重试，由幂等服务恢复；不要换新键并发提交 |

## 参考

- [对外 Agent 服务契约 §2.1](../../../docs/design/agent-service-contract.md)
- [外部 Agent 使用说明 §2–§3](../../../docs/design/agent-service-usage.md)
- [策略示例](../../../docs/examples/agent-service.toml)
- [本地模型委派 skill](../apiarist-local-model-delegation/SKILL.md)