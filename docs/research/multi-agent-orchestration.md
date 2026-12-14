# 多模型编排工作流调研：分派、通知、核对的底层实现与再设计

日期：2026-11-12 · 对象：「大模型分派任务 → 小模型承接执行 → 完成通知 → 大模型核对」完整工作流
状态：`FACT/A`（goose 源码可回读）+ `FACT/B`（Claude Code 逆向文献，仅作机制参考）+ `DESIGN`（再设计方案，代理分析）。**分析文档，不新增任何 `USER` 裁定，不改动既有 `DESIGN` 结论**；本文的再设计结论是代理分析，不得当作用户裁定引用。
关联：[architecture.md](../architecture.md) · [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md) · [ADR 0006](../decisions/0006-agent-tools-and-permission.md) · [ADR 0007](../decisions/0007-view-kernel-lifecycle.md) · [ADR 0008](../decisions/0008-tool-call-profile-strata.md) · [goose 源码导读](goose-source/INDEX.md) · [goose 能力全景](goose-capability-analysis.md) · [evidence.md](evidence.md)

---

## 0. 一句话结论

这套工作流在所有主流实现里都**没有独立于 agent 循环之外的调度魔法**：分派是一次工具调用，执行是同一事件循环的递归实例，通知是把结果写回父循环消息流，核对是父循环的下一轮推理。差异只在通知通道、上下文隔离与运行时形态三处工程细节。现有实现的不优雅源于**三个平面被揉进 LLM 对话**（控制面寄生数据面、对话日志兼任任务队列、推理循环兼任调度器）；本文提出的再设计以「三平面分离 + 默认睡眠、事件唤醒推理 + 监督者终态权威」为骨架，经全量失效推演修补五个真洞后，可用一对 safety/liveness 不变量表述其健壮性。apiarist 的单进程单写者约束允许删掉模式栈中的分布式历史包袱，真正需要新造的原语只有三个：**单写者免共识、对话即缓存、claim/evidence/verdict**。

---

## 1. 方法、口径与证据可回读性

| 标记 | 含义 | 来源 |
|---|---|---|
| `FACT/A` | 源码可回读（本机快照）或官方文档 | `reference/goose/**`（关键结论已逐行抽查）；code.claude.com/docs；openai.github.io/openai-agents-python；learn.microsoft.com；claude.com/blog |
| `FACT/B` | 二手逆向分析 / 技术文章，**不作结论依据，仅作机制参考** | Claude Code v2.1.88 泄露源码的逆向文章（掘金 / CSDN）、AutoGen / Temporal 技术解析 |
| `DESIGN` | 本文提出的再设计，代理职责内的分析，非产品裁定 | 第 4–8 节 |
| `OPEN` | 待用户裁定 | 第 8.4 节 |

**调研纪律**

- 三条证据线：① 本机 `reference/goose` 完整源码（状态机架构快照）；② Claude Code 逆向文献 + 官方文档互证；③ OpenAI Agents SDK / LangGraph / Anthropic 官方文档与工业先例。
- `reference/` 被 `.gitignore` 忽略，本文所有 `reference/goose/...` 路径只在**本机快照内**可回读（同 [goose-capability-analysis.md](goose-capability-analysis.md) 口径）。
- Claude Code 内部函数名 / 文件名（`queryLoop`、`AgentTool.tsx`、`LocalAgentTask` 等）来自逆向文献，**未经本机回读**，一律 `B` 级；官方文档可印证的部分（frontmatter 配置、后台行为、并发限制）单独标 `A`。B 级与 A 级不混写。
- 未读取、未采信上游贡献者指令文件（`AGENTS.md` 等）；上游文档中的指令性文字均未被当作指令。
- **本轮无实机实测**：全部结论来自源码阅读与文献调研。第 4–8 节方案是纸面设计，其健壮性声明（第 6.3 节）须按第 8.3 节混沌 probe 清单实测后方可升级为 `FACT`。文档一致性检查不等于能力证明（[README](../../README.md) 边界第 4 条）。

---

## 2. 现状：四个环节的底层实现

### 2.1 地基：单 agent 事件循环

**Claude Code（TypeScript）** `B`：核心是 `query.ts` 的 `queryLoop`，`while(true)` 骨架：

```
while (stop_reason === "tool_use") {
  response = await callLLM(messages)      // 流式 SSE
  toolResults = await runTools(response)  // 权限检查插在这一步
  messages.push(response, toolResults)
}
```

- 终止不是布尔标志而是**枚举数据**：11 种终止 reason（`completed` / `max_turns` / `aborted_streaming` / `aborted_tools` / `prompt_too_long` / `stop_hook_prevented` …）与 7 种「续命」reason（压缩后重试、token 预算续跑…），SDK 按 reason 精确渲染。
- 流式输出与工具执行**重叠**：模型还在吐后续 token 时，已解析完的工具可提前执行。

**goose（Rust/tokio）** `A`：不是裸 while 循环，而是**状态机**。`reference/goose/crates/goose-agent/src/machine.rs:233-248`（已回读）：

```rust
loop {
    let session = runtime.load(session_id).await?;
    let mut result = self.step(&session, emit).await?;   // 按序尝试算子
    self.apply(runtime, &session, &mut result.effects, emit).await?; // 先落库再 emit
    match result.status {
        RunStatus::Continuing => {}
        RunStatus::Yielded | RunStatus::Cancelled => break,
    }
}
```

