# 对外 Agent 服务验收记录

记录时间：2026-12-18（含当日三轮复核修复后的复跑）。环境：Windows，仓库 `D:\codes\apiarist`；**未 commit**，改动留在工作区供审阅。只记录本机实跑；历史结果不替代复跑。

## 1. 自动化测试

> 注：本节与 §7.3.1 为多轮历史快照，计数随轮次变化；整改后最终实跑以 §7.3.6（2026-12-19）为准。

| 范围 | 命令 | 实际结果 |
|---|---|---|
| 单元测试 | `cargo test -p apiarist-core --lib agent_service` | `70 passed; 0 failed; ignored 0`（第一轮 8 项、第二轮 5 项、第三轮 7 项回归/边界用例，实跑于第三轮修复后） |
| 核心集成 | `cargo test -p apiarist-core --test agent_service -- --test-threads=1` | `27 passed; 0 failed; ignored 0`（约 28s；第三轮新增：已定稿候选恢复、缺失回执的 retry localOnly、控制重放复验失败拒绝、创建响应丢失恢复、并发陈旧接管） |
| CLI/MCP 端到端 | `cargo test -p apiarist-cli --test mcp_agent_service` | `1 passed; 0 failed` |
| 工作区全量 | `cargo test --workspace`（先清 `APIARIST_CONFIG`） | **`1417 passed; 0 failed; 3 ignored`，退出 0**（第三轮修复后实跑：core lib `944 passed / 1 ignored`、agent_service 集成 27、CLI 17+8+1、view 367 passed / 1 ignored 等）。第二轮曾报配置测试失败，第三轮复核定位为**环境变量污染**：shell 里的 `APIARIST_CONFIG` 与 `paths::data_dir()` 候选重合；清掉后 `15 passed; 0 failed`，属测试对进程环境的依赖，非本任务代码回归（见 §8） |

集成测试使用真实 `Store::open`、`AgentRuntime`、`Orchestrator::with_workers`、随机端口 axum WS 与两个独立假 OpenAI SSE Provider（捕获真实请求体）；CLI E2E 启动真实 `apiarist serve` 二进制并用真实 `rmcp` stdio 客户端交互。

## 2. 成本与效率观测

- 适配层自身不调用模型、不消耗 token；仅调用内核既有编排与知识 RPC。测试中「云端 mock 请求数为 0」由 Provider 侧捕获计数断言。
- 单元 0.5s 级；集成约 23s（含内核启动、两次真实 mock LLM 任务、知识发布/撤回、并发恢复、取消重试、角色核对用例）；CLI E2E 约 1.1s（拉起内核 + 握手 + 10 工具 list + 多次调用 + 3 次独立 CLI 进程）。
- 知识授权对照：带 `knowledgeRef` 的任务真实请求含 `KEEP_TEXT`、不含 `REVOKED_TEXT`，未产生额外模型调用。
- **仍未做**：真实外部模型/本地模型的 token 与耗时 A/B 对照（任务卡第十四节）。当前只有上述适配层开销观测，不能替代该实验。

## 3. 质量门禁实跑

| 门禁 | 实跑结果 | 判定 |
|---|---|---|
| `cargo fmt --all -- --check` | 退出码 0 | 通过。⚠️ 为达到该状态本轮执行过 `cargo fmt --all`，它同时重排了 3 个**既有未跟踪文件**（`commands/project/intake.rs`、`project_preview/{flow,mod}.rs`）的空白与换行；无语义改动，但属于任务范围外的触碰，需复核 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 退出码 0（`Finished dev profile`，无 warning/error） | 通过 |
| `bash scripts/check_rs_lines.sh` | `PASS: 所有 crates/**/*.rs 均 < 300 行，无豁免` | 通过（本轮把 `knowledge.rs`、`queries.rs` 拆出 `knowledge_propose.rs`、`queries_events.rs`） |
| `python scripts/unwrap_scan.py --gate` | 输出「0 个文件 / 门禁通过」 | **已核实有效（2026-12-19 正向对照）**：脚本扫到 641 个生产文件；临时探针文件含 1 处 `.unwrap()` 时 `--gate` 输出「1 个文件 / unwrap=1」并 exit 1，移除后 exit 0，故「0 个文件」表示生产代码零 panic 点而非空跑。补充证据：`rg '\.unwrap\(\)|\.expect\(|panic!\|todo!\|unimplemented!'` 扫本轮生产文件，命中全部位于 `agent_service/tests/**`，生产代码 0 处 |
| `python scripts/gen_integration_manifest.py --check` | 通过 | 通过 |
| `python scripts/check_docs.py --gate` | 通过（见 §4） | 通过 |
| `python scripts/perf_gate.py --gate` | 第二轮复核时补跑：5 对通过、噪声对 0 | 通过，但**不能证明本服务无运行时性能回归**：脚本默认用同一工作区、同一条 `cargo build --workspace` 做两臂比较（`scripts/perf_gate.py:158-170`），两臂等价 |
| `bash scripts/ui_test_inventory.sh --gate` | 不适用 | 本轮无 UI 改动 |

## 4. 复跑命令

```powershell
$cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe"
& $cargo test -p apiarist-core --lib agent_service
& $cargo test -p apiarist-core --test agent_service -- --test-threads=1
& $cargo test -p apiarist-cli --test mcp_agent_service
& $cargo clippy --workspace --all-targets -- -D warnings
python scripts/check_docs.py --gate
python scripts/gen_integration_manifest.py --check
```

日志：`target/agent-service-*.log`（构建产物，不提交）。

## 5. 示例与冒烟

- `apiarist agent tools --config docs/examples/agent-service.toml` 实测成功（10 个工具定义）。
- 冒烟脚本实测：临时 `APIARIST_DATA_DIR` + 真实 `apiarist serve` + 示例策略副本（仅改 `journalDir`），输出 `{"ok":true,"callerId":"external-agent-demo","allowedProjects":1,"toolCount":10,...}`，退出码 0。

## 6. 尚未自动验证的场景（人工验收项）

| 场景 | 为什么没自动化 | 建议验收方式 |
|---|---|---|
| D：真实本地模型在临时 Git 项目上改代码并跑测试 | 需要一台配好本地模型（非 mock）的内核；CI 环境无模型 | 在装有本地模型的机器上，用策略示例跑 2–3 个真实任务，记录 token/耗时/人工干预 |
| F：本地模型停摆、连接断开、内核重启 | 需要可控进程暂停/断网；当前只覆盖「连接失败 → `KERNEL_UNAVAILABLE`」与 MCP 每调用重连 | 手动 `kill -STOP` 模型进程或断开端点，观察错误码与恢复 |
| G：协调者退出后批量任务继续 | 需要长任务与中途退出主会话 | 提交 5 个长任务后关闭客户端，隔时重连查 status/events |
| H（审批分支）：等待本地审批、拒绝 | 审批卡片属 GUI 交互，适配层只暴露 `waitingFor=approval` | 在桌面版触发权限审批，确认外部 Agent 看到 `waitingFor` 并停止轮询 |

## 7. 审计修复对照（第一轮）

