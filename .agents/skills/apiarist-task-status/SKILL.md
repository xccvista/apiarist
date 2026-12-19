---
name: apiarist-task-status
description: 使用 apiarist_task_status 查询工作流或单任务的终态、verified、verdict、epoch、模型与人工等待状态。当需要调用 apiarist_task_status、判断任务是否完成、轮询状态、处理 waitingFor 人工介入或查看失败原因时按需加载；不用于读取大段结果/产物（用 apiarist-task-result）或拉取事件流（用 apiarist-events）。
---

# apiarist_task_status · 任务与工作流状态

> 工具名：`apiarist_task_status`；始终可用。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 调用

必填：`projectId`；并且 `workflowId`（编排 scope id）或 `taskId` 至少提供一个（`anyOf`）。

```powershell
apiarist agent call apiarist_task_status --json '{"projectId":"<pid>","workflowId":"<scope-id>"}' --config <策略.toml>
```

MCP：调用工具 `apiarist_task_status`。

## 返回与语义

- 返回 `workflowId`（仅传 `taskId` 时可为 null）、`allTerminal`、`tasks[]`；每个任务含 `taskId`、`workflowId`、`title`、`kind`、`status`、`verdict`、`verified`、`terminal`、`epoch`、`model`、`role`、`updatedAt`。
- **只有传 `workflowId`** 才附带 `workflowStatus`、`workflowTerminal`；仅传 `taskId` 不查编排摘要。要看整个工作流必须传 `workflowId`。
- `terminal=true` 且 `verified=true` 才表示任务完成并通过语义核对；`verified=true` 不代表内容一定正确，仍需回读产物/证据。
- 非终态且需要本地人工介入时额外返回 `waitingFor` 与提示语：`awaiting` 映射为 `approval`，`awaiting_input` 映射为 `human_input`，`paused` 映射为 `local_resume`；出现后**立即停止轮询并转告本地用户**，不要重试、不要自行批准或继续等待。
- 本工具不含大段产物；需要声明/证据/产物时改用 [apiarist-task-result](../apiarist-task-result/SKILL.md)。
- 需要等待变化不要高频轮询 `task_status`（它没有 waitSeconds）；用 [apiarist-events](../apiarist-events/SKILL.md) 的 `waitSeconds` 做有界等待后再查状态，或用合理退避。

## 状态判断

- 终态集合与 `verified/failed/cancelled/skipped` 以返回字段为准；不要用中文文案猜测状态。
- `epoch` 在重试后递增；以最新 `epoch` 的状态为准，旧代次的迟到消息不覆盖新状态。
- 记录已见 `taskId`/`workflowId`；轮询结果与提交回执不一致时向用户说明，不自行认领同名工作流。

## 错误处理

- `NOT_FOUND`：项目/任务/工作流不可见或不存在（`taskVisibility=caller` 时非本 caller 提交的编排也返回此码）；不要跨项目探测或猜测 id。
- `INVALID_ARGUMENT`：缺少 `projectId`，或 `workflowId`/`taskId` 都未提供，或传了未知字段；修正请求，不重试。
- `KERNEL_UNAVAILABLE`：内核不可用；不要循环重试，检查内核是否运行后重试一次。
- `KERNEL_ERROR`：不循环重试；读 message 与本地内核日志。

## 下一步

- 终态后取结果：[apiarist-task-result](../apiarist-task-result/SKILL.md)。
- 增量事件与长等待：[apiarist-events](../apiarist-events/SKILL.md)。
- 取消或重试：[apiarist-task-control](../apiarist-task-control/SKILL.md)。

## 参考

- [对外 Agent 服务契约 §2.2](../../../docs/design/agent-service-contract.md)
- [外部 Agent 使用说明](../../../docs/design/agent-service-usage.md)