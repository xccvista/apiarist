---
name: apiarist-local-model-delegation
description: 本地模型任务委派与 DAG 波次并发派发守则。当要把任务派给本地模型、调用 orch_create / orchestration/scope/create / 外部 Agent 的 apiarist_task_submit、做整单难度识别与角色模型选择、拆分任务卡与 DAG 波次、排查本地模型超时/漏约束/模型混用时按需加载。模型名、能力画像、并发上限与替代关系一律以 apiarist_models 实时返回为准；先过 S/M/L/X 与 G1–G7 闸门再派发；波次（DAG 同一级）只用同一模型、同波并发受该模型 maxConcurrency 限制、不同模型分波次串行；不用于远端大模型的一般问答。
---

# 本地模型任务委派与 DAG 波次并发派发

> 外部 Agent 按需入口：本文件是**可执行守则**；完整社区调研、模型画像与长版提示词见
> `docs/design/local-model-delegation-prompt.md`，裁定与源码落点见
> `docs/decisions/0035-local-model-fleet-wave-concurrency.md`（修订
> `docs/decisions/0033-local-model-delegation-routing-and-single-flight.md` 的 D3/D4），
> 与本仓模型配对总则 `docs/decisions/0022-model-pairing.md` 配套使用。

## 0. 何时用 / 何时不用

**用**：把整单或子任务交给本机模型（模型名、画像与并发上限以 `apiarist_models` 当前 `models[]` 为准）；准备调
`orch_create`、`orchestration/scope/create` 或外部 Agent 服务 `apiarist_task_submit`；
任务已失败需判断是体量、角色、模型路由还是并发问题。

**不用**：远端大模型的一般问答、单步直接回答问题、不涉及模型派发的纯命令执行。

铁律：**波次（wave）= DAG 同一级（同一拓扑层）可协调并发的任务批次；DAG 的 `deps` 负责任务流转与放行。每一波次只能使用同一个模型（从 `apiarist_models` 当前 `models[]` 实时选型）；波次内并发取 `1..=min(本波任务数, apiarist 上限 5, 策略 maxConcurrency, 该模型返回的 maxConcurrency)`；`exclusiveModel=true` 时同并发组换模型必须等当前模型排空，不同模型放到下一波并用 `deps` 做 barrier。模型名、能力画像、替代关系与并发上限一律以实时返回为准，不要照搬本技能里的旧模型示例。**
内核在 `provider::stream_checked` 有进程级并发闸门，规则来自配置并随 `apiarist_models` 返回：按 `concurrencyGroup` 分组，`exclusiveModel=true` 时同组同一时刻只允许一个模型在途（换模型要等当前模型排空），同模型在途达到该模型 `maxConcurrency` 后排队；未声明规则的端点按保守串行（上限 1）。不记录也不依赖具体部署软件的轮转细节；不含 `/props`、`/models` 元数据探测与其它进程直连。闸门不读取 DAG，派发层仍须按下文波次纪律保证同一波（DAG 同层）不混模型。运维可调用内核 `_apiarist/config/reload` 热重载 `apiarist.toml`；目录变化通过 `apiarist_models(sinceRevision)` 或 `apiarist_events(afterRevision, waitSeconds)` 观察，模型下线后按 `replacedBy[]` 改选，不重试旧模型名。

## 1. 模型画像（实时发现，不维护静态表）

> 模型会频繁增删/替换：本技能不维护静态模型画像表。真实可用的模型名、能力画像、推荐角色、替代关系（`notices[].replacedBy`）与并发约束（`maxConcurrency` / `exclusiveModel` / `concurrencyGroup`）**一律以 `apiarist_models` 实时返回为准**；模型已下线会返回 `MODEL_RETIRED`，按 `replacedBy[]` 改选。