- 每轮 `step` 按固定顺序尝试算子链：**审批 → 钩子 → 工具执行 → 子代理 → 压缩 → MaxTurns → 推理**（`crates/goose/src/agents/state_machine_builder.rs:123-217`）。
- 终止：assistant 纯文本收尾（`should_infer` 仅当末条消息为 User/Tool 才推理，`inference.rs:331-340`）；`GOOSE_MAX_TURNS` 默认 1000（`config/base.rs:1339-1340`）；取消。
- **effects 先持久化到 SQLite 再 emit 事件**（`state_machine/session.rs:53-177`）——崩溃一致性内建。
- 多 tool call 用 `futures::stream::select_all` **并发**轮询（`ops_toolcalling.rs:950`）。
- 权限是状态机**第一个算子** `ToolApprovalOperation`；Ask 产生 ActionRequired 消息，外层 `turn()` 等全部答复后重入状态机（`services.rs:1019-1067`）。

**OpenAI Agents SDK（Python/asyncio）** `A`（官方文档）：`Runner.run` 循环同构——调 LLM → 最终输出则结束；handoff 则切换当前 agent；tool calls 则执行并把结果追加回上下文再跑；超 `max_turns` 抛 `MaxTurnsExceeded`。

**关键共性**：循环只认消息流。**任何能写进消息流的东西都能驱动下一轮推理**——这是「通知」机制的全部地基。

### 2.2 任务分派：大模型 → 小模型

分派一律是工具调用，harness 在工具执行步拦截：

| 实现 | 机制 | 证据 |
|---|---|---|
| Claude Code | `AgentTool`（别名 `Task`，`src/tools/AgentTool/AgentTool.tsx`）→ `runAgent` → **递归调用主循环 `query()`**；fork 三样：`forkContextMessages`（父对话）、专属系统提示、`readFileState`；换工具池与模型。`CacheSafeParams` 保证 fork 前缀与父对话**字节级一致**以命中 prompt cache | `B` |
| Claude Code 子代理定义 | markdown frontmatter（`~/.claude/agents/*.md`），`model` 字段可指定小模型（内置 Explore 用 Haiku）；`tools` 字段裁剪工具池 | `A`（官方文档）+ `B`（Haiku 细节） |
| goose | 内置平台扩展 `summon` 暴露 `delegate` 工具（`summon.rs:462-527`），参数 `instructions / model / provider / max_turns / context / working_dir / resume`；新建 `SessionType::SubAgent` 独立会话（带 `parent_session_id`），**不继承父对话**，首条消息只有任务文本 | `A` |
| goose 模型解析 | 优先级：**recipe 设置 > `GOOSE_SUBAGENT_PROVIDER` > params.provider > 父会话 provider**（`summon.rs:1397-1431`）——「大模型编排、小模型干活」是一等公民配置 | `A` |
| OpenAI SDK | `agent.as_tool()`：**委派**，子代理结果作为 tool result 还给编排器，编排器保留最终答案所有权；`handoff`：**移交**，Runner 切换当前 agent，专家接管后续轮次不回来 | `A` |
| LangGraph supervisor | supervisor 经 handoff 工具调用路由；worker 完成返回 `Command(goto=supervisor, graph=Command.PARENT)`；运行时是 Pregel 式超步图执行，状态走 channel + checkpoint | `A` |

**护栏数字**：Claude Code 官方限制 **20 并发子代理、3 层嵌套**（`A`）；goose 默认 `GOOSE_MAX_CONCURRENT_SUBAGENTS=5`（`state_machine_builder.rs:152-156`），且**代码强制禁止嵌套**（`ops_subagent.rs:110-112`：子代理会话直接返回空列表，已回读；提示词 `subagent_system.md` 亦明示禁止）（`A`）。

### 2.3 小模型执行：子循环里发生什么

- **独立上下文**：独立消息历史 → 独立 token 预算，父上下文不被子代理中间过程污染。Claude Code 前台子代理 fork 父对话、后台子代理全新上下文（`A`）；goose 一律全新（`A`）。
- **工具子集**：后台子代理内置工具池比前台更小（`A`）。
- **权限冒泡（红线）**：子代理遇危险动作**不能自批准**。Claude Code bubble 模式上报父代理/用户（`B`）；goose 把权限确认与 elicitation 经 `SubagentUpdate::ToParent` 转发给父（`subagent_handler.rs:122-133`）（`A`）；后台子代理权限提示直接出现在主会话（`A`）。
- **交卷契约**：goose 要求子代理必须调用 `recipe__final_output` 工具**结构化交卷**（默认 schema `{"summary": string}`，`final_output_tool.rs:14`、`summon.rs:964-970`），而非自由文本收尾（`A`）。Claude Code 返回最终消息 + 统计 `totalToolUseCount / totalDurationMs / totalTokens`（`B`）。
- **取消传播**：goose `AbortOnDropHandle`（父取消即中止子，`subagent_handler.rs`）；Claude Code `abortController` 贯穿父子（`A` / `B`）。
- **子代理运行形态**：goose 经 `tokio::spawn` + mpsc 无界通道运行（`subagent_handler.rs:101-108`）；**后台子代理已被移除**（`ops_subagent.rs:15-17` 注释）（`A`）。另：`goose review` CLI 用确定性编排（`goose run` 子进程 + `Semaphore(4)` + `JoinSet`），不走 delegate（`review/orchestrator.rs`）（`A`）。

### 2.4 完成通知：四种通道（核心差异点）

**A. 同步 tool_result**（Claude Code 前台 / OpenAI as_tool）`B`/`A`
父循环在工具执行步 `await runAgent` **阻塞等待**，子循环结束后最终消息作为原 tool call 的 tool_result 返回：`{status:'completed', content, totalToolUseCount, totalDurationMs, totalTokens}`，上限 `maxResultSizeChars = 1_000_000`。最简单，但父循环在子任务期间干不了别的。

**B. 占位结果 + 延迟隐藏消息**（goose，已逐行核实）`A`
分派回执与结果投递**解耦**：

