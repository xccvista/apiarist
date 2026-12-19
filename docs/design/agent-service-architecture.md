# 对外 Agent 服务架构

## 1. 目标与约束

目标：让外部 Agent / 服务通过**本地 MCP stdio** 或**机器可读 CLI JSON** 使用 apiarist 的项目、模型、任务、编排与知识能力，形成可重复、可审计的闭环。

硬约束：

- 不新增内核 RPC，不改既有 JSON 字段/错误语义/UI 行为，不直接写内核 SQLite。
- 策略与运行数据留在仓库外；默认拒绝；`callerId` 只来自本地策略文件。
- 生产 Rust 代码零 `unwrap`/`expect`/`panic`，单文件 < 300 行。

## 2. 组件与链路

```
外部 Agent / 编排器
   ├─ MCP stdio  ── apiarist mcp serve --config <policy.toml>  ─┐
   └─ CLI JSON   ── apiarist agent tools|call --config <...>   ─┤
                                                               ▼
                                       apiarist-core::agent_service
                         (策略/参数校验 · 模型解析 · 幂等日志 · 投影/授权 · JSON 信封)
                                                               │ loopback WebSocket JSON-RPC
                                                               ▼
                                      apiarist 内核（既有 RPC + Orchestrator）
```

- 内核仍是唯一权威状态方；适配层只做协议转换、策略门禁、幂等与受控投影。
- 内核 URL/token 由适配层从 data_dir 的 `endpoint.json` 读取，不暴露给外部调用者；`apiarist_models` / `apiarist_project_list` 等输出不包含 baseUrl、apiKey、内核 token、本地路径。

### 模块职责（`crates/apiarist-core/src/agent_service/`，共 29 个模块）

| 模块 | 职责 |
|---|---|
| `config.rs` | 策略 TOML 解析与校验（默认拒绝、未知字段拒绝、范围检查、`allowExplicitModel`/`taskVisibility`/grant/spec 定义） |
| `service.rs` | `AgentService` 连接内核、工具分发、能力判定（`serviceVersion`/能力开关/`taskKinds`）、写操作归属校验、`call_tool_json` 稳定信封 |
| `schemas.rs` | 10 个工具 JSON Schema、能力开关与可见工具清单 |
| `input.rs` | 严格入参读取（拒绝未知字段、类型/范围检查、`null` 等同省略） |
| `ask_shape.rs` | human 任务 `ask` 嵌套对象字段白名单（未知字段 `INVALID_ARGUMENT`） |
| `resolve.rs` | 复刻内核模型解析链与 `localOnly` 预检（任务端点 + 默认端点都须本地） |
| `inspect.rs` | 项目/模型/任务视图、`metrics` 聚合（§7.4 成本观测）、结果内容脱敏 |
| `inspect_output.rs` | 内容脱敏实现：去 `workerSessionId`/`sessionId`/`parentSessionId`/`endpoint`，本地绝对路径替换 `<redacted-path>`；项目/模型目录投影；输出预算计数 |
| `inspect_events.rs` | 事件视图与预算裁剪（连续前缀、最小表示、游标按交付推进） |
| `idempotency.rs` | 幂等日志记录结构（`JournalRecord`）、读写与 done/pending 判定、恢复入口 |
| `idempotency_claim.rs` | OS 独占文件锁（`File::try_lock`，`<sha256>.lock`，`ClaimGuard` Drop 释放）互斥提交/恢复 |
| `idempotency_hash.rs` | 请求体规范化与 `sha256` 哈希（`requestHash` 校验） |
| `idempotency_write.rs` | 原子落盘：`create_new`+`write_all`+`sync_all`、临时文件 + rename、占用短重试 |
| `journal_ops.rs` | 日志目录扫描与回执/归属查询（`done_submits`、`owns_workflow`、回执读取） |
| `queries.rs` | 项目/模型/状态/结果/事件查询分发，任务视图附加 `metrics` |
| `queries_events.rs` | 事件游标等待、窗口探测（5001）与归属过滤 |
| `knowledge.rs` | 只读知识投影查询（externalSpecs 节点过滤、白名单字段、`maxBytes` 裁剪） |
| `knowledge_grant.rs` | 带 `knowledgeRef` 提交的受信 Grant 构造（camelCase、stamp/revision 同页一致） |
| `knowledge_propose.rs` | 知识候选草稿（`status=draft`、`provenance.source=external-agent`）与幂等 |
| `knowledge_propose_recover.rs` | 候选提交恢复（显式快照限定、provenance 匹配、跨快照汇总、多命中 `CONFLICT`） |
| `workflow.rs` | `task_submit` 总入口：参数/能力校验、幂等门禁、scope 创建编排、回执落盘 |
| `workflow_parse.rs` | 提交计划解析（mode/join/concurrency/isolation/budget、deps 判环、受控 kind、知识约束） |
| `workflow_scope.rs` | scope 生命周期（项目级准入锁、`scope/create`、stop 清理、任务数校验） |
| `workflow_grant.rs` | 知识路径绑定（空 scope → pause → catalog → `knowledge/scope/set` → 逐条建任务 → resume，每步刷新 pending） |
| `workflow_receipt.rs` | 回执构造、`localOnly` 预检复核与 retry 的提交期约束读取 |
| `workflow_recover.rs` | 恢复：拿锁即恢复，按 `scopeId`/名称 tag 找回，任务齐 paused 处理，半成品仅在 `scope/stop` 成功后重来 |
| `control.rs` | 任务取消/重试、写操作归属复验、历史回执重放复验与终态错误映射 |
| `mod.rs` | 模块导出与 `AgentService` 公共入口 |

