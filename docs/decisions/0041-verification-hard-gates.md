# ADR 0041 编排核对硬判据、无证据不自动放行与核对幂等收口

- 状态：已接受（2026-12-25）
- 补充 [ADR 0020](0020-agent-execution-api.md)（核对保持单次 `complete`，不另起 agent 循环）、[ADR 0033](0033-local-model-delegation-routing-and-single-flight.md)（角色绑定 `review` 参与核对路由）与 [ADR 0040](0040-model-catalog-and-explicit-routing.md)（D6 显式模型不可用规则在核对路径采用有界回退而非硬失败，见 D7）
- 相关：`crates/apiarist-core/src/orchestrator/task_verify.rs`、`orchestrator/verify_policy.rs`、`orchestrator/notify/mod.rs`、`worker/impl_backend.rs`、`worker/complete.rs`、`worker/parse.rs`、`worker/prompts.rs`、`state/orchestration_task_runtime.rs`、`endpoint/dispatch/orchestration_status.rs`、`docs/integration/README.md`

## 背景

大小模型配合编排中，“小模型核对大模型/执行者交付”频繁被带偏、几乎恒判 `pass`，且出现多处绕过核对的通道。对照代码事实，病因不在“提示词不够严厉”，而在判据与通道结构：

1. **同链锚定与自述先行**：`worker/impl_backend.rs` 的 `verify` 走 `resolve_for(task)`，与执行同一条模型解析链，不受 `review` 角色绑定影响；`build_verify_messages` 把“完成声明”放在最前，客观材料只有摘要与最多 3 个产物文件头摘录（共享 10000 字符预算），JSON 只允许 `pass/fail` 且 `verdict` 在前（模型先下结论再补理由），`reason` 限 120 字。证据不足时模型只能硬猜 `pass`。
2. **命令非零退出未硬判失败**：`capability/orch_skill_md.rs:43` 对外承诺“命令退出码非零或超时记为失败”，但 `RoutingWorker::verify` 把 `command` 也交给 LLM 语义核对，而 LLM 路径只看 `v.passed`，不查 `claim.status == "failed"` 或 `exit_code`。这是代码与既有文档承诺不一致的缺陷，本 ADR 修代码对齐既有承诺，不构成新的对外承诺。
3. **降级路径近似“有声明即通过”**：`tick` 在无可用 worker 时对 `kind=llm` 也调确定性 `verify_task`，判据为 `claim` 非空、`evidence` 数组非空、`status != failed`；而内核构造的证据恒为 1 条 `task_result` 摘要，`TaskResult.status` 对 `llm` 任务硬编码 `"succeeded"`，实质等于“提交了非空摘要即 `verified`”并放行下游 DAG。
4. **基础设施故障与任务不合格混为一谈**：`complete` 硬编码 120s 外层整轮超时（思考较长的合法核对被掐断），超时/JSON 解析失败/端点故障返回 `Err` 后 `dispatch_verification` 直接 `finish_task("failed")` 毒死 DAG；而 `unknown`/空转缺乏退避时又会随 500ms tick 无限重发烧 token。
5. **TOCTOU 与公开 RPC 绕过**：`submit_claim` 允许在 `status='verifying'` 期间覆盖 `claim_json`/`evidence_json`，内核拿派发时旧快照裁定；`orchestration/task/verdict` 写 `verified` 走 `finish_task`（仅排除终态），连 `pending` 未执行的任务都能直接写成 `verified` 并触发阶段推进。

## 裁定

### D1 机器硬判据先行且不可被模型翻案

任务级核对统一从 `tick_scope` 进入 `orchestrator/task_verify.rs::advance_verification`（纯判定函数放 `orchestrator/verify_policy.rs`）。`orchestrator/verification.rs` 继续只管合并窗口 `coalesce` / `verify_window`，职责不混；原 `dispatch.rs` 中的 `dispatch_verification` 与 `verify_task` 纯搬移拆分出核对逻辑，不改动无关派发逻辑。

