# ADR 0032 · 对外 Agent 服务（本地 MCP stdio + machine-readable CLI）

2026-12-18 · 对外 Agent 服务化任务 · 提案（实现与验证见文末链接，待项目负责人评审后转「接受」）。

## 背景

apiarist 内核只暴露 loopback WebSocket JSON-RPC；第三方 Agent 直接接入需要处理 endpoint.json、token 握手、数十个内部 RPC 与中文错误文本。本决策在不新增内核 RPC、不改 JSON 字段与 schema、不改桌面 UI 行为的前提下，为外部 Agent 提供一层**本地、默认拒绝、可审计**的薄服务适配层。

## 决定

- **分层**：`apiarist-core::agent_service` 是协议无关服务层（参数校验、策略、模型解析、幂等编排、投影/授权），复用既有内核 RPC；`apiarist-cli` 提供两种适配器：`apiarist mcp serve`（MCP stdio）与 `apiarist agent tools|call`（稳定 JSON 信封）。不引入内核直连 SQLite 的写入路径。
- **策略外置且默认拒绝**：策略文件位于仓库外（`--config` / `APIARIST_AGENT_SERVICE_CONFIG` / `<data_dir>/agent-service.toml`），`deny_unknown_fields`；`callerId` 由本地配置固化，绝不从工具参数读取；项目白名单 `allowedProjects` 为空即全拒。写能力（`allowTaskSubmit`、`allowTaskControl`、`allowCommands`、`allowHumanTasks`、`allowWorktreeIsolation`）与知识能力（`allowKnowledgeQuery`、`allowKnowledgePropose`）默认关闭；显式模型需 `allowExplicitModel=true`（默认 false：只能用 `role` 绑定模型，带 `model` 的提交返回 `POLICY_DENIED` 且不创建任何内核数据）；未知字段导致启动失败而非静默放宽。
- **工具面固定 10 个**：`apiarist_capabilities`、`apiarist_project_list`、`apiarist_models`、`apiarist_task_submit`、`apiarist_task_status`、`apiarist_task_result`、`apiarist_events`、`apiarist_task_control`、`apiarist_knowledge_query`、`apiarist_knowledge_propose`。不提供任意 RPC 透传；每个工具显式校验参数并拒绝多余字段。
- **模型解析与 localOnly**：复刻内核 `resolve_for` 链（任务显式 model → 角色绑定 → 默认端点首模型），显式把解析出的 model 写入任务，避免内核静默回落。`localOnly=true`（或策略 `requireLocalOnly=true`）预检要求：每个 llm 任务解析到 `models.localEndpoints` 内，且默认端点也在本地（窗口核对可能回落默认端点）；否则在创建 scope 前拒绝 `MODEL_NOT_LOCAL`。该约束是适配层策略门禁，不是内核级网络隔离。
- **幂等与恢复**：提交/控制/候选按 `(callerId, projectId, requestId)` 记录适配层日志（位于仓库外数据/配置的 `journalDir`）。首次落盘使用 `create_new` + `write_all` + `sync_all`（先写临时文件再 rename 替换）；同 requestId 同请求体返回原回执，不同请求体返回 `CONFLICT`。内核已建 scope 但回执未落盘的崩溃窗口，用 scope 名后缀 ` [ext:<tag>]` 二次对账恢复，不重复建任务。
- **知识投影与授权**：对外查询只返回 `knowledge.externalSpecs` 中登记节点子集，剔除 `origins`/`proof`/`sources`/hash 等内部字段，按 `maxBytes` 截断并反映当前已发布版本（已撤回句子立即不可见）。带 `knowledgeRef` 的提交按受信 `knowledge.grants` 定义从内核当前目录构造 Grant，先建空 scope、暂停、绑定 `knowledge/scope/set` 再逐条建任务、恢复；v1 限制所有 llm 任务同端点同模型、不支持 deps/human。候选提交仅以 `status=draft` + `provenance.source=external-agent` 调 `knowledge/card/create`，不修改已发布目录、快照或裁决。
- **MCP 适配器**：stdout 仅 MCP 协议帧，诊断经内核日志走 stderr；工具调用结果以文本 JSON 信封返回，工具级错误用 `isError=true`，保持连接不因业务错误断开。

