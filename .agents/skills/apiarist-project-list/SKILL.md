---
name: apiarist-project-list
description: 列出外部 Agent 在 apiarist 中被策略授权的项目（id/名称/状态等公开字段）。当需要调用 apiarist_project_list、选择 projectId、确认某个项目是否接入 apiarist 授权范围，或排查 NOT_FOUND / 项目不可见时按需加载；不用于查询模型、提交任务或读取项目本地路径。
---

# apiarist_project_list · 已授权项目发现

> 工具名：`apiarist_project_list`；始终可用。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 何时用

- 需要获取可提交/可查询的 `projectId`。
- 用户只给了项目名称，需要在授权列表中确认对应 id；找不到时不要猜测 id 或跨项目探测。
- 确认 `apiarist_capabilities` 中的策略范围在本工具返回结果中的体现。

## 调用

- 入参：`{}`（无字段）。
- CLI：
  ```powershell
  apiarist agent call apiarist_project_list --json "{}" --config <仓库外策略.toml>
  ```
- MCP：调用工具 `apiarist_project_list`。

## 返回与边界

- 返回 `projects[]` 与 `activeProjectId`：项目项字段为 `projectId`、`name`、`status`、`industry`、`industryRev`；`activeProjectId` 仅当活跃项目在授权白名单内时返回，否则为 `null`。不包含本地路径、配置或 token。
- 只返回策略 `allowedProjects` 白名单内项目；`allowedProjects` 为空等于全部拒绝。返回空列表时不要假设项目不存在，应告知本地用户检查策略授权。
- 拿到 `projectId` 后，把它传给 `apiarist_task_submit`、`apiarist_task_status`、`apiarist_events` 等工具；不要缓存后挪用到未授权项目。
- 其他工具对白名单外项目返回 `NOT_FOUND`（不泄露项目是否存在），不要据此反复重试或探测。

## 错误处理

- `SERVICE_INIT` / `KERNEL_UNAVAILABLE`：服务或内核不可用，不要循环重试，提示本地用户先启动内核并核对策略。
- `CONFIG_ERROR`（仅 CLI）：策略文件无法读取或校验失败，请本地用户修复。
- 本工具无写参数；若返回 `INVALID_ARGUMENT`，检查是否误传了未知字段（如项目名参数）。

## 下一步

- 选择模型：加载 [apiarist-models](../apiarist-models/SKILL.md)。
- 提交任务：加载 [apiarist-task-submit](../apiarist-task-submit/SKILL.md)。
- 跟踪任务：加载 [apiarist-task-status](../apiarist-task-status/SKILL.md) 或 [apiarist-events](../apiarist-events/SKILL.md)。

## 参考

- [对外 Agent 服务契约](../../../docs/design/agent-service-contract.md)
- [外部 Agent 使用说明 §2](../../../docs/design/agent-service-usage.md)
- [交付策略示例](../../../docs/examples/agent-service.toml)