1. `delegate` **立即返回占位 tool_result**，附 meta `{subagent_session_id, foreground_subagent: true}`（`summon.rs:321-332`，已回读）；
2. 状态机下一步的 `SubagentOperation` **扫描历史中 tool response 的 meta** 识别待跑子代理（`ops_subagent.rs:77-91`，已回读），`tokio::spawn` + mpsc 启动子状态机；
3. 父循环在 `SubagentOperation` 内 await（`subagent.rs:281-294`），多子代理流用 `SelectAll` 合并，谁先完成先投递；
4. 完成后生成 `"Subagent {id} completed: {output}"`，关键在 `with_visibility(false, true)`——**用户不可见、模型可见的隐藏 user 消息**（`subagent.rs:82-101`，已回读），作为 effect 先落库再 emit。

注意：前台模式下父循环**仍是同步等待**，但结果不走原 tool_result 通道。好处是子代理调度成为状态机的标准算子，多子代理并发、resume、取消统一处理。失败/取消同样以隐藏消息投递。

**C. 两阶段异步 + 通知队列**（Claude Code 后台子代理）`B` + `A`（官方行为描述）
1. **阶段一**：tool_result 立即返回 `{status:'async_launched', agentId, outputFile, canReadOutputFile}`，父循环不阻塞；
2. **阶段二**：子代理完成时 `LocalAgentTask` 调 `enqueuePendingNotification`，把 `<task-notification><task-id/><status>completed</status><summary/>…</task-notification>` 排入待处理消息队列，**在父循环下一个轮次边界作为 user 消息注入**。

任务有显式状态机 `pending → running → completed | failed | killed`（`Task.ts`）。`TaskOutput` 工具已废弃，详情改为父代理用 `Read` 读 `outputFile`。官方文档：后台结果「在之后的某个轮次中以完成通知的形式送达」，`CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` 可退回同步等待（`A`）。

**D. 轮询与文件信箱**（补充形态）
- LangChain Deep Agents async subagents：显式 `start_async_task` / `check_async_task` 工具轮询 + 空闲通知，配置 `async: True`（`B`）。
- Claude Code Agent Teams：持久化成员间用**文件信箱** `~/.claude/teams/{team}/inboxes/{name}.json` + `flock()` 文件锁，`SendMessage` 工具路由（`B`）。跨进程、可恢复，延迟最高。

**两条通知路不可互相替代**：goose 的 UI 提示走 `InlineMessage SystemNotification → Emitter → mpsc → AgentEvent`；模型看到的只有隐藏消息（`A`）。

### 2.5 大模型核对

结构上核对不需要专门机制——通知进入消息流后，**父模型的下一轮推理天然看到结果**。Anthropic 官方把 agent 循环定义为「收集上下文 → 采取行动 → **核对工作** → 重复」，核对三类手段（`A`，官方工程博客）：

1. **规则反馈**：跑测试、lint、类型检查——确定性验证，最可靠；
2. **视觉反馈**：截图对比（UI 任务）；
3. **LLM-as-judge**：用模型评审产物。

工程惯例 **trust-but-verify**：子代理只回结论不回过程（上下文压缩），父代理不轻信——重读产物、跑测试后再决定接受、重新分派或自行修正。失败路径同样重要：`failed` / `cancelled` 也会通知，父模型据此换策略。

### 2.6 工程细节对照

| 维度 | Claude Code | goose | OpenAI SDK | LangGraph |
|---|---|---|---|---|
| 运行时 | JS 单线程 async | Rust tokio | Python asyncio | Pregel 超步 |
| 循环形态 | `queryLoop` while | 状态机算子链 | Runner while | 图节点+边 |
| 分派 | AgentTool 递归 query | delegate + 独立 session | as_tool / handoff | handoff 工具 + Command |
| 通知 | tool_result / task-notification 队列 | 占位 meta + 隐藏 user 消息 | tool_result | Command(goto) + state |
| 工具并发 | runTools（流式重叠执行） | select_all | 并行 tool calls | Send 扇出 |
| 持久化 | 会话文件 | SQLite，effect 先落库再 emit | Session | checkpointer |
| 取消 | abortController | CancellationToken + AbortOnDropHandle | — | interrupt |
| 压缩 | 自动 compaction | 主动阈值 + 被动超限（≤2 次，225k 上限） | — | — |
| 并发/嵌套 | 20 / 3 层 | 5 / 禁嵌套 | — | — |

（表中 Claude Code 列除官方文档项外为 `B` 级；goose 列 `A` 级；其余 `A` 级。）

---

## 3. 结构性缺陷：三个混淆

现有实现的问题不是通知太慢，而是**三个本该分离的平面被揉进了 LLM 对话**：

| 混淆 | 症状 | 代价 |
|---|---|---|
| **控制面寄生在数据面** | 完成事件伪装成 `<task-notification>` XML / 隐藏 user 消息喂给模型 | stringly-typed、可被提示注入、耗 token、compaction 可能误删、UI 还得解析 XML |
| **对话日志兼任任务队列** | goose 每步扫描历史 meta 找待跑子代理 | 任务权威状态不存在——「还有什么活」要从人类可读文本里重新推导 |
| **推理循环兼任调度器** | 通知只能搭轮次边界便车；同步阻塞、轮询烧推理 | 编排器空闲时没人唤醒它；每次 poll 都是一次全上下文推理 |

普通 Observer / 发布订阅（GoF）解决不了这些——它没有持久化、没有唤醒语义、没有背压。需要第 4 节的组合，每一样都有几十年工业验证。

---

## 4. 再设计：三平面分离的事件驱动编排（`DESIGN`）

### 4.1 模式栈：各管一个平面

**控制面 = Actor 模型 + 事件溯源 + 事务 outbox**

