# 对外 Agent 服务用例清单与符合性

依据 `apiarist-test-case-design`：先清单后自动化；期望来自契约或实测，不臆造。层级：U = `apiarist-core` 单元测试，I = 真实内核集成测试，E = 真实二进制 CLI/MCP 端到端。结论只有三态：**符合 / 偏差（附证据）/ 无法自动验证（说明原因）**。最近实跑见[验收记录](agent-service-acceptance.md)。

| 编号 | 功能点 | 设计基准（文档§/原型元素） | 前置状态 | 步骤 | 期望（selector/state/RPC） | 层级 | 自动化位置 | 实际结果 |
|---|---|---|---|---|---|---|---|---|
| TC-U01 | 默认拒绝与最小策略 | [契约 §2.1.1](agent-service-contract.md)、[架构 §4](agent-service-architecture.md) | 最小 `ServiceConfig`（仅 callerId） | 加载校验；枚举工具 | 校验通过；默认 6 个只读工具；4 项写能力 false；`knowledge.maxBytes=32000`；白名单为空 | U | `tests/config_policy.rs` | 通过 |
| TC-U02 | 能力开启扩展工具表 | 契约 §2 工具表 | 开启 submit/control/knowledge query/propose | 校验并生成 schema | 工具数 10；未知字段配置报错；callerId 空/超长/控制字符拒绝 | U | `tests/config_policy.rs` | 通过 |
| TC-U03 | 策略边界 | 契约 §2.1 默认值注 | 修改各边界字段 | 逐项越界校验 | 任务数/并发/活跃上限/等待秒/结果字节/提案字节/知识字节越界全部中文错误拒绝 | U | `tests/config_policy.rs` | 通过 |
| TC-U04 | 授权重复与自引用 | 架构 §5、契约 §2.4 | 配置 grants | 重复 ref、references 含 primary、空字段、预算越界 | 校验拒绝 | U | `tests/config_policy.rs` | 通过 |
| TC-U05 | 提交白名单与未知字段 | 契约 §1、§2.1 | 项目白名单 | 传未授权项目、顶层未知字段、空任务、标题超长、budgetMs 越界 | `POLICY_DENIED` / `INVALID_ARGUMENT`；不创建 scope | U | `tests/parse_submit.rs` | 通过 |
| TC-U06 | DAG 依赖解析 | 契约 §2.1 `deps` | 合法/非法 deps | 越界、自依赖、三色 DFS 环 | 越界/自依赖/环全部 `INVALID_ARGUMENT`；合法 deps 保留并映射下标 | U | `tests/parse_submit.rs` | 通过 |
| TC-U07 | command/human/worktree 开关 | 契约 §2.1、[使用说明 §5](agent-service-usage.md) | 默认策略 / 逐项开启 | 提交 command、human、worktree | 默认 `POLICY_DENIED`；开启后解析；command 必须有 command 且禁 ask；human 必须有对象 ask | U | `tests/parse_submit.rs` | 通过 |
| TC-U08 | knowledgeRef v1 约束 | 架构 §5、契约 §2.1 | 已登记 grant ref | 组合 command/human/deps/pipeline | command 与 human 均拒绝；deps 拒绝；`mode=pipeline/custom` 拒绝；全 llm + fanout 通过 | U | `tests/knowledge_ref_rules.rs` | 通过（修复后新增） |
| TC-U09 | 模型解析链 | 架构 §6、契约 §2.1 | 多端点/默认端点/角色绑定 | 显式模型、角色、空白角色、未知模型/角色、无默认端点 | 显式模型优先并偏好默认端点；角色确定性解析；未知角色不静默回退；缺失 `MODEL_NOT_FOUND` | U | `tests/routing.rs` | 通过 |
| TC-U10 | localOnly 预检 | 架构 §6 | 本地/远端端点混合 | 任务或默认端点解析到远端 | `MODEL_NOT_LOCAL`；全部本地通过 | U | `tests/routing.rs` | 通过 |
| TC-U11 | 任务结果投影截断 | 架构 §2 模块表、契约 §2.2 | 超限任务结果 | 小预算与极小预算投影 | 先省略 artifacts，再降级最小元数据并标 `truncated=true` | U | `tests/inspect_output.rs` | 通过 |
| TC-U12 | 事件字段脱敏与裁剪 | 契约 §2.2 | 事件含 `workerSessionId`（含嵌套）；20 条超预算事件 | 投影；去 payload；仍超限 | 递归剔除 `workerSessionId`；先置 `payload=null`+`payloadOmitted=true`；仍超限时保留**最早连续前缀**（不是丢弃最旧、保留最新），单条超限退化为最小表示并复验最终对象 ≤ 上限 | U | `tests/inspect_output.rs`、`tests/output_budget.rs` | 通过（第三轮修正描述：第二轮实现已改为前缀交付） |
| TC-U13 | 模型/项目投影脱敏 | 契约 §2 工具表 | 端点含 URL/key、知识节点含内部证据 | 生成 models/projectCatalog | 不含 URL/密钥；剥离内部 evidence/hidden 节点；句子白名单 7 字段 | U | `tests/inspect_output.rs` | 通过 |
| TC-U14 | Grant camelCase 与来源去重 | 架构 §5 | catalog 含多节点/多来源 | 构造 Grant JSON | 键为 `specId/stamp/primary/references/sentences/sources/budgetBytes`，不得混用 snake_case；sources 去重；空发布/primary 不在目录/无句子拒绝 | U | `tests/grant_projection.rs` | 通过 |
| TC-U15 | 幂等日志状态机 | 架构 §3 | 空日志目录 | fresh→pending→done→重放；abandon；同键异体；规范化 JSON | pending 不可当完成；done 返回原回执；同键异哈希 `CONFLICT`；键序不影响哈希 | U | `tests/journal_consistency.rs` | 通过 |
| TC-U16 | 幂等日志并发与原子性 | 架构 §3 幂等键与恢复 | 8 线程同 key；读者线程持续读 | 并发 `begin`；并发 `save` 200 次 | 恰好 1 个 `Fresh`、7 个 `Pending`；更新期间记录从不缺失（修复后为 rename 原子替换） | U | `tests/journal_consistency.rs` | 通过（save 原子性为修复后新增） |
| TC-U17 | 半成品编排恢复判定 | 架构 §3 | 期望任务数 2 | 用 1 / 2 / 3 个任务比对 | 只有相等才视为已受理；旧记录无期望数时兼容 | U | `tests/journal_consistency.rs` | 通过（修复后新增） |
| TC-U18 | 等待人工状态映射 | 契约 §2.2 `waitingFor` | `awaiting` / `awaiting_input` / `paused` / `running` | 生成 task_view | 分别输出 `approval` / `human_input` / `local_resume`；running 不带该字段 | U | `tests/inspect_output.rs` | 通过（修复后新增） |
| TC-I01 | 单任务本地执行与重连查询 | [使用说明 §4 场景 A](agent-service-usage.md) | 项目 alpha，本地/云端 mock 端点 | 提交 localOnly 单任务→丢弃服务→新建服务→查询 status/result | 本地 mock 执行并 verified；云端 mock 请求 0；claim/evidence/模型产物可读；无 `workerSessionId` | I | `workflow_lifecycle.rs` | 通过 |
| TC-I02 | DAG 三任务验证 | 使用说明 §4 场景 B | 同 I 夹具，开启 submit/control | custom DAG：任务 2 依赖 [0,1]，role review | 三任务全 verified；`workflowTerminal=true`；内核仅 1 scope | I | `workflow_lifecycle.rs` | 通过 |
| TC-I03 | 非法提交无副作用 | 架构 §3 生命周期 | 记录内核 scope 数 | 环依赖、缺模型、远端模型 localOnly | 分别 `INVALID_ARGUMENT`/`MODEL_NOT_FOUND`/`MODEL_NOT_LOCAL`；scope 数不变 | I | `workflow_lifecycle.rs` | 通过 |
| TC-I04 | 跨项目隔离 | 契约错误码 `NOT_FOUND` | alpha/beta 均存在 | 用 beta 策略查询 alpha 任务 status/result；control 跨项目 | `NOT_FOUND`，不泄露 alpha 状态 | I | `workflow_lifecycle.rs` | 通过 |
| TC-I05 | 默认拒绝与查询脱敏 | 契约 §2 | 只读策略；未知工具/参数/多余字段 | 调 capabilities/models/project/未知工具/多余参数 | 默认写能力拒绝；models 路径密钥脱敏并标 local；错误码稳定 | I | `policy_and_queries.rs` | 通过 |
| TC-I06 | 并发/重放/恢复幂等 | 架构 §3 | 同 requestId 两服务并发；模拟 pending 日志带 scopeId | 提交、重复 call、异体、改日志 pending 后新服务恢复 | 同 workflowId；内核仅 1 scope；异体 `CONFLICT`；恢复返回 `recovered=true` 并回写 done | I | `idempotency_recovery.rs` | 通过 |
| TC-I07 | 取消/重试与终态 | 契约 §2.3 | 手动创建 paused scope 与任务 | cancel→retry→resume；再 cancel 终态 | cancel 后 cancelled；retry epoch+1；resume 后 verified；终态取消 `TASK_TERMINAL`；非 failed/cancelled 重试 `TASK_NOT_RETRYABLE` | I | `control_and_limits.rs` | 通过 |
| TC-I08 | 活跃编排上限 | 契约错误码 `CONFLICT` | 策略上限 1，已有活跃 scope | 再提交新 workflow | `CONFLICT`，不创建新 scope | I | `control_and_limits.rs` | 通过 |
| TC-I09 | 知识查询投影与撤回 | 使用说明 §4 场景 C；架构 §5 | 已发布两句（keep/revoked） | 查询 v1；未授权节点、越界 maxBytes；撤回发布 v2 后再查 | v1 仅授权句且剥离 origins/proof/hash；非法参数拒绝；v2 不再含 revoked 句 | I | `knowledge_flow.rs` | 通过 |
| TC-I10 | 知识授权任务出站 | 架构 §5、§6 | grant 绑定本地端点；Provider 捕获请求 | 提交 2 个 llm 任务携带 knowledgeRef | 均 verified；实际请求含 `KEEP_TEXT` 且不含 `REVOKED_TEXT`；云端 0；异模型/未登记 ref 拒绝且无模型调用 | I | `knowledge_flow.rs` | 通过 |
| TC-I11 | 知识候选幂等 | 使用说明 §4 场景 D | 开启 propose | 提交候选、同体重放、异体重放 | 仅 draft + provenance `external-agent/requestId`；同 id；异体 `CONFLICT`；投影不变且候选文本不可见 | I | `knowledge_flow.rs` | 通过 |
| TC-I12 | 命令任务核对模型 localOnly | 架构 §6（修复回归） | 角色 review 绑定云端模型；`allowCommands=true` | 提交 command + role + localOnly；再提交 command + 显式远端 model | 两次均 `MODEL_NOT_LOCAL`；不建 scope；云端与本地 mock 请求均为 0 | I | `local_only_and_roles.rs` | 通过（修复后新增） |
| TC-I13 | caller 级任务可见性 | 契约 §2.1.1 `taskVisibility` | A 提交并完成；B 独立日志目录 + `caller` | B 查 status/result/events；A 自查；另测默认 `project` | B 三项均 `NOT_FOUND`；A 正常；默认模式下 B 可见 | I | `task_visibility.rs` | 通过（修复后新增） |
| TC-U19 | 归属按记录 caller 判定 | 契约 §2.1.1（第二轮复核 P0-01） | 同一日志目录里写一条 caller-a 的 done 提交 | 用 caller-a / caller-b / 空 caller 查询归属与回执 | 仅 caller-a 命中；共享目录不得把别人的编排算成本调用方；pending 记录不授予归属 | U | `tests/journal_consistency.rs` | 通过（复核后新增） |
| TC-U20 | 事件按前缀装填与最终对象复验 | 契约 §2.2（P0-04 / P1-01） | 50 条连续事件、预算 4096；消息长度命中 `true`/`false` 占位差 1 字节的真实边界（3875 字符 false=4096；**3876 字符 true=4096 / false=4097**；并测 3877/3880/4096）；单条超长 | 先独立断言原始对象字节数，再用真实 `payloadsOmitted` 组装响应并量最终体积 | 3875/3876/3877/3880/4096 字符均被裁剪到 ≤ 4096；保留 1..k 连续前缀；cursor=最后交付 seq；单条超限逐级截断后仍有终检 | U | `tests/output_budget.rs` | 通过（第四轮改精确边界；旧边界 3885 已超过预算，不能检出旧缺陷） |
| TC-U21 | 知识投影整包预算 | 契约 §2.4（P0-06 / P1-01） | 预算 256；探测含 `returnedBytes`，真实旧占位边界为节点标题 **84 ASCII 字符**（true=256 / false=257；83 字符 false=256）；仅 gaps 或仅 nodes 被删 | 生成投影并量体积 | 响应 ≤ 256；`returnedBytes` 等于含自身的真实体积；装不下的节点骨架先删；删 gaps/nodes 必置 `truncated=true` | U | `tests/output_budget.rs` | 通过（第四轮改精确边界；旧边界 99 字符与当前对象结构不符） |
| TC-I14 | 共享日志目录 + caller 隔离 | 契约 §2.1.1（P0-01/02） | A、B 共用同一日志目录并都设 `caller` | B 查 A 的 workflow；B 做项目级事件查询；A 自查事件 | B 的 status 为 `NOT_FOUND`；B 项目级事件为 0 条；A 能看到自己的事件 | I | `task_visibility.rs` | 通过（复核后新增） |
| TC-I15 | 显式模型写进内核任务 | 架构 §6（P0-03） | `allowCommands=true`，提交 command + 显式本地 model + localOnly | 读取回执里的任务 model | model 等于显式模型（不再留给内核重解析）；云端 0 | I | `local_only_and_roles.rs` | 通过（复核后新增） |
| TC-I16 | 持锁者存活时同键只等待、不做接管 | 契约 §3 提交恢复（P0-05） | 已有完成的编排，日志改为 pending 且由存活实例持 OS 独占文件锁 | 同键再次提交 | 拿不到锁 → `IDEMPOTENCY_IN_PROGRESS`；仍只有 1 个 scope 且未被 stop；持锁者退出（OS 释放锁）后无需等待陈旧期立即恢复回执 | I | `idempotency_recovery.rs` | 通过（2026-12-19 复核：无 15 秒陈旧期） |
| TC-I17 | 控制失败重放不被洗成成功 | 契约 §2.3（P1-01） | 已验证任务 | 同 requestId 连续两次 cancel | 两次均 `TASK_TERMINAL`，第二次不得返回取消成功回执 | I | `control_and_limits.rs` | 通过（复核后新增） |
| TC-U22 | 事件窗口断档判定 | 契约 §2.2（P1-02 / P1-05） | 探测上限 5001：内核实返 5000（恰好完整历史）、4500、返满 5001 且首条分别晚于/等于 `afterSeq+1`；普通窗口 1000 实返 1000/999 | 调 `window_verdict` | 恰好 5000 不置 `resyncRequired`；仅返满 5001 且 `first > afterSeq+1` 才置 true；`first <= afterSeq+1` 不置 true；普通窗口填满继续扩大 | U | `tests/output_budget.rs` | 通过（第四轮后续改 5001 探测） |
| TC-U23 | 单任务结果附加字段后的预算复验 | 契约 §2.2（P1-01） | 任务结果加 `note`/`workflowStatus` 后超限 | 调 `clamp_result` | 最终对象 ≤ 上限，按 artifacts→evidence→claim→verdict→title→note 降级并置 `truncated=true` | U | `tests/output_budget.rs` | 通过（第三轮新增） |
| TC-I18 | 已定稿知识候选掉电恢复不重复建卡 | 契约 §2.5（P0-01） | 候选已创建并定稿，日志为陈旧 pending 且无回执 | 同键重放 `knowledge_propose` | 找回原候选（`requiresReview=false`），内核候选数不变 | I | `knowledge_propose_recovery.rs` | 通过（第三轮新增；第四轮迁移文件） |
| TC-I19 | 提交回执缺 localOnly 约束时 retry 不跳过 localOnly | 契约 §2.3（P0-02） | 手工建已取消任务并移除本地端点标记，日志写入缺 `localOnly` 字段的完成提交回执（归属成立但约束未知） | 调 `task_control retry` | 约束未知且解析到远端 → `POLICY_DENIED`，不发云端请求 | I | `local_only_and_roles.rs` | 通过（2026-12-19 复核；第四轮补 TC-I24） |
| TC-I20 | 控制历史回执重放复验失败即拒绝 | 契约 §2.3（P0-04） | `caller` 模式，Done 历史控制回执关联不存在任务 | 同键重放 `task_control` | 返回 `NOT_FOUND`，不回旧回执 | I | `control_and_limits.rs` | 通过（第三轮新增） |
| TC-I21 | 创建响应丢失按名称后缀恢复 | 契约 §3（P0-03） | 真实提交后把日志改成无 `scopeId` 的陈旧 pending | 同键重放 `task_submit` | 通过 ` [ext:<tag>]` 找回原 scope，scope 数保持 1 | I | `idempotency_recovery.rs` | 通过（2026-12-19 复核：证明 tag 恢复；真实响应丢失未单独注入） |
| TC-I22 | 并发陈旧接管只放行一个适配器 | 契约 §3（P0-03） | 两个独立服务实例同一陈旧 pending | 同时同键提交 | 只有一个取得重建权，另一个只返回 `IDEMPOTENCY_IN_PROGRESS`（第四轮已收紧，不再容忍 `JOURNAL_ERROR`）；同 tag scope 总数恰为 2（残骸+新编排）、日志 done、requestHash 不变 | I | `stale_takeover.rs` | 通过（第四轮收紧断言） |
| TC-I23 | 存活锁持有者阻止陈旧记录被接管 | 契约 §3（P0-02） | 自开 `<sha256>.lock` 并 `try_lock` 模拟存活持有者，日志 pending 做旧 120s | 另一服务同键重放 `task_submit` | `IDEMPOTENCY_IN_PROGRESS`；残缺 scope 未被 stop；不重建 | I | `stale_takeover.rs` | 通过（第四轮新增） |
| TC-I24 | 回执缺失 retry 同时校验默认核对端点 | 契约 §2.3（P0-01） | 原提交 `localOnly=true`，用 `_apiarist/model/default` 把默认端点切到云端 `cloud-mock`，提交回执缺失、任务显式模型为本地 | 同键重放 `task_control retry` | `POLICY_DENIED`；零云端请求 | I | `local_only_and_roles.rs` | 通过（第四轮新增） |
| TC-I25 | 共享日志目录多实例并发遵守活跃编排上限 | 契约 §3（P1-03/R13） | 两个独立服务实例共享同一 `journalDir`，策略 `maxOpenWorkflowsPerProject=1`，并发提交两个不同 requestId 的 human 任务（不自动结束） | `tokio::join!` 同时 `apiarist_task_submit` | 恰一个成功、另一个 `CONFLICT`；最终非 stopped/deleted 的 scope 恰为 1 | I | `workflow_admission.rs` | 通过（本轮新增；不同 `journalDir` 仍不互斥） |
| TC-U24 | Schema 与运行时入参口径一致 | 契约 §1/§2（P2-01） | 可选字段 null/空白串；枚举可选值 null；必填字符串纯空白；`nodeIds` 空数组 | 检查 10 工具 Schema 与 `parse_submit` / `opt_str` | 可选字段 Schema 允许 null；可选枚举 enum 含 null；必填/非空串 `pattern: "\\S"`；`nodeIds` `minItems:1`；运行时 null 按默认、空白串 `INVALID_ARGUMENT`、空 `nodeIds` 拒绝 | U | `tests/schema_contract.rs` | 通过（本轮新增） |
| TC-U26 | `ask` 嵌套字段白名单与 Schema 一致 | 契约 §2.1 | 合法 human ask；ask 顶层加 `unknown`；分支模板项加 `unknown` | 检查 Schema `additionalProperties:false` 并调 `parse_submit` | 合法 ask 通过；两处未知字段均返回 `INVALID_ARGUMENT` 且指明字段名 | U | `tests/schema_contract.rs` | 通过（本轮新增） |
| TC-U27 | 预算体积计量零分配且与序列化一致 | 契约 §2（P2-03） | 含中文、转义、布尔、null、数组的对象 | 调 `size_of` 与 `serde_json::to_string().len()` 对比 | 两者字节数完全一致 | U | `tests/output_budget_edge.rs` | 通过（本轮新增） |
| TC-I26 | 多快照同 provenance 歧义返回 CONFLICT | 契约 §2.5（R09） | 首提候选后，在第二快照写入同 provenance/标题/正文卡片，日志改回陈旧 pending | 同 requestId 重放 `apiarist_knowledge_propose` | 返回 `CONFLICT`；两张快照卡片总数不增加 | I | `knowledge_propose_recovery.rs` | 通过（本轮新增） |
| TC-I27 | 真实内核 5000/5002 条事件断档判定 | 契约 §2.2（R10） | 向真实 Store 追加 5000 条事件；查询后再追加 2 条（5002） | 调 `apiarist_events limit=1` | 5000 条时 `resyncRequired=false` 且 cursor=1；5002 条时 `resyncRequired=true` 且 cursor=2 | I | `event_window_probe.rs` | 通过（本轮新增） |
| TC-I28 | 五任务工作流结果 4096 字节预算 | 契约 §2.2（R11） | 5 个 llm 任务、mock 输出超长，策略 `maxResultBytes=4096` | 等终态后调 `apiarist_task_result(workflowId)` | 最终响应序列化不超过 4096 字节；`results` 为列表或省略摘要 | I | `workflow_result_budget.rs` | 通过（本轮新增） |
| TC-I29 | 半成品编排恢复先 stop 再重建 | 契约 §3（R04/R05 恢复路径） | 日志陈旧 pending 指向仅 1/2 个任务的 scope，`expectedTasks=2` | 同 requestId 重放 `apiarist_task_submit` | 原半成品 scope 变为 `stopped`；返回新 workflow 且任务数为 2；日志补写 done | I | `partial_workflow_recovery.rs` | 通过（本轮新增；真实 stop 失败注入仍缺）
| TC-I30 | 传输断开分类与同键恢复（R16/R05） | 契约 §2.3/§3（P1-04/R05/R16） | 可编程 WS 故障代理对 `knowledge/scope/set` 丢弃连接一次，随后换直连服务同 requestId 重放 | 经代理 `apiarist_task_submit` 再经直连服务重放 | 首次错误码 `KERNEL_UNAVAILABLE` 且 `retryable=true`（不包装成 `KNOWLEDGE_UNAVAILABLE`）；重放立即恢复成功返回原 `knowledgeRef` 与 workflowId；不再等待 15s 陈旧窗口 | I | `transport_faults.rs` | 通过（本轮新增） |
| TC-I31 | human 任务保留显式 model | 契约 §2.1（human model） | `parse_task_specs` 解析带 `model:"qwen-test"` 的 human 任务 | `Store::create_human_task_with_model` 落库 | 返回任务 `kind=="human"` 且 `model==Some("qwen-test")`；scope/create 与 orch_create 分支均改走该入口 | U | `tests/orch_scope_create_tasks.rs` | 通过（本轮新增） |
| TC-U28 | worker 纯文本卡片轮次预算 | worker 执行 spec §5（非 JSON 描述） | 空/空白、短文本、199/200/650 字符、中文 400 字、3199/3200/10000 字符；JSON 卡与非对象 | 调 `round_budget`；真实工具循环用 2003 字符纯文本描述跑 10 次读工具后收尾 | 纯文本 = `8 + floor(chars/200)`，上限 24；JSON 对象仍按 `files_allow + selfcheck` 计数且不受 24 限制；2003 字符预算 18，真实循环 11 次请求成功 | U | `src/worker/loop_chat/tests.rs`、`tests/worker_tool_loop/rounds.rs` | 通过（本轮新增） |
| TC-U29 | 核对器摘录覆盖与 CLAIM 口径 | worker 执行 spec §4（核对输入） | 单文件 9006/8300+ 字符，修改标记位于文件尾部；核对消息 | 调 `delivered_files` 与 `build_verify_messages` | 每文件摘录上限 10000 字符，`FILE_HEAD_BUDGET` 与 worktree `HEAD_CHARS` 同口径，文件尾部可见；核对提示说明内核优先提取 `CLAIM:` 行、缺失时取正文前 200 字符，且不得仅因缺 `CLAIM:` 字样判 fail | U | `src/worker/loop_chat/tests.rs`、`src/worker/tests/verify_input.rs` | 通过（本轮新增） |
| TC-I32 | 空最终正文时一次收尾摘要续写 | worker 执行 spec §4（空正文交付） | 脚本模型连续 8 轮 `write_file`、第 9 轮只输出交付摘要与 CLAIM；另有取消/失败路径 | 跑 `run_turn` worker 适配层 | 交付文件已落盘但正文为空时追加一条 user 提示并再跑最多 1 轮；该轮 `tools_enabled=false` 请求不带 tools；成功后正文含 CLAIM，失败只告警保留文件 | I | `tests/worker_tool_loop/summary_turn.rs` | 通过（本轮新增） |
| TC-U30 | `scope/create` 响应返回落库任务计数 | 内核编排 scope 创建 | 创建 2 个任务的方案 | 调 dispatch `orchestration/scope/create` | 响应 `scope.task_total==2`、`task_running==0`、`task_terminal==0`，与 `list_tasks` 实际 2 条一致 | U | `src/endpoint/dispatch/test_orchestration_scope_create.rs` | 通过（本轮新增） |
| TC-E01 | MCP 握手/工具/CLI 信封 | [MCP §1–§4](agent-service-mcp.md)、契约 §1 | 真实 `apiarist serve`（临时数据目录）+ 策略 TOML | rmcp stdio 客户端握手、list_tools、call；再跑 `agent tools` 与 stdin `agent call` | 10 工具名；submit `readOnlyHint=false`；capabilities 无 token；未知工具 `isError`+`NOT_FOUND`；提交幂等同 workflowId；多余字段 CLI 退出码 2 + `INVALID_ARGUMENT` | E | `cli/tests/mcp_agent_service` | 通过 |
| TC-U31 | Windows 日志文件被独占占用时保存失败且旧记录完整 | 契约 §3（P1-07/R14） | 幂等日志已有 done 记录；子进程以 `share_mode(0)` 独占打开目标 JSON | 父进程尝试 `journal.save` 新记录，子进程被强制终止后再保存 | rename 返回 `PermissionDenied` 语义错误；失败后无残留 `.tmp`；旧记录内容不变且可读；占用解除后可正常保存新记录 | U | `src/agent_service/tests/journal_fault_injection.rs` | 通过（本轮新增） |
| TC-U32 | 持锁进程被强制终止后 OS 文件锁自动释放 | 契约 §3（R14） | 子进程持有同一键的操作系统独占文件锁并阻塞 | 父进程尝试 `try_claim`，强制终止子进程后重试 | 子进程存活期间父进程不能拿锁；子进程被强制终止后 2s 内可重新拿锁 | U | `src/agent_service/tests/journal_fault_injection.rs` | 通过（本轮新增；辅助子进程用例 `#[ignore]` 带原因） |
| TC-I33 | 真实 >15s 慢提交持锁且并发同键不误停 | 契约 §3（R06） | 可编程 WS 故障代理把 `knowledge/scope/set` 延迟 22s；等 pending 日志 `updatedAtMs` 真实超过 15s 后再发同 requestId 并发请求 | `tokio::join!` 第一请求走代理，第二请求直连并在延迟命中且记录陈旧 >15s 后发起 | 发起并发时记录陈旧 ≥15s；第二请求约 3s 返回 `IDEMPOTENCY_IN_PROGRESS` 且 `retryable=true`，在慢提交完成前返回；第一请求真实耗时 ≥20s 后成功；仅 1 个 scope 且未被 stop，2 个任务，日志 done | I | `tests/agent_service/timing_and_pause_faults.rs` | 通过（本轮新增；可检出旧版 15s 误接管） |
| TC-I34 | resume 响应丢失且清理失败后用户暂停不被自动恢复 | 契约 §3（R15/P1-02） | 代理丢弃 `scope/resume` 响应并连续丢弃两次 `scope/stop`；本地 Provider 挂起 | 首次提交返回 `KERNEL_UNAVAILABLE`；用户经直连 RPC 暂停 scope；直连服务同键重放 | 首次保留 `phase=tasks_created`；用户暂停后重放返回 `recovered=true` 原回执，scope 保持 `paused`，不重复建 scope/任务，日志 done | I | `tests/agent_service/timing_and_pause_faults.rs` | 通过（本轮新增） |
| TC-I35 | `scope/create` 逐条建任务中途部分失败与重放重建 | 契约 §3（R04/R05 部分失败） | 真实 Store SQLite 上挂 `BEFORE INSERT ON tasks` 触发器，令第二个任务插入中止 | 首次 `apiarist_task_submit` 失败；移除触发器后同 requestId 直连重放 | 首次 `KERNEL_ERROR`，留下 1 个 scope/1 个任务且日志仍 pending、`scopeId=null`；重放后残骸 scope 为 `stopped`，新建完整 2 任务 scope，`recovered=false`，日志 done 指向新 workflow | I | `tests/agent_service/scope_partial_failure.rs` | 通过（本轮新增；本地 `qwen3.8-27b` 交付并经协调者复核实跑） |
| TC-E02 | MCP 并发长轮询不阻塞其他工具调用 | 契约 §2.2、[MCP](agent-service-mcp.md)（R12） | 真实内核 + 真实 `apiarist mcp serve`，无新事件 | 并发发起 `apiarist_events(waitSeconds=4, afterSeq=999999)` 与 `apiarist_capabilities` | events 真实等待 ≥3.5s 且返回空 events；capabilities 在长轮询未结束时 <2s 返回 `ok=true` 与 callerId | E | `cli/tests/mcp_agent_service/resilience.rs` | 通过（本轮新增） |
| TC-E03 | 内核重启后同一 MCP 会话下一调用自动恢复 | 契约 §1/§3（R12） | MCP 会话已连接旧内核，随后强制终止旧内核并清旧 endpoint，以同数据目录启动新内核 | 在同一条 rmcp 会话中再次调用 `apiarist_capabilities` | 调用重新读取新 `endpoint.json` 成功，`ok=true`、callerId 与 allowedProjects 保持正确；无需重启 MCP 子进程 | E | `cli/tests/mcp_agent_service/resilience.rs` | 通过（本轮新增） |