## 边界与已知风险

- 适配层策略是进程内配置快照；若运维在运行中修改配置文件，需重启 `apiarist mcp serve` / 重新调用 CLI 才生效，内核本身不做项目/模型级外部隔离。
- `knowledgeRef` v1 不支持任务依赖（deps）、human 与 command 任务，且 `mode` 仅 `fanout`/`copilot`；带知识时提交 `pipeline`/`custom` 会被显式拒绝，而不是静默丢掉依赖。
- 幂等日志在极端掉电下仍可能出现「已写 pending 未写 done」，由恢复路径兜底：并发恢复由操作系统独占文件锁（`<sha256>.lock`，随进程退出释放）互斥；持有锁即证明原持有者已退出，立即按内核既有编排恢复（不再等待 15 秒陈旧窗口）；拿不到锁时只返回 `IDEMPOTENCY_IN_PROGRESS` 等待；任务数与提交期望一致才恢复；`scope/create` 结果未知且 `scopeId` 未落日志时保留 pending 靠名称 tag 找回；知识路径每步刷新时间戳并写 `phase`，只恢复知识路径内部暂停；知识候选按 provenance 逐个快照 get 找回（覆盖 finalized 等全部状态），结果未知时保留 pending。
- 知识投递对上下文窗口有硬要求：需在 `apiarist.toml` 为本地端点配置足够大的 `context_window`（或由探测得到），否则内核会以「基础请求超过可用窗口」拒绝。
- `localOnly` 是适配层预检，不是内核或网络隔离：它覆盖 llm 任务的执行模型、command/human 任务的显式模型/角色绑定，并把解析结果写进内核任务；`retry` 时若原提交回执不可读且策略未强制本地，视为「约束未知」——解析到远端即拒绝（`POLICY_DENIED`），不当作 false 放行；但 `retry` 之后内核侧的核对仍按自己存的模型执行，且持有本机 Shell 的进程可绕过适配器；非 llm 的显式模型与角色绑定仍是优先级选择而非各自校验；human 分支已通过 `create_human_task_with_model` 落库显式 model。
- 多调用方共用一个项目时，默认 `taskVisibility=project`：同项目内**读**（status/result/events）共享；**写**（cancel/retry）仅允许提交该编排的 callerId 执行，其他调用方返回 `POLICY_DENIED`（归属证据为已完成提交记录 caller+projectId+workflowId；无法证明归属按拒绝处理）。设为 `caller` 后非本调用方读写一律 `NOT_FOUND`，共享日志目录同样有效；删除日志会失去归属依据。
- MCP 每次工具调用独立连接内核：事件长等待不阻塞其他工具、内核重启后自动重连，代价是每次调用多一次本地握手。
- 复用 workspace 既有 `rmcp 3.9.0`（features `client`、`transport-child-process`）；本任务仅在 `crates/apiarist-cli/Cargo.toml` 增加 `server`、`transport-io` 特性，不新增 crate、不新增网络监听端口。

## 2026-12-18 审计修复

外部审计提出的 P0/P1 问题已在同一 ADR 范围内修复，未改变分层与 10 工具契约：localOnly 覆盖核对模型；knowledgeRef 拒绝 command/pipeline；半成品编排不再当作回执；幂等日志改为 rename 原子替换；知识候选掉电恢复；MCP 改每次调用独立连接；错误码不再依赖内核中文文案；工作流结果与事件裁剪受整体预算约束；知识投影预算计入整包体积；新增 `waitingFor`、`resyncRequired`、`taskVisibility`、`models.visibleEndpoints`。回归用例见[用例清单](../design/agent-service-test-cases.md) TC-U08/U12/U16/U17/U18、TC-I12/I13。

### 第二轮独立复核后的修订（同日）

第二份独立复核判定上一轮若干结论**证据不足**，其中 7 项按 P0 重新修复，原「已完整修复」的表述相应收紧：