CLI 适配器：`crates/apiarist-cli/src/mcp_server.rs`（rmcp stdio ServerHandler）、`crates/apiarist-cli/src/commands/agent.rs`（CLI JSON 信封 + exit code 2）。核心连接能力新增 `Client::connect_endpoint(port, token)` 以便复用随机端口/测试内核。

## 3. 提交生命周期（task_submit）

1. 校验能力开关与参数（requestId/projectId/title/tasks，最多 5 个且受 `maxTasksPerWorkflow` 限制；未知字段拒绝）。
1b. **显式模型许可**：`policy.allowExplicitModel=false`（默认）时，只要任一任务带了非空 `model` 字段，直接返回 `POLICY_DENIED`（发生在任何内核 scope/任务创建之前）；此时只能用 `role` 绑定模型。`allowExplicitModel=true` 才允许 `tasks[].model` 覆盖角色/默认解析。
2. `ensure_project`：项目白名单 + 内核项目存在性。
3. 解析计划：mode/join/concurrency/isolation/budget；任务 deps 越界/自依赖/循环依赖拒绝；受控开关允许 command/human/worktree；带 `knowledgeRef` 时拒绝 deps/human 并要求全部 llm 任务同模型同端点。
4. 读取内核模型端点与角色绑定，解析每个 llm 任务模型；`localOnly` 预检（任务端点与默认端点都必须在 `models.localEndpoints`，否则 `MODEL_NOT_LOCAL`，此时尚未创建任何内核数据）；显式 `model` 最终以策略门禁 `allowExplicitModel` 为准。
5. 读取活跃编排数量，达到 `maxOpenWorkflowsPerProject` 返回 `CONFLICT`。
6. 幂等日志 `begin`（fresh / done / pending）。
7. 建 scope（名称带 ` [ext:<tag>]` 供恢复）并写入 `scopeId` 到日志；必要时暂停 scope，按受信 grant 定义读取当前已发布目录、构造 camelCase 内核 Grant、`knowledge/scope/get` 取 receiver 指纹与 revision、`knowledge/scope/set` 绑定；随后逐条 `task/create`（写入解析后的 model）并 `resume`。
8. 半成品失败：尽力 `scope/stop` 清理并清除日志 scopeId 后按未产生知识编排放弃日志；非知识路径若已建 scope 但后续步骤失败，保留 pending 供同 requestId 重试恢复。
9. 成功后把回执写入日志 done；重复请求返回同一回执，`requestHash` 不同则 `CONFLICT`。

### 幂等键与恢复

- key：`submit\0<callerId>\0<projectId>\0<requestId>`（控制与候选另有独立前缀），文件以 `sha256(canonical_json(args))` 校验请求体一致。
- `pending` 日志存在内核 scope 时，恢复流程按 tag 在 `orchestration/scope/list` 中寻找唯一未删除 scope 并重建回执（`recovered=true`），补写 done；否则返回 `IDEMPOTENCY_IN_PROGRESS`（可重试）。