## 符合性结论

| 范围 | 结论 | 证据 |
|---|---|---|
| 契约入参/错误码/默认拒绝 | 符合 | TC-U01–U10、U18、TC-I05 |
| 编排提交/状态/结果/幂等/恢复/控制 | 基本符合（执行/恢复由 OS 文件锁互斥；拿到锁即恢复，不再等 15s 陈旧期；「查活跃数→建 scope」由本机用户临时目录的项目级准入锁串行（跨 journalDir 生效）；创建结果未知保留 pending，stop 失败保留，任务数校验；仅 `paused_for_grant` 自动 resume；`scope/create` 响应返回重读后的任务计数由 TC-U30 覆盖）。半成品与传输故障由 TC-I29/TC-I30 覆盖；>15s 慢提交、resume 响应丢失后用户暂停、scope 创建中途部分失败分别由 TC-I33/TC-I34/TC-I35 覆盖；未关闭：跨机器/不同 OS 用户上限 | TC-U15–U17、TC-U30、TC-I01–TC-I08、TC-I16–TC-I17、TC-I21–TC-I25、TC-I30、TC-I33–TC-I35 |
| 幂等日志原子写入与 Windows 故障 | 符合（`sync_all` + rename 短重试；文件被独占占用时保留旧记录并清理临时文件；持锁进程被强制终止后 OS 自动释放锁可重领；掉电持久性仍不作保证） | TC-U15、TC-U16、TC-U31、TC-U32 |
| 事件增量交付完整性 | 部分偏差：交付前缀、游标与 5001 探测断档判定符合（恰好 5000 完整历史不再误报）；但按 workflow/task 过滤发生在取窗口之后，窗口外历史匹配事件仍不可达 | TC-U20、TC-U12、TC-U22 |
| 知识投影、授权出站、候选 | 基本符合（候选恢复走 snapshot/get 覆盖全部状态，显式快照限定、校验 `external-agent` 来源、多命中 `CONFLICT`；多快照歧义由 TC-I26 覆盖；候选随项目级联清除后超陈旧期会重建） | TC-U13–U14、U21、TC-I09–I11、TC-I18 |
| localOnly 覆盖核对模型 | 部分符合（回执缺失时视为约束未知，任务模型与默认核对端点都须本地，否则 `POLICY_DENIED`）；非 llm 显式模型与角色绑定仍是优先级选择而非各自校验；human 分支已通过 `create_human_task_with_model` 接收显式 model（TC-I31） | TC-I12、TC-I15、TC-I19、TC-I24、TC-I31 |
| 真实本地模型跑真实项目（场景 D） | 部分符合（自动化以假 OpenAI SSE Provider 为主；本轮用隔离内核 + 本地 `qwen3.8-27b` 实跑第四张真实任务卡 `scope_partial_failure.rs`，内核裁定 `verified`，协调者复核后落地实跑通过；详见[验收记录 §7.3.5](agent-service-acceptance.md)） | TC-I35、[验收记录 §7.3.4–§7.3.5](agent-service-acceptance.md) |
| 本地模型停摆 / 内核重启中提交（场景 F） | 无法自动验证 | 需要可控的进程暂停与断网；当前只覆盖「连接失败 → `KERNEL_UNAVAILABLE`」与重连后调用，见 §6 |
| 批量长任务期间协调者退出（场景 G） | 无法自动验证 | 任务在内核侧继续执行由内核保证，但缺少长任务中断的自动化复现 |
| 审批等待 / 拒绝（场景 H 的审批分支） | 无法自动验证 | 审批卡片属本地 GUI 交互；适配层只暴露 `waitingFor=approval` 状态，未做端到端审批 |
| 多调用方共项目 | 符合（可配置，含共享日志目录） | 默认 `taskVisibility=project`；切 `caller` 后由 TC-I13、TC-I14、TC-U19 覆盖 |
| MCP 并发长轮询 / 内核重启恢复 | 符合（每次工具调用独立连接；长轮询期间 capabilities <2s 返回；内核被强制终止并重启后同一 MCP 会话下一调用自动重连成功） | TC-E01、TC-E02、TC-E03 |