| 原表述 | 复核结论 | 现行实现 |
|---|---|---|
| caller 模式实现完整隔离 | 日志目录默认全局共享，归属只看「目录里有这条 workflowId」 | 记录持久化 `caller`，归属逐条核对 caller + done；项目级事件查询也按归属过滤；控制回执重放复验策略 |
| localOnly 已完整覆盖核对模型 | 非 llm 的显式模型只预检、未写进内核任务，内核会重新解析；retry 不复检 | 预检结果写入任务 payload；retry 按提交期 `localOnly` 重新预检；残余风险见下 |
| 半成品编排不再作为回执 | 陈旧期内的活跃编排会被立即清理 | 存活持有者由 OS 文件锁阻止接管；拿不到锁只返回 `IDEMPOTENCY_IN_PROGRESS`，拿到锁即进入恢复判定 |
| 事件裁剪满足整体预算 | 保留最新丢最旧 + cursor 推到窗口末尾 → 永久漏读；只量数组 | 连续前缀交付、cursor 按实际交付推进、按整响应对象计量、单条超限给最小表示 |
| 工作流/知识投影满足预算 | 均分下限与外层字段仍可超限；`returnedBytes` 在回填前计量 | 按最终对象迭代收缩；`returnedBytes` 为含自身的真实体积 |
| 候选恢复不重复建卡 | 恢复只认 `draft`；结果未知时直接放弃 pending | 不限状态找回；`KERNEL_*` 结果未知保留 pending（⚠️ 第三轮发现实际走 `pending/list` 仍查不到 finalized，已改为快照 get 恢复，见下） |
| 错误码不再依赖中文文案 | `from_kernel` 仍用连接层中文子串匹配 | **已在第三轮关闭**：`client::TransportError` 按错误链类型归类，不再用中文子串匹配（见下） |

> 注：以下为当时轮次的历史记录，多项已被后续轮次关闭或修订，现状以[验收记录](../design/agent-service-acceptance.md) §7.3 为准。

**遗留风险（未在本轮处理）**：`error.rs::from_kernel` 仍依赖连接层中文文案；`ask` 嵌套对象无字段白名单；`maxOpenWorkflowsPerProject` 检查与建 scope 之间存在竞态，属非严格预检；事件按 workflow/task 过滤发生在取窗口之后，窗口外历史匹配事件可能取不到；MCP 并发长轮询与内核重启恢复缺自动化。以上均在[验收记录 §8](../design/agent-service-acceptance.md)登记。

### 第三轮独立复核后的修订（同日）

第三份独立复核判定「不可交付」（4 项 P0、5 项 P1、2 项 P2 与文档冲突）。本轮在不改变 10 工具契约和内核 RPC 的前提下处理：

| 问题 | 现行实现 |
|---|---|
| 已定稿知识候选无法恢复 | 恢复改走 `knowledge/snapshot/list` + `knowledge/snapshot/get`，按 provenance 匹配全部状态卡；内核无单卡删除 RPC，候选随项目被级联清除后无法核对、超陈旧期会重建（已在契约 §2.5 写明） |
| `localOnly` 在提交回执缺失时丢失 | 回执缺失且策略未强制本地 → 约束未知；解析到远端返回 `POLICY_DENIED` |
| 幂等恢复结果未知与并发接管 | 新增 `phase` 与每步刷新；`.claim` 原子接管；`KERNEL_UNAVAILABLE` 且 `scopeId` 未落日志保留 pending 靠 tag 恢复；paused 只恢复知识路径内部暂停 |
| 控制回执重放复验失败放行 | `fetch_task(...).await?` 并复验归属，错误一律返回 |
| 输出预算布尔边界与截断标识 | 真实布尔/最坏占位复验、删节点或 gaps 置 `truncated=true`、单条事件逐级截断 + 终检、单任务结果附加字段后 `clamp_result` |
| 事件窗口断档误报 | `window_verdict`：内核实返满窗口才判截断，4500 条完整历史不再误报 `resyncRequired` |
| 控制提前失败残留 pending | Fresh 分支早退前 abandon；控制 RPC 仅明确业务错误放弃 pending |
| 错误码依赖中文文案 | 客户端新增 `client::TransportError`，`from_kernel` 按错误链类型归类（第二轮表中「未修」项于本轮关闭） |
| P2 小项 | `cleanup_scope` 改用 `.ignore_with_log`；`knowledge_propose` 提取 `ProposeDraft` 去掉 `too_many_arguments`；事件归属集合改 `HashSet` |
| Schema/契约偏差 | `task_status/result` 加 `anyOf`；`afterSeq < 0` 返回 `INVALID_ARGUMENT`；`description` 按字符计数；`null` 等同省略 |