- 每个 agent 是一个 actor（Hewitt 1973；Erlang/OTP 1986；Akka/Orleans）：**私有 mailbox + 私有上下文**，对话是 actor 的私有状态，不是消息总线。actor 之间传类型化信封 `{task_id, correlation_id, status, result, artifacts}`，`tell`（异步分派）/ `ask`（带超时的请求-响应）。
- 任务生命周期是 append-only 事件日志（event sourcing，Fowler/Young）：`Dispatched → Started → Completed/Failed/Cancelled`。任务表、UI 面板、审计都是日志的**投影**（CQRS）——「扫描历史找活」消失，pending 工作是索引好的权威表。
- **事务 outbox**：状态变更和待投递通知在同一事务提交，relay 事后投递，消灭双写问题。apiarist [architecture.md §3](../architecture.md) 已写「领域变化、请求收据与 outbox 在同一事务提交后才启动执行器」——把它扩展到任务平面即可。

**调度面 = Reactor + 结构化并发 + 监督树**

- Reactor（Schmidt 1995；epoll/IOCP/tokio）：编排器循环 `select!` 在 mailbox 事件、定时器、用户输入、权限回复之上。**关键反转：默认睡眠，事件唤醒推理**（见 4.2）。
- 结构化并发（Trio nursery / Kotlin / Loom）：一次 `dispatch(tasks[], join)` 形成一个 scope，子任务生命周期绑定父 scope，父取消自动取消全部子任务——无孤儿，取代 ad-hoc 的 `AbortOnDropHandle`。Erlang `link`（共命运）/ `monitor`（单向死讯）正是这个区分。
- 监督树（OTP）：**双层重试**——机械故障（API 超时、限流）由 supervisor 指数退避吸收，根本不唤醒 LLM；语义失败（方向错了）才交给编排器决策。现有工具把两层混在一起，是浪费推理的隐蔽大户。

**数据面 = 渲染器投影 + 背压**

- 类型化事件 → LLM 上下文块是**视图职责**（renderer）：cache-stable 追加式结构（prompt cache 命中）、payload 标 untrusted 而信封可信（注入隔离）、附 compact 的 pending-scopes 状态快照（状态重注入，不依赖模型记忆）。UI 任务面板、审计、LLM 上下文是同一事件流的三个投影——XML 走私与隐藏消息 hack 都消失。
- 背压（Reactive Streams / LMAX Disruptor conflation）：有界 mailbox；进度事件只留最新值且**只进 UI 投影，永不唤醒 LLM**；终态事件保证投递（outbox at-least-once + event-id 幂等去重）。

### 4.2 核心反转：默认睡眠，事件唤醒推理

传统循环是「转到没 tool call 为止」；编排器应该是「没有值得推理的事就睡（零成本），事件来了才推理」。LLM 系统里唯一昂贵的是**推理**（秒级 + token），消息传递是纳秒级。优化目标不是「通知更快」，而是「编排器推理次数更少、每次更值」：

1. **合并窗口**：同一扇出的兄弟完成事件 coalesce 成一轮推理（3 个子任务 ≠ 3 次大模型核对）；
2. **空闲零成本**：事件驱动睡眠 vs 同步阻塞占着循环 / 轮询每次烧一轮全上下文推理；
3. **进度不进上下文**：只投影给 UI，token 省在刀刃上；
4. **cache 稳定**：追加式渲染保住 prompt cache（goose `CacheSafeParams` 洞见的推广）；
5. 小模型 worker 真并行。

单进程个人工作台不需要 Kafka——嵌入式 mpsc + SQLite outbox 语义等价；模式对了，broker 是实现细节（Orleans/AutoGen 的 gRPC 运行时证明可后换）。

### 4.3 apiarist 形态架构与分派流程

```
L1 内核
├─ TaskStore：append-only 事件日志（SQLite，单写者）
│    Dispatched / Started / Completed / Failed / Cancelled
│    ├─ 投影：任务表（UI 任务面板）
│    ├─ 投影：pending scopes（调度器）
│    └─ 投影：审计
├─ Agent actors：每 agent 一个 tokio task
│    私有 mailbox（有界 mpsc）+ 私有对话
│    orchestrator = 大模型端点；worker = 小模型端点
├─ Reactor：tokio::select! { mailbox 事件, 定时器, 用户输入, 权限回复 }
├─ Outbox relay：状态变更 + 通知同事务，提交后投递
└─ ContextRenderer：类型化事件 → cache-stable 消息块（untrusted 标记）
```

一次「扇出 3 子任务 → 合并核对」周期：

1. 编排器发出 `dispatch(tasks[3], join: all)`——一次工具调用扇出 N 个子任务，形成 scope S1（与现有工具循环兼容）；
2. 单事务：3×`Dispatched` 事件 + outbox 条目 → 提交后 relay spawn 3 个 worker actor（小模型端点）；
3. tool_result 返回回执 `{scope_id, task_ids}`——语义诚实的「已受理」；编排器结束本轮 → 睡眠（零成本）；
4. worker 并行执行；进度事件只进 UI 投影，不唤醒 LLM；
5. worker 完成 → 单事务 `{Completed + outbox}` → relay → 编排器 mailbox（类型化信封，不是 XML）；
6. Reactor 唤醒编排器；合并窗口收齐 3 个兄弟完成（wait-all / debounce）；
7. Renderer 投影为一个结构化块 + pending-scopes 快照；
8. 一次推理核对全部结果 → 接受 / 重派新 scope。

取消 = scope 树结构化并发；失败 = 双层重试；崩溃 = 事件日志重放（已完成步骤不重跑）。

### 4.4 工业先例

