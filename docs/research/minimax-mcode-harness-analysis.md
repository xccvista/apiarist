# MiniMax Code（mcode）开源 Harness 调研与 apiarist 吸收评估

> 调研日期：2026-12-09。证据基线：`MiniMax-AI/minimax-code` main 分支浅克隆
> commit `8928e540d8533886f13cb78687616591cc50fe4c`（2026-12-08），以及
> `MiniMax-AI/mcode-stack` main 分支。文中 `packages/...` 路径均指该基线下的
> 仓库相对路径；apiarist 侧路径指本仓 `<repo-root>`。
> 第三方文章口径与源码不符之处一律以源码为准，差异登记见 §7。

## 1. 执行摘要

MiniMax Code（CLI 命令 `mcode`）是 MiniMax 于 2026-09-18 以 MIT 协议开源的
agentic coding harness 与本地运行时[cite:2][cite:10]，仓库为
`MiniMax-AI/minimax-code`（TypeScript monorepo，`packages/*/src` 下约 3500
个源文件，社区约 2.2k star / 285 fork）[cite:1][cite:9]。配套技能仓库 `MiniMax-AI/mcode-stack`
于 2026-10-28 开源（MIT），存放其团队日常构建 MiniMax Code 实际使用的
SKILL.md 工作流与检查清单[cite:7][cite:8]。官方技术报告
《MiniMax Code: Harness Engineering for Agent Efficiency》提出「三层效率」
框架（Token / Attention / Leverage），并在 230 任务、同一 M4 checkpoint、
8 个 harness 的对照中给出核心论断：顶级 harness 分数收敛（前六名仅差
1.31pt），但每任务 token 成本相差近 3 倍；mcode 以比 Claude Code 少 57% 的
token（20.7M vs 48.2M/任务）达到 Pareto 前沿质量[cite:3]。

架构上最值得吸收的不是某个单点功能，而是五条系统性原则：

1. **上下文是一种每轮重复纳税的成本**——用预算公式、延迟披露、程序化调用、
   前缀冻结、落盘归档把「每请求重复计费」的部分逐项消灭（§3.1、§3.4–3.7）。
2. **权威历史是一等公民**——执行态过程事件与权威历史分离，写入走
   「写→回读→版本号→投影门→Ack」五步提交，轮次用租约/围栏防止僵尸回调
   污染状态（§3.2–3.3）。
3. **协调者不 ingestion 原始工具输出**——coordinator/worker 上下文不相交、
   只回传结构化完成报告，长寿命会话用工作态账本而非摘要承载约束（§3.8）。
4. **效率必须可测量**——非劣性质量门 + 预注册 margin + 配对 bootstrap CI，
   每个机制的收益与代价都有数字（§3.14、§3.24）。
5. **工具面是模型的手**——编辑内核、检索工具、截断恢复协议、工具描述工程
   的完成度直接决定 agent 上限，mcode 把它们当独立工程做并单独测收益
   （§3.15–§3.17）。

第二轮扩展取证（§3.15–§3.25）追加覆盖了十个此前未触及的面：文件编辑内核、
截断恢复协议、工具描述工程与后台任务治理、Browser Core、凭据租约代理与
OAuth、插件/技能/市场契约、SDK 与 ACP 多表面、开源发布工程纪律、性能门禁、
效率建模形式化与模型配对策略。其中最重要的新发现是**工具面结构性差距**：
apiarist 当前工具面只有 read_file / write_file / list_dir / run_script / get_env /
list_env / update_plan / web_* 与编排工具（`crates/apiarist-core/src/tools/mod.rs:114-178,224-239`），
**没有专用 edit_file 与 grep/glob**——模型改代码只能整文件重写或经 shell
转换，token 成本高且易错（AGENTS.md 里「批量文本转换脚本」的教训正源于此）；
mcode 则把编辑内核做成带唯一性校验、保真守卫、膨胀守卫与重读引导的独立
工程（93 任务通过率 0.925→0.978），并在 grep 工具描述里明令禁止经 bash
调 grep/rg。

对照 apiarist 现状（§4），两轮合计给出 33 项吸收点，按成本/收益分四波（§5）：
波次 1 为 provider 重试与流恢复、编辑内核、专用检索工具、截断恢复协议、
工具输出落盘归档、只读工具并行、循环检测增强；波次 2 为 MCP 延迟披露、
前缀布局不变量、显式准入失败、压缩候选阶梯、结构化输出、工具描述规范、
性能门禁；波次 3 为能力租约、历史提交版本号、轮次围栏、消费确认、报告合并、
凭据租约、MCP OAuth 纪律、插件契约工程；波次 4 为 PTC、Bunny 式账本、
Mini Apps、模型配对、双速迭代、Hooks 等需要 ADR 裁定的方向项。
明确不建议短期吸收 8 项（§6），包括云端智能审批、QuickJS PTC 本体、
闭源 computer-use 驱动等。

## 2. 调研对象与证据基线

### 2.1 开源事实

| 项 | 值 | 来源 |
| --- | --- | --- |
| 仓库 | `MiniMax-AI/minimax-code`，TypeScript，MIT（第一方代码） | [cite:1] |
| 开源时间 | 2026-09-18 导入初始 CLI 源码快照（commit `c59cf53`） | [cite:2] |
| 版本口径 | README 自述 v0.8.5；`open-source-status.md` 基线 TUI 0.7.2、npm `@minimax-ai/code` 0.6.9（2026-10-13） | [cite:1][cite:2] |
| 开源边界 | 含进程内运行时、公共工作区依赖、工具、沙箱、OAuth、插件市场客户端；排除内部生成 IDL、Desktop HTTP 前门、cloud-executor 实现 | [cite:2] |
| 入口形态 | 交互式 TUI（`mcode`）、无头 CLI（`mcode exec` / `exec review`）、ACP 编辑器服务（`mcode acp`）、TypeScript/Python SDK | [cite:1][cite:4] |
| 模型接入 | MiniMax 账号 / Token Plan，或 4 协议 BYOK（anthropic-messages、openai-completions、openai-responses、google-generative-ai），多 key 轮换 | [cite:1][cite:4] |
| 运行要求 | Node.js 22.19+ / 24 / 25 / 26 | [cite:1] |
| 技能仓库 | `MiniMax-AI/mcode-stack`，2026-10-28 开源，MIT；ronny / jiachen / req-tpm / youfang 四套 stack，SKILL.md + 检查清单 | [cite:7][cite:8] |
| 官方文档 | `agent.minimaxi.com/docs/cli`（能力总览、工作流） | [cite:4] |

### 2.2 证据分级

- **P0（本报告主要依据）**：源码克隆逐文件取证（§3 各条附路径:行号）、
  技术报告 PDF[cite:3]、`open-source-status.md`[cite:2]、官方文档[cite:4]、
  mcode-stack 仓库[cite:8]。
- **P2（仅作线索，已交叉核验）**：腾讯云开发者社区架构拆解文[cite:5]。
  该文对机制方向的描述基本准确，但若干细节与源码不符（压缩触发公式、
  `ToolResultArchiver` 类名、store/load 持久性语义等），差异登记见 §7。

## 3. 优点逐项拆解

### 3.1 上下文预算模型与三级防爆治理

**机制**。每次模型请求前按 UTF-8 序列化实测计算预算：上下文窗口 C、输出
上限 O、预留 R=16384、安全边界 S=2048（`packages/agent-modules/context-manager/src/settings.ts:5,9`）。
输入硬上限

```text
L = max(1, min(floor(0.95·C), C − R, C − O_eff − S))，O_eff = min(O, R)
```

（`provider-budget.ts:3,37-44`，`PROVIDER_INPUT_RATIO = 0.95`）。自动压缩触发线
实际实现为 `outputReserve = min(O, floor(C/4))`，触发 = `floor((C − outputReserve) × 0.95)`
再与 L 取小（`provider-budget.ts:50-54`）；用户可经 `compactionTriggerAt` 下调
但不可上调（:55-65）；MiniMax-M3 512K/1M 窗口另有 90% 产品级变体
（`settings.ts:18-36`）。

超限时按三级顺序治理，阶段枚举即
`ContextCompactionStage = 'history' | 'llm_checkpoint' | 'post_admission'`
（`packages/harness/src/compaction/contracts.ts:11`）：

1. **history——大体积工具输出外部化**。两个落盘机制：逐结果前置保险丝
   `McpToolResultHistoryExternalizer`（超过 `maxInlineBytes` 的 MCP 结果落盘为
   artifact，历史中替换为可恢复引用，
   `agent-host/execution/mcp-tool-result-history-externalizer.ts:38-99`）；
   压缩时 `CheckpointEarlierFiles.toolOutputs` 把工具图像与超大输出写入会话
   目录、摘要只给目录路径（`contracts.ts:43-53`、
   `algorithm/checkpoint-format.ts:158`）。原文可用文件读工具回读。
2. **llm_checkpoint——LLM 摘要检查点**。以完整 tool-call/result 对为原子单位
   裁剪，「每个工具结果体被替换，ToolRound 配对保持完整」
   （`algorithm/history-reduction.ts:335-341`、`algorithm/compact-context.ts:120-177`）。
3. **post_admission——全量二次校验**。替换后连同系统提示与工具定义实测重算
   （`measurePair` / `admitsFinalRequest`），仍超限则显式抛
   `POST_ADMISSION_FAILED` 并附无内容尺寸诊断，**不做静默丢弃**
   （`compact-context.ts:141-166,881-895`）。

**要点**。压缩失败是显式错误而非静默截断；「最近轮次受保护、旧轮次先外部化」
的次序保证模型不会丢失刚发生的事。

### 3.2 权威历史五步提交与轮次围栏

**机制**。执行态过程事件（`AgentEventDelivery`，流式 UI 帧）与权威历史
（`CanonicalHistoryStore`）是两套独立依赖，先落史再投递事件。所有历史写入经
单一提交写入器走五步（`packages/harness/src/agent-host/history/committed-history-writer.ts`）：

| 步骤 | 实现 | 位置 |
| --- | --- | --- |
| 1. 捕获语义快照并校验 sessionId/turnId/operation.id | `captureSemanticSnapshot` + `validatePreparedChange` | :184-209, :659-670 |
| 2. 同会话操作通道内持久化写入并立即回读 | `KeyedOperationLane` 按 sessionId 串行化，写后 `readActiveCommitted` | `durable-canonical-history-store.ts:67,134-141` |
| 3. 校验回读并取新提交版本号 | `validateCommittedSnapshot` + `committedRevision` | writer:293-299 |
| 4. 等待 HistoryCommitted 投影完成（门控 Ack） | `events.handleHistoryCommitted` | writer:307（注释 :159-161） |
| 5. 返回 Ack | `return delivered` | writer:310 |

**轮次围栏**。被强制释放（context reset）的轮次由
`events/released-turn-fence.ts:31-52` 围栏（校验 sessionId/turnId）；审批迟到
等僵尸回调在控制链拦截：`openToolResultTail` 校验 `entry.phase !== 'running'`
即拒（`engine/reference/turn-control.ts:306-310`），lease 同一性校验
（:143），leaseId 三元组在 `agent-host/accepted-lease.ts:32-34`；审批回调路径
在 permissionGuard 之后复查 `openToolResultTail()`，不通则 block
「Tool-result delivery seam is closed」（`plugin-hook-tool-lifecycle.ts:241-243`）。

**要点**。解决「磁盘已改但历史未记 / 历史已记但轮次已死」两类崩溃与竞态撕裂：
写后回读保证落库即可信，revision 给下游增量同步一个单调锚点，围栏保证失效
轮次的回调无法改写状态。

### 3.3 版本化能力租约（Capability Leasing）