| 审计问题 | 修复 | 回归用例 |
|---|---|---|
| command/human 任务角色绑定或显式远端模型绕过 localOnly | 预检纳入显式模型与角色绑定核对模型 | TC-I12 |
| knowledgeRef 允许 command、pipeline 依赖丢失 | v1 只允许全 llm + fanout/copilot，显式拒绝并说明 | TC-U08 |
| 半成品编排被当作已受理回执 | 记录期望任务数；不足则停掉重来；paused 且任务齐则 resume | TC-U17、TC-I06 |
| 幂等日志 save 非原子（删后改名） | 改为同盘 rename 原子替换 | TC-U16 |
| 知识候选 pending 永久卡死 | 按 provenance 从内核待找回；超龄放弃重来 | TC-I11（重放）+ 超龄分支 |
| MCP 单锁阻塞与断线后全失效 | 每次工具调用独立连接（含启动自检） | TC-E01 |
| 错误码依赖中文文案猜测 | 只按连接层事实归类，业务错误统一 `KERNEL_ERROR`；终态/可重试由状态判定 | TC-I07 |
| 工作流结果每任务各自限额 | 整体预算均分到任务 | 契约 §2.2（实现改动） |
| 事件/知识投影超限仍可超预算 | 事件从最旧丢弃并置 `hasMore`；知识预算计入整包体积 | TC-U12 |
| 事件窗口断档静默 | `resyncRequired` 显式提示 | 契约 §2.2 |
| 知识候选省略 snapshotId 可能选错项目 | 只在本项目快照中取最新 | TC-I11 |
| 模型列表未受策略约束 | 新增 `models.visibleEndpoints` | 契约 §2.1.1 |
| 同项目跨调用方可互相操作任务 | 新增 `policy.taskVisibility=caller` | TC-I13 |

## 7.1 第二轮独立复核修复对照（⚠️ 「P0 全修」结论已被第三轮复核撤回，见 §7.2）

| 复核编号 | 问题 | 修复 | 回归用例 |
|---|---|---|---|
| P0-01 | 归属判定只看日志目录，多调用方共用默认目录时 `taskVisibility=caller` 失效 | 日志记录新增 `caller` 字段，`owns_workflow`/`owned_workflows` 逐条核对 caller 与 done 状态；空 caller 一律拒绝；控制回执重放也复验当前策略 | TC-U19、TC-I14 |
| P0-02 | 不带 `workflowId/taskId` 的项目级事件查询未按 caller 过滤 | caller 模式下先用 `owned_workflows` 取归属集合，再在匹配阶段过滤；契约写明 | TC-I14 |
| P0-03 | 非 llm 任务的显式模型只做预检、不写进内核任务，预检与真实核对模型不一致 | 预检结果直接写入任务 payload（llm 必写，command/human 有解析结果就写）；knowledgeRef 只取 llm 解析；retry 按提交期 localOnly 复检 | TC-I15 |
| P0-04 | 事件裁剪保留最新、丢最旧，cursor 却推到窗口末尾 → 永久漏读 | 改为「从最早事件开始装连续前缀」，cursor 只推进到实际交付位置，`hasMore` 按剩余条数；单条超限退化为最小表示；预算按整响应对象计量 | TC-U12 重写 |
| P0-05 | 陈旧期内的 pending 也会被立即清理，可打断正在逐条建任务的活跃编排 | 原为 15s 内一律 `IDEMPOTENCY_IN_PROGRESS`；本轮已改为「存活持有者由 OS 文件锁阻止，拿锁即恢复」，见 §7.3.3；优先用记录里的 `scopeId`；`expected_tasks` 缺失时只接受非空任务并标注 `recoveredWithoutExpectedTasks` | TC-U17、TC-I16、TC-I30 |
| P0-06 | 工作流结果与知识投影按数组量预算，整体仍可超限 | 两者都改为「组装最终对象 → 量体积 → 收缩」，知识 `returnedBytes` 为含自身的真实体积 | TC-U21（知识）；工作流多任务整体预算缺少真实 `task_result` 端到端用例，见 §7.2 |
| P0-07 | 候选恢复只认 `draft`，已裁定候选找不回；建卡结果未知时直接放弃 pending | 第二轮只删了适配层过滤，实际走 `knowledge/pending/list` 仍查不到 finalized；**第三轮改为逐快照 get 恢复**并新增 TC-I18 | 契约 §2.5、TC-I18 |
| P1-01 | 控制请求业务拒绝后仍留 pending，重放会把拒绝洗成「取消成功」 | 早退前放弃 pending；取消成功判据改为 `cancelled/stopped` | TC-I17 |

## 7.2 第三轮独立复核修复对照

第三轮复核判定「不可交付」：4 项 P0、5 项 P1、2 项 P2 与文档冲突。以下为本轮处置（改动均未 commit，留在工作区）。

| 复核编号 | 问题 | 本轮修复 | 回归用例 |
|---|---|---|---|
| P0-01 | 候选恢复调用 `knowledge/pending/list`，SQL 排除 `finalized`，定稿候选查不到会重复建卡 | 恢复改为 `knowledge/snapshot/list` + 逐快照 `knowledge/snapshot/get`，按 provenance（callerId + requestId + 标题 + 正文）匹配全部状态卡；`requiresReview` 按实际状态；陈旧 pending 用 `.claim` 原子接管 | TC-I18 |
| P0-02 | `control.rs` 读提交回执失败/缺字段时 `localOnly` 归 false，retry 可跳过本地预检 | 回执缺失且策略未强制本地时视为「约束未知」：解析到远端 → `POLICY_DENIED`，本地端点才放行；`localOnly=true` 或策略强制仍走原 `ensure_local_only` | TC-I19 |
| P0-03 | 创建响应丢失即 abandon；并发判陈旧无原子接管；合法慢提交 >15s 被误判；paused 不区分内部/用户暂停 | 记录新增 `phase`；知识路径每步刷新 `updated_at`；`claim_recovery`（`create_new` 独占 `.claim`，过期可重抢）保证只有一个恢复者；`scope_id` 未落日志且 `KERNEL_UNAVAILABLE` 保留 pending 靠名称 tag 恢复；只有知识路径且 `phase != running` 的 paused scope 才被恢复阶段 resume | TC-I21、TC-I22 |
| P0-04 | `recheck_replay_visibility` 对 `fetch_task` 任意 `Err` 返回 `Ok(())` | 改为 `fetch_task(...).await?` 并做归属复验，查询失败/任务不存在返回错误 | TC-I20 |
| P1-01 | 布尔占位差 1 字节导致 4097/257 越界；删 gaps/nodes 未置 `truncated`；最小事件无终检；单任务附 note 后超预算；固定字段无降级 | 探测用更长占位、最终对象按真实布尔值复验；删任何节点/缺口置 `truncated=true`，仍不符退化为 `fallback_catalog`；`with_returned_bytes` 迭代至不动点；单条事件按 200/80/32/8/0 字符逐级截断并复验，最后退化为仅 seq 核心；`clamp_result` 在单任务附加字段后复验并逐级降级 | TC-U20、TC-U21、TC-U23 |
| P1-02 | `reached_cap = fetch >= 5000` 未看内核实返数，4500 条完整历史误报断档 | `window_verdict`：只有内核实返满 `fetch` 才算截断，`fetch>=5000 && truncated && 首条晚于 after` 才 `resyncRequired=true` | TC-U22 |
| P1-03 | 控制 Fresh 分支查询/归属校验早退残留 pending；控制 RPC 错误统一 abandon | 早退前 `abandon`；控制 RPC 仅明确业务错误放弃 pending，连接层未知结果保留 | TC-I17 |
| P1-04 | `from_kernel` 靠中文子串归类连接错误 | 客户端新增结构化 `client::TransportError`（connect/发送/读取/关闭），`from_kernel` 按错误链类型判定；`ServiceError` 实现 `Display` | 无新增自动化用例（编译与全量回归通过） |
| P2-01 | 日志全量扫描、事件归属 Vec、前缀反复复制 | 归属集合改 `HashSet`；其余（目录扫描索引、增量预算）**未改**，列为遗留性能项 | — |
| P2-02 | `workflow_scope.rs` `let _ =` 丢弃 stop RPC；`knowledge_propose` 参数豁免 | 改 `.ignore_with_log("清理半成品编排失败")`；提取 `ProposeDraft` 具名结构去掉两处 `too_many_arguments` | Clippy 通过 |
| Schema/契约偏差 | `task_status/result` 未声明 ID 必填；`afterSeq` 负数静默归零；`description` 字符 vs 字节 | Schema 加 `anyOf`；`afterSeq < 0` 返回 `INVALID_ARGUMENT`；`description` 按字符计数；可选字段 `null` 等同省略写入契约 | 无新增自动化断言；仅文档与 Schema 对齐 |
| 文档冲突 | TC-U12 仍写「删最旧」；事件完整性标符合；验收 §7.1 写 P0 全修；契约候选不限状态承诺与 SQL 冲突 | 均已按现行实现改写；事件完整性标为「部分偏差（窗口外历史匹配事件不可达）」；已定稿候选恢复承诺改为与实际实现一致 | 本文档与契约、用例清单 |

