# 外部 Agent 使用说明

> 外部 Agent 可先按需加载可执行 skill：[apiarist-usage](../../.agents/skills/apiarist-usage/SKILL.md)；10 个对外工具各有一份专项 skill（位于 `.agents/skills/`，名称与工具同名，如 `apiarist-task-submit`；由 `apiarist-usage` 与 manifest 索引）。本文保留完整操作说明与示例。

## 1. 本地准备

1. 启动内核：`apiarist serve`（或打开桌面版）。内核在 `<data_dir>/endpoint.json` 写端口与 token（不要手工读取或传给外部）。
2. 在内核中已有项目与模型端点（`apiarist project ...` / `apiarist model ...` 或内核 RPC）。记录项目 id。
3. 在仓库外创建策略文件，例如 [示例](../examples/agent-service.toml)。至少填写 `callerId`、`policy.allowedProjects`、`models.localEndpoints`（按需）与 `journalDir`。
4. 自检：

```powershell
apiarist agent tools --config <policy.toml>
apiarist agent call apiarist_capabilities --json "{}" --config <policy.toml>
```

## 2. 推荐调用闭环（外部 Agent 系统提示要点）

1. **发现**：先调 `apiarist_capabilities` 了解 callerId、已授权项目、已开启能力与限制；调 `apiarist_project_list` / `apiarist_models` 选择项目与模型。
2. **提交**：`apiarist_task_submit` 必须带调用方生成的稳定 `requestId`（同一业务意图重试复用同一 id 与同一 JSON 请求体）。提交前确认能力开关；请求只读分析时传 `localOnly: true`，要求所有模型与默认端点都在本地。收到 `accepted=true` 只是受理，不是完成。若把任务交给本机本地模型（`qwen3.8-27b` / `qwen4-35b-a3b-iq8r`），先按需加载 [apiarist-local-model-delegation skill](../../.agents/skills/apiarist-local-model-delegation/SKILL.md)（已收录 integration manifest）：先做难度识别与 G1–G7 粒度闸门，再按 **DAG 同一级=波次** 分层——同一波次所有 LLM 任务显式同一模型，波次内可并发（`concurrency` ≤ min(本波任务数, 5, 策略 `maxConcurrency`)；单层并行用 `fanout`，线性链用 `pipeline`，多层用 `custom` + 显式 `deps`），不同模型放到下一层波次并以 deps barrier 等上一波全部 `verified` 后放行，不在同一波次混用或同时派发两个本地模型。内核进程级 fleet 闸门（`provider::inference_gate`，同模型 ≤8 并发）是内核 Provider 侧限制（ADR 0035），不是对外服务上限，不写进对外并发公式。显式 `model` 需策略 `policy.allowExplicitModel=true`（默认 false）；默认只能用 `role` 绑定模型，未许可时提交返回 `POLICY_DENIED` 且不创建任何任务。
3. **跟踪**：轮询 `apiarist_task_status`（或 `apiarist_events` 带 `afterSeq` 增量 + `waitSeconds` 有界等待）。事件按「连续前缀」交付：`cursor` 只推进到实际返回的最后一条，`hasMore=true` 表示还有未交付事件，按 `cursor` 续拉即可，不会跳过本次可见窗口内已存在的事件（内核取项目最新窗口、适配层再过滤；更早的窗口外历史事件当前不可达。`resyncRequired=true` 是保守信号：仅探测请求最新 5001 条、内核实返满 5001 条且首条 seq 晚于 `afterSeq+1` 时置位，恰好 5000 条完整历史不误报）。终态：`verified/failed/cancelled/skipped`；`verified=true` 才表示语义核对通过。任务出现 `waitingFor`（`approval` / `human_input` / `local_resume`）时立即停止轮询并转告用户，不要重试。`task_result` 取 claim/evidence/artifacts（受 maxBytes 截断；按 workflowId 查询时上限是整体预算，超限会给 `results:{omitted:true}`）。`task_status` 的每个任务项与 `task_result` 结果都带 `metrics`（inputTokens/outputTokens/totalTokens/modelCalls/localModelCalls/attempts/retries/elapsedMs/verificationTokens，取不到为 `"unknown"`）；`task_result` 的 claim/evidence/artifacts 已脱敏（去 workerSessionId/sessionId/parentSessionId/endpoint，本地绝对路径替换为 `<redacted-path>`）。
4. **控制**：`apiarist_task_control` 用 `cancel`/`retry`，同样带 `requestId` 幂等。取消已终态任务返回 `TASK_TERMINAL`；只有 `failed`/`cancelled` 能重试，否则 `TASK_NOT_RETRYABLE`，不要盲重试。失败的控制请求不会被重放洗成成功：同 requestId 再调仍返回同样的错误码。要求 `localOnly` 的编排在 `retry` 前会重新预检，端点被改成远端时返回 `MODEL_NOT_LOCAL`。取消/重试是写操作，只有提交该编排的 callerId 可以执行：`taskVisibility=project` 时同项目其他调用方返回 `POLICY_DENIED`（读仍共享）；`taskVisibility=caller` 时他人一律 `NOT_FOUND`。
5. **知识**：`apiarist_knowledge_query` 只查受控节点投影；需要模型使用知识时用配置好的 `knowledgeRef` 提交（v1：全 llm 任务、同模型、无 deps、`mode` 仅 `fanout`/`copilot`）。外部结论只能通过 `apiarist_knowledge_propose` 提交草稿候选，需本地用户裁定发布，外部调用不会自动改已发布内容。

### 失败与重试规则