在进入任何模型调用之前，先执行机器硬判据，命中任一即直接判 `failed`：

- `claim` 为 `None` / `Null` / 空字符串 / 空对象；
- `evidence` 非数组或数组为空（保持 FR-ORCH-26 / 既有空证据必败契约）；
- `claim.status == "failed"`；
- `task.kind == "command"` 且 `evidence` 任一条目的 `exit_code` 为整数且非 0，或 `timed_out == true`。即使外部提交者把 `claim.status` 写成 `"succeeded"`，也不能用非零退出码换 `verified`。

机器硬判据不依赖是否有可用 worker，在 `tick` 内同步判定、写终态并清出核对重试账本；LLM 核对阶段也不存在推翻机器硬判据的入口。

### D2 无核对模型时不自动放行 LLM 任务

先通过 `WorkerBackend::can_verify(task)` 判断当前是否真有可核对模型（`LlmWorker` 按 `resolve_for_verify(task).is_ok()` 判定，`RoutingWorker` 委托 `LlmWorker`，其他实现默认 `available()`）：

- `task.kind == "command"` 且无可用核对模型：机器硬判据（D1）已确认退出码为 0、未超时、`claim` 与 `evidence` 齐备，继续按确定性规则判 `verified`，保持无模型环境下纯命令编排可用。
- 非 `command`（如 `llm`）且无可用核对模型：**不判 `verified`、也不判 `failed`**，保持 `verifying` 安静等待（零模型调用、零 token），写一条按 epoch 去重的 `task.verify_waiting` 事件（`category: "control"`，`dedupe_key = verify-waiting-{id}-{epoch}`）。此后每个 tick 只检查 `can_verify`；一旦核对模型恢复可用即自动进入 LLM 核对。此阶段不消耗重试账本次数。

### D3 三态核对结论、有限退避与方案 A（保持 `verifying` 挂起等人工）

1. 内部结论改为三态 `VerifyVerdict::{Pass, Fail, Unknown}`，`VerifyOutcome` 携带 `verdict`、`reason`、`model`、`independent`、`review_fallback_reason`（wire 传输只面向内部，`task.verified`/`task.failed` 事件的 `payload` 保留 `harness`、`model`、`verdict`，另增 `independent` 与可空 `reviewFallbackReason`）。
   - `parse_verdict` 兼容原通过/失败别名（`pass/passed/verified/true/通过`、`fail/failed/false/不通过`），新增 `unknown/uncertain/abstain/无法确定` → `Unknown`；无法识别的文本（如 `maybe`）仍报解析错误，按 `Err` 处理。`reason` 上限放宽到 300 字。
   - 核对提示词：system 的 JSON 契约改为 `{"reason":"...","verdict":"pass|fail|unknown"}`（理由字段在前，模型先列依据再落结论），明确 `pass` 须由证据支撑、`fail` 须有明确不符点、证据被截断/只有文件名无正文/缺客观运行结果时判 `unknown` 并指出缺什么证据；保留“内核从最终正文提取 CLAIM / 缺失取前 200 字符 / 不要仅因缺少 CLAIM 判 fail”的既有约定。user 材料顺序改为 `任务定义 → 证据 → 产物与落盘清单 → 完成声明（作者单方自述，仅供参考，不得单独作为通过依据）`。
2. 模型核对结果处置：
   - `Pass` → 直接写 `verified`（`verdict` 列写 `Some("verified")`），清重试账本，**不重试**。
   - `Fail` → 直接写 `failed`（`verdict` 列写 `Some("failed")`），清重试账本，**不重试**（判定本身有明确失败理由，重试只会给模型翻案机会）。
   - `Unknown` 或 `Err`（网络、空闲超时、端点故障、JSON 解析失败）→ 判为“本次未取得有效裁定”，进入内存重试账本（键为 `{task.id}:{task.epoch}`），**不改任务状态、保持 `verifying`**：
     - 最多尝试 3 次（首次 + 2 次重试）；第 1、2 次失败后分别退避 5s、15s（记录 `next_at_ms`，未到时间不重复派发；每次失败写去重事件 `task.verify_retry`）。
     - 第 3 次仍 `Unknown` 或 `Err` 时置 `stalled = true`，写 `task.verify_stalled` 事件（`category: "control"`，`dedupe_key = verify-stalled-{id}-{epoch}`，`message` 说明已暂停自动重试、等待人工裁决）。
     - 已 `stalled` 的任务不再自动派发核对（每个 tick 查账本直接跳过），杜绝 500ms 间隔无限重试。