- 选型：先看 `capabilities.tags/useCases` 是否匹配任务，再看 `strengths/limits`、`contextWindow`、`vision`、`toolCalling/reasoning` 与 `recommendedRoles`；并发取 `maxConcurrency`，同组换模型看 `exclusiveModel` 与 `concurrencyGroup`。
- 拆卡：硬约束放第一屏并用短句编号，每卡一个交付物；机械/窄任务切成小卡，证据审查类任务选 `tags` 含 review/research 且 `limits` 标明适合的模型；查不到证据写 `UNKNOWN`。
- 拿不准或当前可见模型都不匹配 → 不派本地模型，交主会话/强模型或先澄清。
- 观察变更：`apiarist_models(sinceRevision)` 或 `apiarist_events(afterRevision, waitSeconds)`；运维热重载 `apiarist.toml` 后无需重启即可看到新 `catalogRevision` 与 `model.*` 事件。

## 2. 第一步：整单难度识别（派发前必做）

先在回复里输出一行：

```text
【整单评估】档位:S/M/L/X | 文件~N | 改动~N行 | 约束~N条 | 不确定性:低/中/高 | 路线:主会话直做/单卡/单 scope 多波 DAG/先追问
```

- `S` 单点：≤1 文件、≤60 行、≤2 函数、≤3 条验收、需求全明确 → 1 张卡。
- `M` 中等：≤2 文件、≤120 行或 2–3 个有序步骤 → 拆成 2–3 张卡，按 DAG 层级落波（同波可同模型并行，跨波可设 deps 换模型）。
- `L` 复杂：>2 文件、>120 行、≥4 步或验收 >3 条 → 拆成 3–5 张/波；超过 5 张分批，每卡仍须满足 S/M 体量。
- `X` 不委派：需求有歧义、跨文件语义重构、开放式排障、需要设计决策、验收主观、先读大量未知文档/「调研整个模块」→ 主会话澄清/定方案或强模型 solo。

`X` 不调用任何编排创建；`S/M/L` 才进入下一步。不要在回复里只写「已评估」，必须留下这行可核对结论。

## 3. 第二步：角色选择与模型路由（role 与 model 分开）

1. `role` 只用内置四键，每卡一个；按 `apiarist_models` 返回的 `recommendedRoles`、`capabilities.tags`、`useCases`、`strengths`、`limits` 选当前模型（不照搬固定模型名）：
   - `research`：只读事实/出处，不改文件；单文件机械提取选 `tags` 含机械提取/只读扫描的模型，语义归纳或高利害证据选 `limits` 标注适合保守核对的模型。
   - `implement`：单文件窄改；判断/正确率敏感选 `recommendedRoles` 含 implement 的模型，纯机械单点选 `tags` 含 narrow-edit/mechanical 的模型。
   - `review`：只读审查单个文件或 ≤80 行 diff，最多 3 条问题且带 `文件:行号`；选 `recommendedRoles` 含 review 且 `tags` 匹配证据审查的模型。
   - `refactor`：仅单文件、行为不变的小结构搬移；跨文件语义重构不派。
2. **每张 LLM 卡显式写 `model`**（只用 `apiarist_models` 当前 `models[]` 里存在的完整模型名）。内核 worker 的解析链为
   `tasks[].model → 角色绑定模型 → 父会话模型 → 默认路由（配置 default_model，缺省为默认端点首个 active 模型）`；外部 Agent 服务（ADR 0032）的解析链为
   `tasks[].model → 角色绑定模型 → 默认路由`（**没有父会话模型一级**，解析结果显式写回内核任务）。
   显式 `model` 优先，必须与所选 `role` 的绑定模型一致，未确认本机绑定时不得依赖 role 自动切模型。前三级只要写了模型名就必须命中当前可用清单，**不可用或已下线（`MODEL_RETIRED`）直接报错、不静默回落**。
3. 内置四档角色 prompt 已收紧到任务卡范围（只跑任务卡列出的定向检查，不跑全量门禁）；
   若本机曾持久化旧 `orch.roleBindings`，旧设置不会自动迁移，先用角色设置确认或重置。