- `retryable=true`（如 `IDEMPOTENCY_IN_PROGRESS`、`KERNEL_UNAVAILABLE`）可按退避重试同 requestId；`false` 时不要原样重试，按 message 修正请求或交由本地用户处理。
- 同 requestId 不同请求体返回 `CONFLICT`：必须生成新 requestId，不能修改旧请求体复用。活跃编排数达 `maxOpenWorkflowsPerProject` 也返回 `CONFLICT`（等待现有工作流结束，不要刷请求）；项目准入锁等待约 2 秒超时返回 `CONFLICT` 且 `retryable=true`，按 message 提示用新 requestId 稍后重试。
- `POLICY_DENIED`：检查策略配置与授权范围，不要尝试伪造 `callerId` 或透传 RPC。
- `MODEL_NOT_LOCAL`：localOnly 要求未满足（包括 `command`/`human` 任务显式模型或角色绑定的核对模型不在本地）；更换本地端点/模型或调整策略后重新提交（旧请求未在内核产生任务）。
- `KNOWLEDGE_UNAVAILABLE`：当前无已发布知识、授权节点无有效句子或接收端变化；重新查询当前投影，必要时让业务方重新发布/更新 grant 定义。
- `KERNEL_ERROR`：内核明确报错且适配层不猜测语义；不证明无副作用，不要换 requestId 重建，按原 requestId 同请求体重放核对并读 message 与本地内核日志定位。
- `apiarist_events` 返回 `resyncRequired=true` 表示 `afterSeq` 之后可能有事件落在窗口外（保守探测信号，恰好 5000 条完整历史不置位）：按 `cursor` 继续/重新同步并向用户报告不可达历史，不要以为窗口内没有更多事件。顶层 `payloadsOmitted=true` 表示部分事件 payload 因体积上限被省略，单条事件可带 `payloadOmitted`/`truncated`；`hasMore=true` 时继续按 `cursor` 拉取即可。

## 3. CLI 速查

```powershell
# 查看策略允许的工具与 schema
apiarist agent tools --config <policy.toml>

# 调用任意工具（参数 JSON 可内联或从 stdin 读取）
apiarist agent call apiarist_project_list --json "{}" --config <policy.toml>
'{"projectId":"<pid>","limit":50}' | apiarist agent call apiarist_events --json - --config <policy.toml>

# 提交只读工作流
apiarist agent call apiarist_task_submit --config <policy.toml> --json '{
  "requestId": "demo-001",
  "projectId": "<pid>",
  "title": "接口一致性只读分析",
  "localOnly": true,
  "tasks": [{"title": "分析模块 A 接口"}, {"title": "分析模块 B 接口"}]
}'
```

CLI 错误退出码 2，stdout 仍是单一 JSON 信封，可直接交给脚本/编排器解析。

## 4. 常见场景

- **单任务只读分析（场景 A）**：`task_submit` → `wait` 轮询状态 → `task_result`；不调用工具修改代码。
- **模块维护工作流（场景 B）**：`tasks` 中按顺序写 `deps: [0,1]` 表达 DAG；`concurrency` 不超过策略；`localOnly` 防止回退云端。
- **带知识契约的检查（场景 C）**：先在策略 `knowledge.grants` 登记 `ref`，提交时传 `knowledgeRef`；服务自动构造 Grant 并限制接收端，模型只收到授权句子；撤回发布后下一次查询/授权不再包含旧句。
- **候选沉淀（场景 D）**：任务完成后用 `knowledge_propose` 提交草稿，由用户在内核/桌面端裁定发布。
- **幂等与重启（场景 E）**：同 requestId 重放返回原回执；内核已受理但客户端断开后，重启服务仍可从内核恢复同工作流，不重复建任务。同一 requestId 的执行与恢复由操作系统文件锁互斥，原进程存活时同键请求只返回 `IDEMPOTENCY_IN_PROGRESS`。恢复只认「任务数等于提交时期望值」的编排：任务不足的半成品只有 `scope/stop` 明确成功后才重来（stop 失败保留 pending 返回错误）；只有知识路径且 `phase=paused_for_grant` 的内部暂停会被自动 resume，`tasks_created` 之后的 paused 可能是用户主动暂停，不会被擅自恢复。
- **人工介入（场景 H）**：任务进入 `awaiting` / `awaiting_input` / `paused` 时 `task_status` 返回 `waitingFor`；外部 Agent 必须停下并转告用户，不得继续轮询或重试。
- **多调用方共项目（场景 I）**：默认 `taskVisibility=project`：同项目读共享；写（cancel/retry）仅提交者，其他调用方 `POLICY_DENIED`。需要完全隔离时设 `caller`，每个调用方只看到自己提交的编排，其余返回 `NOT_FOUND`。

## 5. 运行限制

- 知识授权任务的模型端点需要在 `apiarist.toml` 配置/探测足够的 `context_window`（例如 131072）；否则内核报「基础请求超过可用窗口」并失败，不会截断知识或换云端模型。
- 策略修改需要重启 MCP 进程；`localOnly` 是适配层模型/端点预检，不替代主机网络/防火墙隔离。`command` / `human` 任务的模型在服务层按「显式模型优先，否则角色绑定」预检并纳入 localOnly 校验，且解析出的显式 `model` 会写入内核任务（含 human 分支 `create_human_task_with_model`，TC-I31）；非 llm 显式模型仍只是优先级选择，不改变各自校验范围。
- 幂等日志目录应使用本地持久盘并限制权限；删除日志会导致同 requestId 的重放无法回放旧回执（但不会删除内核任务），也会让 `taskVisibility=caller` 失去归属依据。
- MCP 每次工具调用独立连接内核：单次调用多一次本地握手，换来事件长等待不阻塞其他工具、内核重启后自动重连。
- `allowExplicitModel` 默认 false，显式 `model` 只在策略明确许可时可用；`capabilities` 返回 `serviceVersion`、`policy.taskVisibility`、`policy.capabilities.explicitModel`、`taskKinds`，可用于判断当前能力。