3. 采用方案 A 保持 `verifying` 挂起，不新增 `verify_hold` 状态：
   - `knowledge/delivery/scope.rs` 的 `Review::prepare` 硬要求 `t.status='verifying'`，`lifecycle` 重启恢复与 DAG `is_terminal`/门控语义均以现有状态集合为准；新增状态会引发大规模迁移与状态机不一致风险。
   - **通知通路补齐（防静默卡死）**：`task.verify_stalled` 属 `category = "control"`，而既有 `drain_parent_notifications` 只消费 `category == "terminal"`。在 `orchestrator/notify/mod.rs` 的 `drain_parent_notifications` 中额外按 scope 归集 `kind == "task.verify_stalled"`，仅对**当前仍处于 `verifying`** 的挂起任务（已被人工裁决的任务不发送过期通知），向该 scope 首个非空 `parent_session_id` 写入一条 `role="assistant"`、`kind="system"` 的消息，正文列出挂起任务标题、原因摘要与人工收场方式（`orchestration/task/verdict` 判 `verified` 或 `failed`），消息 `dedup_key = orch-verify-stalled-{scope_id}-{max_event_seq}`。通知游标照常推进（每个挂起事件只消费一次），DB 去重键兜底防重复。无父会话的编排不凭空建会话，以 `task.verify_stalled` 事件流与 UI 事件面板为准。
   - **人工收场衔接**：任务卡在 `verifying` 时，`finish_task` 与 `orchestration/task/verdict` 均允许 `verifying → verified`（满足 D4/D5 前提）和 `verifying → failed`；人工判 `failed` 后如需重做，走既有 `retry_task` 开启新 `epoch`，新 epoch 的重试账本键不同，天然重新开始。
   - **有意设计说明（不得当作缺陷“修复”）**：重试账本保存在内存，内核重启后计数清零，会给挂起或中途失败的任务**再一轮**最多 3 次自动尝试机会（不持久化计数以避免每次状态迁移写库，也避免重启永久卡死）。跨重启不重复产生 `task.verify_stalled` 与 `task.verify_waiting` 事件，由数据库 `dedupe_key` 保证幂等。

### D4 TOCTOU 阻断：源头禁覆盖 + 单语句原子条件收口

不用“先读出来比对、再调用 `finish_task` 写”的两步式校验（两步之间仍有竞态窗口），改用 SQLite 单语句条件更新：

- `Store::submit_claim` 的 `UPDATE` 条件改为 `WHERE id = ?1 AND status IN ('running','awaiting')`（去掉 `'verifying'`）。影响行数为 0 时回查当前状态：若当前为 `verifying`，返回 `Err`（文案含“核对中不可改写材料”），外部 `orchestration/task/claim` 转成错误帧、内置 `settle` 走既有 `Err` 分支打印告警而不改原 claim；其他非运行/等待态（含已终态）保持返回 `Ok(false)`，保证 `settle` 的 `task.late_artifact` 迟到产物围栏行为不变。
- 新增 `Store::task_material_raw(id)` 返回原始 `claim_json`、`evidence_json` 文本，以及 `Store::finish_verifying_if_snapshot(id, status, verdict, epoch, claim_json, evidence_json)`（`status` 仅允许 `verified`/`failed`）：

  ```sql
  UPDATE tasks SET status = ?2, verdict = ?3, lease_until = NULL, budget_remaining_ms = NULL, updated_at = ?4
  WHERE id = ?1 AND status = 'verifying' AND epoch = ?5 AND claim_json IS ?6 AND evidence_json IS ?7
  ```

  直接绑定派发/判定时读取的原始 JSON 文本（不经 `Value` 二次序列化，避免键序差异），利用 SQLite `IS` 对 `NULL` 安全的等值语义，在一条 SQL 内原子完成“仍在核对中 + epoch 未变 + 送审材料未变 + 写入终态”。机器判 `failed`、LLM 判 `verified`/`failed`、无模型 `command` 确定性 `verified` 全部走该方法；若期间任务被取消或人工裁决，返回 `Ok(false)`，不覆盖、不补发终态事件。