## 2026-12-19 P1 整改新增用例

| 编号 | 场景 | 需求/契约 | 输入/夹具 | 步骤 | 预期 | 层 | 自动化落点 | 状态 |
|---|---|---|---|---|---|---|---|---|
| TC-I36 | 显式模型许可门禁（默认 false） | 契约 §2.1.1、架构 §3 1b | `allowExplicitModel=false`；任务带 `model` | `apiarist_task_submit`；再以 `allowExplicitModel=true` 重试 | 前者 `POLICY_DENIED` 且内核 scope 数保持 0；后者可提交 | U+I | `src/agent_service/tests/config_policy.rs`（默认 false）、`tests/agent_service/policy_and_queries.rs::explicit_model_requires_policy_permission` | 通过（2026-12-19） |
| TC-I37 | 同项目跨调用方写操作归属 | 契约 §2.3、架构 §4 | `taskVisibility=project`，两个独立 journal 的服务实例 | caller B 对 caller A 的编排 cancel/retry；A 自己 cancel/重放 | B 得到 `POLICY_DENIED` 且 A 的编排仍存活；A 自己的控制/重放成功 | I | `tests/agent_service/task_visibility.rs::project_visibility_restricts_control_to_the_submitting_caller` | 通过（2026-12-19） |
| TC-U33 | task_result 内容脱敏 | 契约 §2.2、架构 §4 | claim/evidence/artifacts 含 workerSessionId/sessionId/parentSessionId/endpoint 与本地绝对路径 | 生成 task_result 视图 | 内部字段递归删除；本地路径 token 替换 `<redacted-path>`；普通文本不受影响 | U | `src/agent_service/tests/inspect_output.rs::sanitize_result_content_redacts_paths_and_internal_fields` | 通过（2026-12-19） |
| TC-U34 | 成本观测 metrics 聚合 | 契约 §2.2、需求 §7.4 | 多条 evidence 含 `data.usage`/`data.endpoint`（本地/远端各一）与缺失 usage | 生成 metrics 视图 | 聚合 input/output/total tokens、modelCalls、localModelCalls；attempts/retries/elapsedMs 正确；缺失字段为 `"unknown"` 不伪造 0 | U | `src/agent_service/tests/inspect_output.rs::metrics_view_aggregates_usage_and_marks_missing_as_unknown` | 通过（2026-12-19） |
| TC-E04 | 真实本地模型端到端与 metrics 实测 | 需求 §7.4、§14 | 独立数据目录内核 + 真实本地 `qwen3.8-27b` + 外部服务策略（仓库外） | 经 `apiarist agent call apiarist_task_submit` 提交单任务 → status → result | 返回 verified；metrics：attempts=1、retries=0、modelCalls=1、localModelCalls=1、inputTokens=11583、outputTokens=3621、totalTokens=15204、elapsedMs=52262、verificationTokens=`"unknown"` | E | 手工实测记录：[效率报告](../research/agent-service-efficiency.md) §3 | 通过（2026-12-19 实跑） |