4. 走**外部 Agent 服务**（MCP/CLI）时：先调 `apiarist_capabilities` 读 `policy.allowedProjects`、
   `policy.capabilities`、`policy.limits.maxTasksPerWorkflow`、`policy.limits.maxConcurrency`；调 `apiarist_models`
   确认模型与端点。`localOnly=true` 或策略要求 `requireLocalOnly` 时，必须同时满足：**所选模型的端点 `local: true`**
   且**默认端点 `localOnlyReady: true`**（`localOnlyReady` 只描述默认端点本地，不保证全部可见模型都本地）；
   需要精确字段时另见 [apiarist-models](../apiarist-models/SKILL.md)。
5. **同一波次模型一致**：同一波次（DAG 同一级）内所有 LLM 卡的 `model` 必须完全相同；需要换用不同模型时，把新模型的任务放到下一层波次并用 `deps` 连接。

## 4. 第三步：粒度闸门（任一不过，禁止创建该卡，先拆）

- `G1 单一目标`：一句话说清，只有一个交付物；出现「顺便/同时/并且重构」就拆。
- `G2 单文件`：最多改 1 个文件（只读卡最多 1 个文件或 1 份明确清单）。
- `G3 有限改动`：预计新增/修改 ≤60 行代码、≤2 个函数；仅单文件机械改动可放宽到 75 行。
- `G4 有限输入`：所需上下文和精确 `文件:行号` 直接内联，正文约 ≤6K 字符/2K token；禁止「先读 docs/x.md 再动手」。
- `G5 可判真假`：验收 ≤3 条，每条可直接检查（文件存在、字符串出现、指定断言通过、引用指定行号）；不写「完整、优雅、跑通 CI」。
- `G6 无未决语义`：接口名、字段、文案、边界行为全部已定；需要 worker 做设计决策的留在主会话。
- `G7 模型匹配`：多步多约束、开放式排障、跨文件语义重构、模糊需求不派本地模型。

**波次规划（DAG 同级）**：`deps` 表达任务流转；按 `wave(n) = 1 + max(wave(deps))` 分层（无 deps 为第 1 波），同一层可协调并发的任务就是一个波次。同一波次所有 LLM 卡显式 `model` 必须相同；同层任务可并行；跨模型换波时让下一波每张卡依赖上一波全部任务（barrier），保证上一波全部 `verified` 后下一波才放行。

体量估算按「可见输出 + 推理开销」：代码保守用
`completion ≈ 正文行数 × 200 + 500`（60 行 ≈ 12.5K，75 行 ≈ 15.5K）；qwen3.8 单卡红线
16K completion token（思考占比 70–94% 已计入），qwen4 单卡红线 6K 正文 token；文档/审查按每条 300–600 token。
超过红线或需一次以上续跑才能写完 = 卡太大，拆。

## 5. 第四步：DAG 波次派发预检（硬约束）

1. 派发前先查状态：直连 RPC/仓内用 `orch_status` / `orchestration/status` / `orchestration/scope/list`；
   外部 Agent 服务（MCP/CLI）不提供 `scope/list` 透传，只能用已知 workflow 的 `apiarist_task_status` / `apiarist_events`
   查进展，无法查询全局活跃列表时只保留一个自建 scope 并等其终态。只要还有活跃 scope 或
   `running`/`verifying`/`awaiting` 任务，就不新建 scope、不追加任务、不调用其他模型；等它收敛或让用户先停掉。
   同一时刻只保留一个活跃 scope，波次由该 scope 内 DAG 层级推进。
2. 波次与 DAG 参数：
   - **同波同模型**：本波所有 LLM 卡显式 `model` 必须相同（从 `apiarist_models` 当前 `models[]` 选定的一个模型，模型已下线则按 `replacedBy[]` 改选）；不同模型必须分属不同波次（下一层 + deps barrier），禁止同层混用或同时派发不同模型。
   - **波次内可并发**：`concurrency` 取 `1..=min(本波任务数, apiarist 上限 5, 外部策略 maxConcurrency, 本波模型的 maxConcurrency)`；并行波次建议 ≥2。当前 apiarist schema/UI 上限仍是 5、外部服务 `maxConcurrency` 默认 2（范围 1–5），不要提交 `concurrency >5` 或超过策略值；模型 `maxConcurrency=1` 时 `concurrency` 只能取 1，多卡并行只会排队。
   - **mode 选择**：单层并行同模型用 `mode: "fanout"`；线性链用 `mode: "pipeline"`（每层单任务、可逐层换模型）；多层多节点用 `mode: "custom"` + 显式 `deps`（同层同模型、跨层可换模型，换模型时下一波每张卡依赖上一波全部卡形成 barrier）。
   - **任务数**：`tasks` 最多 5（外部 Agent 服务还受 `maxTasksPerWorkflow` 限制，取两者较小值）；一个 scope 超过 5 张卡时分批，上一 scope 到达 `done`/`failed` 后再建下一批，不在同一轮创建多个 scope。
