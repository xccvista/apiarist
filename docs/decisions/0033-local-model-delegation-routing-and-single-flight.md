# ADR 0033 · 本地双模型委派：角色绑定优先、内置角色 prompt 收紧与进程级推理单飞闸门

> **2026-12-19 后续更正**：本文 D1（`orch_create` 不再预填父会话模型 / 角色绑定优先）与
> D2（内置角色 prompt 收紧）继续有效。D3「全局容量 1 的进程级单飞闸门」与 D4「单槽 `concurrency=1`
> / 禁用 `fanout` 派发纪律」已被 [ADR 0035](0035-local-model-fleet-wave-concurrency.md) 修订：
> 本机通过 radiance fleet（轮转）模式部署，**每波次（DAG 同一级）只能调用一个模型，波次内可并发
> （radiance 支持 8 并发）**。下文保留原始裁定作为历史依据，当前实现与派发规则以 ADR 0035 与
> [委派提示词 v2.2](../design/local-model-delegation-prompt.md) 为准。

日期：2026-12-19 · 状态：`USER 指令落地`（按前两轮审计建议修改源码，用户明确要求“按照建议进行源码修改，并给出改正的文档依据，方便后续的追溯”；**D3/D4 已由 ADR 0035 修订**）
关联：[ADR 0022](0022-model-pairing.md)（模型配对策略与 `resolve_for` 解析链）、
[ADR 0020](0020-agent-execution-api.md)（主会话与 worker 同一执行面）
上游分析：[本地模型社区调研与专项任务委派提示词 v2.1](../design/local-model-delegation-prompt.md)、
[编排任务粒度规格](../design/orch-task-granularity-spec.md)

## 1. 背景

本机通过单槽调度运行两个本地模型（`qwen3.8-27b`、`qwen4-35b-a3b-iq8r`），任意时刻只能响应一个模型请求。前两轮只读审计发现三项会让本地任务失败或失控的源码缝隙：

1. **角色绑定模型被父会话模型预填抢占**：`tools/orch/create.rs` 在创建任务时读取父会话模型并执行
   `spec.model.or_else(|| session_model)`，导致 `task.model` 永远非空；`worker/backend.rs::resolve_for`
   的解析链第一级 `task.model` 直接命中父会话模型，`orch.roleBindings` 角色绑定永远轮不到，
   违背 ADR 0022 D1 的「任务显式 model → 角色绑定 → 父会话 → 默认端点」。
2. **内置角色 prompt 范围过宽**：`settings_roles/mod.rs` 的 `BUILTIN` 要求「测试与 lint 全绿」
   「检查……测试覆盖」「改完门禁全绿」，把系统级验收塞进单张任务卡，会诱导本地 worker 跑全量
   测试/lint 或扩大改动范围，与 [orch-task-granularity-spec.md](../design/orch-task-granularity-spec.md)
   的粒度闸门（单文件、≤60–80 行、≤3 条可检查验收）和「要完整、要有测试、要跑通 CI」反例冲突。
3. **调度层 `concurrency=1` 不是全局单槽**：`orchestrator/tick.rs` 的并发上限只统计单个 scope 内
   `status='running'` 的任务；不同 scope 各自独立。任务进入 `verifying` 后不再计入 running，
   下一张 pending 卡可启动，而 `dispatch_execution`、`dispatch_verification`、`verify_window`
   分别 `tokio::spawn` 发起模型请求，`verify_window` 还走 `resolve_default()` 的默认端点首模型。
   单靠 `concurrency=1` 无法保证同一时刻只有一条模型推理流在途。

## 2. 裁定

### D1 `orch_create` 不再预填父会话模型

- `tools/orch/create.rs` 只使用任务卡显式给出的 `spec.model`；未指定时 `task.model = None`，交由
  `worker/backend.rs::resolve_for` 按 ADR 0022 D1 现有链解析：`tasks[].model` → 角色绑定 model →
  父会话 model → 默认端点首模型。`human` 决策节点创建分支保持不变。
- `tools/orch/mod.rs` 的 `orch_create` schema 中 `model` 描述同步改为「缺省走角色绑定模型，再回落当前会话模型」；
  `worker/backend.rs` 中「工具创建面已预拷会话模型」的过期注释同步修正。
- 显式 `tasks[].model` 仍优先于角色绑定（ADR 0022 D1 不变）；`agent_service` 的独立解析链不受本次改动影响。

### D2 内置角色 prompt 收紧到任务卡范围

`settings_roles/mod.rs` 的 `BUILTIN` 四档改为任务卡边界内的窄职责，不再要求全量门禁或测试覆盖：

- `research`：只依据任务卡内联材料只读提取，结论逐条标 `文件:行号`，不改文件，缺证据写 `UNKNOWN`。
- `implement`：只按任务卡做指定单文件窄改，只跑任务卡列出的定向检查；不跑全量门禁；不新增依赖、不改接口；做不完立即停止并报告。
- `review`：只读审查任务卡指定的单个文件或 ≤80 行 diff，最多列 3 条问题且带 `文件:行号` 与原文引用；无问题也须写明检查项。
- `refactor`：只在任务卡指定文件内做行为不变的小结构搬移，只跑任务卡列出的定向检查；不跑全量门禁；超范围立即停止并报告。

口径来源：[local-model-delegation-prompt.md](../design/local-model-delegation-prompt.md) §5 与
[orch-task-granularity-spec.md](../design/orch-task-granularity-spec.md)。

**边界**：`settings_roles::get` 对已持久化 `orch.roleBindings` 的数据库返回已存值，不会自动迁移到新
`BUILTIN`。新装/未保存过设置的环境以及回退 `builtin()` 的路径立即生效；已有自定义设置的环境需用户
在角色绑定设置里更新或重置四档 prompt 后才获得同样边界。此限制已写入委派提示词文档，不以隐式迁移改写用户配置。