- **不修改 `finish_task` 的既有语义**（取消、执行失败、watchdog、人工 `failed` 等多条路径共用）。

### D5 `orchestration/task/verdict` 状态前提收紧（决策 2）

- 方法名、请求字段名、`actor`/`note` 参数保持兼容（`manifest.json` 参数契约不变）。
- `verdict = "verified"`：**仅限当前 `status = 'verifying'`**。新增 `Store::finish_task_if_status(id, status, verdict, from_status)`（单条 `UPDATE ... WHERE id = ?1 AND status = ?2`）原子执行。未命中时回查任务：若已终态返回原文案 `"任务已终态，不能重复裁决"`，否则返回 `"仅核对中（verifying）的任务可裁决为 verified，当前状态：{status}"`。外部文档化正道 `orchestration/task/claim`（先置 `verifying`）→ `orchestration/task/verdict` 完全不受影响。
- `verdict = "failed"`：保持不限来源（`pending`/`running`/`awaiting`/`verifying` 均可人工判失败止损），`finish_task` 不变。
- `note` 仍可选（不强制必填，避免本批破坏对外契约）；人工 `task/verdict` 产生的 `task.verdict` 事件 `payload` 增加 `"override": true`，其余字段与去重键格式不变。`note` 必填与集成文档契约版本同步推迟到 P0.5。

### D6 核对调用去外层硬超时与温度参数化

- `worker/complete.rs` 删除 `tokio::time::timeout(120s, ...)` 外层整轮超时（与 AGENTS“判活看有没有输出、不加整轮超时”一致）。兜底由 provider 层 reqwest `read_timeout(UPSTREAM_READ_SECS = 120s)` 承担：`provider/client.rs` 与 `provider/stream.rs` 均配置读空闲超时，每读到数据即重置；完全静默超过读空闲上限会产生上游超时错误，经 `complete` 的 `rx.recv()` / `delta?` 作为 `Err` 返回，再由 D3 的退避/挂起处理，而不是直接把任务判 `failed`。
- `complete` 改为接收 `temperature: Option<f64>`（并在内部 `complete_with_read_timeout` 允许测试注入读空闲时长）：核对 `verify` 传 `Some(0.0)`（只降低采样方差，不宣称消除上下文锚定或保证推理模型跨批处理可复现），`execute` 降级与 `verify_window` 保持 `Some(0.2)` 原行为。
- 核对继续使用非 agent 循环的单次 `complete`（无工具），不改走 `run_turn`：一是不违反 AGENTS“`run_turn` 唯一 agent 循环”裁定（核对不是多轮工具 agent），二是 `run_turn` 的 `RequestCheck` 走 `Delivery` 而 `Delivery::check_worker` SQL 硬编码 `t.status='running' AND t.kind='llm'`，且上下文超窗自动压缩会写会话消息，均与 `verifying` 核对语义冲突。保持单次 `complete` 后，protected 路径的 `Review` `RequestCheck` 原样保留，非 protected 路径传 `None` 与现状一致。

### D7 核对模型解析与知识授权红线（`review` 优先、不可用回退、protected 锁指纹）