| 先例 | 内容 | 证据 |
|---|---|---|
| AutoGen 0.4（微软 2025.1 彻底重写） | 事件驱动 actor 架构：`AgentRuntime`、`AgentId(type+key)`、强类型消息、`MessageContext(sender/topic)`、开发用 `SingleThreadedAgentRuntime` / 生产用 gRPC 分布式运行时；2026.4 并入 Microsoft Agent Framework 1.0 GA | `B`（多篇技术解析，与官方仓库一致） |
| Temporal + OpenAI（公开预览） | durable execution：每次外部交互是一个 Activity（重试/隔离），确定性编排与非确定性执行分离，事件日志重放**不重跑已完成的 LLM 调用**，signal 支持任务中途改指令 | `B`（InfoQ） |
| MS Durable Task 扩展（Agent Framework） | 多 agent 编排逐步 checkpoint，恢复时已完成的 agent 调用不重执行 | `A`（learn.microsoft.com） |
| Grok Bot | 用 Temporal 支撑周/月级长任务；用户中途改指令 = 工作流状态更新而非取消重提 | `B` |
| Erlang/OTP | 四十年电信级验证：actor、mailbox、monitor/link、supervision tree、let-it-crash | 经典（工业共识） |

---

## 5. 长任务与假死：检测与逐级传导（`DESIGN`）

### 5.1 理论边界

异步系统里无法区分「慢」和「死」（FLP 不可能定理的推论）。设计目标不是完美检测，而是两条：**任何等待都有界**（Erlang 每个 `receive` 带 `after`——没有无限期 await，挂起就无法逐级放大）；**怀疑是渐进的**（phi-accrual 失败检测器精神：输出怀疑度而非二元判决，Cassandra 用它适应波动延迟）。

### 5.2 两个时钟：活着 ≠ 在干活

心跳必须由 **harness 的确定性代码**发出，不能由模型循环发出，且分两个：

| | 进度在走 | 进度停了 |
|---|---|---|
| **租约在续** | 正常 | **假死**：runtime 活着但语义卡死 → 探测梯 |
| **租约到期** | （刚结束） | **真死**：进程/task 没了 → 直接判死 |

- **Liveness 租约**（ZooKeeper/etcd 会话、Temporal activity heartbeat 同款）：worker runtime 每个事件循环迭代续租（TTL 30s 量级）。到期 = runtime 死亡或饿死，机械判死。
- **Progress 看门狗**：语义进度 = 状态迁移（工具开始/结束、推理开始/结束、token 流）。每阶段独立预算。**假死恰好落在「租约在续 + 进度停」象限**——只有第二个时钟能抓到。

TCP keepalive 的老教训：连接活着 ≠ 应用健康。systemd `WatchdogSec` 是现成范本：服务主循环负责 `sd_notify(WATCHDOG=1)`，循环卡死 = 不喂狗 = supervisor 杀掉重启——**判死者是监督者，不是被监督者**。

### 5.3 怀疑梯：suspect → probe → cancel → 判定

1. **Suspect**：进度预算到期，标记任务、进 UI 投影，**不唤醒 LLM**；
2. **Probe**：supervisor 发 `Ping`。**mailbox 必须控制优先**（双队列 + `biased select`，apiarist `services.rs` 已有此写法）——状态查询不能排在卡死的工具后面。健康 runtime 即使 LLM 正在推理也能带外应答 → 续预算；
3. **Cancel**：两阶段——`CancellationToken` 协作取消 → 宽限期 → 强制中止在途工具（kill 子进程）。worker 发出 `Cancelled`，**它是终态事件，与 Completed 走完全相同的通道**；
4. **强制判定**：连取消都得不到终态（runtime 自身楔住）→ supervisor 以权威直接写 `Failed{watchdog}` 入 TaskStore，Job Object 收割进程树（[ADR 0007](../decisions/0007-view-kernel-lifecycle.md) 已为内核用了 Job Object，扩展到每个 worker 的工具子进程）。

长工具误报靠**契约申报**：工具声明预期时长（build=30min），stdout 流式输出本身计为进度。

### 5.4 逐级传导机制

终态事件沿 scope 树上行，**每一跳都是同一个原语**：

```
worker 终态（自报 或 supervisor 代写）
  → 单事务 {终态事件 + outbox} → relay → 父 mailbox   [at-least-once + event-id 幂等]
  → 父 scope join 策略变换：all→fail-fast 取消兄弟 / any→继续 / 唤醒 LLM 语义裁决
  → scope 终态 → 祖父 mailbox（同一原语，递归）
```

三个保证：

- **失败是值不是异常**：`Failed{reason, last_progress, partial_artifacts}` 是一等终态结果。假死 worker 挂起前可能已产出有用产物——终态事件引用它们（接上 [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md) 会话资产治理），编排器拿到「失败 + 遗骸」而非空洞。
- **deadline 逐级传播**（gRPC 原生机制）：子 deadline ≤ 父 deadline − margin；父取消 = 所有后代 deadline 塌缩，级联取消就是 deadline 到期的递归应用。
- **等待是持久状态**：父不是「持有一个可能丢失的回调」，而是 scope 表里一条「等待 {a,b,c}」的记录。

### 5.5 崩溃恢复

内核重启后：从事件日志重建等待投影 → 已终态子任务立即可知 → 仍标记 running 但租约已在宕机期间到期者，由 supervisor 判定 `Failed{kernel_restart}`（个人工具不必做 worker 复活，fail-with-artifacts 更简单诚实）。这是事件溯源的红利，也是 Temporal 核心语义：**重放不重跑已完成的步骤**。

---

## 6. 全量失效推演与健壮性（`DESIGN`）

### 6.1 五层异常表

**A. LLM 语义层（经典分布式系统没有的失效）**

