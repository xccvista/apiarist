# ADR 0035 · 本地模型 fleet 波次并发语义：按网关模型互斥、同模型 8 并发

日期：2026-12-19 · 状态：`USER 纠正落地`（用户明确纠正 radiance 部署与并发语义）
关联：[ADR 0033](0033-local-model-delegation-routing-and-single-flight.md)（D1/D2 继续有效；本文修订其 D3/D4）、
[ADR 0022](0022-model-pairing.md)（模型配对与 `resolve_for` 解析链）
上游文档：[本地模型社区调研与专项任务委派提示词 v2.2](../design/local-model-delegation-prompt.md)、
[apiarist-local-model-delegation skill](../../.agents/skills/apiarist-local-model-delegation/SKILL.md)

## 1. 背景

ADR 0033 D3 把本机本地模型部署误判为「单槽调度、任意时刻只能响应一个模型请求」，
并以进程级 `Semaphore(1)` 单飞闸门与派发层 `concurrency: 1` / 禁用 `fanout` / 仅 `pipeline`
或线性 `deps` 的纪律落地。2026-12-19 用户纠正真实部署语义：

1. 本机通过 **radiance** 部署模型服务，使用 **fleet 模式（轮转）**：每一波次调度只能调用
   `qwen4-35b-a3b-iq8r` 或 `qwen3.8-27b` 其中一个模型；两个模型同时/交替混用会触发轮转。
2. **每波次内调用可以并发**，radiance 服务支持 **8 并发**。
3. **波次（wave）是 DAG 同一级（同一拓扑层）可协调并发的批次**；DAG 负责任务流转（`deps`
   决定任务何时放行）。此前把单 scope 当作「一波」、把 `concurrency` 强制为 1 的做法会把 DAG
   同层本可并发的同模型任务错误串行化。

原单飞闸门只允许 1 条流在途，无法发挥同模型波次的 8 并发能力；同时契约/schema 里的
`concurrency` 上限仍是 1–5（外部策略 `maxConcurrency` 默认 2、范围 1–5），因此内核闸门、
派发提示词与文档必须分层表达「radiance 8 并发服务能力」与「apiarist 当前有效并发上限」。

## 2. 裁定

### D1 内核闸门改为按网关分组的 fleet 模型波次闸门

- `crates/apiarist-core/src/provider/inference_gate.rs` 改为进程级注册表
  `HashMap<base_url（去尾斜杠）, Arc<FleetGate>>`：每个网关独立维护
  `active_model: Option<String>`、`in_flight: usize` 与 `tokio::sync::Notify`。
- 规则：
  - `in_flight == 0`：任意模型可进入并成为 `active_model`，`in_flight = 1`；
  - 与 `active_model` 相同模型且 `in_flight < FLEET_MAX_CONCURRENCY`（常量 8）：允许并发进入；
  - `active_model` 不同：等待当前模型全部在途流归零（`in_flight == 0` 清空 `active_model`）后
    才唤醒竞争者重新判定；第 9 条同模型请求同样异步排队。
  - 排队异步等待、不报错；不新增依赖（沿用 tokio `sync` 与 std）；锁只走
    `crate::sync_ext::MutexExt::lock_recover`；生产代码无 `unwrap`/`expect`/`panic`。
- `provider::stream_checked` 在 `retry::send_checked` 发起 HTTP 请求前调用
  `inference_gate::acquire(base_url, &req.model).await`，拿到 `FleetPermit` 后移入解析 SSE 的
  `tokio::spawn` 任务持有，直到流结束、上游错误、读超时或接收端 drop 导致任务退出才 drop 并释放。
  不能在拿到响应头时释放——此时服务端仍在生成。
- 覆盖范围与不覆盖范围沿用 ADR 0033 D3：所有流式 chat completion 经 `stream_checked`；
  `/props`（`tool_profile::detect`）与 `/models`（`provider::list_models`）元数据探测不经过；
  其它 apiarist 内核进程、其它客户端直连网关不受本闸门约束。

### D2 DAG 波次与单模型并发纪律（修订 ADR 0033 D4）

- **波次定义**：编排数据结构仍是 DAG；波次是 DAG 同一级（同一拓扑层）可协调并发的任务批次。
  节点层级按 `wave(n) = 1 + max(wave(deps(n)))`（无 `deps` 为第 1 波）计算。
- **同一波次只用同一模型**：同一波次内所有 `llm` 任务必须显式 `model` 为
  `qwen3.8-27b` 或 `qwen4-35b-a3b-iq8r` 之一且完全相同；禁止同层混用两个模型或同时派发两个模型。
- **波次内允许并发**：同一波次独立任务可并行；`concurrency` 取
  `1..=min(8, 本波任务数, apiarist 现有上限 5, 外部策略 maxConcurrency)`；
  `mode` 单层并行用 `fanout`，线性链用 `pipeline`，多层多节点用 `custom` + 显式 `deps`。
  本轮不扩大 apiarist 既有 schema/策略/UI 的 `concurrency` 与 `tasks` 上限（仍为 1–5 / 最多 5 张，
  外部策略 `maxConcurrency` 默认 2、`maxTasksPerWorkflow` 默认 3）；radiance 的 8 并发由内核闸门
  按网关整体约束，实际单 scope 有效并发受 `min(8, 5, 策略上限, 本波任务数)` 限制。