**本轮仍未关闭 / 未验证（如实登记）**：

- **P1-05 MCP 并发、长轮询、内核重启与严格并发上限**：仍缺自动化；`maxOpenWorkflowsPerProject` 仍是两个独立 RPC 的非原子预检。对应 reviewer 要求的 R12。
- **R06**（知识授权逐条建任务超过陈旧期不被误停）、**R10**（真实内核 4500/5000 事件断档）、**R11**（五任务 4096 字节真实 `task_result` 端到端）尚无真实内核自动化用例；当前由单元测试分别覆盖 `window_verdict`、`fit_events_to_response`、`clamp_result` 逻辑层。
- **P2-01 性能**：日志目录每次全量扫描解析、事件前缀收缩重复序列化未优化，也无真实负载量测；`scripts/perf_gate.py --gate` 用户本轮未重启工作区进程，未重跑（且默认两臂同源，本不能证明运行时性能）。
- **非 llm 模型语义**：`workflow.rs` 对非 llm 的显式模型与角色绑定仍是优先级选择（非两者各自校验）；human 分支 model 已于本轮关闭（§7.3.3 TC-I31）。
- **ask 嵌套字段**：已在第四轮后续修复关闭——顶层仅允许 `question`/`options`/`multi`/`default_choice`/`human_timeout_ms`/`branches`，分支模板仅允许 `title`/`kind`/`command`/`model`，未知字段返回 `INVALID_ARGUMENT`；Schema 同步声明 `additionalProperties:false`（见 §7.3）。
- **候选被项目级清除**：内核无单卡删除 RPC，若候选随项目数据级联删除，恢复无法核对（与「从未建卡」不可区分），超陈旧期会重新建卡；已写入契约 §2.5。
- `scripts/unwrap_scan.py --gate` 仍空跑（「0 个文件」），不能作为零 panic 证据；替代以 `rg` 扫描生产文件，禁止调用命中均在 `tests/**`。

## 7.3 第四轮独立复核（2026-12-18）修复对照

第四轮复核判定仍「不可交付」（4 P0、7 P1、4 P2）。本轮只处理恢复、幂等、localOnly 与测试有效性根因，未扩大工具面；改动均未 commit。上表 §7.2 中关于 `.claim`、回执未知仅查任务端点、「每步刷新」「返满 5000 即截断」的表述已被本节取代，以本节为准。

