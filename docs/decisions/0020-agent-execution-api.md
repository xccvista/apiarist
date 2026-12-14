# ADR 0020 · agent 执行 API 统一：worker 与主会话共用一份循环

日期：2026-12-08 · 状态：`USER` 裁定（用户原话：「worker 与主 agent 本质一样，都是一等公民」「worker 异常判定不能用整轮超时，要用『没有输出响应 / 输出异常（如循环输出）』」「worker 还能继续就发『继续』，不要强制终止再重派」）
影响：内核新增 `agent/` 模块（`policy` / `round` / `runtime` / `tools` / `turn` / `liveness`），`endpoint::prompt` 与 `worker::loop_chat` 退化成适配层；worker 侧删掉两个整轮超时；`Orchestrator::with_workers` / `RoutingWorker::new` / `LlmWorker::new` 入参收敛
关联：[ADR 0018](0018-first-party-intent-default-on.md) D1-D3（第一方默认启用的三条硬边界）、[ADR 0019](0019-worktree-multi-agent-collaboration.md) D6（合并是人工批准事件）、`AGENTS.md` §4（等审批通道超时须严格大于内核 300s）

## 1. 背景

「跑一轮 agent」这件事此前有**两份实现**：主会话的 `endpoint::prompt` 与编排 worker 的 `worker::loop_chat`。worker 那份是从主会话抄过去的副本，而副本会漂移。核实到的三处事实漂移：

1. **worker 的收集器抄漏了 `finish` 与 `interrupted`**。于是 worker 根本无从知道「这一轮是被 `max_tokens` 截断的」——而那恰恰是它判停唯一需要的信号；它也无法区分「用户取消」与「流内错误」，两者都表现为循环提前结束。
2. **两个整轮超时掐死过合法生成**。`worker/loop_chat/collect.rs` 的 `CALL_TIMEOUT_SECS = 120` 与 `mod.rs` 的 `TOTAL_TIMEOUT_SECS = 600`。本机端点（qwen3.8-27b、`xhigh`、`max_tokens=32768`）写 120 行 Rust 函数实测 **210.8s / completion 28599 tokens，其中 reasoning 26963（94%）**，吞吐约 136 tok/s。120s 硬超时掐掉的是正在写代码的模型。2026-12-08 试点里两条任务就死在「上游超时（120s 未完成响应）」，而模型侧其实还在写。
3. **同一个端点被两条路径用两种成本对待**。主会话走端点能力缓存，worker 每个任务现调一次 `tool_profile::detect` 重新探测 `/props`。

## 2. 裁定

### D1 一等公民：差异全部收进策略参数，循环体内不得出现 `if worker`

执行循环只有一份：`agent/turn.rs::run_turn`（重建上下文 → 流式调用 → 收集 → 落库 → 工具批 → 判停）。两条路径的不同之处一律表达成入参：

| 差异 | 载体 | 主会话 | worker |
|---|---|---|---|
| 免审批 | `TurnPolicy.audit_only` | `false` | `true` |
| 工具禁用集 | `TurnPolicy.deny_tools` | 空 | `orch_create` / `worktree_request_merge` |
| 编排审计归属 | `TurnPolicy.orch_task_id` / `orch_scope_id` | `None` | 任务与 scope |
| 采样与预算 | `TurnSampling` | 会话覆盖 + `AppConfig` | 恒低温 + worker 预算 |
| 端点与模型 | `TurnRequest` | 会话绑定 + 懒绑定 | 路由链解析 |

**「发不发 UI 帧」是假差异**，刻意不做成开关：worker 传的是一条接收端已 drop 的通道，发帧即「对端消失」，本就不阻断执行。给它加一个 `emit_frames: bool` 只会让人以为那里有条分支。

依赖也收进一个 `AgentRuntime`（store / models / broker / mcp / 端点缓存），`App` 与 `LlmWorker` 各持一个 `Arc`。`Orchestrator::with_workers` 因此从四个参数收敛成一个。