`LlmWorker` 新增 `resolve_for_verify(&self, task: &TaskRow) -> Result<VerifyRoute>`，返回 `(endpoint, model, independent, review_fallback_reason)`，`verify` 与 `can_verify` 共用同一解析，保证“`can_verify` 为真”与“实际能派发模型”一致（不再复用只看 `is_default` 端点的 `worker.available()`）：

- protected scope（`knowledge::delivery::scope::protected(store, &task.scope_id)` 为真）：**始终走 `resolve_for(task)`**，`independent = false`，`review_fallback_reason = None`，请求携带 `Review` `RequestCheck`。原因：`Review` 校验请求 `(endpoint, model)` 指纹必须等于知识授权接收端指纹；若因 `review` 角色绑定把核对请求发往另一个未获授权的模型，轻则报“核对授权已变化”核对失败，重则把 protected 知识发往未授权端点泄密。`Review` 授权失败时 `verify` 返回 `Err`，按 D3 进入退避/挂起（不静默绕过授权）。
- 非 protected scope：
  - 查 `settings_roles::find(&store, "review")` 的非空 `model`（内置默认 `model = ""` 视为未绑定）。
  - 有绑定：调用 `models.resolve_explicit(&endpoints, bound_model)`。成功 → 使用该核对端点与模型，`review_fallback_reason = None`；`independent` 按作者模型（`task.claim["model"]` 非空字符串，其次 `task.model` 非空字符串）与核对模型是否不同计算，作者模型未知时记 `true`（显式独立角色路由）。若返回 `Err`（模型已下线/不在目录），**回退** `resolve_for(task)`，置 `independent = false`，`review_fallback_reason = Some("review 绑定模型 {bound} 不可用，已回退默认解析链：{err}")`，不阻断核对。此处对 ADR 0040 D6“显式模型不可用报错不静默回落”做核对专用有界偏离，原因是核对失败会误伤执行任务，且偏离明确以 `independent=false` + 事件字段留痕，不冒充独立核对。
  - 未配 `review` 模型：走 `resolve_for(task)`，`independent = false`，`review_fallback_reason = None`。`resolve_for` 本身严格性保持不变（ADR 0040 D6 及既有 `role_routing` 测试不动）。
  - 用最终核对模型跑 `complete`；protected 路径继续构造 `Review { store, task, endpoint: &ep }` 作为 `RequestCheck` 传入 `complete`，由于 `ep/model` 来自 `resolve_for(task)`，指纹与 `Review::prepare` 预期一致。

### D8 非目标与后续批次设计边界（P0.5 / P1 写死约束，本批不实现）

以下事项**不在本批实现**，在此写死后续设计约束，避免后续实现走样：

- P0.5（权限与对外契约收紧，需独立 ADR）：
  - `orchestration/task/verdict` 的 `note` 必填与 `docs/integration/README.md`、`manifest.json` 契约同步更新。
  - RPC 调用来源与内部执行主体绑定：`actor` 字符串不可作鉴权凭据；同 OS 用户运行的 worker 子进程可读 `endpoint.json` 握手 token，因此“RPC 校验 token/actor”不构成安全边界，必须区分内部 worker 通道与外部客户端通道（或独立监听面/凭据隔离）。
  - `run_script` 在 `audit_only` 下直接放行、子进程与内核同 OS 用户可越界改 worktree 外文件的问题，需收敛 `audit_only` 放行语义与 `TurnPolicy` 白名单工具面（当前只有 `deny_tools` 黑名单）；这些涉及授权/行为契约变更，另起 ADR 裁定，不用字符串黑名单冒充沙箱。