| 复核编号 | 问题 | 本轮修复 | 回归用例 / 证据 |
|---|---|---|---|
| P0-01 | 回执缺失时 localOnly 的「约束未知」分支只查任务端点，未查默认核对端点 | `control.rs::ensure_retry_local_only` 未知分支改为复用提交期同一份 `ensure_local_only`（任务模型 + 默认端点都须本地），失败返回 `POLICY_DENIED` 并提示换新 requestId；`retry` 前预检同样覆盖默认端点 | 新增 `local_only_and_roles::retry_with_missing_receipt_rejects_remote_default_endpoint_too`（真实把 `_apiarist/model/default` 切到 `cloud-mock`，断言拒绝且零云请求）；`--test agent_service` 29 通过 |
| P0-02 | `.claim` 过期重抢「检查→删除→创建」非原子；release 可能删新持有者占位 | `idempotency_claim.rs` 重写为操作系统独占文件锁 `std::fs::File::try_lock`（锁文件 `<sha256(key)>.lock`），`ClaimGuard` 随 Drop 自动释放；不删锁文件、无过期重抢、无迟到释放误删。`task_submit` 与 `knowledge_propose` 持锁贯穿登记/恢复/执行；恢复者先拿锁再重读记录确认仍陈旧 | 新增 `stale_takeover::live_lock_holder_blocks_takeover_even_when_record_is_old`（自开锁模拟存活持有者，记录做旧 120s，断言 `IDEMPOTENCY_IN_PROGRESS` 且残缺 scope 未被 stop）；`stale_takeover` 收紧为只允许 `IDEMPOTENCY_IN_PROGRESS` 并断言同 tag scope 总数、日志 done、requestHash 不变 |
| P0-03 | 知识授权路径 pause 到首个 task/create 之间多个 RPC 不刷新 pending，累计 >15s 会被误判残骸停止 | 持锁使活跃提交不可能被第三方接管；`workflow_grant.rs` 在 pause、catalog、scope/get、scope/set、每个 task/create、tasks_created、resume 成功后都刷新 pending。自动 resume 条件收紧为 `knowledge_ref.is_some() && phase == Some("paused_for_grant")`；`tasks_created` 之后不再自动 resume，避免响应丢失后误解除用户主动暂停（P1-02） | 静态确认 + 全量回归；真实累计 >15s 的确定性故障注入仍缺（见 R06） |
| P0-04 | `KERNEL_ERROR` 被当作零副作用直接 abandon；stop 失败仍可重建；正常提交不校验任务数 | `workflow.rs` 对 `KERNEL_UNAVAILABLE`/`KERNEL_ERROR`（内核可能已建 scope 后中途建任务失败）一律保留 pending；知识路径 stop 失败保留 scopeId 不清零；新增 `ensure_task_count`，普通与知识路径正常提交及恢复都校验实际任务数。`workflow_scope.rs` 新增 `stop_scope() -> Result`，恢复路径仅在 stop 成功后才返回 `Recovery::None`，失败返回 `KERNEL_ERROR` 保留 pending | 全量回归；部分失败/stop 失败的故障注入用例仍缺（见 R04、R05） |
| P1-01 | 候选恢复忽略显式 snapshotId 与 provenance.source，多命中静默取首张 | 拆出 `knowledge_propose_recover.rs`：显式传快照只查该快照；校验 `provenance.source == "external-agent"`；跨快照汇总，0 张重来、1 张恢复、多张返回 `CONFLICT`；恢复前移到持锁且超陈旧期之后 | TC-I18 保持通过；多快照歧义自动化仍缺（见 R09） |
| P1-02 | `phase != running` 无法区分内部暂停与用户主动暂停 | 见 P0-03：只对 `paused_for_grant` 自动 resume；`tasks_created` 之后不确定状态保留暂停 | 恢复逻辑单元/集成覆盖；R15 响应丢失场景仍缺 |
| P1-03 | 工作流数量非原子预检 | `workflow_scope.rs` 新增项目级准入锁 `acquire_project_admission`，锁文件放在本机用户临时目录 `apiarist-agent-service-locks/`（`try_claim_global`），`workflow.rs` 把「查活跃数 → `scope/create`」包在同一锁内，等待重试最多约 2 秒后返回可重试 `CONFLICT`；本机同用户、即使 `journalDir` 不同的多实例并发也不再突破上限 | `workflow_admission::concurrent_submits_respect_open_workflow_limit_across_journal_dirs`（两个独立服务实例、不同 `journalDir`、上限 1，断言一成一拒且仅 1 个活跃 scope）。仍有限制：跨机器/不同 OS 用户无协调、内核未做事务预留 |
| P1-04 | 知识授权 RPC 传输错误被包装成 `KNOWLEDGE_UNAVAILABLE`，丢失未知结果语义 | `workflow_grant.rs::knowledge_error`：`KERNEL_UNAVAILABLE` 原样保留，其余包为 `KNOWLEDGE_UNAVAILABLE`；`KERNEL_ERROR` 在创建路径按结果未知保留 pending | 静态确认；R16 真实传输故障注入仍缺 |
| P1-05 | 事件过滤晚于项目最新窗口获取，5000 满窗可能误报断档 | 交付窗口仍为 5000，但内部探测多取 1 条（5001）：内核恰好返回 5000 即完整历史，不再误报；返满 5001 且首条晚于 `afterSeq+1` 才置 `resyncRequired=true`；`first<=afterSeq+1` 确定无漏读。**事件按 workflow/task 过滤仍晚于窗口获取，窗口外历史仍不可达**（未改内核 RPC/SQL），契约 §2.2 已写明 | `output_budget::window_verdict_reports_gap_only_when_kernel_actually_truncated` 更新（恰好 5000、5001 满窗、首条=after+1 等） |
| P1-06 | 最小事件、最小知识骨架、工作流摘要缺最终预算终检 | `inspect_output.rs::minimal_event_within` 末尾 fallback 增加 `fits` 终检并退化到 `{"seq":seq}`；`queries.rs` 摘要仍超限时退化到固定最小对象 | 边界用例改精确；真实五任务 4096 端到端仍缺（R11） |
| P1-07 | 日志原子可见性改善但 Windows 占用/掉电未证 | 拆出 `idempotency_write.rs`：`create_new` + `write_all` + `sync_all` 落盘，`rename` 遇 `PermissionDenied` 短重试 4 次，失败清理临时文件；`RequestConflict` 独立错误类型替代中文文案分类，`journal_ops.rs` 用 `downcast_ref` | TC-U23/日志并发单测 + 全量；Windows 占用/强制中断仍缺（R14） |
| P2-01 | JSON Schema 与运行时（null、空白 ID、nodeIds 空数组）差异；`ask` 无嵌套白名单 | `schemas.rs` 为全部可选字段显式允许 `null`（可选枚举 `enum` 含 null），必填/可选非空字符串加 `pattern: "\\S"`；`nodeIds` 加 `minItems: 1`；`input.rs::opt_str` 对空白串改为 `INVALID_ARGUMENT`（此前静默视为省略），与 Schema 一致；`ask_shape.rs` 对 `ask` 顶层与分支模板做字段白名单并在 Schema 展开嵌套约束（`additionalProperties:false`），`workflow_parse.rs` human 分支调用；新增 `schema_contract` 单元测试 | 4 个单元测试（含 TC-U26）；`maxBytes` 动态上限仍只由运行时校验，Schema 只声明下限 |
| P2-02 | 个别结果静默忽略（`mcp_server` waiting、claim/恢复 `.ok()`） | `mcp_server.rs` 对 `running.waiting().await` 显式返回错误（`MCP 服务异常退出`）；claim `.ok()` 随文件锁重写消失 | 静态确认 |
| P2-03 | 日志扫描与预算裁剪重复拷贝性能 | `size_of` 改为 `io::Write` 计数写入器，预算探测不再分配中间字符串；事件裁剪先试全量再二分最大前缀，事件视图改 `event_view_owned` 消除二次克隆；知识投影的 gaps/nodes/sentences 同样改为二分最大前缀，保持精确字节语义；`inspect_events.rs` 拆出控制文件长度 | 新增 `size_of_matches_serialized_length_without_allocating_string`；日志目录仍每次全量扫描（无索引缓存），`perf_gate.py` 未跑（默认两臂同源构建，不能证明适配层运行时性能） |
| P2-04 | 文档过度承诺、边界数字与文件归属错误 | 同步本文件、契约、用例清单、usage 与 ADR 0032：撤回「原子接管 / 每步刷新保证唯一恢复者 / 布尔边界已覆盖 / 返满 5000 即断档」等绝对表述；TC-U20 边界改 3876（3875 false=4096）、TC-U21 改 84（83 false=256）；修正 TC-I18/I22 文件归属与新用例 | 文档门禁 `check_docs.py --gate` |

### 7.3.1 测试与门禁实跑（2026-12-19 复核后重跑）

> 注：历史轮次快照，已被后续实跑取代。

清空 `APIARIST_CONFIG` 后执行：

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 退出 0 |
| `cargo test -p apiarist-core --lib agent_service` | 75 passed / 0 failed / 0 ignored |
| `cargo test -p apiarist-core --test agent_service -- --test-threads=1` | 35 passed / 0 failed / 0 ignored（本轮 TC-I30 后） |
| `cargo test -p apiarist-cli --test mcp_agent_service` | 1 passed / 0 failed |
| `scripts/check_rs_lines.sh` | PASS（全部 <300 行） |
| `cargo test --workspace` | 1442 passed / 0 failed / 3 ignored（18 个测试目标，本地模型编排修复后实跑：core lib 952/1 ignored、agent_service 集成 35、view 371/1 ignored、orch_scope_create_tasks 6 等） |
| `python scripts/check_docs.py --gate` | 退出 0（68 entries, 1088 local links） |
| `python scripts/gen_integration_manifest.py --check` | 退出 0（一致 + 引用自检通过） |
| `python scripts/unwrap_scan.py --gate` | 仍空跑「0 个文件」，不计为有效证据；改用生产文件定向 `rg` 禁止调用扫描 |

### 7.3.2 第四轮后仍未关闭（如实登记）