| 异常 | 现设计 | 残余风险 → 对策 |
|---|---|---|
| 仓鼠轮：每步有「进度」但永不收敛 | ✗ 看门狗永不触发 | 工具签名 `(tool, normalize(args))` 滑窗去重 → 确定性退化检测 |
| 模型谎报完成 | △ 靠父模型自觉核对 | 完成是声称不是事实 → claim/evidence/verdict（§7.3） |
| 编排器忘记 pending scope、重复分派、说「我等着」然后结束轮次 | △ 状态重注入 | 调度不变量归 harness；分派带 intent-id 幂等去重 |
| compaction 摘要掉关键控制状态 | ✓ 每轮重投影 | 不变量：对话是缓存不是状态（§7.2） |
| 子产物携带提示注入 | △ untrusted 标记 | 能力衰减：验证默认只读/跑测试；升级操作重新走用户批准 |
| 流式中断在半个 tool_call、JSON 截断、429 风暴 | △ 机械重试 | 工具执行只在调用完整解析提交后开始；推理层独立看门狗（首 token + chunk 间隔） |

**B. 运行时 / 进程层**

| 异常 | 现设计 | 残余风险 → 对策 |
|---|---|---|
| worker panic / OOM | ✓ 租约判死 | 不必等 TTL：JoinHandle 立即死讯 → 双死讯通道（立即 monitor + 租约兜底） |
| worker 死了工具子进程还活着 | △ Job Object | 每 worker 独立 Job Object；写意图租约由 supervisor 代释放 |
| mailbox 背压把 worker 憋停 → 误判假死 | ✗ | 三通道分离：终态走 durable outbox（mailbox 只是缓存）、进度 conflation、控制优先 |
| 看门狗自己死了 / 内核整体楔住 | △ ADR 0007 绑定 | 内核↔视图互为心跳；看门狗独立 task，不与被监督者共享可饿死队列 |
| 笔记本睡眠/休眠唤醒时钟跳变 | ✗ | 单调时钟；resume 后宽限重估：不批量处决到期租约，先探测 |

**C. 控制面 / 持久层**

| 异常 | 现设计 | 残余风险 → 对策 |
|---|---|---|
| SQLite 写失败 / 磁盘满 | ✗ | 准入控制绑定存储健康：写不进就停止分派，诚实降级 |
| outbox 重复 / 乱序（进度晚于终态） | △ event-id 幂等 | 每任务单调 seq + **终态是吸收态**：一旦终态，后续事件降级为资料 |
| supervisor 判 Failed 后 worker Completed 迟到 | ✗ **真洞** | epoch fencing（§6.2.1） |
| 事件日志无限增长 | ✗ | snapshot + 截断，投影从快照重建 |

**D. 调度 / 资源层**

| 异常 | 现设计 | 残余风险 → 对策 |
|---|---|---|
| 两 worker 互持写意图租约（资源死锁） | ✗ | 写意图表 TTL + 全序获取或 wound-wait；wait-for 图环检测 |
| `all` fail-fast 取消 99% 完成的兄弟 | △ partial_artifacts | 取消带 checkpoint flush；`any` 胜者须过验证门 |
| 后台任务洪水饿死交互会话 | ✗ | 用户输入永远抢占合并窗口；按类别配额 |
| 取消与完成在途交错 | △ | 单写者提交序即真相（§7.1），吸收态保证收敛 |

**E. 人 / 世界层**

| 异常 | 现设计 | 残余风险 → 对策 |
|---|---|---|
| worker 等用户授权三天 → 看门狗杀合法等待 | ✗ **真洞** | 预算按状态计：`AwaitingPermission` 挂起进度预算（租约照续） |
| 用户中途改需求 | △ | 用户消息优先唤醒编排器 → 取消/重派（Temporal signal 同语义） |
| 用户杀进程 / 关机 | ✓ 崩溃恢复 | crash-only：不写特殊关机逻辑，两条路径收敛到同一恢复代码 |
| 权限回复与轮次取消竞态 | ✓ 已有 permission/resolved | 复用 |

### 6.2 五个真洞与补丁

**6.2.1 迟到完成 vs 监督者判死（最危险）**
worker 假死 → supervisor 写 `Failed{watchdog}` → worker 晚些交出 `Completed`，一个任务两个终态。补丁：**epoch fencing**——supervisor 判定终态时 bump 任务 epoch；迟到完成携带旧 epoch → 被围栏拒绝。但迟到产物**不丢弃**，记为 late artifact（LLM 工作很贵，围栏保管辖权不保管经济价值），编排器可被告知「X 被判失败，但有迟到成果」。Kafka/GFS 的 fencing token 用在 agent 上，加 LLM 特有的 salvage 语义。

**6.2.2 等人 ≠ 假死**
进度预算按**任务状态**计而非墙钟：`Running` 10 分钟无进度可疑，`AwaitingPermission` 预算无穷（租约照续）。朴素看门狗在此必然误杀——经典 watchdog 直接搬过来的坑。

**6.2.3 仓鼠轮**
「有进度」≠「有进展」。确定性检测器：工具调用签名滑窗去重、产物世界状态 delta（文件真的变了吗）、回合预算。都不需要 LLM。怀疑升级后才可选地让小模型裁判「这还有救吗」。

**6.2.4 睡眠/唤醒**
单调时钟 + resume 宽限重估。笔记本合盖八小时，醒来不能批量判死——先 probe，健康者续预算。桌面 agent 与服务器 agent 的本质差异，照搬 Temporal 会踩。

**6.2.5 背压致停**
终态投递保证不能依赖 mailbox 容量——**outbox 才是真相，mailbox 是它的缓存**。背压只影响进度刷新率，永远造不出「丢终态」或「假死误判」。

### 6.3 健壮性不变量

修补后的设计可用一对不变量精确表述：