- **跨模型换波**：不同模型必须放到不同层级波次；换模型时下一波每张卡都应依赖上一波全部任务
  （`custom` 全量 `deps` 或 `pipeline` 线性链的下一层），由依赖门控保证上游全部 `verified` 后
  下一波才 ready；执行与反审仍串行接力，不并行双跑。
- **单活跃 scope 保留**：同一时刻仍只保留一个活跃 scope，已有未终态任务/活跃 scope 时不新建
  scope、不追加任务；波次由该 scope 内 DAG 层级推进。超过 5 张卡时按批分 scope，上一 scope
  终态后再建下一批。此纪律避免多个 scope 在波次边界外交叉抢模型、造成模型轮转。
- **职责分层**：内核 fleet 闸门只强制进程内「同一网关当前一个模型、同模型 ≤8 并发」并排队；
  它不读取 DAG、不判断波次。同波同模型由派发层（skill / 提示词）保证；网关仍可能因同模型
  新请求抢先而让等待中的另一模型不保证 FIFO，因此更要求同层不混模型。

### D3 文档与 skill 同步

以下文件改为同一口径（波次 = DAG 同级、同波同一模型、波次内并发、跨模型分波）：

- [local-model-delegation-prompt.md](../design/local-model-delegation-prompt.md) v2.2
- [apiarist-local-model-delegation](../../.agents/skills/apiarist-local-model-delegation/SKILL.md)、
  `apiarist-usage`、`apiarist-task-submit`、`apiarist-models` 四份 skill，及宿主同步副本
- [agent-service-usage.md](../design/agent-service-usage.md)、[integration/README.md](../integration/README.md)、
  [04-kernel-runtime.md](../design/tech/04-kernel-runtime.md)、[15-orchestration-domain.md](../design/tech/15-orchestration-domain.md)、
  [docs/changes/README.md](../changes/README.md)、`docs/integration/manifest.json`
- ADR 0033 顶部加后续更正说明（D1/D2 有效，D3/D4 由本文修订），原 ADR 原文保留作历史依据；
  ADR 0022 §4 修订记录补指向本文。

## 3. 取舍与已知边界

- **排队而非报错**：模型不匹配或超过 8 并发时请求异步等待；长流占用会导致核对/另一模型请求延后，
  调用方若需上限应在更外层加超时，或缩短链/降低并发。
- **闸门是进程内且按 `base_url` 字面分组**：同一机器上另一 apiarist 进程、其它客户端或手工
  curl 直连网关不受约束；同一网关用不同地址别名（如 `localhost` 与 `127.0.0.1`）会被视为不同
  闸门，配置时应保持 `base_url` 一致。本闸门对所有端点（不只 loopback）按 `base_url` 应用同规则。
- **无跨模型 FIFO 公平保证**：当前模型归零时多个等待者竞争，同模型新请求可能抢先使另一模型
  再等一轮；派发层以「同波同模型、跨模型分波」规避。
- **非任务卡模型调用也共用闸门**：主会话、压缩/意图识别/`models.check`、任务语义核对、
  `verify_window`（默认端点首模型）都受闸门约束；由于波次模型是派发层纪律，若核对窗口用了
  另一模型，可能在波次内触发排队/切换，属于已知边界，排查时需一并考虑。
- **permit 生命周期与排队超时**：permit 随 SSE 解析任务持有；接收端 drop 后通常在下一次发送
  失败或读超时退出释放，最晚由 `UPSTREAM_READ_SECS` 收尾。排队发生在创建上游请求与 120 s 总
  超时之前，不计入上游超时。

## 4. 验收与追溯证据

| 裁定 | 源码/文档落点 | 验收用例/检查 |
|---|---|---|
| D1 同模型最多 8 并发、第 9 条等待 | `crates/apiarist-core/src/provider/inference_gate.rs` | 单测 `provider::inference_gate::tests::same_model_allows_eight_concurrent_permits` |
| D1 不同模型等待当前模型在途归零 | 同上 | 单测 `provider::inference_gate::tests::different_model_waits_until_active_model_drains` |
| D1 不同网关互不阻塞 | 同上 | 单测 `provider::inference_gate::tests::separate_gateways_have_independent_model_waves` |
| D1 HTTP 全链路 8 槽并发 + 第 9 条等待释放 | `provider/stream.rs`、`tests/provider_fleet_gate/main.rs` | 集成测试 `same_model_streams_share_eight_fleet_slots` |
| D2/D3 派生规则与文档/skill 对齐 | 上文 D2/D3 清单 | `sync_agent_skills.py`、`gen_integration_manifest.py`、`check_docs.py` |

相关文档依据：

- [ADR 0033](0033-local-model-delegation-routing-and-single-flight.md)：D1 角色绑定解析链与 D2 内置角色 prompt 仍有效；D3/D4 由本文修订。
- [ADR 0022](0022-model-pairing.md)：模型配对、`resolve_for` 解析链与「不做内核级难度启发式」仍有效。
- [local-model-delegation-prompt.md](../design/local-model-delegation-prompt.md) v2.2：社区发现、专项委派提示词与 DAG 波次规则。
- [04-kernel-runtime.md](../design/tech/04-kernel-runtime.md) §6/§10 与 [15-orchestration-domain.md](../design/tech/15-orchestration-domain.md) §6：记录 fleet 闸门对象、permit 生命周期与边界。
- [docs/changes/README.md](../changes/README.md)：ADR 0035 变更索引入口。