- **R04/R05**：半成品恢复由 TC-I29 覆盖；R05/R16 已由 TC-I30 用真实 WS 故障代理覆盖（`knowledge/scope/set` 断连一次：错误码保留 `KERNEL_UNAVAILABLE`、`retryable=true`，stop 同连接失败保留 pending，换直连服务同键重放立即恢复）。**真实 scope 创建中途部分失败**仍缺确定性注入（内核 `orchestration_scope_edit.rs` 的 scope+tasks 创建仍未事务化，未改内核）。
- **R06**：真实知识授权路径累计 >15s、单次 RPC >15s 不被误停的自动化未补；当前正确性依赖「执行期间持有 OS 文件锁，恢复者拿不到锁」。
- **R09/R10/R11 已补真实内核自动化**：多快照歧义 `CONFLICT`（TC-I26）、真实内核 5000/5002 条事件探测（TC-I27）、五任务 4096 字节结果预算（TC-I28）。**R12/R14/R15 仍缺传输级故障注入**：MCP 并发长轮询与内核重启、Windows 日志文件被占用/强制中断、resume 响应丢失后用户再暂停；`knowledge/scope/get|set` 传输失败分类已由 TC-I30 覆盖（经故障代理丢弃 `set` 连接）。**R13** 已补共享 journalDir 多实例并发上限集成用例；不同 journalDir 跨进程上限仍无法保证（P1-03 部分关闭）；窗口外历史过滤仍不可达（P1-05 部分关闭）。
- **Schema 与运行时**：P2-01 已对齐（可选字段 nullable、空白串统一拒绝、`nodeIds` 有 `minItems:1`）；仅 `maxBytes` 动态上限由策略运行时判定，Schema 无法静态表达。
- **性能（P2-03，部分）**：输出预算探测已改为零分配计数 + 二分最大前缀（事件/知识投影），事件视图不再二次克隆；但日志目录仍每次全量扫描解析，跨调用索引缓存未做；`scripts/perf_gate.py --gate` 未运行（默认两臂同源构建），不作性能合格结论。
- **非 llm 模型语义**：非 llm 仍按显式模型优先于角色绑定；human 分支 model 已关闭（见 §7.3.3 TC-I31）。`ask` 嵌套字段白名单已在第四轮后续修复关闭。
- **候选删除边界**：项目级联删卡或项目/需求/快照本身失效时恢复不可核对；后者提交会先返回 `NOT_FOUND`，契约已补前提。

### 7.3.3 2026-12-19 本地模型编排复核后的追加修复

使用真实 `apiarist serve`（独立临时数据目录）+ 项目通知 + 本地模型 `qwen3.8-27b` 执行任务卡，模型交付经人工复核后落地：

| 问题 | 根因 / 修复 | 用例 / 证据 |
|---|---|---|
| 传输失败后同键重试误报 `IDEMPOTENCY_IN_PROGRESS` ~15s | `workflow_recover::recover_submit` 与 `knowledge_propose` 仍保留旧「15s 未刷新才恢复」时间门槛，与操作系统文件锁语义重复；拿锁即说明原持有者已退出，现移除提交与候选两条路径的陈旧时间等待，并同步调整 `idempotency_recovery` 旧用例为「无锁持有者立即恢复、持锁者由 TC-I23 阻止」 | TC-I30（`transport_faults.rs`，经真实 WS 故障代理在 `knowledge/scope/set` 丢连接一次：`KERNEL_UNAVAILABLE` 可重试，换直连服务同键重放立即恢复）；`idempotency_recovery` 35 项与全量 1442 passed |
| R05/R16 缺真实传输故障自动化 | 新增 `fault_proxy.rs`（本地 WS 透明转发，按 method 只丢一次连接并关闭两端）与 `transport_faults.rs`（TC-I30），同时覆盖 `KERNEL_UNAVAILABLE` 不被改写、失败时 `stop_scope` 也因连接断开失败从而保留 pending、同键重放恢复成功 | TC-I30 实跑通过（0.39s） |
| human 任务显式 `model` 落库丢失 | 新增 `Store::create_human_task_with_model(scope_id,title,model,parent_session_id,ask)`；原 `create_human_task` 保留为 `model=None` 薄委托；`orchestration_scope_edit.rs` 与 `tools/orch/create.rs` 的 human 分支改传 `spec.model.as_deref()` | TC-I31（`tests/orch_scope_create_tasks.rs::human_task_keeps_explicit_model`）；`orch_scope_create_tasks` 6 passed |

**本轮仍遗留**：R06/R15 真实 >15s 慢提交与 resume 响应丢失再暂停的计时注入；R12（MCP 并发长轮询与内核重启）；R14（Windows 日志占用/强制中断）；日志目录全量扫描与 `perf_gate.py`；窗口外历史事件不可达（需内核正向分页）；`maxBytes` 动态上限 Schema 表达；跨机器/不同 OS 用户准入互斥。**真实使用问题**（记录在产品改进清单）：worker 对非 JSON 任务描述回退 8 轮预算，与 CONTRIBUTING 要求前置 `card.md` 文本提示的写法冲突，导致探索型任务 8 轮耗尽；qwen3.8-27b 在本任务中多次写完交付文件后不输出最终正文/CLAIM，核验器因此把已落盘完整文件判为 failed；`orchestration/scope/create` 响应 `task_total=0` 与实际创建任务数不一致，需刷新后查询。（上述三项与核对器摘录截断/CLAIM 口径问题已由 §7.3.4 处理。）

### 7.3.4 2026-12-19 本地模型编排续战：worker 与 scope/create 修复

**基线实跑（改动前，清空 `APIARIST_CONFIG`）**：`agent_service` 35 passed、`orch_scope_create_tasks` 6 passed；`cargo test --workspace` **1445 passed / 0 failed / 3 ignored（19 个测试目标）**（与 §7.3.1 的 1442 / 18 目标不一致，以当前仓库实跑为准）；fmt、clippy、行数、文档、manifest、unwrap 门禁通过，`OpenConsole=0`。

**真实编排实跑**：复用隔离数据目录 `%LOCALAPPDATA%\apiarist\data-orch-20261219`（项目根 `D:\codes\apiarist`，隔离 `none`），模型 `qwen3.8-27b`，派发 3 张单文件 JSON 任务卡（`files_allow` / `selfcheck`）：

| 任务 | scope / task | 交付产物与模型交付 | 旧核验 verdict / 协调者复核 |
|---|---|---|---|
| A 纯文本卡轮次预算 | `850413e8-cbde-4d88-85c9-d5e6c9d4f209` / `feb83d66-5e26-4431-8461-0cec228ca651` | 交付 `limits.rs`（6351 字节）；最终正文有 `CLAIM:` 行，usage prompt 8774 / completion 1580 / reasoning 905 | `failed`：核对器只看到新增常量，未看到 `round_budget` 函数体；逐行 diff 确认公式与注释精确正确，已落地并补测试 |
| C scope/create 计数 | `01c2dbb7-54b9-4522-93cd-f7421380ca14` / `251fdab7-978b-427a-b17c-4129f1b1b347` | 交付 `orchestration_scope_edit.rs`（9136 字节，195 行）；最终正文有 `CLAIM:` 行，usage 9576 / 486 / 26 | `failed`：核对器正文摘录仅到 `scope/update` 开头，看不到 create 分支改动；逐行复核确认 `get_scope` 重读及 `Ok(None)`/`Err` 分支精确正确，已落地并补测试 |
| B 空最终正文收尾摘要 | `dc356bca-7984-47ea-9822-12e4e58ff1e2` / `8812ea54-a178-4b00-87b6-f3fefdffae4a` | 交付 `mod.rs`（272 行）；最终正文有 `CLAIM:` 行，usage 11833 / 2842 / 2118 | `failed`：核对器只见 `mod.rs` 开头、未看到 `run_inner` 新逻辑，且抱怨 `model_output` 缺 `CLAIM:` 行（该产物已被 `split_claim` 剥离 CLAIM 行）；逐行复核条件、`max_rounds=1`、`tools_enabled=false` 与 warn 逻辑精确正确，已落地并补测试 |