**机制**。扩展注册表状态机 `new → initializing → ready → failed`
（`packages/agent-runtime/src/registry.ts:83,158-187`）。每轮装配在
`assembleTurn()` 的**第一个 await 之前的同步临界区**内对插件/Skill/运行时工具/
Hook 拍版本快照并持有引用——源码注释原文「No await below this point: capture +
registration is one JS critical section」（
`agent-host/assembly/turn-capability-lifecycle.ts:229-235`）；快照结构
`AgentHostTurnCapabilityView` 全 frozen（:152-161）。Turn 结束在 `finally`
中释放租约（`local-agent-host.ts:328-332,418`）。执行期发生的热更新/
`setEnabled()` 只改注册表，in-flight Turn 持旧快照，故只对下一 Turn 生效
（`registry.ts:189-205`）；退役的 MCP runtime 由 generation registry 按
`leaseCount` 计数延迟回收，`leaseCount > 0` 阻止清理
（`service/plugin-system/mcp/generation-registry.ts:15,37,43,82`）。

**要点**。把「模型本轮看到的工具」与「本轮实际执行的工具」锁成同一版本，
消除长任务期间插件热更新导致的描述/执行不一致；引用计数让热更新不必等待、
也不能踩踏在用连接。

### 3.4 Tool Search：MCP 延迟披露

**机制**（`packages/agent-tools/src/mcp-disclosure/`）。核心文件/搜索/shell
工具永远内联；MCP 与插件扩展工具在「估算 schema 总体积 ≤ 27.5k tokens 且
≤ 64 个」时内联（`options.ts:35` `DEFAULT_DEFER_BUDGET_TOKENS = 27_500`、
`plan.ts:40` `MAX_INLINE_CONFIGURED_TOOLS = 64`，64 兼顾 OpenAI 系 128 函数
上限）。超过任一上限（小窗口与 PTC 轮改用窗口相对阈值 0.15×C，
`plan.ts:69-75,123-128`）则**整池延迟**：候选工具转入检索索引 + 延迟调用注册表
（`plan.ts:179,226-241`），模型经客户端工具 `tool_search`（BM25 排序名称/描述/
参数，返回精确单工具或分页的 `mcp__<server>` 列表）发现 schema，经 `mcp_invoke`
在**同一套校验、hooks、权限门**下执行。每个请求恒携带 ≤2,000 tokens 的
server 分组目录（部分列表绝不暗示工具缺失）；`mcp_invoke` 对延迟参数做无损
类型修复后再过 schema 校验（M3.1-Flash 上调用错误 3.15%→0.46%）。

**前缀窗口冻结**。窗口内工具声明与目录字节级不变（`window.ts:14-35`）：
会话中途 MCP 增删改不重排工具列表，而是以「下一条用户消息后的尾部通知」
呈现；被移除工具返回显式 unavailable。窗口终点是下一次压缩（历史反正要重写），
下一轮重新规划工具集。

**实测**（M4 checkpoint，技术报告 §3.2/Table 3）[cite:3]：

| 指标 | 全量内联（162 工具） | Tool Search 开启 | 变化 |
| --- | --- | --- | --- |
| 每会话输入 tokens | 1,016k | 545k | −46% |
| 估算加权成本 τ | 基线 | — | −43.8% [−64.3, −25.8] |
| 通过率 | 88.5% | 93.0% | +4.5pt [−0.5, +10.5]（margin −5） |
| 工具声明 tokens/请求 | 46.2k | ~2.0k | 目录 1.3k 使首次有效工具调用提前 39%（6.3→3.8 请求） |
| 工具变更后字节级相同前缀 | 0% | 100%（54 对会话） | 未缓存输入 −95.9% |

代价如实登记：首个有效工具调用延后约一个请求（2.9→3.9），每会话 +3.5 请求
（+26%），调用错误 0.13→0.26/会话；但总输入仍减半，因为省的是**每个请求都要
重读的缓存前缀**。跨模型验证（报告 §6.4/Table 14）：延迟披露收益在
M3.1-Flash / DeepSeek-V4.1 / M4 上持续存在（G_tok 2.02 / 1.85 / 1.87），
窗口冻结与模型无关（DeepSeek 与 M4 同为 0%→100%、−95.9%）。

### 3.5 PTC：程序化工具调用（run_code）

**机制**。默认开启的 `run_code` 工具让模型在嵌入的 QuickJS WebAssembly
worker（`quickjs-emscripten@0.31.0`，`packages/harness/package.json:40`；
Node `worker_threads` 独立线程，`runner/ptc/quickjs-worker.ts`）里写异步 JS
程序，批量调用 `tools.*`。调度规则写进工具描述：read/grep/glob/web_fetch
放一个 `Promise.all` 并行，shell/编辑/写入/MCP 按调用序串行
（`execution/ptc/run-code-description.ts:59-63`）。沙箱 worker 无文件系统/
网络/进程全局量；每个 `tools.*` 调用仍走宿主标准 schema 校验、hooks、权限
审批，返回结构化错误值而非抛异常（一个失败不丢弃兄弟结果）。用户交互、会话
控制、技能加载、tool_search、子代理派发类工具保持顶层，便于模型先加载延迟
schema 再写程序。程序内工具以紧凑 TypeScript 签名呈现（25k–44k 的 JSON
Schema 压到 13k–17k tokens）。会话级 `store(key,value)/load(key)`：
append-only `store.jsonl` 存于会话临时目录，进程内索引，**不跨重启存活**
（`execution/ptc/session-store/store.ts:26-34`；注意工具描述文案「last until
the app restarts」与实现注释不一致，见 §7）；`--no-ptc` 关闭；`beta.ptcScripts`
支持可复用脚本（`engine/kernel/turn-runtime.ts:32-33,105`）。

**实测**（M4，max effort，报告 §3.3/Table 4）[cite:3]：

| 基准 | 分数 | tokens/次 | 请求数/次 |
| --- | --- | --- | --- |
| 内部编码基准（150 任务） | 49.1 → 51.1（+2.0pt [−0.2, +4.7]，无预注册 margin） | 8.08M → 6.24M（−23%） | 73.4 → 52.8（−28%） |
| GDPval（63 任务） | 81.9 → 80.2（−1.7pt [−4.6, +0.7]） | 14.92M → 8.36M（−44%） | 93.9 → 59.7（−36%） |

报告自己承认：GDPval 的下降主要由超时/提前终止的零分运行（4 vs 2）解释，
但事后剔除违反其 §2.4 规则，故 **PTC 在 GDPval 上不能声称有效优化**，只作为
「省成本的質量权衡」如实登记。典型案例：收集 25 条产品记录，程序化 3 个请求
（全会话 14）对比单步 69 个请求（全会话 93）。

### 3.6 前缀缓存友好设计

**机制**。一条布局不变量：**会话可变字段永不排在不可变前缀块之前**；不可避免
的早期目录（MCP 工具列表、系统提示中的 `<available_skills>` 目录）按压缩窗口
冻结，窗口内变更以尾部用户消息通知（报告 §3.4）。技能目录预算：每个启用技能
都按名字出现，完整描述填满 `min(2% 窗口, 5000)` tokens，按 30 天衰减的使用量
排序——技能从 25 装到 2000 个，128k 窗口下目录仅从 3.1k 涨到 9.6k tokens，
边际持有成本封顶为「名字」。

**实测**（61 技能重放，Table 5）：不冻结时，增删一个技能会从 token 863–4,531
起改变 6.8k 的系统提示并**作废整段会话历史**（150k 历史上约 +120k 加权
tokens，αc=0.2）；冻结后系统提示逐字节不变，代价是每轮 140–296 tokens 的通知。
背景：前缀缓存只匹配到第一个差异字节，其后每个 token 多付 (αu − αc)；缓存读
占其网关计量的 94.5%，79 任务通用套件缓存命中率 98.1%。

### 3.7 异步压缩与按需检索

**机制**（报告 §3.5，Figure 12）。协调者输入越过软线
`L_soft = 0.6·L_max`（`L_max = 窗口 − min(最大输出, 窗口/4)`）时，运行时在
**后台**摘要已覆盖轮次（头部预算 ≤ min(0.2·L_soft, 25k) tokens），下一轮前
换头，**不改写约束账本**；更早细节留在可检索的完整转录里，跨会话笔记在空闲/
归档窗口提取。segment 压缩的保留策略（
`local-runtime-v2/src/service/turn-system/compaction/segment/algorithm/retention.ts:63-70`）：
最近的完整 turn 在配额内保留（工具调用与结果不拆对、delta 块移除、报告缩为
结论），至少保留最后一轮，旧用户话语按新→旧排序。段协调器三态放行
（`segment/coordinator/request-decision.ts:34-36,84-87`）：tokens ≤ hardLine
直接放行；超 hardLine 未超输入上限则后台重建、照常发送；超输入上限才阻塞等待
（前台等待 120s、上限 180s）。

**实测**（BEAM 1M 层改编 8 对话 × 144 问，M3.1-Flash，Table 6）：触发线从
0.95·L_max 降到 0.6·L_max 且检索开启，主请求成本 −28%（1.03×→0.74×），分数
不变（0.65，95% CI [0.59, 0.71]）；**检索关闭则分数从 0.65 跌回 0.47**——
压缩与检索必须成对吸收，只抄压缩会掉质量。压缩调用次数 4.25→7.9 次/对话，
但每次摘要更短段，压缩器开销持平（$0.23–0.27/对话，占主请求成本 11–12%），
重放+压缩合计 0.77×（−23%）。

### 3.8 Bunny 协调者（多工作线运行时，Preview）

**机制**（`packages/local-runtime-v2/src/service/bunny` + 独立 SQLite 库
`<dataDir>/bunny/data/bunny.sqlite`，`infra/db/bunny-store-open.ts:74`）。
长寿命「AI Chief」主对话 + 有界任务会话：

- **数据模型**（`infra/db/bunny-store-migrations.ts`）：Spaces
  （`local_runtime_task_spaces` + `_sessions`）；Assignments
  （`local_runtime_assignment_tasks`，含 `completion_state`/`review_*` 约束 +
  `assignment_task_events` 事件溯源，`dedupe_key` 唯一索引 :135）；工作态账本
  （`local_runtime_working_state_entries`，`kind IN ('correction','constraint',
  'open_question','context_gap')`、`status IN ('active','superseded','done')`，
  带失效条件/取代链接/关闭原因 + 事件表 `operation_id` 唯一使重放成空操作）；
  产物库（`local_runtime_artifact_library`，TUI `/library`）。
- **权限边界靠工具面强制而非约定**：只有 Bunny 持有任务生命周期工具
  （create/send/cancel/stop/summarize），只有它能终结任务、只能向自己派发的
  任务发后续指令；浏览器/计算机操作工具从协调者工具面移除，环境交互一定发生
  在受宿主权限门管辖的任务会话内（报告 §4.1）。
- **账本注入**：活跃全局约束封顶 500 tokens，自动注入每个派发的任务；用户
  逐字原话 + 账本约束以「非持久提醒」下传，共享工作区约定放 AGENTS.md。
- **注意力保护**：只在「进度阻塞在只有人能做的决定」时打断；每轮开始按序状态
  块把待审批/待回答/失败任务排在运行中任务之前；停摆（重复错误、无进展、
  挂起命令）只标记在任务记录上，不唤醒协调者也不唤醒人；任务报告不抢占进行
  中的协调者轮次，且按 60s 滚动窗口限速；派发子任务无需单独审批点击。
- **非阻塞与崩溃恢复**：每用户至多 20 并发任务、FIFO 出队，**等待人工输入的
  任务释放并发槽位**（代价：人的决定积压可能累积）；轮次边界报告合并（轮中到达
  的完成报告攒到轮末一次投递）；投递水位落盘，重启后未报告完成补投一次、被
  中断轮次报一次 failed 不静默重跑；接替任务先停旧再起新。