> 注：以下为当时轮次的历史记录，多项已被后续轮次关闭或修订，现状以[验收记录](../design/agent-service-acceptance.md) §7.3 为准。

**遗留风险**：MCP 并发长轮询/内核重启自动化与 `maxOpenWorkflowsPerProject` 严格并发上限未做（P1-05）；日志全量扫描与事件前缀反复序列化未优化（P2-01）；`ask` 嵌套无白名单（按原样透传写入契约）；事件按 workflow/task 过滤发生在取窗口之后，窗口外历史匹配事件不可达；human 分支模型字段内核未接收；R06/R10/R11 真实内核用例仍缺。以上均在[验收记录 §7.2](../design/agent-service-acceptance.md)登记。第三轮修复后实跑：服务定向 70 + 27、CLI E2E 1，全量 `1417 passed / 0 failed / 3 ignored`（清空 `APIARIST_CONFIG`）。部分表述（`.claim`、每步刷新、返满 5000 即断档、布尔边界 3885/99）已被第四轮修订取代。
### 第四轮独立复核后的修订（2026-12-19 完成修复）

第四份独立复核（2026-12-18）判定仍「不可交付」：4 项 P0、7 项 P1、4 项 P2。本轮不改变 10 工具契约与内核 RPC/JSON/UI，集中修复幂等与恢复根因：

| 复核项 | 问题 | 本轮处置 |
|---|---|---|
| P0-01 | 回执缺失 retry 只查任务端点，未查默认核对端点 | `ensure_retry_local_only` 未知分支复用提交期同一份 `ensure_local_only`（任务模型 + 默认端点均须本地，否则 `POLICY_DENIED`）；新增真切换默认端点的集成用例 TC-I24 |
| P0-02 | `.claim` 过期重抢非原子、release 可误删 | 改为操作系统独占文件锁 `File::try_lock`（`<sha256>.lock`，`ClaimGuard` Drop 释放；不删锁文件、无过期抢占）；`task_submit`/`knowledge_propose` 持锁贯穿执行与恢复；新增存活锁持有者阻断接管用例 TC-I23 |
| P0-03 | 知识授权中间 RPC 未刷新，慢提交被误判残骸；暂停来源不可辨 | 持锁防止并发接管；`workflow_grant` 在 pause/catalog/scope get/set/每个 task create/tasks_created/resume 后刷新 pending；自动 resume 收紧为仅 `knowledge_ref` 且 `phase == paused_for_grant` |
| P0-04 | `KERNEL_ERROR` 被当零副作用 abandon；stop 失败仍重建；正常提交不校验任务数 | `KERNEL_UNAVAILABLE`/`KERNEL_ERROR` 创建失败一律保留 pending；stop 失败保留 `scopeId`；新增 `ensure_task_count` 并用于正常提交与恢复；恢复仅在 `stop_scope` 成功后允许重来 |
| P1-01 | 候选恢复忽略显式快照、来源，多命中取首张 | 拆分 `knowledge_propose_recover.rs`：显式快照限定、校验 `provenance.source == "external-agent"`、跨快照汇总，多命中返回 `CONFLICT` |
| P1-04 | 知识授权传输错误被改写为 `KNOWLEDGE_UNAVAILABLE` | `knowledge_error` 保留 `KERNEL_UNAVAILABLE` 的未知结果语义 |
| P1-06 | 最小事件/摘要缺最终终检 | `minimal_event_within` fallback 增加 `fits` 终检并退化到 `{"seq":seq}`；工作流摘要超限退化为固定最小对象 |
| P1-07 | 日志原子写与文案分类 | 拆分 `idempotency_write.rs`：`create_new`+`write_all`+`sync_all`、rename 遇占用短重试并清临时文件；`RequestConflict` 类型替代中文子串分类 |
| P2-02 | `waiting()` 结果被忽略等 | MCP 服务对异常退出返回错误；claim 相关 `.ok()` 随重写消失 |
| P2-04 | 文档过度承诺与边界数字错误 | 契约/验收/用例/使用说明同步：TC-U20 精确边界改 3876（3875 false=4096）、TC-U21 改 84（83 false=256）；撤回「返满 5000 即断档」「原子接管」「每步刷新保证唯一恢复者」等绝对表述 |