**落地修复与测试**：

| 问题 | 修复 | 用例 / 证据 |
|---|---|---|
| worker 纯文本 description 只有 8 轮预算 | `worker/loop_chat/limits.rs` 从 `mod.rs` 纯搬移后改 `round_budget`：非 JSON 文本按 `min(500, 8 + min(16, floor(chars / 200)))` 计（不足 200 字符仍 8，纯文本至多 24）；空白、JSON 非对象与字段类型不符回退 8；JSON 对象仍按 `files_allow + selfcheck` 计数 | `src/worker/loop_chat/tests.rs` 3 个纯文本用例；`tests/worker_tool_loop/rounds.rs::worker_plain_text_description_scales_round_budget`（2003 字符→预算 18，11 次请求成功） |
| worker 交付文件已落盘但最终正文为空时无收尾机会 | `agent/policy.rs` 新增 `TurnPolicy.tools_enabled`；`agent/turn.rs` 在其为 false 时不发工具定义；`loop_chat/mod.rs` 在正文空、交付文件非空且 `last_stop != cancelled` 时追加 `SUMMARY_CONTINUE_TEXT` user 消息并再跑至多 1 轮（`tools_enabled=false`）；成功并入正文/usage/stop_reason，失败 `warn` 并保留已落盘文件 | `tests/worker_tool_loop/summary_turn.rs`（8 轮写文件 + 第 9 轮纯正文 CLAIM；断言请求 tools 为空、状态 succeeded、claim/交付文件齐全） |
| `orchestration/scope/create` 立即返回的计数为 0 | `orchestration_scope_edit.rs` 创建任务与事件后重新 `get_scope(&sc.id)`，成功返回 fresh scope，`Ok(None)`/`Err` 返回错误帧 | `test_orchestration_scope_create.rs::scope_create_response_counts_created_tasks`（2 任务→`task_total==2`）；重建后的隔离内核真实 RPC 创建 1 human 任务返回 `task_total=1`、`task_running=0`、`task_terminal=0`，`task/list` 该 scope 下恰 1 条 |
| 核对器文件摘录过短且误判 CLAIM 行 | `delivered_files` 每文件摘录 1500→10000 字符；`verify_input.rs` `FILE_HEAD_BUDGET` 8000→10000；`worktree/commit.rs` `HEAD_CHARS` 1500→10000；核对 system 提示说明 claim 由内核从最终正文提取（优先 `CLAIM:` 行，缺失时取正文前 200 字符、换行折为空格），`model_output` 已剥离 CLAIM 行，不得仅因缺 `CLAIM:` 字样判 fail，也不得在摘录之外臆测 | `src/worker/tests/verify_input.rs` 2 个用例（提示口径、8300+ 字符尾部可见）；`src/worker/loop_chat/tests.rs::delivered_files_keeps_long_single_file_tail` |

**最终门禁实跑（清空 `APIARIST_CONFIG`）**：

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 退出 0 |
| `cargo test -p apiarist-core --lib worker::` | 50 passed / 0 failed |
| `cargo test -p apiarist-core --test worker_tool_loop` | 14 passed / 0 failed |
| `cargo test -p apiarist-core --lib dispatch::test_orchestration` | 4 passed / 0 failed |
| `cargo test -p apiarist-core --test agent_service -- --test-threads=1` | 35 passed / 0 failed |
| `cargo test -p apiarist-core --test orch_scope_create_tasks` | 6 passed / 0 failed |
| `cargo test --workspace` | **1453 passed / 0 failed / 3 ignored（19 个测试目标）**，含 core lib 960 passed / 1 ignored、view 371 passed / 1 ignored、doc-tests 2 passed；相对基线 +8 来自本轮新增测试 |
| `scripts/check_rs_lines.sh` | PASS（全部 crates/**/*.rs < 300 行） |
| `python scripts/check_docs.py --gate` | 退出 0 |
| `python scripts/gen_integration_manifest.py --check` | 退出 0 |
| `python scripts/unwrap_scan.py --gate` | 仍空跑「0 个文件」，不计为有效证据；沿用生产文件定向扫描 |
| `cmd /c scripts\build.bat` | 成功（重建 `dist\apiarist.exe`）；重建前已停旧隔离内核，重建后真实 RPC 复验通过，OpenConsole=0 |

**本轮仍未关闭**：R06/R15 真实 >15s 慢提交与 resume 响应丢失再暂停的计时注入；R12（MCP 并发长轮询与内核重启恢复）；R14（Windows 日志占用/强制中断）；`orchestration_scope_edit.rs` 的 scope+tasks 创建仍非事务，缺中途部分失败的确定性注入；P1-05 事件按 workflow/task 过滤发生在 5000/5001 窗口之后，窗口外历史仍不可达（需内核正向分页）；`maxBytes` 动态上限只能运行时校验；日志目录每次全量扫描无缓存、`perf_gate.py` 未跑；跨机器/不同 OS 用户项目准入互斥不存在。**本轮新发现并已处理**：核对器 `delivered_files` 仅摘录 1500 字符导致长文件正确交付被判假阴性（三张真实任务卡全部命中）、核对提示未说明 `model_output` 已剥离 `CLAIM:` 行；另确认 `split_claim` 无 `CLAIM:` 行时取正文前 200 字符而非首句，提示与文档已按真实实现校正。**边界**：空正文收尾续写只覆盖“正文为空且有交付文件”，正文非空但缺 `CLAIM:` 行时不做额外续写，由核对器按 claim 提取口径判断。

### 7.3.5 2026-12-19 本地模型编排再战：R06/R15/R12/R14 与 scope 部分失败注入

**基线实跑（改动前，清空 `APIARIST_CONFIG`）**：`cargo test --workspace` **1453 passed / 0 failed / 3 ignored（19 个测试目标）**；开始前无 `apiarist serve` 或 `OpenConsole` 进程，上一轮隔离目录仅残留旧 `endpoint.json`（对应 PID 已不存在）。

**真实编排实跑**：复用隔离数据目录 `%LOCALAPPDATA%\apiarist\data-orch-20261219`（项目 `apiarist-orch-fix`，`1738af47-c5d0-4f45-a7ed-907fd3daf3c2`，隔离 `none`），模型 `qwen3.8-27b`，派发 1 张单文件 JSON 任务卡：