- **交付前自检**：完成报告固定 schema（任务身份、发起人、状态、目标、逐条
  完成标准、最终回复、产物路径）；回复超 4k tokens 截为首尾各 800 + 完整转录
  指针；派发独立复核时**直接从已核对轮次的落库状态拷贝**目标/标准/回复/产物
  引用，不靠协调者复述（防评估到过期或转述变形的输出）；终结权专属 Bunny。
- **高风险升级边界只有三个**：登录（用户私密输入凭据，agent 永不索要密码/
  验证码）、支付、提交（任何不可逆或外部可见动作：发布/发送/购买/删除）；
  导航、阅读、可逆表单填充在已授权权限内 Proceed。

**成本如实登记**：K=1 时协调者是纯 token 与轮次开销（报告 Table 9）。

### 3.9 韧性套件

全部集中在 `packages/agent-core/src/pi-turn-runner/`：

- **统一重试预算**：`LLMRetryPolicy {maxRetries, baseDelayMs, maxDelayMs,
  maxRetryElapsedMs}` + `createRetryBudget`/`decideAttemptRetry`
  （`llm-retry.ts:108-113`）。
- **Retry-After / 限流重置头**：`parseRetryAfterMs` 支持秒 / HTTP-date /
  retry-after-ms 三种格式（`llm-retry-support.ts:533-545`）；
  `RATE_LIMIT_RESET_HEADER_RE` 识别 x-ratelimit-reset 系列（:582-583）；
  限流失败优先响应头、其次 error 头、再取桶重置头（:650-668）。
- **中断流恢复**：`LLM_AWAIT_PARTIAL_STREAM_RESET`、`partialStreamResetEvent`、
  `replayStream`、`streamInterruptionFailure`（`llm-retry.ts:17,60-73`）。
- **重复循环检测**：`llm-reply-loop-guard.ts:24-38`，`LOOP_WINDOW=256` /
  `LOOP_DISTINCT=16`，流式判定 reasoning/text 复读并终止（内容级，不依赖
  tool_calls 字面相同）。
- **压缩候选阶梯**：检查点模型输出耗尽时抛
  `CheckpointCandidateTooLargeError(…, 'output_exhausted')`，候选阶梯自动降级
  到更小候选重试（`compaction/execution/checkpoint-provider.ts:235-236`、
  `compact-context.ts:739`）。

### 3.10 权限、沙箱与删除护栏

- **权限模式**：`default`（Ask 逐次确认）/ `auto`（Smart 智能授权）/
  `bypassPermissions`（Full）/ `acceptEdits` / `off`；TUI 暴露前三种
  （`service/permission/permission-mode-mapping.ts:1-42`）。**auto 模式的智能
  判定走云端网关**（`local-runtime/src/permissions/facade.ts:891`
  「consult cloud gateway BEFORE ask」）——这是 apiarist 不可吸收项（§6）。
- **判定入口 fail-closed**：`LocalTurnPermissionGate.beforeToolCall`
  （`harness/src/agent-host/runner/policy/local-turn-permission-gate.ts:249-257`）；
  确认通道不可用时 `CONFIRMATION_UNAVAILABLE`「the call fails closed」（:49）。
  审批请求携带 sessionId + turnId + toolCallId（gate :86-88），PTC 子调用另带
  parentToolCallId（:99），审批服务按 turnId 记账。
- **OS 沙箱**：`third_party/sandbox-runtime` fork 自
  `anthropic-experimental/sandbox-runtime` v0.0.74（pin `0.0.74-mcode.2`，保留
  SecurityServer、独立 unlink scope 等扩展）。Linux 用 **bubblewrap + seccomp**
  （`bwrap --unshare-net`，`src/sandbox/linux-sandbox-utils.ts:28,930`；全仓无
  landlock），macOS 用 seatbelt（`macos-sandbox-utils.ts:1234`
  `/usr/bin/sandbox-exec`）。**开源仓只接线了 darwin 后端**
  （`service/sandbox/initialize.ts:34-39`，其余平台报「No sandbox backend is
  registered」），且默认全平台关闭（`config/src/sandbox-settings.ts:14-15`
  `enabled: false, filesystemMode: 'full_access'`）。
- **回收站删除护栏**：`mavis-trash` 脚本播种到 `<dataDir>/bin`，把文件移入
  系统回收站而非 unlink（`local-runtime/src/infra/trash-script.ts:3-5`）；bash
  工具普通执行前先走该通道（`core-tools/bash-tool.ts:252`），prompt 引导模型
  使用，护栏拒绝受保护目录祖先与 `/`（`trash-script.ts:179,200`）。

### 3.11 Hooks 生命周期

11 个事件：`SessionStart, SessionEnd, UserPromptSubmit, PreToolUse,
PermissionRequest, PostToolUse, SubagentStart, SubagentStop, Stop, PreCompact,
PostCompact`（`agent-modules/plugin-hooks/src/contracts.ts:3-13`）。
PreToolUse/PostToolUse 为可门控链（`Gatable`），hook 可原地改写输出；
PermissionRequest 可回 `allow|deny|ask|defer`（contracts.ts:146）。命令 hook
有并发上限（`MAX_CONCURRENT_COMMANDS = 8`）与事件预算（普通 15s、SessionEnd
3s，`runner.ts:42-43,2164`）。失败语义 **fail-open**：超时/报错记诊断并放行
（`runner.ts:150`「Plugin hook command failed open」）；内部 hook 链单点错误
隔离非致命（`hooks/engine/types.ts:57-58`）。注意与权限门的 fail-closed 并存：
可用性语义按通道分别裁定。

### 3.12 会话操作套件（fork / rewind / btw / compact）

- **存储**：会话在 SQLite 主库 `runtime-state.sqlite`（`<dataDir>/v2/sqlite/`）
  表 `local_runtime_sessions`，`record_json` 整记录 + 列化索引；默认目录
  `~/.minimax`，`--profile <name>` / `MINIMAX_PROFILE` 隔离
  （`migration-0006-session-storage-ddl.ts:2-29`、`client.ts:48,89`）。
- **/fork**：分阶段可恢复 manifest，带 worktree 端口
  （`application/session/conversation-fork-service.ts:67`）——与 apiarist ADR 0019
  的「一任务一分支一 worktree」同方向。
- **/rewind**：DB 侧 `planInclusive` 规划删除后缀、校验已提交用户消息
  （`service/session-system/messages/rewind/service.ts:22-58`）；文件侧 TUI 逐
  文件预览 `Restore/Delete/Skip`，scope 分 `conversation` 与
  `conversation_and_files`（`tui/src/runtime/port.ts:41,51-55`）。「冲突文件自动
  跳过」的判定计算未在开源仓找到（应在桌面端适配层，§7）。
- **/btw 旁路提问**：从「最近一次已提交（settled）会话边界」发起旁路问题，
  无已提交边界时拒绝（`BTW_REJECT_NO_BOUNDARY`）；旁路会话是独立 peek 分支
  子会话，不打断进行中轮次、不污染主对话；与 fork 共用同一 boundary 探针
  （`tui/src/tui/commands/side-session.ts:48-80`）；边界提示词声明「边界前历史
  仅供参考、子代理禁用、默认不可变」（`conversation-fork-service.ts:31-48`）；
  ACP 方法 `mcode/session/btw`（`tui/src/acp/side-question.ts:10`）。
- **/compact**：手动整段重建（`segment/coordinator/manual.ts:13-60`）。

### 3.13 MCode Stack：团队自用技能资产

`MiniMax-AI/mcode-stack`（MIT，2026-10-28）不是提示词合集，而是团队日常构建
MiniMax Code 实际使用的工作流[cite:7][cite:8]。ronny stack（研发负责人出品）
含 19 个技能目录与 5 份检查清单，另有 jiachen / req-tpm / youfang 三套。与
apiarist 直接相关的技能：

| 技能 | 主题 |
| --- | --- |
| `context-tax-audit` | 盘点每请求注入物（系统提示/技能目录/工具定义/每轮提醒），逐项审必要性、频率、精度、位置与前缀缓存影响 |
| `subagent-split-check` | 何时该把任务拆给子代理 |
| `tool-budget-audit` | 工具面预算审计 |
| `long-session-check` / `long-command-check` | 长会话防钝化；长命令等多久 |
| `independent-review` / `evidence-first-review` / `trajectory-review` | 独立复核、证据先行、轨迹复核 |
| `handoff-doc` / `agent-brief` | 交接文档与代理简报 |
| `taste-to-checks` | 把审美判断转成可执行检查 |

检查清单（`checklists/context-tax.md`、`subagent-split.md` 等）是纯文本，
MIT 允许直接改编。安装形态为 Claude Code / Codex 插件市场或复制技能目录。

### 3.14 效率基准方法学

技术报告的方法学本身是一项可吸收资产[cite:3]：

- **全系统效率定义**：accepted work / 稀缺资源，稀缺资源分三层——token
  （机器）、注意力（人）、杠杆（可复用能力），每层增益必须过**非劣性质量门**。
- **上下文税公式化**：系统指令、工具声明、累积工具输出在全部 N 个请求上重复
  计费（缓存权重 αc=0.2、未缓存 αu、输出 αo=4），长会话对累积历史付**二次
  方**代价；162 个 MCP 工具内联声明 = 每请求 46,168 tokens，工具 schema 约占
  总输入 60%、加权成本约 40%。
- **对照设计**：同一模型 checkpoint 跨 8 harness × 230 任务；前六名分数差
  1.31pt 而 token 差近 3 倍 → 「能力天花板由模型定，成本由 harness 定」。
- **统计纪律**：预注册非劣性 margin + 配对 bootstrap 95% CI；不满足预注册
  条件就不下结论（PTC 在 GDPval 上自我否决即为例证）；事后剔除违规数据必须
  如实标注。
- **收益跨模型分类**：上下文约束类机制跨模型持续（Tool Search G_tok
  2.02/1.85/1.87）；模型错误垫片被新模型吸收（参数修复在 M4 上已近错误率
  地板）；纯运行时不变量与模型无关（窗口冻结三模型同值）。
- **注意力换算**：把人机边界文本按参数化阅读/书写速率（300/30 tok/min、
  切换恢复 5s）换算成注意力分钟，45 点速率敏感性网格，避免不可靠的自报数据。

### 3.15 文件编辑内核（第二轮补充）

编辑工具底层复用 vendored 的 `third_party/pi-mono`
（`packages/coding-agent/src/core/tools/edit-diff.ts`），mcode 侧
`packages/agent-tools` 是其上的包装层。定位方式为**精确匹配优先 + 受控模糊
回退**：先 `indexOf` 精确匹配；失败则在归一化空间（NFKC、去行尾空白、
smart-quote 折叠，edit-diff.ts:28-61）定位，再**映射回原文 span**，保证只
触碰匹配区域（`fuzzyFindText`，:164-198）。

三道护栏：

- **唯一性校验**：`countOccurrences` > 1 即报错并给出前 3 处行号——
  「Found N occurrences … The text must be unique. Please provide more
  context to make it unique.」（:262-266，`findOccurrenceLineNumbers` :213）。
- **保真守卫**（:184-195）：映射回原文后重新归一化必须复现目标文本，否则
  fail-closed——防止 NFKC 反向吞掉配字字符（注释举例：`"ix"` 匹配 `"ﬁx"`
  会毁掉 ligature）。
- **膨胀守卫** `isDisproportionateMatch`（:281-291）：模糊匹配跨度超过
  oldText 行数 2 倍/+3 行或长度 4 倍/+500 字符即拒改（注释注明阈值 follow
  opencode）。

空白/编码处理：BOM 剥离 + 行尾归一 LF、写回还原（edit.ts:346-353）；多
edits 全部对原始内容匹配、**逆序应用**保偏移稳定（:312-315）；
`withFileMutationQueue` 文件级锁。失败语义带恢复引导：not-found 错误附
`RELOAD_HINT`——「use the read tool to reload it before retrying」
（edit-diff.ts:232-233）。mcode 侧另有增强：`edit-line-number-retry.ts`
（模型把 read 的 `N→` 行号前缀误粘进 old_string 时，剥前缀重试一次，且仅当
每行都是前缀形态）；`replace-all-edit.ts`（`replace_all` 折叠为单次全文件
替换，自计数改写成「Successfully replaced N occurrence(s)」）。