> 注：以下为当时轮次的历史记录，多项已被后续轮次关闭或修订，现状以[验收记录](../design/agent-service-acceptance.md) §7.3 为准。

**仍未关闭**：P1-03 工作流数量非原子预检；P1-05 事件过滤晚于最新窗口获取（恰好 5000 条完整历史仍可能被保守标 `resyncRequired`）；P2-01 Schema 与运行时（null/空白 ID/`nodeIds` 空数组）差异；P2-03 日志扫描/裁剪性能；R04–R06、R09–R16 所需真实故障注入/多实例/MCP 并发自动化；human 分支内核未接收 `model`；`ask` 嵌套无白名单；`unwrap_scan` 空跑未改脚本。详见[验收记录 §7.3](../design/agent-service-acceptance.md)。实跑：单元 70、集成 29、CLI E2E 1、全量 1419 passed / 0 failed / 3 ignored（18 个测试目标）（清空 `APIARIST_CONFIG`）。

### 第四轮后续补充修复（2026-12-19）

- **P2-01 关闭（除动态上限）**：`schemas.rs` 可选字段显式 nullable、可选枚举含 null、非空字符串加 `pattern: "\\S"`、`nodeIds` 加 `minItems: 1`；`input.rs::opt_str` 空白串改为 `INVALID_ARGUMENT`。新增 `schema_contract` 3 个单元测试。`maxBytes` 动态上限仍只由运行时按策略校验。
- **P1-03 部分关闭**：`workflow_scope.rs` 的 `acquire_project_admission` 改用本机用户临时目录 `apiarist-agent-service-locks/` 的 OS 独占锁（`try_claim_global`，约 2 秒重试后返回可重试 `CONFLICT`），`workflow.rs` 将「检查活跃上限 → `scope/create`」包在锁内；`workflow_admission` 集成用例改为两个不同 `journalDir` 的独立实例、上限 1、并发提交恰一成一拒。仍有限制：跨机器/不同 OS 用户无协调，内核仍无事务预留。
- **P1-05 部分关闭**：`queries_events.rs` 探测上限改为 5001；恰好 5000 条完整历史不再误报 `resyncRequired`；仅返满 5001 且首条晚于 `afterSeq+1` 才置 true。按 workflow/task 过滤仍晚于窗口获取，窗口外历史事件仍不可达（不改内核 RPC/SQL）。
- **`ask` 嵌套白名单关闭**：新增 `ask_shape.rs`，顶层仅允许 `question`/`options`/`multi`/`default_choice`/`human_timeout_ms`/`branches`，分支模板仅允许 `title`/`kind`/`command`/`model`，未知字段返回 `INVALID_ARGUMENT`；Schema 展开 `ask` 嵌套约束并声明 `additionalProperties:false`；TC-U26 覆盖。
- **P2-03 部分关闭**：`size_of` 改零分配计数写入器；事件裁剪与知识投影裁剪改二分最大前缀；事件视图改 owned 避免二次克隆。日志目录仍全量扫描（无索引缓存），`perf_gate.py` 未跑。\n- **故障注入自动化补强**：R04 半成品恢复（TC-I29）、R09 多快照歧义（TC-I26）、R10 真实内核 5000/5002 事件探测（TC-I27）、R11 五任务 4096 字节结果（TC-I28）已补真实内核集成用例。\n- **仍遗留**：日志目录全量扫描、传输级故障注入 R05/R06/R12/R14/R15/R16（需可编程故障代理）、human 分支 `model`、`unwrap_scan` 空跑、不同 `journalDir` 跨实例上限与窗口外历史过滤。本地模型编排复核后全量实跑：**1442 passed / 0 failed / 3 ignored（18 个测试目标）**；服务单元 75、集成 35、CLI E2E 1、orch_scope_create_tasks 6。新增：移除拿锁后的 15s 陈旧等待（TC-I30 真实 WS 故障代理覆盖 R05/R16）；human 任务 model 透传（TC-I31）。