| 任务 | scope / task | 交付产物与模型交付 | verdict / 协调者复核 |
|---|---|---|---|
| 新增 scope 部分失败注入测试 | `1ed1a063-793f-4e0a-9ccb-54eca51ec005` / `609e4b45-4086-4526-afff-6b75f4b15110` | 隔离工作区 `%LOCALAPPDATA%\apiarist\data-orch-20261219\workspaces\1738af47-c5d0-4f45-a7ed-907fd3daf3c2\20261219-183849-t009-新增-scope-部分失败注入测试\scope_partial_failure.rs`（5530 字节）；最终正文有 `CLAIM: 已交付 scope_partial_failure.rs，包含真实 SQLite 触发器注入与重放恢复断言。` | `verified`：落盘清单仅 `scope_partial_failure.rs`；协调者逐行复核 SQLite 触发器、pending/重放断言与任务卡一致，复制到 `crates/apiarist-core/tests/agent_service/scope_partial_failure.rs` 后仅由 rustfmt 调整行宽（逻辑未改），编译实跑通过 |

**本轮补充的故障注入与并发恢复自动化**：

| 遗留项 | 本轮补充 | 用例 / 证据 |
|---|---|---|
| R14 Windows 日志占用/强制中断 | 测试用当前测试二进制拉起自身辅助子进程：`exclusive-file` 模式以 `share_mode(0)` 独占目标 JSON，`lock` 模式持有操作系统文件锁；父用例验证占用期间 `save` 返回 `PermissionDenied`、清理 `.tmp`、旧记录完整、释放后可保存，以及子进程被强制终止后 OS 自动释放锁可重新 `try_claim` | TC-U31、TC-U32（`src/agent_service/tests/journal_fault_injection.rs`）；单测 77 passed / 1 ignored（辅助子进程用例带原因 ignored） |
| R06 真实 >15s 慢提交 | 扩展 WS 故障代理支持延迟、转发后丢响应与连续断连；代理把 `knowledge/scope/set` 延迟 22s，先等 pending 日志 `updatedAtMs` 真实陈旧 ≥15s 再发同键并发请求，确认其 3s 等待后返回 `IDEMPOTENCY_IN_PROGRESS` 且在慢提交完成前返回，首请求 ≥20s 后成功，scope 仅 1 个且未停止 | TC-I33（`tests/agent_service/timing_and_pause_faults.rs`）；实际耗时约 22.4s 通过，可检出旧版 15s 误接管 |
| R15 resume 响应丢失后再用户暂停 | 代理丢弃 `scope/resume` 响应，并连续丢弃随后两次 `scope/stop`（主动清理与 cleanup 尝试），保留 `phase=tasks_created` 与 `scopeId`；本地 Provider 挂起防止任务抢先终态；用户直连 pause 后同键重放只恢复回执，不自动 resume，scope 保持 `paused`、不重复建 scope/任务 | TC-I34（`tests/agent_service/timing_and_pause_faults.rs`）；通过 |
| scope 创建中途部分失败 | 在真实 Store SQLite 状态库安装 `BEFORE INSERT ON tasks` 触发器，令第二个任务插入中止；首次提交返回 `KERNEL_ERROR` 且留下 1 个 scope/1 条任务、日志 pending `scopeId=null`；拆除触发器后同键重放先 stop 残骸再重建完整 2 任务工作流 | TC-I35（`tests/agent_service/scope_partial_failure.rs`，本地 `qwen3.8-27b` 交付，协调者复核实跑通过） |
| R12 MCP 并发长轮询与内核重启 | 真实二进制 E2E：并发 `apiarist_events(waitSeconds=4, afterSeq=999999)` 与 `apiarist_capabilities`，后者 <2s 返回；同一 MCP 会话在旧内核被强制终止、清旧 endpoint 并启动新内核后下一调用自动重连成功 | TC-E02、TC-E03（`cli/tests/mcp_agent_service/resilience.rs`）；MCP 测试 3 passed / 0 failed |
| 文档与口径 | 契约 §3 补 Windows 占用/强杀恢复与掉电边界、部分失败注入；用例清单新增 TC-U31/U32、TC-I33–TC-I35、TC-E02/E03；ADR 0032 增补第六轮结语；`maxBytes` 动态上限保持“仅运行时校验”口径 | 本文 §7.3.5、[用例清单](agent-service-test-cases.md)、[契约 §3](agent-service-contract.md)、[ADR 0032](../decisions/0032-external-agent-service.md) |

**最终门禁实跑（清空 `APIARIST_CONFIG`）**：

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 退出 0 |
| `cargo test -p apiarist-core --lib agent_service` | 77 passed / 0 failed / 1 ignored（辅助子进程用例） |
| `cargo test -p apiarist-core --test agent_service -- --test-threads=1` | 38 passed / 0 failed / 0 ignored |
| `cargo test -p apiarist-cli --test mcp_agent_service` | 3 passed / 0 failed |
| `cargo test --workspace` | **1460 passed / 0 failed / 4 ignored（19 个测试目标）**；相对基线 +7 passed / +1 ignored（日志单测 +2、agent_service 集成 +3、MCP E2E +2，另 1 个带原因 ignored 的子进程辅助用例）；含 core lib 962 passed / 2 ignored、view 371 passed / 1 ignored、doc-tests 2 passed；2026-12-19 独立复核复跑 1463 passed / 0 failed / 4 ignored（19 个目标，545.5s；core lib 965 passed / 2 ignored）；整改后最终实跑见 §7.3.6 |
| `scripts/check_rs_lines.sh` | PASS（全部 crates/**/*.rs < 300 行） |
| `python scripts/check_docs.py --gate` | 退出 0（72 entries, 1250 local links, 91 FR, 39 NFR, 15 V2 targets, 51 RPC references） |
| `python scripts/gen_integration_manifest.py --check` | 通过（manifest 与源码一致 + 引用自检通过） |
| `python scripts/unwrap_scan.py --gate` | 退出 0，但仍空跑「0 个文件」，不计为有效证据 |
| 隔离内核与构建 | 本轮未改生产源码/内核可执行文件，不需重建 `dist\apiarist.exe`；隔离 `dist\apiarist.exe serve` 在真实编排完成后停止，OpenConsole=0 |

**本轮仍未关闭**：P1-05 事件按 workflow/task 过滤仍晚于 5000/5001 窗口获取，窗口外历史事件不可达（需内核正向分页或改 RPC，未获确认前不动内核）；`orchestration_scope_edit.rs` 的 scope+tasks 创建仍非事务（恢复语义已有 TC-I35，是否改事务需用户确认）；`maxBytes` 动态上限只能运行时校验；日志目录每次全量扫描无跨调用缓存、`perf_gate.py` 未跑（未作性能合格结论，且本轮未改根 Cargo 清单/内核源码，性能门禁未触发）；跨机器或不同 OS 用户无项目准入互斥；整机掉电/磁盘持久性未验证；worker 正文非空但缺 `CLAIM:` 行时不额外续写（维持既有口径）；`unwrap_scan.py` 仍空跑 0 文件。**新发现使用问题**：本轮未发现新的生产功能缺陷；仅工具链备注：当前 PowerShell 的 `python` 是无 `Source` 的别名，门禁实际使用 `D:\dev\python13\python.exe` 跑通。

### 7.3.6 2026-12-19 P1 整改（经 apiarist 编排派发本地模型执行）

整改输入：`target/review-2026-12-19/review-report.md`（10 项 P1、文档冲突 D-1..D-10、P2 缺口），需求基线 `target/original-requirement-2026-12-19.md`。所有代码与主要文档改动均经 apiarist 自身的 `orchestration/scope/create` 派给本地模型 `qwen3.8-27b`（独立数据目录 `data-orch-20261219` 的真实内核、`isolation=none`、worker 只写各自交付目录，协调者逐行复核差异后备份原文件并落回仓库，未 commit/push）：

