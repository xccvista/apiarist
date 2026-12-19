---
name: apiarist-events
description: 使用 apiarist_events 按 seq 游标增量读取 apiarist 编排事件，并用 afterSeq/cursor/waitSeconds 做有界长等待与断点续拉。当需要调用 apiarist_events、跟踪工作流进度、恢复事件游标、处理 hasMore / payloadsOmitted / resyncRequired 或避免漏事件时按需加载；不用于获取终态声明和产物（用 apiarist-task-result）。
---

# apiarist_events · 增量事件与游标续拉

> 工具名：`apiarist_events`；始终可用。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 调用

必填：`projectId`。可选：`workflowId`、`taskId`、`afterSeq`（≥0，默认 0）、`limit`（1–200，默认 50）、`waitSeconds`（0–60，默认 0）。`waitSeconds` 还不得超过策略 `maxEventWaitSeconds`（默认 30）；**超过上限返回 `INVALID_ARGUMENT`，不会被截断为策略上限**。

```powershell
apiarist agent call apiarist_events --json '{"projectId":"<pid>","workflowId":"<scope-id>","afterSeq":0,"limit":50,"waitSeconds":30}' --config <策略.toml>
```

MCP：调用工具 `apiarist_events`。长等待期间不会阻塞同一 MCP 会话的其他工具调用。

## 返回语义

返回 `projectId`、`events`、`cursor`、`hasMore`、`payloadsOmitted`、`resyncRequired`，按 seq 升序：

- **连续前缀交付**：从 `afterSeq` 之后最早可见事件开始装，装不下就停；`cursor` 只推进到**真正交付的最后一条**。下次把 `afterSeq` 设为上次 `cursor`，不要跳号或自行推算 seq。
- `hasMore=true`：还有未交付的匹配事件，立即用 `cursor` 继续拉取；不要以为一轮就取完。
- 顶层 `payloadsOmitted=true` 表示**部分事件 payload 被整体省略**；单条事件可另带 `payloadOmitted: true`、`truncated: true`（payload 过大被降级/截断）。不要臆测被省略内容，需要细节时结合 `task_status` / `task_result`。
- `resyncRequired=true` 是**保守信号**，不是精确缺口计数：仅当探测请求最新 5001 条、内核实返满 5001 条，且首条 seq 晚于 `afterSeq + 1` 时才置 true；恰好 5000 条完整历史不会触发。它表示 `afterSeq` 之后可能有事件落在窗口外，**不要以为空结果就是没有事件**；重新从合适游标同步或向用户报告历史缺口。
- **窗口边界**：内核先取项目最新窗口再按 `workflowId`/`taskId` 过滤；高频项目里目标工作流更早的事件可能已被窗口挤掉（过滤后 `events` 可能为空但 `resyncRequired=true`）。窗口外历史不可达，当前不提供跨窗口历史查询。
- `waitSeconds` 用于有界等待新事件，长任务用「游标 + 有界等待」循环，不要忙轮询或无限阻塞。

## 游标持久化

- 跨轮次/跨会话保存 `cursor`（或最后确认的 `afterSeq`）再续拉；重连/重启后从保存值继续，不要每轮从 0 重读并重复处理。
- 首次查询可从 `afterSeq: 0` 开始以获取当前可见窗口历史；若已知 `workflowId`，带上它以缩小结果。

## 错误处理

- `INVALID_ARGUMENT`：`afterSeq` 为负、`limit` 越界、`waitSeconds` 越界或超过策略 `maxEventWaitSeconds`、传未知字段；修正参数。
- `NOT_FOUND` / `POLICY_DENIED`：项目或工作流不可见/未授权；不要探测。
- `KERNEL_UNAVAILABLE`：检查内核后重试一次；`KERNEL_ERROR` 不循环重试，读 message 与日志。

## 下一步

- 状态快照：[apiarist-task-status](../apiarist-task-status/SKILL.md)。
- 终态结果：[apiarist-task-result](../apiarist-task-result/SKILL.md)。
- 控制任务：[apiarist-task-control](../apiarist-task-control/SKILL.md)。

## 参考

- [对外 Agent 服务契约 §2.2（连续前缀 / resyncRequired / 窗口边界）](../../../docs/design/agent-service-contract.md)
- [外部 Agent 使用说明](../../../docs/design/agent-service-usage.md)