3. 跨模型波次：允许按波次切换模型（如第 1 波做机械修改 → 第 2 波换模型做审查，按实时模型画像选型），但必须由 `deps`/`pipeline` 放行，上一波全部 `verified` 后下一波才启动；review 仍排在 implement 之后，禁止不同模型并行或同层混跑。
4. 回复里先给 3 行以内【派发预检】，没有预检不调用创建工具/接口：
   - 第 1 行：整单评估（见第二步）；
   - 第 2 行：DAG 波次表（每波一行：`波次/序号/role/model/文件/预计行数+completion/依赖`；同波 model 必须相同）；
   - 第 3 行：并发确认（无其他活跃 scope；本波全部 model=X；`concurrency=N ≤ min(本波任务数, 5, 策略上限, 该模型 maxConcurrency)`；`exclusiveModel=true` 时同组换模型须等前模型排空；`deps`/`pipeline` 表达下一波放行）。
5. 运行期间不另起新 scope 补位，由当前 scope 的 DAG 推进下一波。若观察到排队过久、worker 超时、网关并发报错或重复工具调用：
   先查是否同层混模型触发切换、总在途是否超过 8（含主会话/核对窗口/外部客户端占用）或多 scope 抢占；
   再按失败诊断拆小或停止并报告，不重派原卡；若只是内核 fleet 闸门排队变慢，降低并发或缩短任务链并等当前任务收敛。

## 6. 任务卡模板（卡片描述/正文用）

```text
【硬约束 · 先读】
1. 只允许修改：<文件路径>（只读参考：<文件:行号范围>）；其余文件禁止改动。
2. 唯一交付物：<一个文件或一份结论>，正文不超过 <N> 行/条。
3. 只做本卡「角色边界」内的事；只跑本卡「验收」列出的定向检查，不跑全量测试/全仓 lint/全量门禁；不得新增依赖、改接口/RPC/字段、顺手重构、git commit/merge、猜未给出的数据。
4. 缺证据或做不到：立即停止，写「已完成 / 未完成（缺什么）/ 下一步」；缺证据写 UNKNOWN，不得编造或用最接近的项代替。
5. 同一工具调用失败最多重试 1 次，不得原样重复；按下列步骤做，不超过 <N> 步。

【角色边界】<research / implement / review / refactor 一句话说明；review 只读不改>
【唯一目标（一句话）】<目标>
【已知事实与内联材料（只据以下材料）】
- `<文件:行号>`：<10–40 行相关摘录，截断处标注>
- 接口/格式契约：<精确签名/字段/必须出现的字符串>
【步骤（最多 <N> 步）】
1. ...
【验收（全部为可检查事实）】
- [ ] <文件路径> 中存在 `<精确字符串/函数名>`
- [ ] <指定断言/检查> 通过
- [ ] 结论每条都带 `文件:行号` 引用；无证据处写 UNKNOWN
【输出格式】
- 产物写入：<文件名>（只读卡不写文件）
- 最终回复末尾单独一行：CLAIM: <一句话>
- 再列三行：已核对 / 未核对 / 决策或假设
```

## 7. 收敛、验收与失败诊断

- worker 的 `CLAIM` 不是事实：交付后核对真实文件、命令输出、证据和每条验收项；
  核对实际返回的 `model`/`role`，确认路由符合预期。