**刻意留在适配层的**（沉进来就会破坏既有行为）：主会话的准入 / 斜杠命令 / 意图注入 / 会话自动改名 / `status == "ended"` 守卫；worker 的任务卡组装与 `Completion → TaskResult` 转换。自动改名尤其不能下沉——worker 会话的 `"worker: "` 前缀会在第一轮就被冲掉。

### D2 活性判定：看「有没有输出」，不看「有没有跑完」

worker 的两个整轮超时全部删除。**但这条裁定不等于「永不设限」**——它只是把时限的语义从「跑完没有」换成「有没有进展」：

| 判据 | 落点 | 语义 |
|---|---|---|
| 空响应 `empty` | `run_turn` 收尾轮 | 既无正文也无工具调用 |
| 停摆 `stall` | `provider::UPSTREAM_READ_SECS`（120s **空闲**超时） | 每读到一次数据就重置，等的正是「下一个增量」 |
| 循环输出 `looping` | `agent/liveness.rs`（新增） | 连续三轮发出完全相同的 tool_calls |
| 取消 `cancelled` | `watch<bool>` + 看门狗 | 用户停止 / `orch_cancel` / scope 停止 |

**`stall` 的实现仍然是时间基的，这一点必须写明**：它的时间基衡量的是「无进展」而不是「超预算」。一条持续吐字的流可以跑任意久而不被判停；一条 120s 不吐字的流会被判停——后者无论跑多久都不会有结果。把它读成「不设限」是误读。

`looping` 的比对**只看工具名与参数，不看 call id**（服务端每轮给的 id 都不一样，带上它永远判不出重复），也**不看正文重复**（正文重复多半是思考模型复述推理，停掉它是在跟「模型想得多」过不去；工具调用重复则必然意味着上一轮结果没被读进去，是确定性空转）。判停时给已发出的每个调用补一条 tool 结果保持配对，并落一条系统注记说明原因。

### D3 续跑只在 worker 适配层

worker 被 `max_tokens` 截断时，适配层落一条 user 消息「继续。」再发一次 `run_turn`；交付正文按顺序无缝拼接（不加连接符——后半段本就是前半截的续文）。

**自动续跑绝不进 `run_turn`**：主会话被截断该由用户决定要不要接着说，内核替用户自动再问一遍是越权。

用户明确否掉的替代方案是「强制终止再重派」——重派会让 worker 重读一遍上下文、进度对不上。

**续跑次数的沿革（上限 `MAX_CONTINUES`）**：

| 日期 | 上限 | 理由 |
|---|---|---|
| 2026-12-08 | 3 | 「同一件事说不完三遍」的极限；说不完即任务太大，应由派发侧拆细（见任务粒度 spec），而不是加次数 |
| 2026-12-12 | 30 | 用户裁定放宽——委派任务经常撞限额失败，3 次不足以拼完一份被拆成多段的交付 |

放宽只动计数，不动语义：卡太大仍是要拆细的首要信号（内置编排 skill 的 `## 任务粒度` 段随 1.5.0 同步改了措辞，不再用「三次」当判据）。**注意放大面**：空响应不参与活性判定（D2 的循环判定只看重复的 `tool_calls`），所以这个上限对「持续空转的端点」就是真实调用次数——单任务最坏 31 轮输出预算。真正的护栏是活性判定与派发侧的卡尺寸，不是这个计数。

### D4 单次输出预算：32K 在共用循环里已经成立

`ToolCallProfile::min_max_tokens()` 对 `Qwen3Strata` 返回 32768，`run_turn` 下发时取 `max_tokens.max(min)`。因此 worker 在该档位上早就是 32K 预算，`MAX_TOKENS = 1400` 只对 `Generic` 档位生效。裁定里的「32K 是单次输出预算」不需要改常量就成立。

### D5 随共用消失的三处 worker 私有行为（均有意）

