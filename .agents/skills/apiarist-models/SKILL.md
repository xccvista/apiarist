---
name: apiarist-models
description: 查看外部 Agent 在 apiarist 中可见的模型目录、能力画像、并发约束、推荐角色、默认路由、本地标记与目录变更通知。当需要调用 apiarist_models、按能力选型、提交任务时选择 model/role、确认是否可传 localOnly:true、判断 MODEL_NOT_LOCAL / MODEL_NOT_FOUND / MODEL_RETIRED，或把任务派给本地模型前按需加载；不用于提交任务或检查服务真实连通性。
---

# apiarist_models · 可用模型、能力画像与路由发现

> 工具名：`apiarist_models`；始终可用。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 何时用

- 提交 `apiarist_task_submit` 前，需要选 `model` / `role`，或确认 `localOnly: true` 是否可行。
- 收到 `MODEL_NOT_LOCAL` / `MODEL_NOT_FOUND` / `MODEL_RETIRED` 后，核对当前可用模型与替代关系。
- 要按任务特点（审阅、窄改、机械提取、长上下文、是否需要视觉等）选模型时：看 `capabilities` 与 `recommendedRoles`，不要凭记忆猜模型名。

## 调用

- 入参：`{}` 或 `{"sinceRevision": <非负整数>}`（只过滤 `notices[]`，返回 revision 大于该值的通知）。
- CLI：
  ```powershell
  apiarist agent call apiarist_models --json "{}" --config <仓库外策略.toml>
  ```
- MCP：调用工具 `apiarist_models`。

## 读取要点

- 兼容旧字段：`endpoints[]`（`endpointId`、`name`、`models`、`isDefault`、`local`）、`defaultEndpointId`、`localOnlyReady`、`filtered`；不包含 base URL、密钥、部署名或内核 token。
- **`models[]` 是当前唯一可选模型面**（仅 active）：每项含 `endpointId`、`model`、`local`、`state`（`cold`/`resident`/null）、`contextWindow`、`vision`、`toolCalling`、`reasoning`、`reasoningEfforts[]`、`maxConcurrency`、`exclusiveModel`、`concurrencyGroup`、`capabilities{tags[],useCases[],strengths[],limits[]}`、`recommendedRoles[]`。
- **已下线模型不在 `models[]` 里**，只在 `notices[]` 出现过（`kind: "model_retired"`），且只带 `model` 与 `replacedBy[]`。不要对着 `notices[]` 里的旧模型继续派单；按 `replacedBy[]` 改选当前 `models[]` 中的模型。
- 目录会随部署变化：`catalogRevision` 单调递增；保存上次的值，下次用 `sinceRevision` 只取增量通知。需要确认最新状态就省略 `sinceRevision` 或直接重拉。运维热重载 `apiarist.toml`（内核 `_apiarist/config/reload`）后目录对账会递增 revision 并产生通知，外部 Agent 无需重启即可按游标看到。
- 等待模型切换时可用 `apiarist_events` 的模型事件通道：入参加 `afterRevision`（模型目录游标，与项目事件 `afterSeq` 独立），响应增加 `modelEvents[]`、`catalogRevision`、`modelCursor`、`modelHasMore`，并可用 `waitSeconds` 做有界长轮询（项目事件或模型事件任一就绪即返回）。事件 `type` 为 `model.added` / `model.retired` / `model.changed`，字段只有 `revision/type/endpointId/model/replacedBy?`；退役事件不带任何画像或观测字段。每次都应把 `modelCursor` 存为下次的 `afterRevision`（即使 `modelEvents` 为空：被 `visibleEndpoints` 过滤的隐藏端点通知只推进游标不泄露名称）；`modelHasMore=true` 时立刻用新游标续拉。
- `roles[]`：角色绑定解析结果（`role`、`model`、`resolved`、`reason`）。`reason = model_retired` 时看 `replacedBy[]` 改绑或显式指定模型；`model_not_found` / `unbound` 表示绑定已失效或未绑定。
- `defaultRoute`：未显式指定模型且角色未绑定时解析到的 `{endpointId, model}`，可能为 `null`。解析链为 `tasks[].model` → 角色绑定模型 → `defaultRoute`，**不会静默回落**：指定/绑定的模型不可用会直接报错。
- `policyWarnings[]`：默认路由缺失、默认端点非本地、角色绑定悬空等提示；有告警时先处理或转告用户。
- `local` 由本地策略 `models.localEndpoints` 判定，未列出的端点一律按远端对待；不要因为名称为「local」或地址像本机就自行认定本地。
- `localOnlyReady` 只表示**默认端点**存在且被策略标记为本地；它不保证每个可见模型都在本地端点。`localOnly` 预检还要求每个任务解析出的模型所在端点也在 `localEndpoints`。
- `filtered=true` 表示策略 `models.visibleEndpoints` 过滤了端点、模型与通知；未显示不代表不存在。
- 只使用返回的完整模型名或角色绑定；不要编造别名或端点。本工具只反映目录与策略可见性，不证明模型此刻在线或一定能生成，真实结果以任务状态为准。

## 按画像选型与并发约束

- 选型看结构化字段：任务标签匹配 `capabilities.tags` / `useCases`，能力边界看 `strengths` / `limits`，推荐角色看 `recommendedRoles`；需要长上下文看 `contextWindow`，需要读图看 `vision`，需要工具/推理看 `toolCalling` / `reasoning` / `reasoningEfforts`。
- 并发约束以返回值为准，不要硬编码任何部署的并发数：
  - `maxConcurrency` 是该模型同时可并发的请求上限；
  - `exclusiveModel = true` 表示同一 `concurrencyGroup` 内同一时刻只允许一个模型在途（切换模型要等前一个模型排空）；
  - 同一波次（DAG 同一级）只用同一个 `model`；需要换模型时放到下一层波次并用 `deps` 做 barrier；
  - 波次并发 `concurrency` 取 `1..=min(本波任务数, apiarist 上限 5, 策略 maxConcurrency, 本波模型的 maxConcurrency)`；`exclusiveModel = true` 时同组不同模型不得同时派发。
- `MODEL_RETIRED` 时不要原样重试：读取 `error.details.replacedBy[]`，按替代模型改选（或改角色绑定）后换新 `requestId` 提交。
- `MODEL_NOT_LOCAL` 时不要绕过：改选本地端点/模型，或报告本地用户调整策略后重新提交（失败提交不会在内核产生任务）。
- `MODEL_NOT_FOUND` 时核对 `models[]` 中的完整模型名、角色绑定与 `defaultRoute`；不要反复原样重试。

## 下一步

- 提交任务：加载 [apiarist-task-submit](../apiarist-task-submit/SKILL.md)。
- 需要查看授权限制：加载 [apiarist-capabilities](../apiarist-capabilities/SKILL.md)。
- 本地模型委派纪律：加载 [apiarist-local-model-delegation](../apiarist-local-model-delegation/SKILL.md)（其模型画像须以本工具实时返回为准）。

## 参考

- [对外 Agent 服务契约 §2.2](../../../docs/design/agent-service-contract.md)
- [模型目录与显式路由 ADR 0040](../../../docs/decisions/0040-model-catalog-and-explicit-routing.md)
- [策略示例](../../../docs/examples/agent-service.toml)