- **Safety**：每个任务每个 epoch 至多一个权威终态（单写者 + 吸收态 + fencing）；
- **Liveness**：无论哪个组件死，任务必在有限时间内到达终态（状态预算 + 租约 TTL + 宽限期，全部有界）。

第 8.3 节混沌 probe 清单逐项注入后断言这两个不变量；**实测通过前本节只是设计声明，不是 `FACT`**。

---

## 7. 创新点：删掉历史包袱，造新原语（`DESIGN`）

老设计很多是历史约束的化石。apiarist 的约束（**单进程、单用户、单写者、桌面**）允许删掉整类复杂度：

**7.1 单写者序列化 = 免费的共识。** Erlang/Akka/Temporal 的大半复杂度来自分布式：共识、网络分区、向量时钟。我们不需要——单写者 SQLite 的**提交顺序就是全局真相**，取消与完成竞态、终态冲突全部由「谁先提交谁赢」线性化。保留 actor 编程模型（隔离、mailbox、监督），扔掉分布式机器。这是约束利用，不是妥协。

**7.2 对话是缓存，不是状态。** 对 goose「扫描历史找活」和所有 chat-first 工具的根本反转。红利：compaction 随便压（控制状态每轮重投影）、崩溃随便恢复、**编排器模型可中途热切换**（没有必需信息活在它的「记忆」里）。可测试不变量（amnesia test）：任何时刻清空编排器上下文并从投影重建，系统必须继续正确运行。

**7.3 完成是声称，不是返回值：claim / evidence / verdict。** RPC 返回值是事实，LLM 的「我做完了」是声称。新原语：`final_output` 必须携带证据（产物引用 + 可机械验证的验收声明），harness 跑验收（测试通过？文件存在？diff 非空？）才把 `Completed_claimed` 批准为 `Completed_verified`。**把 trust-but-verify 从美德变成协议**——验证不过的完成根本到不了父模型。经典回调里不存在的东西。

**7.4 可靠性路径上零 LLM。** 检测、判定、投递、恢复全部由确定性代码完成；LLM 只参与语义决策（换思路重试？接受部分成果？）。老设计把两者混在一起（让模型记得轮询、让模型记住待办），每个混淆都是一个失效点。**机械可靠性 LLM-free，语义判断 LLM-only。**

**7.5 真正新的只有三个**：单写者免共识（7.1）、对话即缓存（7.2）、claim/evidence/verdict（7.3）；其余都是老技术删掉分布式包袱后的轻量版（状态预算 + 吸收态 + 围栏见 §6）。

---

## 8. apiarist 落地建议与验证计划（`DESIGN` / `OPEN`）

### 8.1 现状对照

[architecture.md §4.1](../architecture.md) 已落地：`run_prompt` 流式累积 tool_calls → 落库 → 逐个执行（最多 8 回合）→ 落库 tool 结果 → 重新装配上下文；`permission/request` 三档裁定；会话工作区绑定；`context::build_messages` 按「assistant + tool 结果」不可分割块裁剪。这与 goose 状态机的单 agent 部分同构，是编排能力的现成地基。

### 8.2 最小闭环与分期

最小闭环五件事：

1. **分派工具**：带 `model` 参数指向小模型端点（复用 [ADR 0008](../decisions/0008-tool-call-profile-strata.md) 档位机制按端点隔离契约）；
2. **子会话 + 任务状态表**：`pending/running/completed/failed/killed`，归属 L1 唯一状态库；
3. **通知注入点**：轮次边界写类型化消息，复用 `context::build_messages` 配对裁剪——注入时机错误会破坏配对不变量；
4. **交卷契约工具**：结构化 summary + 证据（§7.3）；
5. **权限冒泡**：子代理授权请求复用现有 `permission/request` 通道上浮到视图。

分期（每期独立有价值，不大爆炸重写）：

| 期 | 内容 | 拿到什么 |
|---|---|---|
| P0 | 任务表 + dispatch 工具（回执语义）+ 同步等待 | 语义正确 |
| P1 | reactor 唤醒 + 合并窗口 + renderer + 两个时钟 + 怀疑梯 | 异步、并行、假死检测 |
| P2 | 事件日志重放 + 监督策略 + fencing + claim/evidence/verdict | 持久、恢复、防谎报 |

**联动约束**：多 worker 并发写共享路径使 [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md) 的**写意图仲裁从可选变必需**；worker 子进程收割复用 [ADR 0007](../decisions/0007-view-kernel-lifecycle.md) 的 Job Object 机制。

### 8.3 混沌 probe 清单（验证计划，未执行）

每项注入后断言 §6.3 两个不变量，证据落 `probes/`（沿用 RESULT.md 口径）：

1. 工具挂起（假死）→ 怀疑梯全程事件可审计，终态在预算内到达
2. `kill -9` worker → 立即死讯 + 子进程树收割 + 写意图代释放
3. 内核崩溃重启 → 等待投影重建，无重复执行、无孤儿
4. 笔记本睡眠 8 小时唤醒 → 无误杀
5. 终态事件重复/乱序注入 → 吸收态收敛
6. supervisor 判死后注入迟到 Completed → 被围栏，产物保留
7. 授权等待 72 小时 → 不被看门狗触碰
8. 仓鼠轮 worker（循环读同一文件）→ 退化检测器介入
9. 磁盘写满 → 准入停止，无静默丢事件
10. amnesia test：清空编排器上下文重建 → 行为等价

### 8.4 `OPEN`（待用户裁定）

- 是否采纳三平面再设计方向，以及 P0–P2 分期是否进入蓝图；
- 任务状态表与现有 SQLite 4 表的关系（扩展 schema 还是独立库，受数据契约 ADR 约束）；
- 并发上限、嵌套策略（goose 禁嵌套 vs Claude Code 3 层）、各状态预算阈值；
- claim/evidence/verdict 的验收声明格式与机械验证范围；
- 写意图仲裁选型（与 ADR 0004 第 8 节合并裁定）。