- P1（内核确定性取证器与证据回查，本批不实现）：
  - 内核取证循环界定为 `collect → verify → 补采`：**最多 1 轮补采，即同一任务单次核对周期内总计最多 2 次 `complete` 调用**；补采后仍为 `unknown` 立即转入 D3 挂起（或计入 D3 重试账本），禁止无限 `collect/verify` 循环。
  - 证据切片必须取自 `isolation::finalize` 提交后的 **git 树**（`git show` / git diff 读提交对象），不读可变工作区；每段切片携带 `content_hash`，核对返回后复核哈希未变才采纳模型结论。
  - 判分脚本/测试资产与作者工作区隔离、干净副本重跑测试属于 P1 能力；本批 D1 只固化退出码/`timed_out` 与状态/非空判据，不宣称在 `isolation=none` 或无测试脚本场景下具备防作弊 oracle。
- P2（采样校准与结构化输出）：provider 当前无 logprobs 解析，无法做 logprob 差校准；后续只能先做离线评测集与多次采样一致率评估。`ChatRequest` 当前无 `response_format` 字段，后续加约束解码需做 provider 能力探测与降级（本批单次 `complete` 无工具循环，若未来给核对加工具，约束解码只能在最终无工具轮启用）。

## 兼容性

- 不新增或删除 RPC 方法，不改请求字段名与可选性，不改 `tasks.status` 取值集合与 `finish_task` 语义。
- 改变的状态语义（行为收紧）：`llm` 在无核对模型时不再自动 `verified`；`command` 非零退出或超时在核对阶段一律 `failed`；LLM 核对 `Err`/`unknown` 不再判 `failed` 而是退避/挂起；`orchestration/task/verdict` 的 `verified` 仅限 `verifying`；`submit_claim` 在 `verifying` 期间拒绝覆盖。
- 兼容的事件 payload：`task.verified` 保留 `"harness": "llm"`（LLM 核对通过时）、`"model"`、`"verdict": "pass"`；`task.failed` 保留 `"harness"`、`"verdict": "fail"`；新增字段均为增量字段。

## 测试用例清单

按 `apiarist-test-case-design` 与 `docs/design/rust-test-authoring-spec.md` 编写；测试函数名为裸描述句、AAA 结构、断言带失败消息；涉及异步派发的测试用 `#[tokio::test]` 与有界轮询，退避与空闲超时测试通过注入时间/退避时间戳/读超时完成，不真实等待秒级到分钟级超时。