**效果**（报告 §6.3）[cite:3]：文件编辑内核累计改进把 93 个任务通过率从
0.925 提到 0.978；「result-handling with truncation-recovery guidance」把
检索准确率从 0.706 提到 0.754。

### 3.16 截断与截断恢复协议（第二轮补充）

核心在 `packages/agent-tools/src/desktop/output-limit.ts`：按**字节**限额
（read 24KB / bash 24KB / grep 内容 16KB，:7-13），两种策略
`prefix_lines`（:86）与 `head_tail_lines`（首 45% 尾 55%，:136-137），整行
保留、UTF-8 边界不切坏多字节字符（`fitUtf8Prefix/Suffix` :302-316）。read
另有单行 2000 码点截断并报被截行号（`read-postprocess.ts:38`）。

恢复引导是**结构化 + 文案双通道**：`DesktopOutputTruncation.continuation_hint`
带 `tool` / `preserve_args` / `instruction` / `next_offset` / `offset_unit`
（output-limit.ts:36-58）。文案示例：read「continue with read using
offset=${nextOffset} and the same path」（read-tool.ts:419-420）；bash「head+tail
shown; Full output: <路径>」+「Read the full output at …; continue long reads
with the returned next_offset」（bash-tool.ts:605,633）；无落盘文件时明确
防副作用重跑——「Do not blindly rerun a potentially side-effecting command;
narrow it or redirect output to a file, then use read」（:639）；grep 保留全部
搜索参数续读（grep-tool.ts:287-289）；bash 后台任务引导 `task_output` +
next_offset（:627）。工具描述还**预先声明该协议**（defs.ts:29）——即「按需
回读」而非无脑续传。PTC 子调用另有 8MiB 全量通道（output-limit.ts:31）。

### 3.17 工具描述工程与后台任务治理（第二轮补充）

描述集中在 `packages/agent-tools/src/core-tools/defs.ts`，风格特征：

- 首句一句话定位 + 分条 bullet；**显式反模式引导**（grep：「ALWAYS use this
  tool… NEVER invoke grep/rg via bash (that would bypass filtering…)」，:180）。
- **参数名内嵌单位**防混淆（:107-110 注释：「models read a bare `timeout` as
  milliseconds about as often as seconds」）；未知键直接拒绝而非静默默认。
- read 描述内嵌截断续读协议与「不要为确认成功编辑而重读」（:34）。
- 云端/桌面版有**契约测试强制描述对齐**（:22-23）。
- bash 描述含超时/后台/非交互语义与 Git 危险约束：「Commit or push only when
  the user asks」、禁 `-i` 交互 flag（:157-160）。

后台任务分层（`desktop/local-bash-timing.ts`）：前台默认 120s / 上限 300s；
managed 前台 3600s；**显式后台上限 86400s（24h）**，缺省走 1h runtime
limit；`timeout_ms` 硬顶 2,147,483s（int32 毫秒上限）；被 cap 时在结果尾追加
「[bash timeout: requested Xms; effective Yms command limit.]」并向模型声明
（:80-84）；请求 60s 无输出自动转后台（defs.ts:127）。

**轮询失控护栏**（runaway-guard）：`packages/agent-modules/runaway-guard/src/reminder.ts:63-70`
——`polling_repeat` 信号连续 3 次读同一后台任务即注入 `<system-reminder>`
「Stop polling and wait for the automatic completion notification…」，且
`state.reminderAttempted` 单次预留防重投（:26-28）。`/tasks` 面板数据源为
runtime 任务状态通知（`tui/src/runtime/port.ts:773`，
`tui/shell/task-panel.ts:165` 按 status 聚合）。

### 3.18 Browser Core 与浏览器程序（第二轮补充）

**Provider 中立传输**：`packages/browser-core/src/browser-transport.ts:58-64`
「Provider-neutral lower boundary for a browser page… The current provider is
Headless Chrome over a DevTools WebSocket」。TUI 侧
`headless-chrome-provider.ts` 实现该契约并复用 BrowserCore；
`headless-cdp-connection.ts:25` 用原生 `ws` 走 CDP WebSocket（**非
playwright/puppeteer 依赖**）；`chrome-for-testing.ts:26-29` 专用版本化
Chrome build，「never drives the user's everyday Chrome installation」。

**controlled-tab**：`tabs/agent-browser-control.ts:1-10`——Agent 唯一可写的
tab，**按轮持有租约**，Electron FilePanel 与 headless Chrome 共享；含 owner
（agent/user）、retention（temporary/carryover/deliverable）、用户 takeover
语义（:71）。

**run_script 限额**：程序在独立 Worker/QuickJS 里跑
（`program-executor.ts:61-65`「one Worker with a fresh QuickJS runtime per
program… the limits (time, guest heap, page operations) and `state` between
programs」）；`BROWSER_SCRIPT_MAX_CODE_BYTES = 200KB`、
`MAX_SCRIPT_CALLS = 20_000`（browser-script.ts:43,54）、
`BROWSER_PROGRAM_MAX_OPS = 500`（local-browser-program.ts:21）。

**元素引用过期治理**（报告称快照引用在导航/重渲染后失效，源码确有专门机制）：
`browser-ref-rebind.ts:5-16` 仅对 fill/type/paste 目标按稳定身份（id /
data-testid / 唯一 name / aria-label + 位置容差 8px）重绑定 ref；**click 等写
操作永不重绑**（「the control in a row's place is the next row's」）；歧义则
保持 `STALE_ELEMENT_REF`。程序层另有 `BrowserWriteLedger` /
`WriteOutcomeUnknown` 防止失败后盲目重写。

**紧凑观测**：`local-browser-compact-inspect.ts:4-13`——`browser.compactInspect`
（默认开）把 inspect/semantic query 压成「one line per element」（注明 hard210
数据中两种读占结果文本 67%、单页约 42KB）；name/value 截断 100/80 字符、交互
角色恒列出。程序内 `page.observe()` 只回 `{ref, role, name, value, checked}`
扁平列表 + 可选 outline（`browser-core/src/program/ops.ts:918-948`）。

**安全边界**：`browser-use/policy.ts` 强制 Browser Skill 先单独加载（retry
hook）；PTC 内失败即停（`BROWSER_PTC_STOPPED`:126）；turn 结束释放 tab
lease。SKILL.md「Browser Safety — Always Applies」：最终
publish/send/submit/delete/purchase 需即时用户确认，「Continue/finish it」
不算确认。凭据处理（`control-in-app-browser/SKILL.md:173-208`）：认证输入
（密码/验证码/CAPTCHA/安全密钥）视为 user-controlled，必须 `ask_user`
takeover；agent 永不索要/读取/回显凭据；禁止改用 Computer Use、shell 读凭据
或另开 Playwright。代码层配套：`browser-query.ts:624-632`
`credentialMarkupSpans` 把 `type=password` 或 secret autocomplete 的 markup
整段标为敏感区，宿主 redaction 消费。

**开源边界**：computer-use 的 accessibility + screenshot 驱动为闭源 Electron
端（`local-runtime-v2/src/service/computer-use/index.ts` 是空壳，
`COMPUTER_USE_TOOL_NAMES = []`；`config/src/config.ts:1124` 指明实现在
`apps/electron/main/modules/`，本仓无 `apps/`）。开源侧有 fail-closed 门禁
（`local-runtime/src/cu/gate.ts`）、截图压缩（`cu-screenshot-pruner.ts`）与
技能操作纪律（`skills/cu-desktop/SKILL.md`：「Consecutive actions do not need
intermediate screenshots — e.g. click → type can happen back-to-back」「Do not
re-screenshot an unchanged screen」）。Chrome 扩展本体亦不在开源仓（仅
`mcode-browser` 插件引用）。

### 3.19 凭据租约代理与 OAuth（第二轮补充）

**租约协议**（`packages/oauth-lease-protocol/src/contracts.ts`）：三种方法
`status | lease | unauthorized`（:14）；请求携带 capability（43 字符
base64url，:11）；`lease` 响应只含 `accessToken / expiresAtMs / generation /
audience / scopes`（:64-71），**协议里没有 refresh token 字段**。硬限制：帧
≤64KiB（:6）、`minValidityMs ≤ 5min`（:7）、audience 固定 `agent-backend`、
scope 固定 `agent.default`（:4-5）、逐字段精确键校验（:290）+ 错误文案白名单
（:174），防注入/防伪造。

**Broker**（`packages/mcode-tools-host/src/lease-broker.ts`）：启动时生成
32 字节随机 capability，原子写入 0600 文件、0700 目录（:54,365-385）；
endpoint 为 dataDir 下的 Unix socket/命名管道，路径超长时落入隔离私有目录
（`broker-endpoint.ts:18-56`）。颁发：`acquireLease` 经
`session.getAccessToken(minValidityMs)` 取租约并缓存（:118-162），带 25s
等待上限（:69-71）。续期：host 的 OAuth Core 负责刷新，broker `session.watch`
用 epoch/generation 双栅栏——登出后 `minimumGeneration` 抬升使旧租约全部失效、
`admissionOpen=false`（:219-232）。回收：`unauthorized` 请求触发
`invalidate()` + `handleUnauthorized`（:193-195）；`dispose()` 删 capability
文件并关服务（:244-259）。

**动机**（`mcode-tools-host/README.md:7-10`）：host 是唯一 credential-store /
Refresh Token / refresh / logout 属主，内嵌子进程只收短时效 Access Token
租约；`SECURITY.md:17`「Never pass refresh tokens to tool processes」。工具
子进程运行任意工具代码，即使被攻陷也只暴露短时效 token，撤销权
（generation/登出）全在 host。

**远程 MCP OAuth**（`local-runtime-v2/src/service/mcp/oauth/`）：PKCE 强制——
`discovery.ts:157-158` 要求服务端声明 `code_challenge_methods_supported` 含
`S256`，否则抛 `MCP_OAUTH_PKCE_UNSUPPORTED`；verifier/state 存内存
（`attempts.ts:2`）。客户端注册三级降级：预注册 client → CIMD
（`client_id_metadata_document_supported` 且 `token_endpoint_auth_methods` 含
`none`，`registration.ts:141-147`）→ 复用已有 DCR client → `registerDcrClient`
动态注册（:2-4,124-133）；回调绑定 `http://127.0.0.1` 环回端口（:96,162）。
`--no-browser` paste-back（SSH 场景）：打印地址让用户在自己电脑浏览器打开、
把跳转到的 localhost 地址栏完整地址粘贴回来（`tui/src/cli/mcp-command.ts:50,
247-251`；:383 注明粘贴地址携带授权码、不回显诊断）。Token 存储：
`<dataDir>/mcp-oauth/` 每凭据键一个私有 JSON（0600 文件、0700 目录，
`credential-store.ts:4,234-235`）；主账号 `auth.json` 0600 且带被外部 chmod
破坏后的修复逻辑（`file-store.ts:18,71-87`）。

### 3.20 Plugin V1、技能与市场（第二轮补充）

**包格式**（`docs/plugins/package-format-v1.md:10-21`）：每个插件是独立
package root，根下 `.minimax-plugin/plugin.json`，可含
`skills/<name>/SKILL.md`、`hooks/hooks.json`、`bindings/*.binding.json`、
`*.mcp.json`。