| 波次 | scope | 任务与结果 |
|---|---|---|
| W1 代码（3 卡） | `d4aabbbe-d64d-473b-9876-d979b057318b` | T3（P1-3/P1-4 脱敏+metrics）`verified`；T1（P1-1 allowExplicitModel）、T2（P1-2 写归属+capabilities）交付文件完整、内容经复核落回后测试通过，但核对器因 worker 末轮模型端错误未列出交付清单判 `failed`（文件质量由协调者 diff+实跑验证，不采信 worker 自述） |
| W2 文档与夹具（4 卡） | `96fd17f4-f1c6-44df-9ee6-36f920f19ea5` | W2-3 契约重写 `verified`；W2-1 测试夹具交付经 diff 复核落回（核对器因缺正文摘录判 `failed`，落回后 40 passed）；W2-2 架构重写在 worker 侧上下文压缩时失败（内核 worker「会话未绑定端点，无法调用模型做压缩」），由协调者重写；W2-4 usage/handoff README 文件已交付并由协调者复核落回后停 scope（`cancelled`） |
| W3 示例（5 卡） | `5c0066f0-5d8a-4659-b165-b90c4c1e083c` | W3-3 Python MCP 示例 `verified`（真实内核实跑 exit 0）；W3-1/W3-4/W3-5 在 worker 侧压缩失败；W3-2 长任务未产出后停止（`cancelled`） |
| 协调者集成（依赖落回后） | — | architecture.md 重写、ADR 0032/test-cases/acceptance/integration README/Cargo.toml/mcp.md 冲突修正、smoke 脚本修复、静态 schema `docs/integration/agent-service-tools.json`、`docs/research/agent-service-efficiency.md`、`docs/handoff/agent-service-review/*` 10 文件、manifest 登记 |

**最终门禁实跑（2026-12-19 20:32–20:41，清空 `APIARIST_CONFIG`）**：

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 退出 0（Finished dev profile，25.73s） |
| `cargo test -p apiarist-core --lib agent_service` | 79 passed / 0 failed / 1 ignored（基线 77；新增 metrics 与 sanitize 2 个单测） |
| `cargo test -p apiarist-core --test agent_service -- --test-threads=1` | 40 passed / 0 failed（基线 38；新增 TC-I36、TC-I37；含归属夹具修正后 `control_and_limits` 通过） |
| `cargo test -p apiarist-cli --test mcp_agent_service` | 3 passed / 0 failed（4.76s） |
| `cargo test --workspace` | **1467 passed / 0 failed / 4 ignored（19 个测试目标，约 8.7 分钟）**；相对复核基线 1463 +4 passed（core lib 967 / 2 ignored、view 371 / 1 ignored、doc-tests 2 passed） |
| `bash scripts/check_rs_lines.sh` | PASS（全部 crates/**/*.rs < 300 行） |
| `python scripts/unwrap_scan.py --gate` | 退出 0（「0 个文件」）；**正向对照证明有效**：临时探针文件含 1 处 `.unwrap()` → 「1 个文件 / unwrap=1」exit 1；移除后 exit 0。上游复核 P2-14「空跑」判断撤回 |
| `python scripts/check_docs.py --gate` | 退出 0（76 entries, 1367 local links, 102 FR, 40 NFR, 15 V2 targets, 102 RPC references） |
| `python scripts/gen_integration_manifest.py --check` | 通过（manifest 与源码一致 + 引用路径自检） |
| 真实内核实跑 | smoke 脚本（allowedProjects=1, toolCount=8, explicitModel=true, exit 0）；Python MCP 示例（rmcp 3.9.0 握手、8 工具、capabilities/project_list，exit 0）；真实本地模型外部服务端到端：`status=verified`、`metrics` inputTokens=11583 / outputTokens=3621 / totalTokens=15204 / modelCalls=1 / localModelCalls=1 / attempts=1 / retries=0 / elapsedMs=52262 / verificationTokens=`"unknown"`，结果 2,519 B 无内部字段/本地路径（[效率报告](../research/agent-service-efficiency.md) §3） |

**P1 状态**：P1-1/2/3/4 已关闭；P1-5 部分（静态 schema + Python 示例，无 TS 示例）；P1-6 部分（A/B/C 实测，无真实云端模型与知识投影臂）；P1-7 已关闭（本交接包）；P1-8 已关闭（D-1..D-10 修正，见 ADR/contract/test-cases/architecture/usage/integration README/Cargo.toml）；P1-9 已关闭（smoke 路径修复并实跑）；P1-10 部分（代码核对 + plan_startup 单测，Job Object/PDEATHSIG 无头未自动化）。

**仍未关闭/新增登记**：三级结果选择器（summary/evidence/full）、知识证据引用、CLI 退出码细分、单调用方总配额/递归委派限制、跨机器/不同 OS 用户准入互斥、事件窗口外历史不可达、`perf_gate.py --gate` 未跑、场景 D/F/G/H 真实本地模型审批分支人工验收；worker 侧上下文压缩失败（「会话未绑定端点，无法调用模型做压缩」）是本轮编排观察到的内核 worker 限制，未在本轮修改内核；TS 示例未提供。

## 8. 风险与限制（与 ADR 0032 一致）

`localOnly` 是适配层预检，不是内核/网络隔离；`knowledgeRef` v1 不支持 deps/human/command；掉电恢复依赖日志中的 scopeId/名称 tag 与期望任务数；同一 requestId 的执行与恢复由操作系统独占文件锁（`<sha256>.lock`，随进程退出释放）互斥，不再有租约过期抢占，拿到操作系统锁即证明原持有者已退出并立即恢复（不再以 15s 未刷新作为阈值）；日志先 `sync_all` 再 `rename`，Windows 文件独占占用与持锁进程被强制终止已由 TC-U31/TC-U32 故障注入覆盖，但整机掉电/磁盘持久性仍未验证；知识任务要求端点 `context_window` 足够；MCP stdout 只输出协议帧，每次工具调用独立连接，并发长轮询与内核重启重连已由 TC-E02/TC-E03 覆盖；新增 `rmcp` 依赖仅用于本地 stdio。

**未修/未验证项（记录在案，截至 2026-12-19 P1 整改）**：`maxOpenWorkflowsPerProject` 用本机用户临时目录的项目级准入锁串行（同机同用户即使不同 `journalDir` 也互斥），跨机器/不同用户仍无严格上限；事件按 workflow/task 过滤发生在取最新窗口之后，窗口外历史匹配事件取不到（恰好 5000 条完整历史已改 5001 探测不再误报）；内核 `scope+tasks` 创建仍非事务（部分失败恢复语义已由 TC-I35 覆盖，改事务需单独确认）；日志扫描无跨调用缓存与事件裁剪性能未优化（P2-03，`perf_gate.py` 未跑）；Schema 已对齐 nullable/空白串/`nodeIds`（仅 `maxBytes` 动态上限只能运行时校验）；整机掉电/磁盘持久性未验证；human 分支模型字段已通过 `create_human_task_with_model` 落库；unwrap_scan 仍空跑 0 文件，未改脚本。测试环境依赖 `APIARIST_CONFIG` 等进程环境变量，跑全量前应清空，否则会误报配置候选重复。