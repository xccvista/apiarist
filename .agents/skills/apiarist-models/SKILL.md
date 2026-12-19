---
name: apiarist-models
description: 查看外部 Agent 在 apiarist 中可见的模型端点、模型名、默认端点、本地标记与 localOnlyReady。当需要调用 apiarist_models、选择提交任务的 model、确认是否可传 localOnly:true、判断 MODEL_NOT_LOCAL / MODEL_NOT_FOUND，或把任务派给本地模型前按需加载；不用于提交任务或检查服务真实连通性。
---

# apiarist_models · 可用模型与本地端点发现

> 工具名：`apiarist_models`；始终可用。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 何时用

- 提交 `apiarist_task_submit` 前，需要选 `model` 或确认 `localOnly: true` 是否可行。
- 收到 `MODEL_NOT_LOCAL` / `MODEL_NOT_FOUND` 后，核对可见端点与本地标记。
- 目标为本机本地模型（如 `qwen3.8-27b` / `qwen4-35b-a3b-iq8r`）时，先停在这里确认路由，再加载委派 skill。

## 调用

- 入参：`{}`（无字段）。
- CLI：
  ```powershell
  apiarist agent call apiarist_models --json "{}" --config <仓库外策略.toml>
  ```
- MCP：调用工具 `apiarist_models`。

## 读取要点

- 返回结构：`endpoints[]`（每项 `endpointId`、`name`、`models`、`isDefault`、`local`）、`defaultEndpointId`、`localOnlyReady`、`filtered`；不包含 base URL、密钥或内核 token。
- `local` 由本地策略 `models.localEndpoints` 判定，未列出的端点一律按远端对待；不要因为名称为「local」或地址像本机就自行认定本地。
- `localOnlyReady` 只表示**默认端点**存在且被策略标记为本地（代码等价于默认端点在 `localEndpoints`）；它不保证每个可见模型都在本地端点，也不等于任意任务传 `localOnly: true` 都会通过。`localOnly` 预检还要求每个任务解析出的模型（`tasks[].model` → 角色绑定 → 默认端点首模型）所在端点也在 `localEndpoints`。
- `defaultEndpointId` 为当前默认端点；`filtered=true` 表示策略 `models.visibleEndpoints` 过滤了端点与模型名；未显示不代表不存在，不要猜测被隐藏的模型。
- 只使用返回的完整模型名或角色绑定；不要编造别名或端点。
- 本工具只反映配置可见性，不证明端点在线、模型能生成或工具调用可用；真实生成结果以提交后的任务状态为准。

## 本地模型与波次约束

- 目标是本机本地模型时，先加载 [apiarist-local-model-delegation](../apiarist-local-model-delegation/SKILL.md)：先做难度识别与 G1–G7 闸门，并把 DAG 按同一级分层为波次（`wave(n)=1+max(wave(deps))`，无 deps 为第 1 波）。
- **同一波次（DAG 同一级）只能用一个模型**：本波所有 LLM 卡显式 `model` 必须同为 `qwen3.8-27b` 或 `qwen4-35b-a3b-iq8r` 之一；两个本地模型不得在同一波次同时派发，不同模型必须分到下一层波次并用 `deps` 放行。
- **波次内可并发**：`concurrency` 取 `1..=min(8, 本波任务数, apiarist 上限 5, 策略 maxConcurrency)`；独立同模型卡可用 `fanout`，有依赖用 `custom` + `deps` 或 `pipeline`。radiance fleet 服务支持 8 并发（内核 fleet 闸门按 `base_url` 限制同模型 ≤8、不同模型等待当前模型在途归零），但当前 apiarist 单 scope 并发上限仍为 5、外部策略默认 2（范围 1–5）。
- `localOnly: true` 是适配层策略预检，要求任务解析模型和默认核对端点都在 `localEndpoints`（`command`/`human` 的显式模型/角色绑定核对模型也纳入）；它不等于 OS 或网络隔离。
- `MODEL_NOT_LOCAL` 时不要绕过：改选本地端点/模型，或报告本地用户调整策略后重新提交（失败提交不会在内核产生任务）。
- `MODEL_NOT_FOUND` 时核对模型名、显式 model、角色绑定与默认端点；不要反复原样重试。

## 下一步

- 提交任务：加载 [apiarist-task-submit](../apiarist-task-submit/SKILL.md)。
- 需要查看授权限制：加载 [apiarist-capabilities](../apiarist-capabilities/SKILL.md)。

## 参考

- [对外 Agent 服务契约 §2.1](../../../docs/design/agent-service-contract.md)
- [外部 Agent 使用说明](../../../docs/design/agent-service-usage.md)
- [策略示例](../../../docs/examples/agent-service.toml)