**Manifest**（`schemas/plugins/plugin-v1.schema.json`，
`additionalProperties: false`）：`schemaVersion / name / version /
displayName / description / author / icon / category / exampleQueries / apps /
mcpServers / skills / hostBindings / hooks`。**没有 commands 字段、没有
effect 类型声明、没有 agents/subagents 字段**——V1 插件不能定义子代理
（README 声称可，差异登记见 §7）；hooks 只统计并执行 `type=command` 且未声明
`async=true` 的 handler，单包最多 64 个、单 handler timeout 1~10 秒
（package-format-v1.md:66-71）。能定义：App（Connector provider）、MCP server
（仅 stdio/streamable-http/sse，:133-139）、Skill、hooks、hostBindings
（browser/computer-use，`docs/plugins/host-bindings.md`）。

**契约工程**：5 份公开 JSON Schema（`schemas/plugins/`：plugin-v1、mcp-v1、
marketplace-v1、host-binding-v1、app-v1）；`pnpm check:plugin` =
`tools/plugins/validate-plugin.mjs`（根 package.json:27），校验 manifest
schema、被引用文件存在且合 schema、Skill frontmatter name 与目录一致且
description 非空、portable ASCII path（`docs/plugins/README.md:68-72`）；
`test-vectors/plugins/` 存放 content-digest 契约参考向量（source 输入树 +
expected 判定），由 validate-plugin.mjs:523-526 消费、缺失即报错——**把契约
判定固化为跨实现回归数据**。市场边界：客户端 in、服务端 out
（`open-source-status.md:20`；`tui-capabilities.md:88`：任意市场注册与 GitHub
URL 导入不在 CLI/TUI 暴露；`validate_marketplace.py` / `publish_marketplace.py`
不在开源仓）。

**技能系统**（`local-runtime/src/skills/roots.ts:34-68`）：多根优先级——
workspace 外部根、agent 根（`dataDir/agents/<name>/skills`）、user-global
（`dataDir/skills`）、builtin seeded（`.builtin-skills`）。

**目录预算与衰减**（`agent-modules/context-manager/src/skill-catalog.ts`）：
预算 `min(2% 窗口, 5000)` tokens（:89-98，上限常数 :13）；排序分数
`useCount × 0.5^(days since last use / 30)`（半衰期 30 天，:24,278）；新技能
保护 7 天（:25）；protected skills 为 `mcode-tools-master` /
`minimax-code-product`（:16）。冻结窗口：`agent-tools/src/skill-catalog-window/
state.ts` 的 `FrozenSkillCatalog` 跨 compaction 逐字节重复；system prompt 侧
装配在 `harness/src/agent-host/preparation/system-prompt/skill-catalog-window.ts:121`；
窗口状态可跨进程导出/恢复（state.ts:34-36）。

「skill-loading 工具保持顶层」指 `skill` 工具（读 SKILL.md 的 IO 工具，
`agent-tools/src/desktop/builtin-defs.ts:119`），它住 host 而非 extension SPI
（`agent-extension/src/skills.ts:21-25`）；PTC turn 中被技能解锁的命名空间
工具须「as a top-level tool call outside run_code」
（`assembly/local-turn-tool-managed-skills.ts:355-373`）。

### 3.21 SDK、ACP 与多表面同源（第二轮补充）

**TypeScript SDK**（`packages/code-sdk/src/index.ts`）：`MCode`、`Thread`、
8 个错误类、`MAX_TIMEOUT_MS`、`MIN_CLI_VERSION`。**「One run = one CLI
process = one Turn」**，每次 run 起 `mcode exec --output-format stream-json`；
`Thread` 只持 Session id，`resumeThread` 恢复（README.md:15-21）；崩溃宿主可
凭 id 恢复（README:19-20）。权限仅为策略枚举
`PermissionPolicy = 'smart' | 'full' | 'off'`（types.ts:182）——**没有交互式
工具批准回调**。发布约束（RELEASING.md:9-53）：只发 npm registry、版本不可变、
无预发布通道、只从 main 上已审 PR 的 commit 发布；`release:check` 校验
registry 配置、干净树、零运行时依赖、tarball 扫描内部主机名/凭证/用户路径、
空项目安装验证 import/require；`prepublishOnly` 拒绝目录内直接 publish。

**Python SDK 对等**（`packages/code-sdk-python`）：`minimax_code` 提供
`MCode.start_thread / resume_thread`（client.py:16-40）、
`Thread.run / run_streamed`（thread.py:271-326）及 sync 包装（sync.py:52-79）；
自述「mirrors the TypeScript SDK」，同一 `mcode exec` 契约。

**ACP**：`packages/code-acp` 只是零依赖启动器（自举安装 `@minimax-ai/code`
并代答 initialize，README.md:13-26）；广告方法 `session/activate`、
`mcode/session/steer|btw`、`queue/*`、`delegation/*`、`goal/*` 及三个
notification（acp.js:59-86）。真正协议实现在 `packages/tui/src/acp/`
（基于 `@agentclientprotocol/sdk`，agent.ts:4）：`initialize`（含
`loadSession: true`，agent.ts:663-672）、session/new/load/resume/fork、prompt
队列与 `session/cancel`、`session/set_model`（模型切换，agent.ts:1255）、权限
请求走 `session/requestPermission`（interactions.ts:575,727）。

**同源链**（README.md:292、docs/architecture.md:3）：「TUI / exec / ACP →
CliService → local Applications → Session / Turn / Agent services → Pi / model
providers / local tools」。入口 `local-runtime-v2/src/local/cli-service.ts:153-154`
「In-process CLI entry point: call local Application directly, without HTTP or
RPC envelopes」；TUI 经 `TuiRuntimeAdapter`（tui/src/runtime/adapter.ts:153-180）、
exec 经 `createTuiRuntime`（cli/run-exec-command.ts:9,52,82）、ACP 消费同一
runtime 的 `TuiAcpRuntime`（acp/runtime.ts:18-30）与同一 `TuiRunCoordinator`
（agent.ts:11）；SDK 是唯一进程外表面，经 `mcode exec` 子进程收敛回同一 CLI。
会话一致性靠共享数据目录 `~/.minimax`（config.ts:1332）与其 SQLite。

### 3.22 开源发布工程纪律（第二轮补充）

这套纪律回答「如何保证开源仓可安全公开」，本身即是优点：

- **check:source**（`scripts/source-inventory.mjs`）：拒绝符号链接（:36）；
  root LICENSE SHA-256 钉死防被 vendor 许可偷换（:46-55）；拒 `.env`（:59）；
  逐文件扫「内部地址/生成协议/凭据」——正则见
  `scripts/lib/public-text-policy.mjs:3-6`（`*.xaminim.com`、`weaver/idl`、
  `@mavis/thrift-gen`、`/Users/minimax`、`/archon/internal/api/`；私钥块、
  `ghp_`/`github_pat_`、`sk-` token）；每包必须有开源 license、workspace
  依赖可解析、exports 存在（:77-103）；sandbox 原生 helper SHA-256 完整性
  （:104-116）；插件契约用外部作者同一校验路径验证（:118-125）；最后与
  `release/public-source.json` 清单做增删 diff（:136-146）。
- **check:standalone**（`check-standalone-boundary.mjs`）：检查真实构建依赖
  图——退役内部实现不得进入 CLI 产物，且 12 个关键能力文件必须在产物中
  （:11-28）。
- **release:check**（code-sdk/RELEASING.md:38-53）：npm pack 后逐文件扫内部
  主机名/凭据/本地用户路径、空项目安装验证、只打印 publish 命令不代发布。
- **mcode-tools 提取**（`scripts/lib/mcode-tools-artifact.mjs:8-53`）：钉死
  公开 npm tarball URL + SHA-512 integrity + cli.mjs SHA-256，只解出 3 个
  条目，校验 manifest（version、buildEnv prod、包名）。
- **source-sync.md**：`release/extraction.json` 钉基线，三方合并候选、冲突
  保留标记、新文件逐个审查（内部地址/生成 IDL/凭据/许可），PR 前全历史
  Gitleaks 扫描，禁止把内部仓配成可合并 upstream。
- **release-audit.md**：记录 Gitleaks 8.24.3 三扫（历史/快照/dist）、假阳性
  按文件+值排除、真服务验收表、以及 2026-09-12 根 LICENSE 误带 Anthropic
  署名的发现与修正。
- **publication-authorization.md:19**：每次发布记录 commit、candidate
  receipt、archive SHA-256、清单摘要、验证结果、已知限制、审查人。
- **性能门禁**（docs/performance-ci.md）：每 PR 跑 performance（basic：
  upstream-100，15min 超时）；`perf:full` 标签触发 full（startup +
  upstream-100 + history-300，45min）。回归预算（:40-44）：时长超基线 >25%
  且 >1s、CPU >20% 且 >0.5 core-秒、峰值 RSS >20% 且 >32MiB；REGRESSION 需
  5 对中 ≥4 对超预算，噪声限为极差 > 中位数 30%；退出码 0/1/2，basic 的
  INCONCLUSIVE 在 CI 降级为带警告通过、full 保持失败（:62-71）。报告 §6.1
  补充：每次发布还 gate 桌面与 CLI 响应性——startup、idle CPU/RSS、长历史
  滚动、流式延迟、多小时 soak 稳定性——跨 50 个客户端场景，「runtime
  regressions never ship behind unchanged task scores」。
- **许可结构**（LICENSE-STATUS.md）：第一方默认 MIT、root LICENSE 哈希被
  source gate 钉死（:21）；第三方例外逐项列出（sandbox-runtime Apache-2.0、
  pi-mono MIT 且改动记录于 MINIMAX_CHANGES.md、QuickJS MIT / Mediabunny
  MPL-2.0 等）；依赖许可清单 `release/dependency-licenses.json`（503 条、
  13 种表达式）。

### 3.23 杠杆层形式化与 Mini Apps（第二轮补充）

**形式化**（报告 §2.2/§5，Eq. 8/15/16/17）[cite:3]：可复用能力 c（skill /
plugin / Mini App）有构建成本 B_c、维护成本 M_c、每次复用节省 Δ_c,i。杠杆
Λ_c = ΣΔ/(B+M)，摊销任务成本 c̄(n) = c₀ − Δ̄ + (B+M)/n，盈亏平衡复用次数
n*_c = (B+M)/Δ̄。关键修正项是**上下文持有成本**：能力若向请求前缀注入 h_c
tokens，会影响其持有者的全部 N_P 个请求（包括绝大多数从不调用它的轮次），
于是 M_c = M_c^upkeep + αc·h_c·N_P（Eq. 15）；净正杠杆需要
n_c·Δ̄_c > B_c + M_c^upkeep + αc·h_c·N_P（Eq. 16）；由于持有税随每个请求
增长，盈亏平衡要求超过渐近复用率阈值 **r*_c = αc·h_c/Δ̄_c（Eq. 17）——
r*_c 随 h_c 线性缩放，把 h_c 压缩 k 倍，能力回本所需的复用频率就降低 k 倍**。

量化：MCP 工具 schema 从 ~285 tokens/请求延迟到 ~12（162 工具套件），
r*_c 降约 **23 倍**——αc=0.2 下一个每次使用节省 1,000 加权 token 的工具，
内联声明需要约每 18 个请求被调 1 次才回本，延迟后只需约每 400 个请求 1 次。
技能预算使额外技能的边际成本只有名字；压缩窗口冻结使会话中途安装插件零
前缀缓存失效。**报告同时如实声明不给出经验 Λ_c 值**，理由有三：Δ̄_c 是
反事实（朴素前后对比会把能力价值与任务选择/用户水平/模型更新混淆）；
telemetry 只记录安装覆盖与原始调用、不是完成任务级复用 n_c；人类创作分钟
未逐包埋点。

**Mini App 形态**：版本化插件，manifest 声明交互式 web view（宿主渲染）+
Node 后端（独立进程管理），可捆绑 skills 与 MCP server 工具（报告 §5.1）；
用户可经 `/miniapp-creator` 从任务描述对话式创作；本地发布即安装并启动
runtime，共享经社区仓库与官方市场；安装后宿主把其技能注册进
`<available_skills>`、MCP 工具注册进工具列表，app 后端调用宿主/agent 能力
的调用被用户可撤销的权限门控。

