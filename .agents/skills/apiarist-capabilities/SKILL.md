---
name: apiarist-capabilities
description: 查询 apiarist 对外 Agent 服务的当前 callerId、已开启能力开关、策略上限、允许工具与被授权项目/知识授权名。当外部 Agent 首次连接 apiarist、需要调用 apiarist_capabilities、确认写权限或限流上限、判断某工具是否可用，或排查 POLICY_DENIED 前按需加载；不用于列出项目、查询模型或提交任务。
---

# apiarist_capabilities · 服务能力与策略发现

> 工具名：`apiarist_capabilities`；始终可用（无需能力开关）。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 何时用

- 首次连接 apiarist，或用户要求查看「你能用 apiarist 做什么」。
- 准备调用写工具（submit / control / knowledge propose）之前，确认开关是否开启。
- 需要知道策略上限（任务数、并发、结果大小、事件等待、候选大小等）或可引用的 `knowledgeRef` 授权名。

## 调用

- 入参：`{}`（无字段；传未知字段会返回 `INVALID_ARGUMENT`）。
- MCP：直接调用工具 `apiarist_capabilities`。
- CLI：
  ```powershell
  apiarist agent call apiarist_capabilities --json "{}" --config <仓库外策略.toml>
  ```
- 成功返回 `{"ok":true,"result":{...}}`；失败返回 `{"ok":false,"error":{"code","message","retryable"}}`。

## 读取要点

- `callerId` / `service`：本地策略固化的调用方身份（`service` 为 `apiarist-agent-service`）；不要伪造、修改或向用户索要 token。
- `policy.allowedProjects`：策略允许的项目白名单（为空即全部拒绝）。
- `policy.capabilities`：`read`、`taskSubmit`、`taskControl`、`commands`、`humanTasks`、`knowledgeQuery`、`knowledgePropose`、`worktreeIsolation`、`localOnlyRequired`；未开启的工具调用会 `POLICY_DENIED`。默认策略只开放发现与只读查询。
- `policy.limits`：`maxTasksPerWorkflow`、`maxConcurrency`、`maxOpenWorkflowsPerProject`、`maxEventWaitSeconds`、`maxResultBytes`、`maxProposeBytes`；以实际返回值为准，不假设更大额度。
- `tools`：当前允许的工具名数组；只调用其中出现的工具，不要猜参数或尝试绕过。
- `knowledgeRefs`：可引用的知识授权名；只有这里返回的名称才能用于 `task_submit.knowledgeRef`，不要自造。
- `notes`：服务提示；结果不含内核 token、base URL、密钥或本机路径，不要尝试向工具索要这些信息。
- 本工具**不返回** `knowledge.maxBytes` 或 `taskVisibility`：知识字节上限由查询运行时按策略校验（超限返回 `INVALID_ARGUMENT`），`taskVisibility` 的影响体现在查询是否返回 `NOT_FOUND`，不要从 capabilities 臆测这两个值。

## 下一步

- 看授权项目：加载 [apiarist-project-list](../apiarist-project-list/SKILL.md)。
- 看可用模型与 `localOnlyReady`：加载 [apiarist-models](../apiarist-models/SKILL.md)。
- 确认能力后按 [apiarist-usage](../apiarist-usage/SKILL.md) 的标准闭环调用对应专项 skill。

## 错误处理

- `SERVICE_INIT` / `KERNEL_UNAVAILABLE`：服务或内核未就绪；不要循环重试，提示本地用户先启动内核（`apiarist serve` 或桌面版）并检查策略配置。
- `CONFIG_ERROR`（仅 CLI）：策略文件无法读取或校验失败；请本地用户修复，不要自行修改策略或伪造字段。
- `POLICY_DENIED` / `INVALID_ARGUMENT`：不重试；按 message 修正能力范围或请求。

## 参考

- [对外 Agent 服务契约 §2](../../../docs/design/agent-service-contract.md)
- [外部 Agent 使用说明](../../../docs/design/agent-service-usage.md)
- [MCP stdio 接入](../../../docs/design/agent-service-mcp.md)