| 编号 | 功能点 | 基准 | 前置 | 步骤 | 期望 | 层级 |
|---|---|---|---|---|---|---|
| VT-01 | 非零退出码不可被模型翻案 | D1 | `command` 任务退出码 1 但 `claim.status="succeeded"`，注入 `can_verify=true` 的 spy worker | 提交 claim 后 tick 并等待结算 | 任务 `failed`；spy `verify` 调用次数为 0；事件 `task.failed` | 集成（编排） |
| VT-02 | 命令超时必败 | D1 | `command` 任务 evidence `timed_out=true`、`exit_code=0` | 提交 claim 后 tick | 任务 `failed`，不调模型 | 集成（编排） |
| VT-03 | `claim.status=failed` 机器拦截 | D1 | `llm` 任务 claim `status="failed"`，有可用核对 worker | tick 结算 | 任务 `failed`，不调模型 | 集成（编排） |
| VT-04 | 空证据恒败 | D1 / FR-ORCH-26 | `llm` 任务 evidence `[]` | 提交后 tick | 任务 `failed`，不会 `verified` | 集成（既有更新） |
| VT-05 | 无 worker 时 `llm` 不自动放行 | D2 | `Orchestrator::new` 无 worker，`llm` 提交合法 claim | 连续多次 tick | 始终 `verifying`、scope 未 done；`task.verify_waiting` 仅 1 条；0 次模型调用 | 集成（编排） |
| VT-06 | 无 worker 时 `command` 确定性通过 | D2 | `Orchestrator::new` 无 worker，`command` `exit_code=0`、未超时 | 提交后 tick | `verified`，payload `harness="deterministic"` | 集成（编排） |
| VT-07 | 核对端点恢复后自动继续 | D2 | 先用无 worker 让 `llm` 进入 `verify_waiting`，随后可替换 worker 或注入可控 `can_verify` 开关 | 切换 `can_verify=true` 后再 tick | 进入 LLM 核对并最终 `verified` | 集成（编排） |
| VT-08 | LLM `Fail` 直接失败不重试 | D3 | 核对 worker 返回 `VerifyVerdict::Fail` | tick 并等待终态，再多跑几轮 tick | 一次即 `failed`；`verify` 调用次数为 1 | 集成（编排） |
| VT-09 | `Unknown` 退避不重发、耗尽挂起 | D3 | 核对 worker 返回 `Unknown`，注入可控时钟/退避时间戳 | 连续触发退避到期与未到期 tick | 未到期不重发（次数保持 1）；到期后重试共 3 次后 `stalled`，状态保持 `verifying`，不再调模型；`task.verify_stalled` 仅 1 条 | 集成（编排） |
| VT-10 | `Err`（端点/解析故障）不判任务失败 | D3 | 核对 worker 返回 `Err` | tick 并等待第 1 次失败入账 | 任务仍 `verifying` 而非 `failed`，记录退避 `next_at_ms` 与 `task.verify_retry` | 集成（编排） |
| VT-11 | 退避纯函数间隔与上限 | D3 | `verify_policy` 初始状态 | 注入 `t=0`、`t=1s`、`t=5s` 等时间点推演 | 退避窗口内不可派发，5s 后可第 2 次、再 15s 后可第 3 次，第 3 次失败后 `stalled` | 单元（纯函数） |
| VT-12 | 重试账本按 epoch 隔离 | D3 | 任务旧 epoch 已 `stalled`，随后进入新 epoch | 触发新 epoch 核对 | 新 epoch 可重新派发，不受旧账本影响 | 单元 / 集成 |
| VT-13 | 重启式新实例账本重置但事件去重 | D3 | 同一 Store 先跑至 `stalled` 发出 `task.verify_stalled`，再新建 Orchestrator 实例 | 新实例继续 tick | 账本清零允许再尝试；`task.verify_stalled` 因 `dedupe_key` 仍只有 1 条 | 集成（编排） |
| VT-14 | 挂起任务人工判 `verified` 收场 | D3 / D5 | `llm` 任务停在 `verifying`（无 worker 或 `stalled`） | 调 `orchestration/task/verdict` `verified`（不带 `note`） | 成功变 `verified`；事件 `task.verdict` `payload.override == true`，`note` 为 Null；不再发过期挂起通知 | 集成（RPC） |
| VT-15 | `submit_claim` 核对期禁覆盖 | D4 | 任务已 `verifying` 且已有 claim A | 再次提交 claim B | 返回 `Err`（含“核对中不可改写材料”），库内 claim 仍为 A | 单元/存储集成 |
| VT-16 | `submit_claim` 非运行态 `Ok(false)` | D4 / 兼容 | 任务已终态（`verified` 或 `failed`） | 调 `submit_claim` | 返回 `Ok(false)`，不报错 | 单元/存储集成 |
| VT-17 | 快照条件原子收口 | D4 | 任务 `verifying`，持有快照 S0 | 分别篡改 epoch、claim、evidence、status（置 cancelled）后调 `finish_verifying_if_snapshot` | 全部返回 `Ok(false)` 且状态/材料不被覆盖；仅完全匹配时返回 `Ok(true)` | 单元/存储集成 |
| VT-18 | `task/verdict` 禁止非核对中写 `verified` | D5 | `pending` 与 `running` 任务 | 调 `orchestration/task/verdict` `verified` | 返回错误、状态不变，错误文案指出当前状态；事件无 `verified` | 集成（RPC） |
| VT-19 | `task/verdict` 保留人工判失败兜底 | D5 | `pending` / `running` 任务 | 调 `orchestration/task/verdict` `failed` | 成功置 `failed`；重复裁决报“任务已终态，不能重复裁决” | 集成（RPC） |
| VT-20 | 挂起写父会话通知且幂等、已裁决跳过 | D3 | scope 带 `parent_session_id`，先 tick 建通知游标基线 | 产生 `task.verify_stalled` 后 tick；再裁决其中一条后再制造/重放游标外事件 | 父会话新增 1 条 `kind="system"` 中文挂起说明且含人工裁决指引；重复 tick 不重复写；已裁决任务不出现在正文中；全已裁决则不发送 | 单元/集成（notify） |
| VT-21 | `review` 绑定优先与 `independent` 判定 | D7 | 非 protected scope，配置 `review` 绑定模型 B，作者模型 A | 调 `resolve_for_verify` | 解析到 B；`independent = (A != B)`；`review_fallback_reason = None` | 单元（worker） |
| VT-22 | `review` 绑定不可用回退并留痕 | D7 | `review` 绑定已下线/不存在模型，默认解析链可用 | 调 `resolve_for_verify` 与 `can_verify` | `can_verify == true`；结果回退到 `resolve_for(task)` 的模型；`independent=false`；`review_fallback_reason.is_some()` | 单元（worker） |
| VT-23 | 未配 `review` 回退默认链 | D7 | `review` 绑定 `model=""` | 调 `resolve_for_verify` | 走 `resolve_for(task)`，`independent=false`，`review_fallback_reason=None` | 单元（worker） |
| VT-24 | protected scope 忽略 `review` 绑定 | D7 | protected scope 授权模型为 A，另把 `review` 绑成模型 B | 调 `resolve_for_verify` | 仍解析到模型 A，`independent=false`，`review_fallback_reason=None`（不换模型） | 单元（worker） |
| VT-25 | `parse_verdict` 三态与兼容别名 | D3 | 输入 pass/fail 别名、`unknown`/`uncertain`/`无法确定`、`maybe`、非法文本 | 调 `parse_verdict` | 别名映射正确；`unknown` 族映射 `Unknown`；`maybe` 与空文本为 `Err` | 单元（解析） |
| VT-26 | 核对提示词去锚定且保留兼容锚点 | D3 | 带 claim、截断产物与长正文的任务 | 调 `build_verify_messages` | system 含三态 JSON 且 `"reason"` 在 `"verdict"` 前；保留正文提取/200 字符/不因缺 CLAIM 判 fail 锚点；user 中任务定义 < 证据 < 产物清单 < 完成声明，且完成声明标注“作者单方自述” | 单元（提示词） |
| VT-27 | `complete` 活跃慢流不被整轮/读空闲掐断 | D6 | 本地环回 SSE 服务每 35ms 发一块、共 16 块（约 560ms）；`CompleteOptions.read_timeout = 200ms` | 调 `complete(models, endpoint, model, messages, opts, None)` | 收全 JSON 并返回 `Ok`，总耗时 > 200ms 证明无整轮超时 | 集成（本地 HTTP） |
| VT-28 | `complete` 完全静默触发空闲超时 | D6 | 本地环回 SSE 服务发首块后静默 900ms；`CompleteOptions.read_timeout = 200ms` | 调 `complete(...)` 并计耗时 | 返回 `Err`（含超时提示），总等待显著短于 900ms 静默期 | 集成（本地 HTTP） |
| VT-29 | 既有核对与窗口核对不回归 | 全部兼容契约 | 既有 `worker::tests`、`orchestrator::tests`、`knowledge` 交付核对测试 | 跑定向测试模块 | 除显式更新契约预期的用例外全部通过（含 `verify_window`、protected `Review` 授权/撤销测试） | 回归 |

## 参考

- 外部治理原则参考（防奖励篡改、证据与权限分离、独立核对者）：Anthropic *Harness design for long-running application development*（https://www.anthropic.com/research/harness-design-long-running-apps）。
- 仓内约束：`AGENTS.md`（`run_turn` 唯一循环、单轮 max_tokens、禁整轮超时、300 行红线、快照回滚纪律）、`CONTRIBUTING.md` §4、`docs/design/rust-test-authoring-spec.md`。