**开源仓实现**：miniapp 是插件的 `miniapp` contribution
（`plugin/package/types.ts:180`），清单 `miniapp/miniapp.json`
（`plugin/package/miniapp/reader.ts:16`），校验要求 surface 仅含 route path、
进程 runtime entry 必须是 .js/.mjs/.cjs 且被 node artifacts 覆盖
（`validation.ts:121-141`）——即「前端 surface + Node 后端进程 + MCP
endpoints」三件套（`service/miniapp/contracts.ts:13-22`
ProcessMiniAppCandidate：nodeEntry、mcpEndpoints、**hostConnectorPolicy**）。
Supervisor（`service/miniapp/supervisor/supervisor.ts`）管理 generation
生命周期：active/retiring/disabled/cold/quarantined 集合、lease（acquire）、
`MiniAppStatus.phase`（inactive/cold/starting/active/preparing/disabled/failed/
quarantined，contracts.ts:186-196）、cutover 协调器、持久化 state store 与
运行时日志。**人机双表面统一**：agent 通过浏览器工具操作 Mini App UI
（`builtin-browser-defs.ts:736` `open_tab { miniAppId }`，「Electron only…
makes it the Browser operation target」；`agent-browser-control.ts:77` Mini
App tab 禁止 navigate）；人通过 Electron 面板直接看；
hostConnectorPolicy: deny-all | allowlist 是权限面。

**案例**（报告 §5.4）：MiniMax Video 共编持久项目面——多轨时间线跨轮持久，
动效标题卡保留措辞/字体/颜色为对象级属性，人播放时直接调（带 undo），agent
读取、经 `edit_item` 批量更新、逐帧预览后交用户批准；chat-only 导出模式下
局部微调必须翻译成自然语言坐标→agent 新轮执行→重导出复查，共享面消除该
往返。MCode Stack 案例：evidence-backed MR 审查栈的 pass/fail 判定由确定性
脚本强制（每周在团队 MR 上调参），曾在一次 MR 中抓住「批量更新路径截断工具
输入预览」的缺陷并促成回归测试。

### 3.24 效率建模形式化（第二轮补充）

报告 §2 把三层效率写成可计算的模型[cite:3]：

- **定义**（Eq. 1）：系统 s=(m,h)，任务 x 以验证器分数 q∈[0,1] 诱导二值
  接受 a；交付价值 W(s)=Σ w(x)·a(x;s)；资源效率 η_k = W / Σ(c_k(x;s) +
  c_k^sh(s))。**η_k 是总量之比而非逐任务比率的均值：被拒运行对分子贡献零、
  对分母贡献全成本——「fail cheaply 永远看起来不高效」**。
- **Harness 增益与跨模型交互**（Eq. 2）：G_k(h1|h0;m) = η_k(m,h1)/η_k(m,h0)；
  I_k 度量增益在更强/外部模型上放大还是缩小。
- **上下文账单分解**（Eq. 5，全部 token 层机制的靶点图）：
  L_j = S + D_j + H_j + u_j，Σ L_j ≈ N(S + D̄ + ū) + g·N(N−1)/2——静态前缀
  付 N 次、历史随 N **二次方**增长。各机制各打一项：Tool Search 缩 D_j、
  PTC 与动作批减 N 和 g、压缩与紧凑感知限 g、窗口冻结保 κ_j。
- **注意力层**（Eq. 6-7）：A = Σ(A_read + A_write) + A_recap（排除被动等待）；
  γ 为 on-task 份额、Y 为 on-task 回报、E = γY；协调者增益
  G_att = (γ1/γ0)×(Y1/Y0) ≤ (1/γ0)·(Y1/Y0)——类 Amdahl 上界。
- **跨层传导**（Eq. 9-11）：E = γ·η_tok·ρ_task（ρ_task = 每个 on-task 人类
  分钟 Sustained 的加权 token）；token 层省出的注意力分钟投入能力创建，
  Λ_c>1 跨任务流复利、Λ_c<1 拖累。
- **质量门**（Eq. 12-13）：放弃「难而低效」任务会人为抬高 W/C——故每个优化
  必须满足 Q(m,h) ≥ Q(m,h0) − ε，ε=0.05 **执行前固定**，用 95% 配对
  task-bootstrap 区间下界检验；无预注册 margin 的比较只报区间、不下正式
  优化结论。
- **跨层权衡表**（Table 16）：少验证 → τ 降但返工（A_task 升、Y 降），须把
  一次通过率与干预次数同 token 节省并排报告；委派到任务会话 → 协调者上下文
  降但总 L_j 升（每会话静态前缀），须报告**全部会话**的 token 而非只报
  协调者；worker 路由到 Flash → C_cost 降但紧耦合任务可能掉质量，须报费率
  表 + C_cost vs all-M4 + ΔQ；少问用户 → γ 升但意图漂移（Y 降），Eq. 7 两
  因子必须一起读；建能力 → 后续成本降但前期 B+M、少用则 Λ<1，须报每能力
  Λ_c 与 n*_c。
- **双速迭代**（Figure 25、§6.1）：内环 = 轻量 TUI build（共享核心运行时）
  + 小规模人工评审的高价值诊断切片（暴露通用 prompt/工具契约/上下文/运行时
  缺陷，而非基准特异怪癖），容器内快速迭代；机制收敛后才 promote 到完整
  基准与不相交 held-out 集，配冻结验证器；**验证器校准重放归档轨迹检查判定
  变化，新验证器版本发布到任务库、旧结果永不覆盖**；PTC 开启时验证器检查
  run_code 内实际执行的工具操作而非只看顶层工具名。
- **公开基准**（Table 12，M4 checkpoint、max effort）[cite:3]：DeepSWE
  68.14（113×4）、ProgramBench 74.81（200×1）、Terminal-Bench 2.1 92.13
  （89×5）、Terminal-Bench 4.0 CPU 35.98（63×3）、Terminal-Bench-Science
  0.1 15.24（70×3）、BrowseComp 87.44（1266×1）、DRACO 69.36（100×1）、
  GDPval 88.33（220×1）、APEX-Agents 48.33（480×1）、AutomationBench 46.17
  （600×1）、OSWorld 2.1 69.21（108×2）、WebArena Verified hard subset
  82.86（210×1）。

### 3.25 模型配对策略（第二轮补充）

报告 §4.4 给出多模型分工的实测依据[cite:3]：

- **Token 分布**：worker 消耗约 90% 总 token 做有界探索与执行，协调者只占
  ~10%，但治理隐式约束识别、无歧义任务分解、按验收标准验证交付物、状态
  报告——这些跨任务判断不能再委派，直接依赖协调者模型能力。
- **协调者选择敏感性**（59 任务产品套件、三维行为 rubric、68/69 场配对
  评估）：固定 DeepSeek-V4.1-Flash-1017 High 为 worker，M4 Medium 总分领先
  （73.2 vs 69.6 vs 65.1）且三个维度全胜（需求解读 75.3/71.7/67.9、委派与
  验证 75.6/70.8/64.3、状态报告 68.4/66.1/62.6）；固定 M3.1-Flash High 为
  worker 复现同一不对称（M4 High/Medium 领先 +7.6~+7.8 分），M4 Medium 以
  更低成本在各维度追踪 M4 High（差 ≤2.3pt）。
- **配对成本**（111 任务 × 4 轮，Table 10）：M4 Medium + DS-Flash = 0.23×
  （CNY 2.97/任务，Q 0.681）、M4 High + DS-Flash = 0.28×（3.63，0.688）、
  M4 Medium + M3.1-Flash = 0.37×（4.73，0.676）、M4 High + M3.1-Flash =
  0.45×（5.73，0.689），对比全 M4 = 1.00×（12.87，0.700）——**成本降
  55%–77%，质量 0.676–0.689 vs 0.700（报告如实注明点估计不构成等价证明）**。
- **角色反转更糟**：DS-Flash 当协调者 + M4 High 当执行者 → 94%+ token 留在
  M4 High，成本反超全 M4（1.08×），质量降（0.654）且行为 rubric 降（68.0）。
  **强模型必须在协调位，而不是执行位**。
- **两种运行制式**：多任务/可委派工作流 → M4+Flash 配对处理常规探索与有界
  子任务；紧耦合、歧义大或单线程长程工作 → M4 solo 避免协调间接层、保留
  完整前沿上限。无需脆弱的「按任务选模型」矩阵。

## 4. apiarist 现状对照

apiarist 侧证据来自本仓代码核对（2026-12-09）。

| 能力域 | mcode | apiarist 现状 | 差距判定 |
| --- | --- | --- | --- |
| 执行环 | Session/Turn 分离，PiTurnRunner 驱动推理↔工具循环，每轮独立事件桥/取消信号/历史游标 | `run_turn` 唯一实现（`crates/apiarist-core/src/agent/turn.rs`），主会话与 worker 经 `TurnPolicy`/`TurnSampling`/`TurnRequest` 参数化（ADR 0020） | 同构，apiarist 已有裁定 |
| 工具批 | 只读工具程序内并行，写类串行 | `run_tool_batch` 顺序执行（`agent/tools.rs:64,81`） | **apiarist 可并行未并行** |
| 工具装配 | Turn 级能力租约 + 同步临界区快照 + generation registry 延迟回收 | 每轮从内存快照 clone（`turn.rs:88-90`），MCP 手动 reload 刷新（`mcp/registry/lifecycle.rs:33`），无租约计数/状态机 | 快照已有，**租约与热更新竞态防护缺失** |
| MCP 披露 | 27.5k/64 双阈值延迟披露 + BM25 tool_search + ≤2k 目录 + 前缀窗口冻结 | 全量 schema 注入，仅「工具数 > 20」提示不截断（`mcp/registry/query.rs:27-49`） | **明显差距** |
| 上下文预算 | R/S 常数 + L/T 公式 + 三级治理 + POST_ADMISSION_FAILED 显式失败 | `context_guard` 有占用度量与触发线（`endpoint/context_guard/mod.rs:58-117`），超窗两段降级 ≤2 次重发后交回服务端错误（`endpoint/overflow.rs:25-110`），压缩失败不阻断本轮（`mod.rs:179`） | 度量/压缩已有，**预算公式化与显式准入失败语义缺失** |
| 工具输出治理 | 超大输出落盘 artifact + 可恢复引用，原文可回读 | `MAX_OUTPUT = 24000` 字符硬截断（`tools/outcome.rs:4,60-61`），**截断即永久丢失**；超窗降级只裁内存副本 | **明显差距** |
| 历史持久化 | 权威历史五步提交：写→回读→committedRevision→投影门→Ack | `messages` 表权威 + 流式帧分离（`round.rs:74-88`）+ 分散的「写入后读不回」自检（`state/projects_crud.rs:23,39` 等）+ 审计 hash 链（`audit/chain.rs:43`） | 回读自检已有但未统一，**无提交版本号** |
| 审批防护 | 审批绑定 sessionId+turnId+toolCallId，openToolResultTail 相位+lease 校验拦僵尸回调 | `APPROVAL_TIMEOUT_SECS = 300`（`permission/ask.rs:17`），reply 按 requestId remove 防迟到（:174-179），超时不冒充拒绝（:130-132） | 等效防护已有，**覆盖面窄于 mcode（无 context-reset 围栏）** |
| Provider 韧性 | 统一重试预算 + Retry-After/reset 头 + 流恢复 + 内容级循环检测 + 压缩候选阶梯 | **provider 层无自动重试**、不 honoring Retry-After（429 仅翻译文案，`provider/sse.rs:136`）；`LoopWatch` 连 3 轮相同 tool_calls 判停（`agent/liveness.rs:56-75`）；流中断补悬空结果后退出（`turn.rs:168-190`） | **最大差距** |
| 编排回传 | wake 投递带 idempotencyKey + receipt 绑定确认，未确认指数退避重试，事件 dedupe_key 落库崩溃后分页重放 | worker `TaskResult` + 落盘证据（`worker/impl_backend.rs:54-79`），下游读上游 claim（`worker/prompts.rs:39-54`），**无消费确认** | **明显差距** |
| 协调者模式 | Bunny：SQLite 工作态账本 + 槽位释放 + 轮次边界报告合并 + 水位补投 + 4k 报告截断 | 编排底座 500ms tick + 租约阶梯 + 进度预算 + 事务性事件追加 + outbox + epoch 重试 | 同构不同细节，**账本/合并/水位语义可对照吸收** |
| CLI 结构化输出 | exec：stdout/stderr 严格分离、stream-json NDJSON（schemaVersion/sequence）、--output-schema 校验（STRUCTURED_OUTPUT_INVALID）、退出码表 | `apiarist-cli chat` 需常驻内核，stdout/stderr 有分流（`main.rs:40-42`），**无结构化输出与 schema 校验**，rpc 裸透传（`args/command.rs:110`） | **明显差距** |
| 前缀缓存 | 布局不变量 + 窗口冻结 + 技能目录预算 | 工具 schema 走 API tools 字段、system prompt 短（`context.rs:96-105`），基础好但无冻结/布局约定 | 低成本可立 invariant |
| Hooks | 11 事件、可门控链、fail-open + 并发上限 + 事件预算 | 无（插件体系在规划：视图贡献点/写意图） | 未来插件设计时吸收 |
| 沙箱/删除 | OS 沙箱（仅 macOS 接线、默认关）+ mavis-trash 回收站护栏 | 覆写前快照到回收区、资产删除入项目回收区、检查工具独立受限执行类别 | 方向一致，**shell 级 rm 护栏可吸收** |
| 编辑/检索工具面 | 专用编辑内核（精确+受控模糊+三重护栏+重读引导）与带内置过滤的 grep/glob | 仅 read_file/write_file/list_dir/run_script/web_*/编排工具，**无专用编辑与检索工具**（`tools/mod.rs:114-178,224-239`） | **结构性差距（本轮最高优先）** |
| 截断恢复 | 结构化 continuation_hint + bash 全文落盘 + 防副作用重跑文案 | 24K 硬截断、无恢复引导（`tools/outcome.rs`） | **明显差距**（与 A3 同设计） |
| 凭据管理 | 租约代理：短时效 token + generation 栅栏，refresh token 只留 host | 授权记忆/会话级联撤销、write-intent 单写者，无租约协议 | 设计对照（C6） |
| 插件契约 | 公开 JSON Schema + 确定性 validator + test-vectors 契约回归 | 插件体系在规划（ADR 0011/0015 范畴） | 设计期吸收（C8） |
| 性能门禁 | performance-ci：时长/CPU/RSS 回归预算 + 4/5 对判定 + 50 客户端场景响应性 gate | 五条正确性门禁（test/fmt/clippy/行数/unwrap） | 可增第六条（B7） |
| 发布工程 | 机器可读清单 + 逐文件内容扫描 + Gitleaks 三扫 + 发布授权记录 | 未开源、无发布审计记录 | 纪律储备（C8） |