### 第五轮后续：本地模型编排实战后的 worker 与核对修复（2026-12-19）

复用独立数据目录的真实 `apiarist serve` 与本地 `qwen3.8-27b` 派发 3 张单文件修复卡（纯文本卡轮次预算、空最终正文收尾摘要、`scope/create` 响应任务计数）。模型均落盘了完整文件并输出 `CLAIM:` 行，但旧核对器把三张卡都判 `failed`：`delivered_files` 每文件仅摘录前 1500 字符，核对器看不到文件中后段修改，且提示未说明 `model_output` 已由 `split_claim` 剥离 `CLAIM:` 行。协调者逐行复核三份交付均正确后落地并补充测试：

- **worker 轮次预算**：`worker/loop_chat/limits.rs::round_budget` 对非 JSON 纯文本描述按每 200 字符 +1 轮、加成封顶 16（即最多 24 轮），不足 200 字符与空白/非对象 JSON 仍为 8 轮；JSON 对象卡公式不变。新增单元与真实工具循环用例（TC-U28）。
- **空正文收尾摘要**：`TurnPolicy` 新增 `tools_enabled`；worker 交付文件已落盘、最终正文空且未取消时追加一条要求纯正文摘要与 CLAIM 的 user 消息，再跑至多 1 轮且不发送工具定义；失败仅告警并保留文件。`agent/turn.rs` 在该开关关闭时传 `tools: None`（TC-I32）。
- **scope 创建响应计数**：`orchestration/scope/create` 在任务与事件落库后重新 `get_scope` 返回 fresh scope，修复立即返回 `task_total=0` 的不一致；重建内核后真实 RPC 复验通过（TC-U30）。
- **核对输入与口径**：`delivered_files` 摘录上限 1500→10000 字符，`verify_input.rs` `FILE_HEAD_BUDGET` 8000→10000，`worktree/commit.rs` `HEAD_CHARS` 1500→10000；核对 system 提示说明 claim 由内核从最终正文提取（优先 `CLAIM:` 行，缺失时取正文前 200 字符），`model_output` 已剥离 `CLAIM:` 行，不得仅因缺 `CLAIM:` 字样判 fail（TC-U29）。

本轮不改任何内核 RPC 方法名/JSON 字段/UI，不新增 `unsafe`，生产代码零 `unwrap`/`expect`/`panic`。最终实跑（清空 `APIARIST_CONFIG`）：fmt/clippy 通过，`worker` 单测 50、`worker_tool_loop` 14、`agent_service` 35、`orch_scope_create_tasks` 6、全量 `cargo test --workspace` **1453 passed / 0 failed / 3 ignored（19 个目标）**，行数/文档/manifest 门禁通过；仍遗留项见[验收记录 §7.3.4](../design/agent-service-acceptance.md)（R06/R15、R12、R14、scope 创建非事务、P1-05 窗口外历史、日志缓存与 `perf_gate.py`、跨机器准入互斥等）。

### 第六轮后续：R06/R15/R12/R14 与 scope 部分失败故障注入（2026-12-19）

基线实跑（改动前，清空 `APIARIST_CONFIG`）：`cargo test --workspace` **1453 passed / 0 failed / 3 ignored（19 个测试目标）**。

