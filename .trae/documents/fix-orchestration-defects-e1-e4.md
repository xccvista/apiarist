# 方案：修复编排使用缺陷 E1–E4（E3/E4 合并「放宽限制」）

## Context

2026-12-10 用编排产品面跑「三域完整度分析 DAG」暴露 4 个 worker 执行层 / 模型集成层缺陷（已立卡台账 §8）。DAG 调度层本身实测可靠（并发派发、依赖门控、失败传播、收敛、事件账本均符合预期）；缺陷集中在「worker 撞硬上限 / 模型报错 → 整任务清零」。

用户裁定：**E1/E2 按台账已定方案修；E3/E4 从「放宽限制」角度合并处理**——模型对难任务会 legitimately 多想多调工具，不该因此撞硬上限就把已完成的工作清零。

目标：让 worker「降级 + 部分交付」而非「撞限清零」，并修掉编号竞态与错误误分类。

## 现状证据（关键代码事实，已逐一核对）

- **E4 真相**：[loop_chat/mod.rs:235](/crates/apiarist-core/src/worker/loop_chat/mod.rs#L235) 只在「正文与文件全空」才 `bail`——**有文件本就放行到语义核对**。第二轮失败是 worker 读 64 条消息却零写文件。故「单纯提预算」治标不治本，关键是「别把已写的工作清零」+「别把模型错误当零交付」。
- **部分交付缺口在错误路径**：[impl_backend.rs:72-82](/crates/apiarist-core/src/worker/impl_backend.rs#L72-L82) 仅在 loop_chat 返回 Ok 时构造 `TaskResult{status:"succeeded"}`；而 [loop_chat/mod.rs:218](/crates/apiarist-core/src/worker/loop_chat/mod.rs#L218) 的 `run_turn(...).await?` 把模型错误直接上抛、**到不了 :231 的 `completion_evidence`** → 错误时文件永不收集、[settle.rs:95](/crates/apiarist-core/src/orchestrator/settle.rs#L95) `fail_execution` 零产物。
- **E3 降级链现成**：[overflow.rs:60](/crates/apiarist-core/src/endpoint/overflow.rs#L60) 的 `is_context_overflow` 守卫已实现「裁历史工具输出 → 压缩 → 重发」两段降级（`MAX_RESENDS=2`、`trim_history_tool_outputs`、`compact_and_rebuild`）。模板拒绝可直接复用此链。
- **E2 误分类**：[sse.rs:139-147](/crates/apiarist-core/src/provider/sse.rs#L139-L147) 400 分支按 body 含 `model` 子串判「模型不存在」；模板拒绝文案含 "the model's chat template" → 落入该支。本仓无 ProviderError 枚举（裁定 anyhow + 标记类型），`ContextOverflow`（[sse.rs:99-118](/crates/apiarist-core/src/provider/sse.rs#L99-L118)）是现成标记先例。
- **E1 竞态**：[workspace_dir.rs:95-107](/crates/apiarist-core/src/orchestrator/workspace_dir.rs#L95-L107) `allocate_under` 撞号重扫只靠 `create_dir` 的 `AlreadyExists`（仅完整目录名相同才触发）；slug 不同则同编号并发双成功。调用点 [dispatch.rs:64](/crates/apiarist-core/src/orchestrator/dispatch.rs#L64) 在每任务 spawn 体内、同秒派发 → 同 stamp 撞号。
- **锁惯例**：`sync_ext::MutexExt::lock_recover`（[sync_ext.rs:54-60](/crates/apiarist-core/src/sync_ext.rs#L54-L60)）是本仓毒化恢复策略。
- **行数预算**（单文件 <300 门禁，改后均有余量）：loop_chat 255、workspace_dir 251、sse 234、overflow 285。

## 改动方案

### E1 — 交付目录编号竞态（`orchestrator/workspace_dir.rs`）
- 加进程级锁 `static ALLOC_LOCK: Mutex<()>`，在 `allocate_under` 的「扫编号 → create_dir 占坑」临界区用 `ALLOC_LOCK.lock_recover()` 串行化（内核单进程、kernel.pid 保单实例，std Mutex 足够；allocate_under 全同步 fs、无 .await，持锁安全）。
- 不改目录名格式 / 审计 / `ALLOC_ATTEMPTS` 语义。
- **测试**（内联、裸描述句命名）：`std::thread::scope` N 线程同 stamp 不同 slug 并发 `allocate_under`，断言编号唯一且连续推进。复用文件内已有 `temp_dir().join(uuid)` 模式（L211/224）。预算：锁 ~4 行 + 测试 ~20 行 → ~275，<300。

### E2 — 模板拒绝误分类（`provider/sse.rs`）
- 仿 `ContextOverflow`（L99-118）加 `TemplateRefusal` 标记结构体 + `is_template_refusal(e)` + `template_refusal(detail)` 构造（带标记，供 E3 降级用）。
- `classify_status` 400 分支（L139-147）在 `contains("model")` 判定**之前**插入模板拒绝识别（body 小写含 `chat template refused` 或 `refused this conversation`）→ 返回 `template_refusal(...)`。
- `summarize_body` 不动（160 字符已足够含 "chat template refused"，核心是修分类标签）。
- **测试**（内联、表驱动）：`(400, 模板拒绝 body)`→命中 TemplateRefusal；`(400, "unknown model")`→仍「模型不存在」（不破既有 L210-220 表）；`(400, 超窗 body)`→ContextOverflow。预算：prod ~24 行 + 测试 ~25 行 → ~283，<300（测试务必紧凑）。

### E3 — 模板拒绝降级重试（`endpoint/overflow.rs`）
- `stream()` 降级守卫（L60）：`is_context_overflow(&e)` → `(is_context_overflow(&e) || is_template_refusal(&e))`，复用现有「裁工具输出 → 压缩 → 重发」两段降级。
- 耗尽分支（L80）保留超窗诊断；模板拒绝耗尽 fall through 到 `Err(e) => return Err(e)`（带 E2 精确文案）。
- ⚠️ **假设级修复**：模板拒绝根因在模型服务端（Jinja 模板），裁剪是否奏效待 DAG 复跑验证；即便不奏效，E4 部分交付是兜底。`stream()` 依赖真实网络 `provider::stream_chat`，守卫改动不单独单测——靠 (a) sse.rs `is_template_refusal` 单测 + (b) 端到端 DAG 复跑验证。预算：~3 行 → ~288，<300。

### E4 + E3 合并 —「别清零工作」部分交付（`worker/loop_chat/mod.rs`）
- **核心（合并点）**：`:218` 的 `run_turn(...).await?` 改为 match——模型硬错误（Err）时先收 `completion_evidence`：
  - **交付目录已有文件 → 返回部分交付 Completion**（正文标注「worker 因模型端错误提前终止，以下为部分交付」+ 错误原因，files 照常进 artifacts）→ 流到 impl_backend → `TaskResult{status:"succeeded"}` → 语义核对裁定（核对器看到错误标注 + 部分文件，不足则 failed）。
  - **确实零产出 → 上抛 Err**（零交付失败）。
  - 这让错误路径与既有 tool_limit 路径（有文件即放行核对）语义对齐，统一在「别清零工作」原则下。
- **预算放宽（可选，用户可否决）**：`MAX_ROUNDS_CAP` 24 → 40，让大/难卡的自适应预算（8+文件数+selfcheck 数，常 26-30）不被 24 夹顶。⚠️ 诚实说明：**这不治第二轮「只读不写」失败**（该卡预算 18、未触顶 24；根治是 write-first 卡式，已实证并记录台账 §8/记忆），只防大卡被夹顶。值可调或不动。
- tool_limit + 文件放行逻辑（:235）不变。
- **测试**：把 :235 的「有文件即放行 / 全空才 bail」判定抽成纯函数（如 `fn empty_delivery(stop_reason, delivered, files) -> Option<String>`）以便单测三类空交付文案 + 部分交付分支；mock `run_turn` 错误成本若过高，错误路径以「DAG 复跑」验证并登记。预算：~15 行 → ~271，<300。

## 复用与一致性
- 标记类型复用 `ContextOverflow` 模式；降级链复用 overflow.rs 现有 `trim_history_tool_outputs`/`compact_and_rebuild`（不写第二份）。
- 锁用 `sync_ext::MutexExt::lock_recover`。
- 错误处理遵本仓裁定：anyhow + 标记，无 thiserror，生产代码零 unwrap/expect/panic。
- 部分交付复用现有 `completion_evidence` + `delivered_files` artifact + 语义核对链（不新造核对路径）。

## 验证
1. **定向测试**：`cargo test -p apiarist-core --lib` 跑 workspace_dir / sse / overflow / loop_chat 相关模块。
2. **全量门禁**（提交即触发）：`cargo test --workspace`（基线 1005 passed/0 failed/2 ignored，只增不减）、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`bash scripts/check_rs_lines.sh`、`python3 scripts/unwrap_scan.py --gate`。
3. **端到端**：复跑三域分析 DAG（write-first 卡式 + 钉模型），确认模板拒绝不再误报（E2）、降级或部分交付生效（E3/E4）、并发派发不再 t 号重复（E1，看交付目录命名）。
4. **登记**：新增用例数同步进 AGENTS.md §3 基线（只增不减）。

## 待用户确认（批准时可调整）
1. **E4 预算上限**：24→40 提不提？（不治「只读不写」，只防大卡被夹顶；值可调。）
2. **E3 降级重试**：模板拒绝复用「裁+压缩」链属假设级修复，做不做？（兜底是 E4 部分交付。）
3. **部分交付核对路由**：错误+有文件时标 `succeeded` 交语义核对裁定（任务可凭部分交付 verified）——推荐；还是更保守「fail 但保留产物」？

## 不在范围
- 模型服务端 Jinja 模板缺陷（根因）——需网关侧修，apiarist 只能降级 + 留证。
- 「只读不写」模型行为——write-first 卡式（已实证）解决，属派发层非内核。
- P1 资产域「覆盖前快照」缺口（分析发现、非编排缺陷）——另行立卡。