## 5. 吸收建议

按「成本 / 收益 / 是否触碰既有裁定」分四波。凡涉及 ADR 0020（执行环）、
ADR 0010（MCP）、ADR 0019（worktree）语义的项，落地前需补 ADR 或修订登记。

### 波次 1：韧性、信息保全与工具面补齐（无新依赖，改 apiarist-core 局部）

| # | 吸收项 | mcode 依据 | apiarist 落点 | 说明 |
| --- | --- | --- | --- | --- |
| A1 | Provider 重试预算 + Retry-After/reset 头 | §3.9 `llm-retry*.ts` | `provider/client.rs` 请求层包重试循环 | 内网端点可能不回标准头，解析要宽容（秒/HTTP-date/ms 三格式 + 默认预算）；仅重试「无副作用阶段」 |
| A2 | 流中断恢复（partial stream reset + replay） | §3.9 `llm-retry.ts:17,60-73` | `turn.rs:168-190` 中断分支 | apiarist 现状补悬空结果后退出；先做「已收内容保留 + 整轮显式报中断」，replay 语义二期 |
| A3 | 工具输出落盘归档替代硬截断 | §3.1 history 级 | `tools/outcome.rs` MAX_OUTPUT 分支 | 超限输出写会话临时目录/项目回收区，上下文替换为「路径 + 首尾预览 + 字节数」；`read_file` 天然可回读；需配套会话删除时的归档清理策略 |
| A4 | 循环检测增强（内容级复读窗口） | §3.9 `llm-reply-loop-guard.ts:24-38` | `agent/liveness.rs` | 在「连 3 轮相同 tool_calls」之外增加 reasoning/text 复读判定（窗口/ distinct 阈值可先抄 256/16 再按本地模型调） |
| A5 | 只读工具批内并行 | §3.5 PTC 调度声明 | `agent/tools.rs:64,81` | 给工具定义标注只读性，相邻只读调用（read_file/search 类）JoinSet 并发，写类保持顺序；这是 PTC 的 lite 版，直接省 wall-clock |
| A6 | 专用 edit_file 工具（编辑内核护栏） | §3.15 | `tools/fs/` 新工具 | apiarist 现无编辑工具，模型改代码靠 write_file 整文件重写或 shell 编辑（AGENTS.md「批量文本转换脚本」教训即此类风险）；吸收组合拳：精确匹配优先 + 受控模糊回退（NFKC 归一 + 原文 span 映射）、唯一性校验（报错附前 3 处行号）、保真守卫、膨胀守卫、not-found 附重读引导 |
| A7 | 专用 grep/glob 检索工具 + 反模式描述 | §3.17 | `tools/` 新工具 + 描述 | apiarist 模型现经 run_script 走 shell grep，绕开过滤、吃满上下文；mcode grep 工具内置过滤且描述明令「NEVER invoke grep/rg via bash」；检索截断走 A8 协议 |
| A8 | 结构化截断恢复协议 | §3.16 | 与 A3 同设计 | continuation_hint（tool/preserve_args/instruction/next_offset/offset_unit）+ head_tail 首 45% 尾 55% + UTF-8 安全 + 「勿盲目重跑副作用命令」文案；A3 的落盘句柄正是其 next_offset/path 的载体 |

### 波次 2：上下文效率与工程规范（中成本，需测试基线护体）

| # | 吸收项 | mcode 依据 | apiarist 落点 | 说明 |
| --- | --- | --- | --- | --- |
| B1 | MCP 延迟披露（Tool Search） | §3.4 | `mcp/registry` + 工具装配 | 双阈值（估算 tokens + 工具数）整池延迟；客户端 `tool_search` + `mcp_invoke` 两工具走同一权限门；恒载 ≤2k 目录。本地小模型检索能力弱：目录需含中文名/描述，BM25 可先退化为关键词打分避免新依赖。**触碰 ADR 0010 语义，需登记** |
| B2 | 前缀布局不变量 + 窗口冻结 | §3.6 | 请求装配层 + 工具列表变更通道 | 「会话可变字段永不在不可变前缀之前」写成约定；工具集变更只在压缩窗口边界生效，窗口内以尾部通知呈现。对 vLLM automatic prefix caching 同样受益 |
| B3 | 显式准入失败语义 | §3.1 post_admission | `endpoint/overflow.rs`、`context_guard/mod.rs:179` | 复核「压缩失败不阻断本轮」是否会静默超限发送；对齐为「替换后全量重测，不过则显式错误 + 尺寸诊断」 |
| B4 | 压缩候选阶梯 | §3.9 checkpoint-provider | `endpoint/command/compact.rs` | 压缩模型输出被 max_tokens 截断时自动降级到更小候选重试，而非交付半份摘要 |
| B5 | apiarist-cli 结构化输出 | §3.12 exec 面 | `apiarist-cli` | stdout（结构化结果）/stderr（日志）分离已有基础；增 `--output-format json|stream-json` 与 `--output-schema` 校验（需引入 JSON Schema 依赖，按 AGENTS.md 在交付说明登记 crate/版本/用途）；使 apiarist-cli 可进 CI 与脚本 |
| B6 | 工具描述工程规范 | §3.17 | `tools/mod.rs` 描述审查 | 参数名内嵌单位（timeout_ms）、未知键拒绝而非静默默认、反模式引导、截断续读协议预声明；建描述契约测试（mcode 用契约测试强制云/端描述一致） |
| B7 | 性能门禁 | §3.22 | `scripts/` 第六门禁 | 抄 performance-ci 回归预算：时长 >25% 且 >1s、CPU >20% 且 >0.5 core-秒、峰值 RSS >20% 且 >32MiB、5 对中 ≥4 对超预算判 REGRESSION、噪声限极差 > 中位数 30%；与现有五条正确性门禁并列 |

### 波次 3：状态一致性（中成本，加固既有原则）

| # | 吸收项 | mcode 依据 | apiarist 落点 | 说明 |
| --- | --- | --- | --- | --- |
| C1 | 能力租约（generation + 引用计数 + 状态机） | §3.3 | `mcp/registry`、`agent-runtime` 对应层 | reload/热更新不杀在用连接；注册表状态机 new→initializing→ready→failed；「本轮所见即本轮所用」 |
| C2 | 历史提交版本号 + 统一回读 | §3.2 | `state` 层 messages 写入路径 | 把分散的「写入后读不回」自检收敛为公共 helper；messages 增 per-session 单调 revision，视图按 revision 增量同步（强化「内核唯一权威、视图仅投影」） |
| C3 | 轮次围栏扩面 | §3.2 | `permission/ask`、worker cancel 路径 | 对照 openToolResultTail 语义：审批回调到达时校验轮次相位与租约同一性，失效轮次直接 block；作为 checklist 复查现有路径 |
| C4 | worker 产出消费确认 | §3.8 wake receipt | 编排事件表 + `worker/impl_backend.rs` | 完成事件带 idempotencyKey，主会话侧 receipt 绑定才算已消费；未消费指数退避重投；事件落库带 dedupe key，崩溃后分页重放。消除「worker 结果没人看过」歧义 |
| C5 | 轮次边界报告合并 + 水位补投 | §3.8 | 编排调度器（500ms tick 层） | 轮中到达的 worker 完成合并到轮末一次投递；投递水位落盘，重启补投一次、中断轮报一次失败不静默重跑 |
| C6 | 凭据租约代理设计对照 | §3.19 | 插件/授权体系设计 | apiarist「插件不得直接获得写句柄」需要具体机制承载：短时效租约 + generation 栅栏 + 长效凭据只留宿主 + capability 文件 0600 + unix socket + unauthorized 即失效；可直接用于 apiarist write-intent/授权记忆的撤销语义 |
| C7 | 远程 MCP OAuth 纪律 | §3.19 | `mcp/`（扩展 http/sse 时） | PKCE S256 强制、客户端注册三级降级（预注册→CIMD→DCR）、环回回调、token 0600 存储、--no-browser paste-back（SSH 场景） |
| C8 | 插件契约工程纪律 | §3.20、§3.22 | 插件体系落地 | 公开 JSON Schema + 确定性 validator + test-vectors 契约回归数据 + 外部作者与内置插件同一校验路径；发布审计纪律（机器可读清单 + 内容扫描 + 发布授权记录）为未来开源预留 |

### 波次 4：方向项（需 ADR 裁定，暂不实施）