## 副作用与证据位置补充列（2026-12-19）

需求 §17 要求用例清单包含「预期副作用 / 禁止出现的副作用 / 证据位置」。原表已有编号/场景/需求/输入夹具/步骤/预期/层/自动化落点/状态，此处对 P0/P1 与整改用例逐条补齐三列；其余用例的副作用由 TC-I03（非法提交无副作用）、TC-I04（跨项目隔离）、TC-I05（默认拒绝）共同约束。

| 编号 | 预期副作用（内核/磁盘） | 禁止出现的副作用 | 证据位置 |
|---|---|---|---|
| TC-I03 | 无（拒绝发生在任何内核写入之前） | 新增 scope、任务、幂等 done 记录 | `tests/agent_service/workflow_lifecycle.rs` |
| TC-I04 | 无 | 泄露 alpha 项目编排存在性或内容 | `tests/agent_service/workflow_lifecycle.rs`、`task_visibility.rs` |
| TC-I05 | 无 | 写能力被默认开启；models 返回 baseUrl/密钥/本地路径 | `tests/agent_service/policy_and_queries.rs` |
| TC-I06 | 同一 requestId 内核仅 1 个 scope；日志由 pending 回写 done | 重复建 scope/任务；同键异体覆盖原回执 | `tests/agent_service/idempotency_recovery.rs` |
| TC-I16 | 同键等待期间不建新 scope、不改日志 | 接管存活持有者的编排；清理活跃编排 | `tests/agent_service/idempotency_recovery.rs` |
| TC-I19 | 无云端请求；任务保持已取消 | 跳过 localOnly 预检把任务重试到远端 | `tests/agent_service/local_only_and_roles.rs` |
| TC-I21 | 通过 ` [ext:<tag>]` 找回原 scope 并补写 done | 新建第二个 scope 或重复建任务 | `tests/agent_service/idempotency_recovery.rs` |
| TC-I23 | 持锁者存活时同键请求只返回 `IDEMPOTENCY_IN_PROGRESS` | 第二个实例接管并并行建 scope | `tests/agent_service/idempotency_recovery.rs` |
| TC-I30 | 传输失败保留 pending；直连重放恢复回执 | 失败后丢弃 pending 重建 scope | `tests/agent_service/transport_faults.rs` |
| TC-I35 | 部分失败保留 pending 与 `scopeId`；重放先 stop 残骸再重建 2 个任务 | 超建重复任务；未 stop 残骸就重建 | `tests/agent_service/scope_partial_failure.rs` |
| TC-I36 | 拒绝时无任何内核写入（scope 数 0）；打开许可后按显式 model 建 1 个 scope | 未许可时仍创建 scope/任务或静默改用其他模型 | `tests/agent_service/policy_and_queries.rs`、`src/agent_service/tests/config_policy.rs` |
| TC-I37 | B 拒绝时 A 的编排保持原状态（未暂停/未取消）；A 自己重放成功 | 同项目其他调用方成功取消/重试他人编排；归属缺失时放行 | `tests/agent_service/task_visibility.rs` |
| TC-U33 | 纯投影（只读） | 结果中残留 workerSessionId/sessionId/parentSessionId/endpoint 或本地绝对路径 | `src/agent_service/tests/inspect_output.rs` |
| TC-U34 | 纯投影（只读） | 缺失 usage 时伪造 0；把远端端点计入 localModelCalls；elapsedMs 为负 | `src/agent_service/tests/inspect_output.rs` |
| TC-E04 | 内核新增 1 个 scope + 1 个任务（真实验证）；本地模型 1 次调用 | 云端模型调用；结果残留内部字段或本地路径；metrics 字段缺失 | `docs/research/agent-service-efficiency.md` §3、`target/remediation-2026-12-19/eff-*.json`（仓库外/构建目录） |