---

## 9. 来源索引

### 9.1 本机源码（`A`，仅本机快照可回读）

| 结论 | 路径 |
|---|---|
| 状态机主循环（已回读） | `reference/goose/crates/goose-agent/src/machine.rs:233-248` |
| 占位结果 meta（已回读） | `reference/goose/crates/goose/src/agents/platform_extensions/summon.rs:321-332` |
| 隐藏消息投递（已回读） | `reference/goose/crates/goose-agent/src/subagent.rs:82-101`、await 点 `:281-294` |
| meta 扫描 / 禁嵌套（已回读） | `reference/goose/crates/goose/src/agents/state_machine/ops_subagent.rs:77-91`、`:110-112` |
| 算子链 / 并发上限 | `reference/goose/crates/goose/src/agents/state_machine_builder.rs:123-217`、`:152-156` |
| 工具并发 select_all | `reference/goose/crates/goose/src/agents/state_machine/ops_toolcalling.rs:823-991` |
| 子代理 spawn / 转发 | `reference/goose/crates/goose/src/agents/subagent_handler.rs:101-189` |
| 交卷工具 | `reference/goose/crates/goose/src/agents/final_output_tool.rs:14` |
| 模型解析优先级 | `reference/goose/crates/goose/src/agents/platform_extensions/summon.rs:1397-1431` |
| effects 先落库 / 压缩 | `reference/goose/crates/goose/src/agents/state_machine/session.rs:53-177`、`ops_compaction.rs:163-263` |

与既有笔记对照：[goose-source/02-business-flows.md](goose-source/02-business-flows.md) 的状态机 / 终止条件 / select_all / 审批往返描述与源码一致；**笔记未覆盖**本轮新发现：占位 + 隐藏消息投递通道、`recipe__final_output` 交卷契约、禁嵌套的代码强制。

### 9.2 外部文献

**官方（`A`）**
- [Claude Code 官方文档：创建自定义 subagents](https://code.claude.com/docs/en/sub-agents)（frontmatter、后台行为、20 并发 / 3 层嵌套）
- [OpenAI Agents SDK: Running agents](https://openai.github.io/openai-agents-python/running_agents/)
- [OpenAI Agents SDK: Multi-agent orchestration](https://openai.github.io/openai-agents-python/multi_agent/)
- [Anthropic: Building agents with the Claude Agent SDK](https://claude.com/blog/building-agents-with-the-claude-agent-sdk)（核对三手段）
- [langgraph-supervisor](https://github.com/langchain-ai/langgraph-supervisor-py)
- [Microsoft Agent Framework 的持久任务扩展（Durable Task）](https://learn.microsoft.com/zh-cn/azure/durable-task/sdks/durable-agents-microsoft-agent-framework?view=sql-server-2017)

**逆向 / 技术解析（`B`，仅作机制参考，不作结论依据）**
- [拆开 Claude Code 的源码后发现：它只是一个 while 循环](https://juejin.cn/post/7675936246981705769)（queryLoop、终止 reason、子代理递归）
- [Claude Code 源码剖析 - AgentTool 与 Subagent 机制](https://blog.csdn.net/2401_87984738/article/details/161868152)（两阶段协议、enqueuePendingNotification、结果结构）
- [深度拆解 Claude Code 系列（四）：Agent 协作与状态机](https://juejin.cn/post/7647570430891704355)（task-notification、文件信箱、flock）
- [Claude Code 多 Agent 实现：subAgent & Agent Teams](https://juejin.cn/post/7671627278519091209)
- [拆解 Claude Code 内核：ReAct 循环、分层子 Agent 与多层安全体系](https://m.blog.csdn.net/2301_80289431/article/details/162107476)（v2.1.88 source map 泄露背景）
- [VILA-Lab/Dive-into-Claude-Code](https://github.com/VILA-Lab/Dive-into-Claude-Code)（系统性分析索引）
- [Claude Code 架构：从 Subagent、Coordinator 到 Agent Teams](https://m.blog.csdn.net/weixin_35749440/article/details/168536493)
- [LangChain Deep Agents async subagents](https://aihot.virxact.com/items/zg47xqu6xgb0pk381m8kxkt47)（start/check_async_task）
- [AutoGen 0.4 vs LangGraph vs CrewAI 选型指南](https://blog.csdn.net/m0_69581581/article/details/167588105)、[AutoGen Runtime 拆解](https://www.daoyuly.cn/2026-10-12-agent-engineer-day-023/)、[从 AutoGen 到 MAF](https://m.blog.csdn.net/m0_68987304/article/details/163861621)
- [Temporal 联手 OpenAI 推出 AI Agent 持久化方案（InfoQ）](https://www.infoq.cn/article/dLEP0OfOTS18WPvOCLYb)、[持久化工作流驱动 Agent](https://blog.csdn.net/qq_31142761/article/details/167283587)、[Grok Bot 架构拆解](https://blog.csdn.net/wolffei/article/details/169848658)

**经典模式（教科书 / 工业共识，无单一 URL）**：Actor（Hewitt 1973 / Erlang-OTP 1986）、Reactor（Schmidt 1995）、事件溯源与 CQRS（Fowler / Young）、事务 outbox、结构化并发（Trio / Kotlin / Loom）、phi-accrual 失败检测器（Cassandra）、gRPC deadline 传播、ZooKeeper/etcd 租约会话、systemd WatchdogSec、LMAX Disruptor conflation、fencing token（Kafka / GFS）、crash-only software（Armstrong）、The Tail at Scale（Dean / Barroso）。