| # | 吸收项 | 判断 |
| --- | --- | --- |
| D1 | PTC / run_code 程序化调用 | 收益实测显著（tokens −23%~−44%）但依赖强代码生成模型 + QuickJS/WASM 运行时（Rust 侧需 quick-js/deno_core，依赖面大）；apiarist 主力是内网本地小模型（输入 ≤256k/输出 ≤32k 派发约束），写对 JS 编排程序门槛高，且 mcode 自证 GDPval 上有质量权衡。建议：以 A5（只读并行）+ B1（延迟披露）先拿大头；若未来接入强模型端点，再把 run_code 做成端点级能力开关（TurnPolicy 字段）评估 |
| D2 | Bunny 式工作态账本 | 「correction/constraint/open_question/context_gap 四 kind + 失效条件/取代链接/关闭原因 + ≤500 tokens 活跃约束注入派发」与 apiarist 编排的「pipeline 上游注入」同构，是自然延伸；但新增状态表需走 schema 迁移纪律（备份 + 单事务），建议随下一次编排波次立项 |
| D3 | /btw 旁路提问、/rewind 会话+文件同步回滚、/fork | rewind 的地基（覆写前回收区快照）apiarist 已有，补「会话回滚 + 文件还原」编排即可先行；btw/fork 依赖「已提交边界」语义，与 C2 的 revision 机制耦合，宜在 C2 落地后评估；fork 与 ADR 0019 worktree 能力同向，mcode 的 fork 也带 worktree 端口，可互相印证 |
| D4 | Hooks 生命周期（11 事件面） | 插件体系（ADR 0015/0011 范畴）设计时吸收事件面与「fail-open + 并发上限 + 事件预算」组合；注意与权限门 fail-closed 的语义分工 |
| D5 | 效率基准方法学 | apiarist 门禁目前只有正确性维度（test/fmt/clippy/行数/unwrap）。建议建最小 harness 回归：固定任务集 + 每任务 tokens/请求数/轮数台账 + 非劣性质量门（预注册 margin + 配对 bootstrap），否则后续所有吸收的收益都无法证伪。形式化细节见 §3.24：Eq. 5 上下文账单逐项治理映射（每个机制打哪一项）、Eq. 13 质量门、Table 16 跨层权衡的配对指标表、Eq. 16-17 能力持有成本阈值；「上下文税」盘点法可直接借用 `context-tax-audit` 技能落地 |
| D6 | MCode Stack 技能改编 | MIT 许可允许直接改编：优先 `context-tax-audit`、`subagent-split-check`、`long-session-check`、`independent-review`、`evidence-first-review` 五个，转成 apiarist skill 或 AGENTS.md 规则（符合「Skill 是模型能力利用的根」惯例）；纯文本资产，成本最低 |
| D7 | OS 沙箱与 trash 护栏 | mcode 开源版沙箱仅接线 macOS 且默认关闭，只能作远期研究（fork 选型与平台矩阵有参考价值）；trash 护栏可低成本吸收：apiarist 命令执行工具描述引导 + 受保护目录祖先拒绝 |
| D8 | Mini Apps 双表面打包 | §3.23 | 插件 UI（WebView 沙箱）规划 | 一个能力包 = 人机双表面（人看 UI、agent 经 API/浏览器工具操作同一持久状态）+ 技能 + MCP 工具 + hostConnectorPolicy（deny-all|allowlist）；supervisor 的 generation 生命周期（cold/quarantined/cutover）与 controlled-tab「按轮租约」模型值得对照；持有成本公式（Eq. 16-17）是插件目录预算的裁定依据 |
| D9 | 模型配对策略 | §3.25 | 编排端点分配 | 强模型在协调位（~10% token）+ 快模型在 worker 位（~90% token），实测成本 0.23×–0.45×、质量 0.676–0.689 vs 0.700；角色反转更糟（1.08×、质量降）——apiarist 编排「主会话 vs worker」的端点分配应照此裁定，属产品级 ADR |
| D10 | 双速迭代 + 验证器校准 | §3.24 | 门禁与编排 LLM 核对 | 内环轻量 build + 人工评审诊断切片快速迭代，收敛机制 promote 到全量 + held-out 集 + 冻结验证器；验证器更新重放归档轨迹、旧判定永不覆盖——对 apiarist 的 LLM 核对（窗口合并核对、确定性降级）与回归体系直接可用 |

## 6. 不吸收项与避坑登记

1. **云端智能审批（auto 模式 consult cloud gateway）**：与 apiarist 本地优先/
   内网原则冲突。只参考其本地三模式（Ask/Auto/Full 的语义划分）。
2. **QuickJS PTC 本体**：见 D1，短期不引入 WASM 运行时依赖。
3. **store/load 的持久性文案**：mcode 工具描述称「Stored values last until the
   app restarts」，实现注释明确「目录随运行时退出删除，不跨重启存活」
   （`store.ts:26-34`）。若未来吸收，以源码语义为准并在 apiarist 侧文案写实。
4. **「冲突文件自动跳过」**：/rewind 的该判定计算不在开源仓（桌面端适配层），
   无可取证实现，不可照抄。
5. **沙箱成熟度**：开源仓 Linux 沙箱代码存在但未注册后端、默认全关，不能
   当作已落地参考；apiarist 检查工具的受限执行类别维持现状。
6. **computer-use 驱动与 Chrome 扩展本体**：均不在开源仓（开源侧
   computer-use 为空壳 + fail-closed 门禁 + 截图压缩 + 技能操作纪律）；
   浏览器相关吸收仅限 Browser Core 的传输抽象、controlled-tab 租约、ref
   重绑纪律与紧凑观测预算（§3.18）。
7. **市场服务端**：`validate_marketplace.py` / `publish_marketplace.py` 不在
   开源仓，只能参考客户端边界与 manifest 契约（§3.20）。
8. **SDK 交互式审批回调**：mcode SDK 的权限仅为策略枚举（smart/full/off），
   无交互式审批回调——apiarist 的审批交互是核心通道（300s 排序约束），将来若做
   apiarist SDK 不可照抄此点，应参考其 ACP 的 `session/requestPermission` 回调
   形态（§3.21）。

## 7. 第三方声称与源码核验差异

腾讯云拆解文[cite:5]方向基本准确，以下细节以源码为准修正：

| 声称 | 源码核验 |
| --- | --- |
| 压缩触发 T = min(L, max(1, C − min(2R, floor(C/4)))) | 实际 `outputReserve = min(O, floor(C/4))`，触发 = floor((C − outputReserve) × 0.95) 再与 L 取小（`provider-budget.ts:50-54`）；无 2R 项、有 95% 系数 |
| 存在 `ToolResultArchiver` 类与「归档句柄回读工具」 | 全仓无此类名；实际是 `McpToolResultHistoryExternalizer`（逐结果保险丝）+ checkpoint `toolOutputs` 落盘两处机制，回读靠普通文件工具 |
| 轮次围栏校验 sessionId/turnId/leaseId 拦审批僵尸回调 | `released-turn-fence.ts` 只校验 sessionId/turnId 且针对强制释放轮次；leaseId 校验在 `accepted-lease.ts`，相位校验在 `turn-control.ts`——机制存在但分布不同 |
| MCP 延迟披露阈值 15% | 15% 是默认 `thresholdPct`，但当前默认另有 27.5k 固定预算取小生效；128k 窗口下 0.15×C=19.2k 先触发（报告 Figure 9 口径） |
| store/load 值持久保存 | 会话级 append-only，不跨重启（`store.ts:26-34`） |
| 子代理产出「主任务终态提交后才确认消费」指向 pending-settlement-recovery | 该文件实为 Turn 终态写入失败的租约恢复；真实机制在 `closed-task-background.service.ts`（wake receipt + dedupe 重放），确认粒度是「wake Turn 被 ingress 接受」 |
| 会话按 JSONL 文件存储 | 实际为 SQLite `record_json` 整记录 + 列化索引（`migration-0006`） |
| README 称插件可定义子代理（「Plugin-defined subagents」） | Plugin V1 schema（`additionalProperties: false`）无 agents/subagents 字段；hooks 仅统计 `type=command` 且同步 handler、单包 ≤64 个 | 以 V1 schema 为准，README 表述超出 V1 实现 |
| 报告称 computer-use 有「action batches + semantic change feedback」实现 | 开源仓 computer-use 为空壳（`COMPUTER_USE_TOOL_NAMES = []`），实现在闭源 Electron 端；开源侧只有技能纪律版（「Consecutive actions do not need intermediate screenshots」） | 驱动实现不可参考，只可参考纪律与 fail-closed 门禁 |
| 报告 §5.1 称 Mini App 可捆绑「subagent definitions」 | 开源仓 miniapp manifest 校验只见 route/nodeEntry/mcpEndpoints/hostConnectorPolicy 三件套，未见 subagents 字段 | 以开源仓实现为准；捆绑能力按 skills + MCP tools 理解 |

## 8. 结论

mcode 的核心贡献是把「harness 工程」从经验谈变成了可测量的学科：每个机制
带常数、带阈值、带对照实验、带非劣性门，甚至对自己不利的数据（PTC 在 GDPval
上的质量权衡、延迟披露的请求数开销、K=1 时协调者的纯开销、模型配对点估计
不构成等价证明、不报告未测量的 Λ_c）都如实登记。两轮取证共覆盖 25 个机制面、
33 项吸收点。

对 apiarist 而言，第二轮扩展修正了一个隐含假设：差距最大的不是上下文治理，而是
**工具面本身**——apiarist 没有专用 edit_file 与 grep/glob，模型改代码靠整文件
重写或 shell 转换，而 mcode 把编辑内核做成了带唯一性校验、保真守卫、膨胀
守卫与重读引导的独立工程（93 任务通过率 0.925→0.978），把截断做成带
continuation_hint 的结构化协议（检索准确率 0.706→0.754）。这是波次 1 的
第一优先级。

其余价值排序：韧性套件与上下文治理（波次 1/2）> 状态一致性与安全机制加固
（波次 3）> 多智能体协调、模型配对与杠杆层（波次 4）。apiarist 已有的裁定
（run_turn 统一执行环、内核唯一权威、审批 300s 排序、worktree 隔离、回收区
快照）与 mcode 的多数机制同向，吸收过程主要是「补细节、加显式失败语义、把
分散自检收敛为统一机制」，不存在方向性冲突。建议下一步从波次 1 立项
（A1–A8 均不动 RPC 方法名与 JSON 字段），并以 D5/D10 的效率台账作为后续
所有吸收项的收益度量基础。

## Sources

- [cite:1] MiniMax-AI/minimax-code — GitHub 仓库 — https://github.com/MiniMax-AI/minimax-code
- [cite:2] MiniMax Code 开源状态文档 open-source-status.md — https://github.com/MiniMax-AI/minimax-code/blob/main/docs/open-source-status.md
- [cite:3] MiniMax Code Technical Report: Harness Engineering for Agent Efficiency (PDF) — https://github.com/MiniMax-AI/minimax-code/blob/main/docs/MiniMax_Code_Technical_Report.pdf
- [cite:4] MiniMax Agent 官方文档 · 能力总览 — https://agent.minimaxi.com/docs/cli/features
- [cite:5] 腾讯云开发者社区 · 开源 Coding Agent 运行时架构拆解与工程实战笔记：以 MiniMax Code（mcode）为例 — https://cloud.tencent.com/developer/article/2797831
- [cite:6] MiniMax M3 官方博客（MiniMax Code / Agent Team 更新） — https://www.minimaxi.com/blog/minimax-m3
- [cite:7] MarkTechPost · MiniMax Open-Sources MCode Stack: 15 Agent Skills Its Coding Team Uses Daily — https://www.marktechpost.com/2026/10/28/minimax-open-sources-mcode-stack-agent-skills/
- [cite:8] MiniMax-AI/mcode-stack — GitHub 仓库 — https://github.com/MiniMax-AI/mcode-stack
- [cite:9] mcpchannel.ai · minimax-code（社区星标/fork 数据，2026-11-11） — https://mcpchannel.ai/discover/721463c9-c986-4ac3-bb6d-671de448598f
- [cite:10] AI Wiki · MiniMax Code（开源导入时间线交叉验证） — https://aiwiki.ai/wiki/minimax_code/edit