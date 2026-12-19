---
name: apiarist-task-control
description: 使用 apiarist_task_control 对 apiarist 任务执行取消（cancel）或重试（retry），并处理 requestId 幂等、TASK_TERMINAL、TASK_NOT_RETRYABLE 与 localOnly 重新预检。当需要调用 apiarist_task_control、停止运行中的任务、重试失败/取消任务或排查控制错误时按需加载；不用于提交新任务或查询状态。
---

# apiarist_task_control · 取消与重试

> 工具名：`apiarist_task_control`；需策略开启 `allowTaskControl`。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 调用

必填：`requestId`（1–128 字符，幂等键）、`projectId`、`taskId`、`action`（`cancel` | `retry`）。

```powershell
apiarist agent call apiarist_task_control --json '{"requestId":"ctl-001","projectId":"<pid>","taskId":"<task-id>","action":"cancel"}' --config <策略.toml>
```

MCP：调用工具 `apiarist_task_control`。

## 行为与判据

- **cancel**：成功判据是任务状态为 `cancelled` / `stopped`（不是「任意终态」，任务自己跑完变成 `verified` 不算取消成功）。已终态任务取消返回 `TASK_TERMINAL`，不要重复调用。
- **retry**：仅 `failed` / `cancelled` 任务可重试，返回 `epoch` 递增后的任务；其他状态返回 `TASK_NOT_RETRYABLE`，不要盲重试。
- 两种动作成功回执字段：`taskId`、`action`、`status`、`epoch`、`recovered`；`cancel` 的成功回执状态为 `cancelled`，`recovered=true` 表示来自幂等日志/内核恢复的既有回执，不要再次执行。
- retry 是一次新的模型调用；提交期要求 `localOnly` 的编排（`localOnly:true` 或策略 `requireLocalOnly`）在 retry 前会重新做本地端点预检，端点被改成远端时返回 `MODEL_NOT_LOCAL` 且不发起重试。
- 原提交记录不可读且策略未强制本地时视为「约束未知」；解析到远端或默认核对端点非本地会返回 `POLICY_DENIED`，需按提示换新 `requestId` 重新提交，不要当作成功重试。
- 控制回执按当前策略复验归属；`taskVisibility=caller` 下非本 caller 提交的任务返回 `NOT_FOUND`。

## 幂等与错误

- 同一控制意图重试复用**同一 requestId 与完全相同请求体**；同键重放返回同一回执，不重复执行 RPC。
- 同 requestId 不同请求体返回 `CONFLICT`：生成新 `requestId`，不要修改旧请求体复用旧键。
- `IDEMPOTENCY_IN_PROGRESS`：`retryable=true`，退避后用同 requestId 重试。
- 失败的控制请求不会被重放洗成成功：`TASK_TERMINAL` / `TASK_NOT_RETRYABLE` 等业务拒绝同键重放仍返回同样错误码，不重试。
- `POLICY_DENIED` / `INVALID_ARGUMENT`：不重试；检查能力开关/权限或修正参数。
- `KERNEL_ERROR` / `KERNEL_UNAVAILABLE`：结果未知时保留 requestId 供同键重放复验，不要换新键重复操作。

## 下一步

- 重试后跟踪新 epoch：[apiarist-task-status](../apiarist-task-status/SKILL.md)、[apiarist-events](../apiarist-events/SKILL.md)。
- 取终态结果：[apiarist-task-result](../apiarist-task-result/SKILL.md)。

## 参考

- [对外 Agent 服务契约 §2.3](../../../docs/design/agent-service-contract.md)
- [外部 Agent 使用说明 §2](../../../docs/design/agent-service-usage.md)