- 返回 `partial`/`blocked`、需要续跑、重复调用或空转 ⇒ 不重派同一张卡；按未完成项拆卡后再派，
  仍遵守 DAG 波次纪律（同波同模型、跨模型分波、波次内并发不超上限）。
- 常见诊断：

| 观察到的失败 | 先怀疑 | 下一张卡怎么改 |
|---|---|---|
| 输出截断、反复「继续」 | 卡太大 / 思考挤占预算 | 按 G3 拆成单文件单函数；不重派原卡 |
| 只写占位/只审一部分就 finish | 卡太大或约束太多 | 缩到 1 个文件/≤3 条验收 |
| 漏约束、要求 A 只做 B | 约束埋太深或超过 3 条 | 硬约束挪到第一屏，压成编号短句；多约束拆卡 |
| 缺失证据却给确定结论 | 材料未内联或未禁猜测 | 内联证据 + 明确 UNKNOWN 规则 |
| 重复工具调用、循环「Here it is」 | 思考-工具边界 / reasoning 历史未回传 | 查端点是否回传 `reasoning_content`；提示加失败上限；仍无效则停止 |
| 实际执行模型不是指定的那个 | 显式 model 拼错/未写且 role 未绑定；或旧库存旧绑定；或模型已下线 | 核对 `apiarist_models` 当前清单与角色绑定；每卡显式写 `model`；`MODEL_RETIRED` 按 `replacedBy[]` 改选 |
| 模型频繁轮转/切换 | 同一 DAG 波次混用不同模型；或 `verify_window`/其它后台调用用了默认端点另一模型 | 同波全部 LLM 卡显式同模型；跨模型换波加 deps barrier；核对默认端点模型是否与波次模型一致 |
| 排队过久/超时/并发报错 | 同波混模触发切换、在途达到模型/组并发上限（主会话/核对窗口/外部客户端占用）或多 scope 抢占 | 同波统一模型、跨模型分波 barrier；`concurrency` 按实时 `maxConcurrency` 与策略上限；单活跃 scope；确认外部客户端占用；缩短任务链并等收敛，不重派硬扛 |
| 模型思考吃满预算、正文为空/截断 | 长规格触发过度思考（看实时画像 `limits`） | 缩到单文件/≤60 行/≤3 验收、材料内联；拆更小卡；不重派原卡 |
| 模型并行变慢/排队 | 该模型 `maxConcurrency=1` 或 `exclusiveModel=true` 同组串行 | 该波 `concurrency=1`，单卡串行；不与其它模型同层混跑 |
| 图片任务报 400（模型声明支持但实际不可用） | 以 `apiarist_models` 的 `vision` 与 `limits` 为准，必要时在配置里显式 `vision=false` | 不派视觉任务；改文本描述或交主会话 |

## 8. 关联依据（按需展开）

- 完整版守则、社区发现与来源：`docs/design/local-model-delegation-prompt.md`（v2.3）
- DAG 波次并发与 fleet 闸门裁定（修订 ADR 0033 D3/D4）：`docs/decisions/0035-local-model-fleet-wave-concurrency.md`
- 模型目录、显式路由与规则化并发约束（修订并发闸门实现、修订 ADR 0032 的 `apiarist_models` 契约）：`docs/decisions/0040-model-catalog-and-explicit-routing.md`
- 三项源码修复裁定（角色绑定优先 / 内置 prompt 收紧 / 推理闸门，D3 由 ADR 0035 修订）：`docs/decisions/0033-local-model-delegation-routing-and-single-flight.md`
- 模型配对与解析链总则：`docs/decisions/0022-model-pairing.md`
- 任务粒度实测依据：`docs/design/orch-task-granularity-spec.md`
- 对外接入、RPC / 外部 Agent 服务与 skill 索引：`docs/integration/README.md` 与 `docs/integration/manifest.json`
- 本仓开发工作流派卡与 worktree 并发隔离（另一层，不要混用）：`docs/integration/README.md` §4 与 `.agents/skills/apiarist-worktree-isolation/SKILL.md`