## 4. 权限与安全边界

- 能力与工具映射：默认只开放发现与只读查询（capabilities/project_list/models/task_status/task_result/events）；写与控制、知识查询/候选分别由显式布尔开关开放。
- 项目白名单对每个工具生效；跨项目 taskId/workflowId 查询返回 `NOT_FOUND`（不泄露存在性）。
- 参数不接受权限字段；`knowledgeQuery.nodeIds` 必须是 `externalSpecs` 登记节点子集。
- `task_result` / `events` 输出有字节上限，**按最终响应对象的序列化体积**判定：`task_result` 按 workflowId 查询时迭代收缩每任务预算，收缩到下限仍装不下则给 `results:{omitted:true}` 摘要；`events` 从最早事件开始装前缀，`cursor` 只推进到真正交付的位置，单条超限给最小表示。
- MCP stdio 仅本机父子进程管道，不新开 TCP 端口；stdout 只允许协议帧。每次工具调用独立建立内核连接（启动时先自检一次），事件长等待不阻塞其他工具，内核重启后自动重连。
- `policy.taskVisibility`：默认 `project`：同项目内所有编排的**读**（status/result/events）对策略持有者可见；但写操作（cancel/retry）仅允许提交者 callerId 执行；`caller` 时只有**本 callerId 提交过**的编排可见，其余读写一律 `NOT_FOUND`。归属看日志记录里的 `caller` + `projectId` + `workflowId` 字段，因此多个调用方共用一个日志目录也不会串；不带 `workflowId/taskId` 的项目级事件查询同样按归属过滤。无法证明归属的历史记录按拒绝处理。
- **写操作归属**：`cancel` / `retry` 仅允许提交该编排的 callerId 执行；归属证据来自幂等日志中已完成的提交记录（caller + projectId + workflowId）。`taskVisibility=project` 时同项目其他调用方仍可读 status/result/events，但 cancel/retry 返回 `POLICY_DENIED`；`taskVisibility=caller` 时非本调用方读写一律 `NOT_FOUND`；历史控制回执重放同样复验归属；归属不通过时清掉本次 pending，同键重放不会洗成成功。
- `apiarist_capabilities` 额外返回 `serviceVersion`、`policy.taskVisibility`、`policy.capabilities.explicitModel`、顶层 `taskKinds`（`["llm","command","human"]`）。
- **结果内容脱敏**：`task_result` 的 `claim`/`evidence`/`artifacts` 与任务视图递归删除 `workerSessionId`/`sessionId`/`parentSessionId`/`endpoint` 字段；字符串中的本地绝对路径 token（盘符 `X:\` 或 `X:/`、`/Users/`、`/home/`、`/root/`、`/tmp/`、`/var/`、`/etc/`、`\\` 开头）替换为 `<redacted-path>`；截断与预算按脱敏后的对象计算。
- **§7.4 成本观测**：`task_status` 的每任务项与 `task_result` 的单任务/工作流结果新增 `metrics` 对象：`inputTokens`、`outputTokens`、`totalTokens`、`modelCalls`、`localModelCalls`、`attempts`、`retries`、`elapsedMs`、`verificationTokens`；数值从任务 evidence 的 `data.usage` 聚合、`data.endpoint` 对照 `models.localEndpoints` 判本地调用；取不到一律返回字符串 `"unknown"`，不伪造 0。
- `models.visibleEndpoints` 可把未授权的端点与模型名从 `apiarist_models` 中滤除；填了它仍不影响内核实际调度，只是对外不可见。
- 非终态任务需要人工介入时输出 `waitingFor`（`approval`/`human_input`/`local_resume`），外部 Agent 应停止轮询并转告用户。

## 5. 知识投影与授权

- 查询：只读 `knowledge/reader/get` current；按 externalSpecs 允许节点过滤句子；输出白名单字段 `id,node,aspect,value,text,limits,kind`；剔除 `origins,proof,selected,hash,reference,materials`；`maxBytes`（256..配置上限，默认 32000）约束**整个响应**：先量节点/缺口骨架，骨架超限继续删骨架，再逐句装填；`returnedBytes` 是含自身在内的真实体积。
- 授权提交：`knowledge.grants` 定义 `ref/projectId/specId/primary/references/budgetBytes`；Grant 字段按内核要求使用 camelCase（`specId/stamp/primary/references/sentences/sources/budgetBytes`），stamp 与有效句子来自同一份 reader/get 当前页，避免竞态版本错位；仅收 primary/references 节点句子与其 sources。
- 撤销：新发布版本 withdraw 后，当前 reader 目录不再包含旧句，查询与后续授权自动不含；已绑定 scope 的旧任务仍按内核规则（授权 revision 变化/任务终态）执行。
- 候选：`knowledge/card/create` 固定 `status=draft`、`provenance={source:"external-agent",callerId,requestId}`；需要本地用户裁定才能进入树/发布；草稿不改变当前投影。

## 6. localOnly 与时序说明

- 预检时点在内核 scope 创建之前；通过后适配层把解析出的 model 显式写入**每个**任务（llm 必须写；command/human 一旦解析出显式模型或角色绑定也写），避免内核按自己的优先级重新解析出另一个模型。
- command / human 任务不跑 worker，但内核语义核对仍按「显式模型 → 角色绑定 → 默认端点」解析模型；适配层把显式模型与角色绑定结果一并纳入 localOnly 预检，并把同一结果写进内核任务，预检与执行用的是同一个模型。
- `retry` 是一次新的模型调用：提交期要求 `localOnly` 的编排（`localOnly:true` 或策略 `requireLocalOnly`），重试前重新做本地端点预检。
- **恢复判定**：同一 requestId 的提交/恢复由操作系统独占文件锁（`<sha256>.lock`，随进程退出由 OS 释放）互斥；持有锁即证明原持有者已退出，立即按记录中的 `scopeId` 与期望任务数核对并恢复，不再等待陈旧期；拿不到锁时同键请求只返回 `IDEMPOTENCY_IN_PROGRESS`。记录任务数必须等于提交时期望值才认作已受理；任务不足的半成品只有 `scope/stop` 明确成功后才重来；任务齐但 `paused` 的编排会被 resume（仅知识路径 `phase=paused_for_grant` 的内部暂停自动 resume）；知识路径「建空 scope → pause → 绑授权 → 逐条建任务 → resume」每步刷新记录时间戳。
- 已知边界：策略文件是进程启动/调用时读取的快照；配置中 `models.localEndpoints` 或默认端点若在任务运行期间被修改，适配层不会再次校验；需要严格隔离时请固定本地模型配置并限制配置写权限。
- 知识任务需要内核为本地端点探测或配置足够的 `context_window`（例如 131072）；窗口不足时内核在工作线程前以「基础请求超过可用窗口」失败，不会静默截断知识或回退云端。

## 7. GUI / 内核生命周期核对（需求 §2.10）

- **外部手动 `apiarist serve`**：`client::ensure_kernel()` 读到存活端点走 `StartupAction::Reuse`（`crates/apiarist-core/src/client/ensure.rs:27-42`），返回借用态 `KernelGuard`（`child: None, job: None, stopped: true`），`stop()` 不会关闭外部内核；端口活但端点不可达走 `Refuse`（ensure.rs:51-56），不误杀外部 serve。决策有 `crates/apiarist-core/src/runtime/tests.rs` 的 `plan_startup` 单测覆盖（Reuse/Foreign→Reuse、Foreign→Refuse）。
- **GUI 自拉内核**：`Spawn` 分支（ensure.rs:67-113）以 `CREATE_NO_WINDOW` 拉起 `apiarist serve`；Windows 下由 `client::job::bind`（job.rs:14-48）放进 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 的 Job Object，视图退出/崩溃时 OS 关闭最后一个 Job 句柄即终止内核及子孙进程；Linux 用 `PR_SET_PDEATHSIG` + `setpgid`（ensure.rs:93-110）。
- **结论**：现有实现满足「外部手动 serve 不被 GUI 关闭误杀、GUI 自拉内核随视图退出」；`plan_startup` 决策有自动化单测；Job Object 实际回收与 Linux PDEATHSIG 属桌面/OS 运行期行为，无头测试环境未自动化，复现步骤见验收记录 §2.10。