### D3 在 provider 层加进程级推理单飞闸门

- 新增 `crates/apiarist-core/src/provider/inference_gate.rs`：进程级 `tokio::sync::Semaphore`，容量 1，
  经 `OnceLock` 惰性初始化；无新增依赖（根 `Cargo.toml` 已启用 tokio `sync`）。
- `provider::stream_checked` 在调用 `retry::send_checked` 发起 HTTP 请求**之前** `acquire().await`，
  拿不到槽位就在队列中等待（不报错）；拿到响应后把 `OwnedSemaphorePermit` 移入解析 SSE 的
  `tokio::spawn` 任务内部持有，直到流正常结束、上游错误、读超时或接收端已 drop 导致任务退出才释放。
  **不能只在拿到响应头时释放**——此时服务端仍在生成，双模型仍会并发。
- 覆盖范围：所有流式 chat completion 调用，包括主会话与 worker 回合（`endpoint/overflow.rs` →
  `agent/turn.rs`）、单次补全/任务核对/窗口核对（`worker/complete.rs`）、`provider::stream_chat`
  的其它消费者（压缩、意图识别、`models.check`）。同一进程内所有端点（含远程端点）的流式对话都会串行。
- **不覆盖**：控制面元数据探测 `/props`（`tool_profile::detect`）与 `/models`（`provider::list_models`）。
  它们不是生成请求，也未经 `stream_checked`；本闸门不承诺对它们排队。

### D4 调度层与提示词层的职责边界

- `orchestrator` 的 scope 级 `concurrency` 保持不变（`orch_create` 默认 1，数据库 schema / DEMO 参数默认 3），
  本次不改任务状态机，不把 `verifying` 塞回并发计数。
- 单飞闸门只保证「同一时刻至多一条 chat completion 流在途」，不保证同一模型连续执行：多 scope 仍可能
  在回合边界交错（A 回合 1 → B 回合 1 → A 回合 2），窗口核对也可能在 worker 两回合之间排队插队，
  造成本地双模型反复换载或排队延迟。因此派发层仍保持
  [local-model-delegation-prompt.md](../design/local-model-delegation-prompt.md) §2.4 的单 scope /
  `concurrency=1` / `pipeline` 或显式线性 `deps` 纪律；依赖门控要求上游全部 `verified` 后才放行下游。

## 3. 取舍与已知边界

- **排队而非报错**：槽位被占用时调用线程/任务异步等待；若一条长流占槽，窗口核对或另一 scope 的请求会延后，
  可能接近/触及调用侧超时。按单槽硬件语义，这是正确的串行化，但提示词仍要求派发前确认无活跃任务。
- **闸门是进程内的**：同一台机器上若另开一个 apiarist 内核进程、其他推理客户端或手工 curl 直连网关，
  本闸门管不到；只约束本进程内的 `stream_checked` 流。
- **远程端点也被串行化**：当前按单槽本地部署假设实现为全局容量 1，不区分端点；若未来需要远程并行，
  需另立 ADR 引入「按端点/本地集合配置闸门」而不是默默放宽。
- **permit 生命周期跟流任务**：接收端被 drop 后，解析任务通常在下一次发送失败或读超时时退出并释放槽位；
  若上游静默挂起，最晚由 `UPSTREAM_READ_SECS` 读超时收尾。
- **排队等待不在上游 120 s 超时内**：闸门在创建 HTTP 客户端请求之前等待，`complete.rs` 的 120 s `timeout` 也包在
  `stream_checked` 返回之后；因此槽位排队时间由上游流长度决定，调用方若需上限应在更外层加超时或缩短串行链。

## 4. 验收与追溯证据

源码落点与对应测试：

| 裁定 | 源码落点 | 验收用例 |
|---|---|---|
| D1 | `crates/apiarist-core/src/tools/orch/create.rs`、`tools/orch/mod.rs`、`worker/backend.rs` | `tools::orch::tests::orch_create_keeps_explicit_model_and_leaves_default_to_resolver`、`worker::tests::role_binding_priority::resolve_for_role_binding_beats_parent_session_model` |
| D2 | `crates/apiarist-core/src/settings_roles/mod.rs` | `settings_roles::tests::builtin_role_prompts_stay_within_task_card_scope` |
| D3 | `provider/inference_gate.rs`、`provider/mod.rs`、`provider/stream.rs` | 原集成测试 `tests/provider_single_flight/main.rs::second_chat_stream_waits_until_first_stream_finishes`；该闸门已由 ADR 0035 改为按网关 fleet 闸门，验收见 `tests/provider_fleet_gate/main.rs::same_model_streams_share_eight_fleet_slots` 与 `provider::inference_gate::tests::*` |

相关文档依据：

- 外部 Agent 按需入口（skill，已自动收录 `docs/integration/manifest.json` 的 `skills` 段）：[apiarist-local-model-delegation](../../.agents/skills/apiarist-local-model-delegation/SKILL.md)。
- [ADR 0022](0022-model-pairing.md) §4 修订记录：确认本次只是让既有 D1 解析链在 `orch_create` 路径真正生效，不改变模型配对裁定。
- [local-model-delegation-prompt.md](../design/local-model-delegation-prompt.md) v2.1：同步修复后的机制口径（角色绑定生效、内置 prompt 已收紧、provider 单飞闸门已落地及其边界）。
- [04-kernel-runtime.md](../design/tech/04-kernel-runtime.md) §6 / §10：记录 `provider::stream_checked` 的进程级单飞闸门与 permit 生命周期。
- [15-orchestration-domain.md](../design/tech/15-orchestration-domain.md)：worker 解析链与 scope 默认值仍以代码/表结构为准，本次不改调度状态机。