1. **单条工具结果 16K 截断（`clip_result`）删除**。工具层 `tools::outcome::MAX_OUTPUT = 24000` 已经兜住单条上限，再加条数预算与自动压缩。保留一层只属于 worker 的私有裁剪，等于让两条路径的上下文口径继续分叉。
2. **「轮次用尽后补一轮无工具收尾」取消**。`run_turn` 到顶就停；交付正文取最后一条非空正文（`TurnOutcome.final_text`），不会因为末轮只有工具调用就把已完成的执行误判成失败。
3. **会话历史落库失败由 `ignore_with_log` 改为上抛**。历史就是 worker 的上下文来源，写不进去等于下一轮失忆，继续跑只会烧预算。

### D6 任务卡进每轮重建的 system

上下文每轮从库里按条数预算从尾部重建，长任务跑久了首条用户消息会出窗，任务定义随之消失。system 每轮重建，是唯一能保证「任务定义恒在场」的位置，所以 `exec_system` = 人设 + 角色要求 + 任务卡全文。

user 消息照旧落库（账本完整 + 模型调用失败也不丢）。两者是同一份文本，**只有首轮重复**，代价可忽略；换来的是任务定义不会在第 40 条消息之后消失。

### D7 MCP 不再是可选依赖

`LlmWorker.mcp` 此前是 `Option<Arc<McpRegistry>>`，而 `AgentRuntime.mcp` 不是。迁移到 runtime 后这个分叉自然消失：MCP 要么接了，要么是个空注册表，没有「半接」状态。

## 3. 契约影响

| 项 | 变化 |
|---|---|
| `session/prompt` 响应 | `stopReason` 新增取值 `looping`；其余取值（`end_turn` / `max_tokens` / `empty` / `cancelled` / `tool_limit`）与 JSON 字段不变 |
| 兜底 tool_call id | worker 由 `wcall_{i}` 变为 `call_{round}_{i}`（共用收集器；仅供日志与配对，不参与语义） |
| `LlmWorker::new` / `RoutingWorker::new` / `Orchestrator::with_workers` | 入参收敛为 `Arc<AgentRuntime>`；均为 crate 内与测试构造点，无对外 API |
| 端点能力探测 | `resolve_caps` / `resolve_profile` 移入 `AgentRuntime::{caps, profile}`，两条路径共用同一张缓存表；缓存键 `(端点, 模型)`，窗口按端点 |
| worker 会话历史 | 落库失败不再静默；worker 会话现在也会有 `kind="system"` 注记 |
| `sessions.kind`（v28） | 新增列，出身从 `name` 前缀落成结构事实；旧库按 `worker: ` 前缀回填，CHECK 只放行 `main` / `worker`。**初期不进 RPC JSON**——先让账本有这一维，出口等消费方出现再说 |

## 4. 验证

五条门禁全绿（`AGENTS.md` §1）：`cargo test --workspace` 681 passed / 2 ignored、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`scripts/check_rs_lines.sh`、`scripts/unwrap_scan.py --gate`。

端到端取证走 `LlmWorker::execute` 公开缝（不起 App、不连真实模型，假 SSE 服务端脚本化应答）：工具执行与审计、`orch_create` / `worktree_request_merge` 零审计拒绝、循环输出停轮、截断续跑。

## 5. 配套 spec

任务太大是共用循环之后唯一的失败模式（超时已经删掉了），它由两侧各管一半：

- [编排任务粒度 spec](../design/orch-task-granularity-spec.md) —— 派发侧负责**卡的大小**：一卡一目标只碰一个文件、内联上下文而非「必读清单」、写不完就拆细。落地在内置编排 skill 的 `## 任务粒度` 段（`ORCH_SKILL_MD` 1.5.0）。
- [worker 执行 spec](../design/worker-execution-spec.md) —— worker 侧负责**做不完怎么说**：边做边落盘、诚实收尾「已完成 / 未完成 / 下一步」、禁止 commit / merge。落地在 `EXEC_SYSTEM_BASE`（每轮重建的 system，用户不可关）。