- **真实编排**：隔离数据目录 + `qwen3.8-27b` 派发单文件任务卡（`scope-partial-failure-test`），交付 `scope_partial_failure.rs`（5530 字节）并输出 CLAIM；内核 verdict `verified`，协调者逐行复核后落地，仅 rustfmt 调整行宽，实跑通过。
- **R14**：新增 `journal_fault_injection.rs`，用测试二进制自身拉起辅助子进程制造 Windows 独占文件占用与持锁进程；验证 `save` 权限错误语义、旧记录完整、临时文件清理、占用解除后保存恢复，以及强制终止后 OS 锁自动释放可重领（TC-U31、TC-U32）。
- **R06/R15**：扩展 `fault_proxy.rs` 支持延迟、转发后丢响应与连续断连；TC-I33 把 `knowledge/scope/set` 延迟 22s 并在 pending `updatedAtMs` 超过 15s 后发起同键请求，确认约 3s 返回 `IDEMPOTENCY_IN_PROGRESS`、慢提交 ≥20s 后成功且 scope 未被停；TC-I34 丢 `resume` 响应并连续丢两次 `stop`，用户暂停后重放只恢复回执、保持 `paused` 不自动 resume。
- **scope 部分失败**：TC-I35 用真实 Store SQLite 触发器让第二个任务插入失败，验证保留 pending、重放先 stop 残骸再重建完整 2 任务工作流；不改变内核 scope+tasks 非事务语义。
- **R12**：TC-E02/E03 真实二进制 E2E 覆盖 MCP 并发长轮询不阻塞其他工具调用（capabilities <2s），以及内核被强制终止重启后同一 MCP 会话下一调用自动重连。
- **文档**：契约 §3、验收 §7.3.5、用例清单 TC-U31/U32、TC-I33–TC-I35、TC-E02/E03 已同步；`maxBytes` 仍仅运行时校验动态上限；P1-05 窗口外历史、日志扫描缓存、`perf_gate.py`、跨机器准入互斥、整机掉电持久性仍未关闭。
- **最终实跑**：fmt/clippy 通过；agent_service 单测 77 passed / 1 ignored；agent_service 集成 38 passed；MCP E2E 3 passed；全量 `cargo test --workspace` **1460 passed / 0 failed / 4 ignored（19 个测试目标）**（相对基线 +7 passed / +1 ignored）；行数/文档/manifest 门禁通过；`unwrap_scan.py` 仍空跑 0 文件，不计有效证据。

### 第七轮整改（2026-12-19，经 apiarist 编排派发本地模型执行）

外部独立复核（`target/review-2026-12-19/review-report.md`）指出 10 项 P1 与若干 P2/文档冲突；本 ADR 相关整改：
- **显式模型许可**：新增 `policy.allowExplicitModel`（默认 false）；false 时任一任务带非空 `model` 返回 `POLICY_DENIED`，在任何内核 scope/任务创建之前拒绝；只能靠 `role` 绑定模型。
- **写操作归属**：`cancel` / `retry` 经 `ensure_workflow_owned` 校验提交归属（日志已完成提交记录 caller+projectId+workflowId）；`taskVisibility=project` 下同项目其他调用方写操作返回 `POLICY_DENIED`，读仍共享；`caller` 下非本人一律 `NOT_FOUND`；历史控制回执重放同样复验归属。
- **结果脱敏与成本观测**：`task_result` 的 claim/evidence/artifacts 递归删除内部会话/端点字段并把本地绝对路径替换为 `<redacted-path>`；任务视图新增 `metrics`（inputTokens/outputTokens/totalTokens/modelCalls/localModelCalls/attempts/retries/elapsedMs/verificationTokens，缺失为 `"unknown"`）。
- **能力字段**：`apiarist_capabilities` 增 `serviceVersion`、`policy.taskVisibility`、`policy.capabilities.explicitModel`、`taskKinds`。
- **省略字段裁定（P2-4）**：`project_get` 由 `apiarist_project_list` 覆盖；`task_list` 由 `apiarist_task_status`（带 workflowId）+ `apiarist_events` 覆盖；`knowledge_projection`/`knowledge_evidence` 不单独暴露（v1 只返回 `knowledge_query` 投影，不返回 origins/proof/source）；`generate`/`analyze`/`summarize` 不内置（由外部 Agent 自行完成文本任务）；`goal`/`constraints`/`acceptanceCriteria`/`outputFormat` 由 `title`/`description` 与任务卡正文表达，不单列字段。
- 新增文档：`docs/integration/agent-service-tools.json`（静态工具 schema）、`docs/examples/agent-service-mcp-python.py`、`docs/handoff/agent-service-review/`（独立复核交接包）、`docs/research/agent-service-efficiency.md`（§14 成本与效率实测）。

## 验证

- 实现模块：`crates/apiarist-core/src/agent_service/`、`crates/apiarist-cli/src/mcp_server.rs`、`crates/apiarist-cli/src/commands/agent.rs`。
- 测试与实测记录：[验收记录](../design/agent-service-acceptance.md)、[用例清单](../design/agent-service-test-cases.md)、[交接包](../handoff/agent-service/README.md)。