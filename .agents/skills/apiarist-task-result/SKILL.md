---
name: apiarist-task-result
description: 使用 apiarist_task_result 读取 apiarist 任务终态后的声明、证据与产物，并正确处理 terminal=false 与截断/省略标记。当需要调用 apiarist_task_result、按 workflowId 或 taskId 取结果、看到 truncated / results.omitted / note 或判断结果是否完整时按需加载；不用于轮询状态或读取事件流。
---

# apiarist_task_result · 获取终态结果与证据

> 工具名：`apiarist_task_result`；始终可用。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 调用

必填：`projectId`；并且 `taskId` 或 `workflowId` 至少提供一个（`anyOf`）。

```powershell
apiarist agent call apiarist_task_result --json '{"projectId":"<pid>","taskId":"<task-id>"}' --config <策略.toml>
```

MCP：调用工具 `apiarist_task_result`。

## 返回与截断语义

- 未终态返回 `terminal=false`；先用 [apiarist-task-status](../apiarist-task-status/SKILL.md) / [apiarist-events](../apiarist-events/SKILL.md) 等待终态，不要靠反复调用本工具当轮询。
- 终态后读取声明（`claim`）、证据（`evidence`）与产物（`artifacts`）；返回还含 `taskId`、`workflowId`、`title`、`status`、`outcome`、`verified`、`epoch`、`verdict`、`workflowStatus`、`workflowTerminal` 等（按查询范围出现）。`verified=true` 只说明模型核对通过，不代表内容正确或动作成功；必须回读实际文件、差异与证据。
- 结果大小上限由策略 `policy.maxResultBytes` 控制（默认 200000 字节），按**整个响应对象**序列化体积判定。
- 按 `workflowId` 查询时该上限是整体预算：装不下时可能返回 `results: {omitted: true, count}` 与 `truncated=true`；单任务降级顺序为 `artifacts → evidence → claim → verdict → title → note`，并标记 `truncated=true`。最小兜底仍保留 `taskId`、`workflowId`、`status`、`terminal`、`verified`、`waitingFor`、`workflowStatus`、`workflowTerminal`、`truncated` 等关键状态字段。
- 看到 `truncated=true`、`results` 中 `omitted: true`、`note` 或缺失字段：**不要臆测未返回内容**；改查 `taskId` 单任务获取更细结果，仍不完整则如实向用户报告缺口。
- `note` 可能是截断/降级说明，不是新证据；不要把它当结论引用。

## 示例

```json
{
  "projectId": "<pid>",
  "workflowId": "<scope-id>"
}
```

单任务更完整：

```json
{
  "projectId": "<pid>",
  "taskId": "<task-id>"
}
```

## 错误处理

- `NOT_FOUND`：项目/任务/工作流不可见或不存在；不要跨项目探测。
- `INVALID_ARGUMENT`：缺少 `projectId`，或 `taskId`/`workflowId` 均缺失，或未知字段；修正请求。
- `KERNEL_UNAVAILABLE`：内核不可用；检查内核后重试一次，不循环。
- `KERNEL_ERROR`：不循环重试；读 message 与本地内核日志。

## 下一步

- 需要按增量事件核对过程：[apiarist-events](../apiarist-events/SKILL.md)。
- 需要取消/重试：[apiarist-task-control](../apiarist-task-control/SKILL.md)。
- 需要把结论沉淀为知识候选：[apiarist-knowledge-propose](../apiarist-knowledge-propose/SKILL.md)。

## 参考

- [对外 Agent 服务契约 §2.2](../../../docs/design/agent-service-contract.md)
- [外部 Agent 使用说明](../../../docs/design/agent-service-usage.md)