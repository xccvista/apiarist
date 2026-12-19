# ADR 0022 · 模型配对策略：强模型在协调位，快模型在 worker 位

日期：2026-12-10 · 状态：`USER` 裁定（用户 2026-12-10 批准按 mcode 调研 §3.25 建议固化）
影响：编排端点分配的默认口径；[mcode 吸收规格](../design/mcode-absorption-spec.md) §7 D9 收口
关联：[ADR 0020](0020-agent-execution-api.md)（worker 与主会话同一执行面，配对只换模型不换执行面）、
[ADR 0008](0008-tool-call-profile-strata.md)（strata 档位，与端点选择正交）

## 1. 背景

mcode 报告 §4.4 的配对实测（59 任务产品套件 + 111 任务 × 4 轮成本评估）给出明确不对称：

- worker 消耗约 90% 总 token 做有界探索与执行，协调者只占 ~10%，但协调者承担
  隐式约束识别、无歧义任务分解、按验收标准验证交付物、状态报告——这些跨任务
  判断不能再委派，直接依赖协调者模型能力。
- 固定快模型 worker、换不同协调者：强协调者三维 rubric 全胜（73.2 vs 69.6 vs 65.1）；
  配对成本 0.23×–0.45×（对比全强模型 1.00×），质量 0.676–0.689 vs 0.700。
- **角色反转更糟**：快模型当协调者 + 强模型当执行者 → 94%+ token 留在强模型侧，
  成本反超全强模型（1.08×），质量与行为 rubric 双降。
- 两种运行制式即可覆盖，无需「按任务选模型」矩阵：多任务/可委派 → 配对；
  紧耦合、歧义大或单线程长程 → 强模型 solo。

apiarist 侧现状核对（2026-12-10，只读调研）：能力面已齐——多端点配置
（`config.rs` `[[provider]]` + `default` 标志）、会话绑定 `provider_ref`+`model`、
task 表 `model` 列、worker 解析链 `worker/backend.rs::resolve_for`
（任务指定 model → 角色绑定 `orch.roleBindings` → 父会话 model → 默认端点首个模型）。
**事实上已是配对形态，缺的只是显式裁定与默认口径。**

## 2. 裁定

### D1 强模型在协调位，快模型在 worker 位 —— 固化

- **协调位** = 主会话（用户对话、意图判定、编排决策）与编排者的任务创建/验收判断。
  落点：会话绑定的 `provider_ref`+`model`，或 `default=true` 端点。
- **worker 位** = 编排派发的执行任务。落点（优先级从高到低，即 `resolve_for` 既有链）：
  `tasks[].model` 任务级指定 → `orch.roleBindings` 角色绑定（内置 implement/review
  等角色可统一绑快模型）→ 父会话 model → 默认端点。
- 推荐配置口径：`default` 端点指向强模型（兜底即协调位），`roleBindings`
  把常规执行角色统一绑到快模型端点；难任务经 `tasks[].model` 显式升档。

### D2 禁止默认角色反转 —— 固化

任何「快模型协调 + 强模型执行」的默认配置都视为反模式：实测成本反超
（1.08×）且质量降。特例仅一种：紧耦合/单线程长程工作走强模型 solo
（不派发 worker，不存在反转问题）。

### D3 不建「按任务难度自动选模型」机制 —— 裁定

mcode 明确「无需脆弱的按任务选模型矩阵」。apiarist 保持现状：模型选择是
**调用方显式意图**（任务创建时 `spec.model`、角色绑定设置、会话切换），
内核不做难度启发式。派发者（人或编排者）对任务难度有第一手判断，
自动分档反而引入不可解释的路由漂移。

### D4 本 ADR 零代码改动 —— 裁定

既有能力面（default 端点 + roleBindings + tasks[].model）已完整表达本裁定，
只固化默认口径与反模式登记。若未来要更硬（如 roleBindings 缺省即绑快模型），
须另立修订，不在本 ADR 预支。

## 3. 外部依据

- mcode 报告 §4.4（Table 10 配对成本、68/69 场 rubric 配对评估）：
  [minimax-mcode-harness-analysis.md](../research/minimax-mcode-harness-analysis.md) §3.25
- apiarist 现状证据：`crates/apiarist-core/src/config.rs`（ProviderConfig 多端点）、
  `crates/apiarist-core/src/worker/backend.rs::resolve_for`（worker 模型解析链）、
  `crates/apiarist-core/src/endpoint/prompt/mod.rs`（会话绑定模型）
- 质量点估计不构成等价证明（0.676–0.689 vs 0.700）——mcode 如实注明，
  本 ADR 的收益口径同样以 [效率台账](../research/efficiency-ledger.md) 后续两臂对照为准。

## 4. 修订记录

- **2026-12-19 — D1 解析链落地修复，见 [ADR 0033](0033-local-model-delegation-routing-and-single-flight.md)**：
  审计发现 `tools/orch/create.rs` 曾把父会话模型预填进 `task.model`，使 `resolve_for` 第一级就命中
  父会话、角色绑定档从未生效。ADR 0033 D1 删除该预填，恢复 D1 既定解析优先级
  （`tasks[].model` → 角色绑定 → 父会话 → 默认端点）；本 ADR 的配对策略、D2/D3/D4 裁定不变。
  同时 ADR 0033 D2 收紧内置角色 prompt、D3 在 `provider::stream_checked` 加进程级单飞闸门，
  用于单槽本地模型部署；D4「本 ADR 零代码改动」仅指 2026-12-10 当时状态，后续代码改动以 ADR 0033 为准。
- **2026-12-19 — 并发语义更正，见 [ADR 0035](0035-local-model-fleet-wave-concurrency.md)**：
  ADR 0033 D3 的「全局单槽 / 容量 1」与 D4 的 `concurrency=1` 被用户纠正为 radiance fleet
  （轮转）语义：每波次（DAG 同一级）只用一个模型、波次内可并发（服务支持 8 并发），
  不同模型分波次串行。模型配对策略、D1 解析链与 D3「不做内核级难度启发式」不变。
