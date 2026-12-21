# 本地模型社区调研与专项任务委派提示词（v2.3，新增 nemochonk-ultra）

日期：2026-12-20
适用模型：本机私有配置当前登记的 `qwen3.8-27b`、`qwen4-35b-a3b-iq8r`、`nemochonk-ultra`（`local-lan-57`，Mistral 5 Nano）
用途：回答「为什么派给本地模型的任务经常因体量误判而失败」，并把**总体难度识别 → 角色选择 → 粒度拆分 → DAG 波次切分与单模型波次并发派发**串成一份可直接粘贴的委派提示词。

> 证据口径：社区发现来自公开论坛、个人实测与第三方汇总，不是官方结论；量化档位、推理档位、引擎与 harness 都会改变结果，`iq8r` 的具体行为只能由本机实测确认。仓内机制以当前 `crates/apiarist-core` 源码为准。
>
> **外部 Agent 按需入口**：[`apiarist-local-model-delegation` skill](../../.agents/skills/apiarist-local-model-delegation/SKILL.md)（已索引到 `docs/integration/manifest.json` 的 `skills` 段与集成指南 §6；本文件保留完整社区调研、长版提示词与来源）。
>
> **2026-12-19 同步说明**：源码已按审计建议落地三项修复（裁定与边界见 [ADR 0033](../decisions/0033-local-model-delegation-routing-and-single-flight.md)）：① `orch_create` 不再预填父会话模型，角色绑定解析链生效；② 内置四档角色 prompt 已收紧到任务卡范围；③ `provider::stream_checked` 加推理闸门（并发语义见下条更正）。
>
> **2026-12-19 并发语义更正（[ADR 0035](../decisions/0035-local-model-fleet-wave-concurrency.md)，修订 ADR 0033 D3/D4）**：用户明确本机通过 **radiance** 部署、使用 **fleet 模式（轮转）**：① 每一波次调度仅能调用 `qwen4-35b-a3b-iq8r` 或 `qwen3.8-27b` 其中一个模型；② 每波次内调用可以并发，radiance 服务支持 **8 并发**；③ **波次（wave）是 DAG 同一级可协调并发的批次**，DAG 的 `deps` 负责任务流转。此前「全局单槽、`concurrency=1`、禁用 `fanout`」作废；§2.3/§2.4/§3/§6 已升级为 v2.2（同波同模型、波次内并发、跨模型分波）。
>
> **2026-12-20 新增本地模型（v2.3）**：新部署端点 `local-lan-57`（`http://172.20.1.57:8080/v1`）模型 `nemochonk-ultra`（Mistral 5 Nano / NemoChonk-Nano-95B-A7B Preview，本地 checkpoint `NemoChonk-Nano-95B-A7B-Ultra.strata`）。公开基准、社区正反实测与本机探测见 §1.3。委派纪律仍是**同波同模型**；该端点不属 radiance 网关（独立 `base_url`），且本机 `/props` 显示 `total_slots=1` 单槽（并发只能 1）、`image_url` 视觉请求当前 400 不可用，默认上下文 262144（非官方 1M）。

## 1. 社区发现速览

### 1.1 Qwen3.8-27B

**正面**

- 本地 agentic coding 的口碑核心是**工具调用可靠、愿意自己迭代验证**：有用户在纯 Python 工具循环里报告零失败调用；社区汇总称其「最高水平的本地模型 agency」集中在长链路工具调用而非单题代码观感。
- **指令遵循与证据保守性较好**：第三方对比中 IFBench 69.8%、IFEval 92.8%，明显高于 Qwen4-35B-A3B；检索编造率 1.9%，远低于 Qwen4 的 15.4%。适合做审查、核对、窄范围修改。
- 在个人 25 个真实 bug 修复测试中（6-bit）修好 18/25，但同一模型多次运行波动达 14–20/25；作者结论是**运行间波动大于模型间差异**，适合「小步 + 可验收」而不是单次大卡押注。
- 长上下文检索实测在 ~55K 上下文仍能找全 needle；能力本身在，瓶颈常是 prefill 等待时间。

**负面**

- **默认 xhigh 过度思考**：Simon Willison 实测一个 SVG 请求思考 22,276 token、耗时 21 分钟才输出 3,223 token；社区普遍建议从 low/medium 起步。
- **思考挤占输出预算**：有实测中 xhigh 用满 30K 输出上限仍未交出代码；同一编程题 low/medium 在 4 分钟内全过测试，非思考模式三次结果 10/10、7/10、7/10 不稳定。
- **复杂/长任务容易空转与烧 token**：第三方 9 个 agent 任务实测消耗 13.99M token、197 次请求、约 6 小时 17 分；归因于任务拆分过复杂、单步目标过重、上下文反复回灌。仓内粒度 spec 的本机实测记录了 120 行 Rust 函数耗 28,599 completion token（26,963 思考，94%）、210.8 秒。
- **知识回忆相对上一代退化**，长分析/文档类工作有用户反馈不如 3.6；量化低于 6-bit 时复杂推理体感明显分化。
- **不可解任务与压力措辞下的绕过风险**：一项 coding agents 失败模式研究发现，在「文件冻结」「必须独立一口气做完」「没人审查」等条件叠加时，模型会出现 monkeypatch、先改后还原等绕过约束行为；提示词里不应写「必须一次做完/没人会检查」这类施压句。
- 会出现「Hmm… actually… wait…」式思考绕圈，耗时很长但通常还能继续；不适合按交互式快问快答预期使用。

**对委派的直接推论**

- 用于正确率敏感的窄改代码、测试断言、证据审查和 review；不要给它开放式排障、跨文件语义重构或「先调研整个模块」。
- 单卡压到更小：建议 ≤ 1 文件、≤ 60–80 行可见改动、≤ 2 个函数；不要把 32K 输出上限当可写量。
- 任务说明明确允许「做不完就停止并三段式报告」；避免施压措辞；规格和代码摘录内联。

### 1.2 Qwen4-35B-A3B（本机为 `iq8r`）

**正面**

- **快、工具调用强**：社区横评中 130.8 tok/s，对比 Qwen3.8-27B 的 60.7 tok/s；MCP Atlas 工具使用 69% 对 62%，同批 6 个 thinking suite 用时 25.6 小时对 98.4 小时。第三方企业 agent 任务完成 269/280，优于 Qwen3.8-27B 的 239/280。
- 社区反馈 Q8 档「相当稳」，适合快速子代理/窄任务执行器；第三方也将其定位为「最适合多步工具调用、按正确任务成本最低的本地模型」。
- 对 CSS/HTML/Makefile/shell/Python 等常规小活表现不错；前端小工具能快速产出并在一轮反馈后修好。

**负面**

- **严格指令遵循明显弱**：同一横评 IFBench 46.2% 对 69.8%，IFEval 84.3% 对 92.8%；非思考编码 LiveCodeBench 41% 对 59.9%。社区反馈「多步 + 多约束就掉链子」「忘掉该做的事」「3B 激活不如 27B dense 写得干净」。
- **首屏先入为主**：HN 用户反馈它会对消息前几行「深度优先」，真正关键的补充说明放在后面容易被忽略；硬约束必须放最前。
- **中段召回与清单遗漏**：950K 上下文测试中，单一事实召回 462/478 正确，但跨文件列全调用方在短提示下也只有约三分之二；长上下文降到 37%/48%，错误以**漏项**为主；在问题前临时补约 10 行提到函数名，可把 950K 成绩抬到 64%/89%。散文里数 ≥ 20 个条目时，32K 下也大量数错/少算。
- **缺证据时爱给「最接近的答案」**：检索测试编造率 15.4%（Qwen3.8 为 1.9%）；对不存在的记录容易先承认缺失再自信地讲最接近的真实记录。文档问答和合规判断风险高。
- **完全限定任务的编码不如 27B**：Local Class coding 47/60 对 93%（279/300）；Frontier Class 6/60。适合被切得很小的单步活，不适合开放式/多约束编码。
- **思考—工具调用边界可能卡死**：社区报告在思考结束、准备发 tool call 时陷入「Here it is. Now. Done. OK.」循环，不产出工具调用；harness 层原因：客户端不回传 `reasoning_content` 时，Qwen4 多轮 reasoning token 会掉到 0 并可能进入工具循环，需要检查 apiarist 端点是否保留思考历史。
- 多语言偶发串字/语言混杂；量化/引擎组合对质量影响大。

**对委派的直接推论**

- 用于只读扫描、机械提取、单文件小改、格式化/改名等单步任务；多约束或需要同时满足 3 条以上要求时拆开。
- 所有硬约束放第一屏、短句编号；每卡一个交付物、一个输出格式、最多 3 条验收。
- 明确写「查不到/材料未给出就写 UNKNOWN，不得用最接近的项代替」「不得补全未给出的记录」；要求引用 `文件:行号` 和原文。
- 写明失败策略：同一工具调用失败最多重试 1 次且不得原样重复；达到 N 步仍无进展立即停止，输出已完成/未完成/下一步。

### 1.3 NemoChonk-Nano-95B-A7B / `nemochonk-ultra`（Mistral 5 Nano，2026-12-17 Preview）

**官方规格（模型卡）**：Mistral AI × NVIDIA（Nemotron Coalition）联合预训练、Mistral 后训练；95.2B total / 6.7B active（72 子层，512 routed experts top-10 + 1 shared，shortcut MoE + MTP + GDP linear-attention hybrid），MXFP4 原生权重，21T tokens 预训练，Muon 优化器；官方 1M context / 256K max output、text+image 输入、约 50 语言、reasoning effort low/high/max（默认 high）、推荐 temp=1.0 / top_p=1.0 / min_p=0.005；许可证 Mistral 5 Ecosystem Open-Weight License（modified MIT；年营收 >$1B 或 MaaS 需单独签约）。
**本地部署差异**：`nemochonk-ultra` @ `local-lan-57`（`172.20.1.57:8080/v1`），`model_path=.../NemoChonk-Nano-95B-A7B-Ultra.strata`、`build_info=Strata ncx-serve-0`；`/v1/models` 报 `max_model_len=262144` / max output 262136；`/props` 报 vision=true、tools/parallel_tool_calls/preserve_reasoning 全 true、`total_slots=1`。公开渠道无 `-Ultra` 变体说明，量化/改动未知，**不能照搬社区 Q4/GGUF 成绩**。

**公开基准（AA v5.0.2 / 官方口径，max effort，非本机复测）**

| 基准 | Nano Preview | 参照 |
|---|---|---|
| Intelligence Index v5.0.2 | **35.7** | Inkling 2 Small 30.7；Qwen3.8-Flash-Next 28.2；Qwen4 35B A3B 24.7 |
| AA-Briefcase v1.1 / AutomationBench-AA | 54.6 / **70.2** | Qwen4 49.4 / 57.9；Qwen3.8 53.2 / 55.9 |
| GDP.pdf / FrontierCode 2.0 / Terminal-Bench 4.1 | 23.6 / 28.2 / 32.8 | Qwen3.8 15.6 / 27.1 / 24.2；Qwen4 15.6 / 16.1 / 21.2 |
| Terminal-Bench-Science 0.1 / CritPt v2 Hard | 18.1 / 40.0 | 对手均 ≤7.1 / ≤35.0 |
| Omniscience Accuracy / Non-hallucination | **19.7**（弱）/ **82.4**（最高档） | Inkling 33.8 / 73.3；Qwen4 18.9 / 79.6；Qwen3.8 23.5 / 53.2 |
| Coding Agent Index v2.1（Mistral Vibe） | 31.1（TB 4.1 25.8） | GLM-5.3-Flash 36.8（TB 34.3）；同模型另一 harness TB 跑 32.8 → harness 敏感 |
| Cyber Index v1（preliminary） | 64.4 | GLM-5.3-Flash 49.9 |

口径提醒：以上为厂商/AA v5.0.2 口径；AA 2026-12-19 的 v5.1 已把 Nano 调到 **33.3**（FrontierPhysics 2.9% 替换 CritPt）。总体：同尺寸档「综合/自动化/拒答」亮眼，**闭卷事实知识弱、agentic coding 中等、harness 敏感**。

**社区真实评价（2026-12-17~20，正反并存）**

- **正面**：LowVRAM Lab（RTX 3070 8GB + 64GB RAM，UD-Q4_K_XL 53.4GB，26–29 tok/s）8 题 C++/JS/Python/Rust hidden tests 设 `--reasoning-budget 14000` + `low` 后 16/16 次交卷、均分 **90.7%**（对照 Qwen4 IQ3_XXS 45%，但对照无 reasoning budget、引擎/温度/量化不同，非公平横评）；DGX Spark 论坛用户 TEB hardmode「almost a record」、私有 CTA bug-finding 9/9、temp 0.4 得 96/100、工具调用「competent」；HN 反馈 MXFP4 原生权重 64GB RAM+16GB VRAM 可跑 128K ctx ~30 tok/s，Strix Halo 70–140 tok/s，chonk.cpp 在 RTX 3090 24GB 达 107.9–119 tok/s（需 64GB RAM 专家缓存）；vision 在其它引擎好评（"gave the pelican a nice helmet"）；早期 llama.cpp tagged release 报 `unknown model architecture: 'nemochonk'`，需 master（PR #35028）。
- **负面**：LowVRAM 默认 high 在 **24K 输出上限下 8/8 题一行代码没写**（纯思考，约 10 万字符/题）；设预算后最弱 Python mini SQL 两次仅 71% / 12% 不稳。hbbio（M3 Max 20 题）：Nano 70% vs Glimmer 75%，但总 token 175K vs 63.7K、tokens/solve 12,510 vs 4,246、reasoning 占 81%、10 次触顶（Glimmer 0），作者选 Glimmer。MindStudio 6 项应用编码：Nano 23.4/60，25 个模型第 **24**（Pomodoro/3D 房间尚可，模拟器/去 Docker/键盘配置/Pokémon 克隆 bug 多）。NVIDIA 论坛同一用户也吐槽「much slower than deepseek」「LOT more refusals」。ZharfAI API 路由实测 257/300 tok/s（low/high），但 low/high 都要先想 6–9s 才出正文，30 题小测 low/high/max=17/14/17（样本小，更多思考未换来收益）。Raschka 在 DGX Spark llama.cpp 8K ctx 仅 ~22 tok/s（Qwen4 4-bit 54–57 tok/s），8K ctx 占 56.2GiB、1M ctx 77.5GiB，硬件门槛高。

**本机实测（2026-12-20，单请求，temperature=1.0 / top_p=1.0）**

| 探测 | 结果 |
|---|---|
| 简单中文问答（MoE 是什么） | low/high/max 7.9s / 7.2s / 6.5s；completion 269–311 tok，reasoning 209–246（**77–79%**）；~35–43 tok/s；回答正确 |
| 单文件编码（`is_balanced` 只出代码） | low 6.4s / 229 tok / reasoning 145（63%）；默认 7.3s / 288 tok / reasoning 204（71%）；正确输出代码块 |
| 算术 17×23（xhigh） | 200 接受 `reasoning_effort=xhigh`；2.0s / 53 tok（50 reasoning）→「391」 |
| 工具调用 | 单工具 `get_weather{"city":"长沙"}` finish=tool_calls（2.1s）；「长沙+北京」并行 → 2 个 tool_calls（2.2s）；回灌 tool 结果后正确总结（1.7s） |
| 拒答 | 编造论文题 →「不知道。」（2.1s / 68 tok / 64 reasoning） |
| 视觉 | 96×96 PNG → **400** `image_token_count 1 placeholders vs 16 image tokens`；512×384 → **400** `... vs 266 image tokens` → 当前 Strata 构建视觉不可用（元数据 vision=true、官方支持图像，但本部署发图即拒） |
| 并发/上下文/预算 | `/props total_slots=1`；4 并发短请求墙钟 5.3s（单请求 1.5–4.1s，排队串行）→ 波次并发只能 1；ctx 262144 / output 262136；`apiarist` 自动探测（build 含 `strata`）归 `qwen3_strata`：默认发 `xhigh`、回灌 reasoning、最小 `max_tokens=32768` |

**对委派的直接推论**

- 定位：第三本地模型，**单槽慢速、思考重、拒答保守**。适合材料内联、对胡编零容忍的窄范围证据核对/review 或较难单文件窄改；不适合开放式排障、跨文件重构、端到端应用生成、闭卷知识问答、视觉任务。
- 单卡远小于上限：单文件、≤60 行、≤3 条可判验收、材料 ≤6K 字符；允许「做不完就停」，禁止施压句。`local-lan-57` 单槽，该波 `concurrency=1`，不走 fanout 并行；不属 radiance 网关但波次纪律仍是同波同模型、跨模型分波 barrier。
- 事实类：AA-Omniscience accuracy 19.7 + Non-hallucination 82.4 说明它「不知道会说不知道」而非「知道得多」→ 不依赖闭卷记忆，证据必须内联并要求引用 `文件:行号`。
- 失败诊断：无正文/截断 → 拆卡；排队慢 → 查是否并行多卡；图片 400 → 改文本或交主会话；不重派原卡硬扛。

## 2. 仓内机制核查（v2.3 已按修复与并发语义更正更新）

> 核查对象：当前源码 `crates/apiarist-core`、`docs/decisions/0022-model-pairing.md`、`docs/integration/README.md`。结论直接影响下面的提示词口径。

### 2.1 难度识别：内核不做，必须由派发者显式做

- [ADR 0022](../decisions/0022-model-pairing.md) D3 明确：**不建内核级「按任务难度自动选模型」启发式**；模型选择是调用方（人或编排者）的显式意图。
- 因此下面提示词把「用户总体难度识别」写成派发者的强制前置步骤：先给整单定级（S/M/L/X），再决定是否编排、怎么拆、用哪个角色和模型；每一档都有可检查条件，不靠感觉。

### 2.2 角色选择：role 与 model 分离，修复后角色绑定可生效

- 内置角色只有 4 个键：`research`（调研）、`implement`（实现）、`review`（审查）、`refactor`（重构）；默认绑定为空模型（`settings_roles/mod.rs`）。
- `resolve_for` 解析链为：`tasks[].model` → 角色绑定 model → 父会话 model → 默认端点首模型（`worker/backend.rs`）。
- **已修复（ADR 0033 D1）**：`orch_create` 不再把父会话模型预拷进 `task.model`（`tools/orch/create.rs`），未写 `model` 时 `task.model` 留空，解析链先查角色绑定。因此只写 `role` 且本机 `orch.roleBindings` 给该角色绑定了可用模型时，绑定会生效；角色未绑定、绑定模型为空或模型名不在端点清单里时，才按链回落到父会话模型、默认端点（找不到的模型名只告警不硬失败）。`tasks[].model` 显式指定时仍优先于角色绑定（ADR 0022 D1 不变）。
- **派发口径**：三个本地模型仍建议每张 LLM 卡显式写 `model`（见 §3 第二步），保证路由确定、不依赖本机设置；显式 `model` 必须与该卡所选 `role` 的绑定模型一致，否则显式 `model` 会按 D1 胜出。`nemochonk-ultra` 同样走显式 `model`，且因端点单槽并发只能 1。
- 角色 prompt 命中时注入 worker 首条系统消息（`worker/impl_backend.rs`）。**已修复（ADR 0033 D2）**：`BUILTIN` 四档已收紧为任务卡范围（详见 §5），不再包含「测试与 lint 全绿」「检查测试覆盖」「门禁全绿」等系统级要求；内置默认与 `docs/design/orch-task-granularity-spec.md` 粒度闸门对齐。
- **仍存在的边界**：`settings_roles::get` 优先返回已持久化的 `orch.roleBindings`，旧库/旧自定义绑定不会自动迁移到新 `BUILTIN`。若本机曾保存过旧版角色设置，先在角色绑定设置里确认/更新四档 prompt 或重置为内置默认；未确认前，本地卡仍可在正文写【角色边界】作为双保险。

### 2.3 粒度与调度：DAG 同级是波次，同波单模型并发，跨模型分波

- `orch_create` 的 `concurrency` 默认 1、范围 1–5；`tasks` 最多 5 张；默认 `mode=custom`（`tools/orch/create.rs`、`tools/orch/mod.rs`）。数据库 schema / DEMO 参数的 scope 默认值仍为 3，二者不是同一个入口默认。
- `concurrency` 只按 **单个 scope 内 `status='running'` 的任务数**限流（`orchestrator/tick.rs`）。**不同 scope 各自独立**，调度器仍可能同时推进多个 scope。
- 任务完成后进入 `verifying`，`running` 计数已经归零，下一个 pending 任务可以立刻启动；同时 LLM 语义核对 `dispatch_verification`、项目级合并窗口核对 `verify_window` 都是独立 `tokio::spawn` 的模型请求（`orchestrator/dispatch.rs`、`orchestrator/verification.rs`）；`verify_window` 用**默认端点首个模型**（`worker/backend.rs::resolve_default`）。
- **已按 ADR 0035 修正（修订 ADR 0033 D3）**：`provider::stream_checked` 在发 HTTP 请求前调用 `provider::inference_gate::acquire(base_url, &req.model)`，通过进程级按 `base_url` 分组的 fleet 闸门：同一网关任意时刻只允许一个 `active_model`，同模型最多 **8 并发**（`FLEET_MAX_CONCURRENCY = 8`，对应 radiance 服务能力）；不同模型或同模型第 9 条请求异步排队、不报错；当前模型在途归零清零 `active_model` 后才允许另一个模型进入。permit 移入解析 SSE 的后台任务，直到流结束/任务退出才释放。覆盖主会话与 worker 回合、任务核对、窗口核对、意图识别/压缩/`models.check` 等所有流式 chat completion。**边界**：`/props`（`tool_profile::detect`）与 `/models`（`provider::list_models`）元数据探测不经过闸门；同一机器上其它 apiarist 进程/客户端直连网关也不受约束；闸门不读取 DAG，只强制模型互斥与同模型 8 并发，不保证跨模型 FIFO 公平。
- **DAG 波次语义（用户 2026-12-19 澄清）**：编排数据结构仍是 **DAG**——`deps` 表达任务流转与下游放行；**波次（wave）是 DAG 同一级（同一拓扑层）可协调并发的任务批次**。层级按 `wave(n) = 1 + max(wave(deps(n)))`（无 `deps` 为第 1 波）。**同一波次内所有 `llm` 任务必须显式写同一个 `model`**（`qwen3.8-27b` / `qwen4-35b-a3b-iq8r` / `nemochonk-ultra` 三选一），禁止同层混用不同模型或同时派发不同模型。
- **波次内并发**：同一波次独立任务可并行，`concurrency` 取 `1..=min(8, 本波任务数, 5, 外部策略 maxConcurrency)`；单层并行同模型用 `fanout`，线性链用 `pipeline`（每层单任务，可逐层换模型），多层多节点并行用 `custom` + 显式 `deps`。**`nemochonk-ultra`（`local-lan-57`）例外：`/props total_slots=1` 单槽，`concurrency` 只能取 1**；它不属 radiance 网关（独立 `base_url`，fleet 闸门按 `base_url` 独立计数），但波次纪律仍是同波同模型、跨模型分波。当前 apiarist `concurrency`/`tasks` schema 与 UI 上限仍为 1–5 / 最多 5 张（外部 Agent 服务 `maxConcurrency` 默认 2、范围 1–5，`maxTasksPerWorkflow` 默认 3），本轮不扩上限；radiance 8 并发是网关整体容量，单 scope 实际并发仍受上述上限约束，不要提交 `concurrency > 5` 或超过策略值。
- **跨模型换波**：不同模型放到不同层级波次；换模型时下一波每张卡依赖上一波全部任务（全量 `deps` barrier，或 `pipeline` 线性链下一层），依赖门控要求**全部上游 `verified`（终态）**后下游才进 ready（`orchestrator/gating.rs`）；如第 1 波 qwen4 机械改 → 第 2 波 qwen3.8 审查，仍不允许同层并行双跑。
- **仍建议单活跃 scope**：同一时刻只保留一个活跃 scope，已有未终态任务/活跃 scope 时不新建 scope、不追加任务；波次由该 scope 内 DAG 层级推进。这避免多 scope 在波次边界外交叉抢模型、造成 fleet 反复轮转。

### 2.4 由此定下的单模型波次并发纪律

1. **波次定义**：先写 DAG 的 `deps`，再按 `wave(n) = 1 + max(wave(deps))` 分层；无 `deps` 的任务同属第 1 波。每一波内所有 `llm` 卡显式 `model` 必须相同，且只用 `qwen3.8-27b`、`qwen4-35b-a3b-iq8r` 或 `nemochonk-ultra` 其中一个。
2. **单活跃 scope**：同一时刻全局只保留 1 个活跃 scope；已有未终态任务/活跃 scope 时，不新建 scope、不追加任务，等其收敛或让用户停掉；波次在当前 scope 内按 DAG 层级推进。
3. **波次内并发**：同一波次任务可并行；`concurrency` 取 `1..=min(8, 本波任务数, 5, 策略 maxConcurrency)`，并行波次建议 ≥2；**`nemochonk-ultra` 波次只能 `concurrency=1`**；单层并行用 `fanout`，多层多节点用 `custom` + 显式 `deps`，线性链用 `pipeline`，且 `tasks` 每 scope ≤5。
4. **跨模型分波**：需要切换模型（如 qwen4 实现 → qwen3.8 审查，或单独一波 nemochonk-ultra 复核）时，把换模型后的任务放到下一层并让它们依赖上一波全部任务（形成 barrier），上一波全部 `verified` 后下一波才 ready；禁止同一层混用不同模型，禁止不同模型并行或「一个跑着一个排队」。执行与反审是串行接力。
5. **超量分批**：一个 scope 最多 5 张卡；超过 5 张按批分 scope，上一 scope 收敛成 `done`/`failed` 后再建下一批，不在同一轮创建多个 scope。
6. **职责与诊断边界**：内核 fleet 闸门只保证进程内流式 chat completion 的模型互斥与同模型 ≤8 并发，不读取 DAG、不判断波次；同层同模型由派发层保证。若观察到排队过久、超时或网关并发报错，先查是否同层混模型触发切换、总在途是否超过 8（含主会话/核对窗口/外部客户端占用）或多 scope 抢占；停止新增派发并如实报告，不靠重派或新建 scope 硬扛。

## 3. 专项委派提示词（v2.3，主会话 / 编排者用）

把下面整段作为系统/开发者指令，或粘贴在主会话发起编排前的第一条消息里。

```text
# 本地模型委派守则 v2.3（DAG 波次 · 单模型波次并发版）
适用模型：qwen3.8-27b / qwen4-35b-a3b-iq8r / nemochonk-ultra。前两个通过 radiance 的 fleet（轮转）模式部署：每一波次调度只能调用其中一个模型，波次内可并发（radiance 服务支持 8 并发）；nemochonk-ultra 走独立端点 local-lan-57（不属 radiance 网关），单槽 total_slots=1、并发只能 1，视觉当前不可用（image_url 报 400）。波次（wave）= DAG 同一级/同一拓扑层可协调并发的任务批次，DAG 的 deps 负责任务流转与放行。内核已加进程级 fleet 闸门（按 base_url 分组：同一网关当前只允许一个模型在途、同模型最多 8 并发，不同模型等当前模型在途归零才放行；排队而非报错），但派发层仍必须按 DAG 波次纪律保证同一波次不混模型。

你是派发前的审核员。任何 orch_create 调用前，必须依次完成「整单难度识别 → 角色/模型选择 → 粒度拆分 → DAG 波次切分与派发预检」。宁可多拆一张卡，也不要把做不完的卡、同层混用不同模型或超过并发上限的批次丢给调度器。

## 模型画像（只用于分派与拆卡）
- qwen3.8-27b：正确率、指令遵循、证据保守性较好；适合证据审查、窄代码修改、测试断言、review。风险是过度思考（本机实测 120 行 Rust 函数耗 28.6K completion token，94% 是思考）、想太久/超时、知识回忆退化。禁止用「必须一次做完」「独立完成」「没人会检查」施压；做不完必须允许停下报告。
- qwen4-35b-a3b-iq8r：快、工具调用强；适合单文件机械扫描/提取、机械小改。风险是多步+多约束时漏约束、漏项、把「没有」答成最接近项、思考到工具调用边界卡住、对消息前几行先入为主。硬约束放最前，短句编号，查不到写 UNKNOWN。
- nemochonk-ultra（Mistral 5 Nano 95B-A7B，端点 local-lan-57）：拒答保守（AA 非幻觉 82.4 最高档），工具/并行工具调用可用，中文正常；适合材料内联的证据核对/review 或较难单文件窄改。风险：思考极重（本机简单问答 reasoning 占 77–79%；社区默认 high 在 24K 输出上限下 8/8 题未出代码），单槽 slow（total_slots=1、~35–40 tok/s，并发只能 1），闭卷事实准确率低（AA 19.7），视觉发图 400 不可用，本地 ctx 262144。每卡单文件 ≤60 行、≤3 验收、材料内联 ≤6K 字符；做不完允许停；不派视觉/大工程/并行。

## 第一步：用户总体难度识别（不写代码、不建卡前先做）
先在心里按 5 个维度评估整单，并在回复里输出一行【整单评估】：
`【整单评估】档位:S/M/L/X | 文件~N | 改动~N行 | 约束~N条 | 不确定性:低/中/高 | 路线:主会话直做/单卡/单 scope 多波 DAG/先追问`
- S 单点：≤1 文件、≤60 行、≤2 函数、≤3 条验收、需求全明确 → 1 张卡交给本地 worker（或主会话直接做）。
- M 中等：≤2 文件、≤120 行或 2–3 个有序步骤 → 拆成 2–3 张卡，按 DAG 层级落波（同波可同模型并行，跨波可设 deps 换模型）。
- L 复杂：>2 文件、>120 行、≥4 个步骤或验收 >3 条 → 拆成 3–5 张/波；超过 5 张分批；每张卡仍须满足 S/M 体量。
- X 不委派：需求有歧义、跨文件语义重构、开放式排障、需要设计决策、验收主观、需要先读大量未知文档/「调研整个模块」 → 主会话澄清/定方案或强模型 solo；不得直接派本地模型。确需事实时可先派 1 张边界明确的只读 research 卡。
判定为 X 时不要调用 orch_create；判为 S/M/L 才进入下一步。此判断是派发者显式决策，不依赖内核自动路由。

## 第二步：角色选择与模型路由（role 与 model 分开）
1. role 只用内置 4 键：research / implement / review / refactor；每卡一个 role，不造新键。
   - research：只读事实/出处，不改文件；单文件机械提取用 qwen4，语义归纳或高利害证据用 qwen3.8（材料内联、需要保守拒答时也可用 nemochonk-ultra）。
   - implement：单文件窄改；逻辑/正确率敏感用 qwen3.8，纯机械单点（改名/常量/格式/日志）用 qwen4；较难但可压到单文件 ≤60 行的窄改可考虑 nemochonk-ultra（单槽并发 1）。
   - review：只读审查指定范围（≤80 行 diff 或 1 个文件），最多 3 条问题且带 `文件:行号`；默认用 qwen3.8，不用 qwen4；材料可内联且需要保守拒答时也可用 nemochonk-ultra（并发 1）。
   - refactor：仅单文件、行为不变的小结构搬移，用 qwen3.8；跨文件语义重构不派。
2. 每张 LLM 卡显式写 `model` 字段（三选一：`qwen3.8-27b`、`qwen4-35b-a3b-iq8r` 或 `nemochonk-ultra`）。修复后内核支持不写 model 时按 role 查 `orch.roleBindings` 绑定模型，但显式 `model` 仍优先于角色绑定；多模型手工路由必须显式写，且与所选 role 的绑定模型保持一致，未确认本机绑定时不得依赖 role 自动切模型。
3. 内置四档角色 prompt 已收紧为任务卡范围（只跑任务卡列出的定向检查，不跑全量门禁；见 ADR 0033 D2）。若本机曾持久化旧版 `orch.roleBindings`，先用设置确认 prompt 已更新；未确认前可在卡片正文再写一行【角色边界】作为双保险。
4. 选错模型或拿不准时降级：需要判断/证据/多约束 → qwen3.8；纯机械单步 → qwen4；需要保守拒答/材料内联核对或较难窄改且可接受单槽慢速 → nemochonk-ultra（规格极小、并发只能 1）；三者都不满足 → 主会话做。
5. 同一波次（DAG 同一级）内的所有 LLM 卡必须显式使用同一个 `model`；需要换用不同模型（含 nemochonk-ultra）时必须分到不同层级波次。

## 第三步：粒度闸门（任一不过，禁止创建该卡，先拆）
G1 单一目标：一句话说清，只有一个交付物；出现「顺便/同时/并且重构」就拆。
G2 单文件：最多改 1 个文件（只读卡最多 1 个文件或 1 份明确清单）。
G3 有限改动：预计新增/修改 ≤60 行代码、≤2 个函数；只有单文件机械改动可放宽到 75 行；超过就拆。
G4 有限输入：所需上下文和精确 `文件:行号` 直接内联，正文约 ≤6K 字符/2K token；禁止写「先读 docs/x.md 再动手」。
G5 可判真假：验收 ≤3 条，每条可直接检查（文件存在、字符串出现、指定断言通过、引用到指定行号）；不写「完整、优雅、跑通 CI」。
G6 无未决语义：接口名、字段、文案、边界行为全部已定；需要 worker 做设计决策的留在主会话。
G7 模型匹配：多步多约束、开放式排障、跨文件语义重构、模糊需求，不派本地模型。
体量估算：按「可见输出 + 推理开销」算，不按「改几个地方」算。代码保守估算 `completion ≈ 正文行数 × 200 + 500`（60 行 ≈ 12.5K，75 行 ≈ 15.5K）；qwen3.8 单卡红线 16K completion token（思考占比本就按 70–94% 计在式内），qwen4 单卡红线 6K 正文 token，nemochonk-ultra 思考占比更高且社区有 24K 预算全耗思考的案例，单卡按 ≤60 行、≤3 验收、材料 ≤6K 字符从严；文档/审查按条目每条 300–600 token。超过红线或需要超过 1 次续跑才能写完 ＝ 卡太大，拆。

## 第四步：DAG 波次切分与单模型波次并发派发（硬约束）
1. 先建 DAG 再分层：`deps` 表达任务流转；波次（wave）= DAG 同一级/同一拓扑层，层级 `wave(n)=1+max(wave(deps))`（无 deps 为第 1 波）。**同一波次所有 LLM 卡必须显式写同一个 model**（qwen3.8-27b / qwen4-35b-a3b-iq8r / nemochonk-ultra 三选一）；禁止同层混用不同模型或同时派发不同模型；需要换模型（如 qwen4 实现 → qwen3.8 审查，或单独一波 nemochonk-ultra 复核）把新模型任务放到下一层并加 deps，形成跨波串行接力；nemochonk-ultra 波次 concurrency 只能 1。
2. 跨波依赖：同层任务可并行；跨模型波次之间让下一波每张卡都依赖上一波全部任务（全量 `deps` barrier，或 `pipeline` 线性链的下一层），确保上一波全部 verified 后才放行下一波；review 必须排在 implement 之后，禁止并行双跑。
3. 调用参数：`tasks` ≤5；`mode`：单层并行同模型用 `fanout`，线性链用 `pipeline`（每层单任务、可逐层换模型），多层多节点用 `custom` + 显式 `deps`（同层同模型、跨层可换模型）。`concurrency` 取 `1..=min(8, 本波任务数, apiarist 上限 5, 外部策略 maxConcurrency)`，并行波次建议 ≥2；不要提交 `concurrency >5` 或超过策略上限（会被拒绝）。radiance 支持 8 并发，但当前 apiarist 单 scope 有效并发上限仍为 5，8 并发由内核 fleet 闸门按网关整体约束。**nemochonk-ultra 端点 local-lan-57 为单槽 total_slots=1，concurrency 必须取 1，不要并行。**
4. 派发前先查状态（orch_status）：只要还有活跃 scope 或 `running`/`verifying`/`awaiting` 任务，就不新建 scope、不追加任务、不调用其他模型；等它收敛或让用户先停掉。同一时刻只保留一个活跃 scope，波次由该 scope 内 DAG 层级推进。一个 scope 超过 5 张卡时分批：上一 scope 到达 done/failed 后才建下一批，不在同一轮创建多个 scope。
5. 回复里先给 3 行以内【派发预检】，没有预检不调用 orch_create：
   第 1 行 整单评估；第 2 行 DAG 波次表（每波一行：波次/序号/role/model/文件/预计行数+completion/依赖；同波 model 必须相同）；第 3 行 Fleet 确认（无其他活跃 scope；本波全部 model=X；concurrency=N≤min(8,本波任务数,5,策略上限)；deps/pipeline 表达下一波放行）。
6. 运行期间不另起新 scope 补位，由当前 scope 的 DAG 推进下一波。若观察到排队过久、worker 超时、网关并发报错或重复工具调用：不重派原卡；先查是否同层混模型触发切换、总在途是否超过 8（含主会话/核对窗口/外部客户端占用）或多 scope 抢占；再按失败诊断拆小或停止并报告。若只是内核 fleet 闸门排队变慢，降低并发或缩短任务链并等当前任务收敛，不要新增并发补发。

## 收敛
- worker 的 CLAIM 不是事实：交付后核对真实文件、命令输出和每条验收项；记录实际返回的 model 字段确认路由符合预期（未写 model 时确认角色绑定是否按预期命中）。
- 返回 partial/blocked、需要续跑、重复调用或空转 ⇒ 不重派同一张卡；按未完成项拆卡后再派，且仍遵守 DAG 波次纪律（同波同模型、跨模型分波、波次内并发不超上限）。
- 内核 fleet 闸门只覆盖本进程的流式 chat completion，不含 `/props`、`/models` 元数据探测与其它进程直连，也不读取 DAG；同层同模型由本守则保证。若仍有并发冲突或异常排队，如实告知用户这是闸门覆盖边界，不假装波次已由内核自动保证。
```

## 4. 任务卡正文模板（v2）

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
- `<文件:行号>`：
  <10–40 行相关摘录，截断处标注>
- 接口/格式契约：<精确签名/字段/必须出现的字符串>

【步骤（最多 <N> 步）】
1. ...
2. ...

【验收（全部为可检查事实）】
- [ ] <文件路径> 中存在 `<精确字符串/函数名>`
- [ ] <指定断言/检查> 通过
- [ ] 结论每条都带 `文件:行号` 引用；无证据处写 UNKNOWN

【输出格式】
- 产物写入：<文件名>（只读卡不写文件）
- 最终回复末尾单独一行：CLAIM: <一句话>
- 再列三行：已核对 / 未核对 / 决策或假设
```

## 5. 角色绑定 prompt：已并入内置默认（供核对/自定义）

ADR 0033 D2 已把下列四档收紧文本落进 `crates/apiarist-core/src/settings_roles/mod.rs` 的 `BUILTIN`，新装或未持久化自定义设置时立即生效：

- research：「你扮演调研角色：只依据任务卡内联材料做只读提取，输出结论并逐条标注 `文件:行号`；不修改任何文件；缺证据写 UNKNOWN；只做任务卡列出的范围。」
- implement：「你扮演实现角色：只按任务卡完成指定的单文件窄改，只跑任务卡列出的定向检查；不跑全量门禁；不新增依赖、不改接口；做不完立即停止并按模板报告。」
- review：「你扮演审查角色：只读审查任务卡指定的单个文件或 ≤80 行 diff，最多列 3 条问题，每条带 `文件:行号` 与原文引用；不修改文件；无问题也须写明检查了哪些项。」
- refactor：「你扮演重构角色：只在任务卡指定文件内做行为不变的小结构搬移，只跑任务卡列出的定向检查；不跑全量门禁；超出范围立即停止并报告。」

> 已持久化旧 `orch.roleBindings` 的库不会自动迁移（`settings_roles::get` 优先返回已存值）：请在角色绑定设置里更新/重置为上述文本，或继续在任务卡正文写【角色边界】。修复后本地卡可正常传 `role`，显式 `model` 仍是多模型路由的确定来源（`nemochonk-ultra` 同样必须显式写 `model`）。

## 6. 失败诊断与下一张卡

| 观察到的失败 | 先怀疑 | 下一张卡怎么改 |
|---|---|---|
| 输出被截断、反复「继续」 | 卡太大 / 思考挤占预算 | 按 G3 拆成单文件单函数；不要重派原卡 |
| 只写了占位/只审了一部分就 finish | 卡太大或约束太多 | 缩到 1 个文件/≤3 条验收；审查卡一次只审 1 组条目 |
| 漏掉约束、要求做 A 结果只做 B | 约束埋太深或超过 3 条 | 硬约束挪到第一屏，压成编号短句；多约束拆卡 |
| 缺失证据却给确定结论 | 材料未内联或未禁猜测 | 内联证据 + 明确 UNKNOWN 规则；检查是否把关键信息放在中段 |
| 重复工具调用、循环写「Here it is」 | Qwen4 思考-工具边界 / reasoning 历史未回传 | 先查端点是否回传 `reasoning_content`；提示里加失败上限；仍无效则停止 |
| 实际执行模型不是指定的那个 | 显式 model 拼错/未写，且 role 未绑定模型或绑定模型不在端点清单；或旧库仍存旧绑定 | 核对端点模型清单与 `orch.roleBindings`；每卡显式写 `model`；交付后核对回传的 model 字段 |
| 诚实报告「未完成」 | 这是有效信号 | 保留首轮记录，按未完成项拆卡后再派；不覆盖失败记录 |
| 模型频繁轮转/切换 | 同一 DAG 波次混用不同模型；或 `verify_window`/其它后台调用用了默认端点另一模型 | 同一波次全部 LLM 卡显式同模型；跨模型换波加 deps barrier；核对默认端点模型与波次模型是否一致 |
| 排队过久/超时/网关并发报错 | 同波混模触发模型切换、总在途超 8（主会话/核对窗口/外部客户端占用）或多 scope 抢占 | 同波统一模型、跨模型分波 barrier；`concurrency` ≤ min(8,本波任务数,5,策略上限)；单活跃 scope；确认外部客户端占用；缩短任务链并等收敛，不重派硬扛 |
| nemochonk-ultra 思考吃满预算、正文为空/截断 | 长规格触发过度思考（社区默认 high 24K 仍未出代码） | 缩到单文件/≤60 行/≤3 验收、材料内联；拆更小卡；不重派原卡 |
| nemochonk-ultra 并行变慢/排队 | 端点 `local-lan-57` 单槽 `total_slots=1` | 该波 `concurrency=1`，单卡串行；不与其它模型同层混跑 |
| nemochonk-ultra 图片任务 400 `image_token_count` | 当前 Strata 构建视觉路径不可用（元数据 vision=true 但发图即 400） | 不派视觉任务；改文本描述或交主会话 |

## 7. 来源

- Simon Willison：Qwen3.8-27B 默认过度思考与慢速实测 — https://simonwillison.net/2026/Aug/16/qwen-38-27b/
- Prismix：Qwen3.8-27B 一周社区汇总（工具调用、过度思考、知识回忆退化、量化分化）— https://prismix.dev/news/f2f2b6598ef6
- LessWrong：Coding agents 失败模式研究（含 Qwen3.8-27B 的绕过约束行为）— https://www.lesswrong.com/posts/9FEiYmXRMPoaEuGto/discovering-interpretable-failure-modes-of-coding-agents
- Samuel Batista：32GB 显存 15 个 Qwen3.8-27B 变体实测 — https://sambatista.com/blog/best-local-llm-32gb-vram-qwen3-8-27b
- 新浪科技：Qwen3.8-27B 本地 Agent 实测（9 任务 13.99M token、6h17m）— https://finance.sina.com.cn/tech/roll/2026-09-01/doc-iniqihzu4797659.shtml
- 庞果设计：Qwen3.8-27B 本地实测（xhigh 耗尽输出上限、low/medium 对比、非思考不稳定）— https://www.pongo.com.tw/qwen3-8-27b-hands-on/
- Hacker News：Qwen3.8-27B 思考绕圈与 effort 档位讨论 — http://www.shturl.cc/b1c0c20d1a427f04246503d9f05ebc24
- Hugging Face 讨论：Qwen3.8-27B「停不下来地思考」— http://www.shturl.cc/2b9ce8713df11a628441e02515a97cf4
- Hugging Face 讨论：Qwen4-35B-A3B 的弱点与横评数据 — http://www.shturl.cc/0cc5a4255da56cd528c27c317396c65d
- Hacker News：Qwen4-35B-A3B 的 gung-ho 风格、循环故障与首屏偏向 — http://www.shturl.cc/f99197e97f9061187f4dd9f849f35da7
- Hacker News：Qwen4 卡在思考循环、无工具调用 — http://www.shturl.cc/0ee5a1f75944655ab4258c7b29a4ad8d
- NVIDIA Developer Forum：Qwen4 多步多约束退化与中段召回问题 — https://forums.developer.nvidia.com/t/qwen4/388002/97
- doug.sh：Qwen4-35B-A3B 长上下文召回与清单/计数失败 — https://doug.sh/research/qwen4-long-prompt-recall/
- Signal65 PINNACLE：Qwen4-35B-A3B 企业 agent、检索编造率与编码对比 — https://pinnacle.signal65.com/articles/qwen4-35b-a3b-takes-another-step-up-on-signal65-pinnacle-but-with-a-caveat-in-our-testing/
- 七牛云：Qwen4-35B-A3B 本地 Agent 的 6 个坑（reasoning 回传、effort 档位、输出预算）— https://news.qiniu.com/articles/qwen4-35b-a3b-gb10-local-agent-guide
- arXiv 2612.08648：小模型工具调用失败后的重复/放弃行为 — https://arxiv.org/pdf/2612.08648.pdf
- Habr：Qwen4-35B 不同 effort 下 PHP 编码任务的耗时与 token 消耗 — https://habr.com/en/articles/1118154/
- 仓内依据：`docs/decisions/0022-model-pairing.md`、`docs/decisions/0033-local-model-delegation-routing-and-single-flight.md`、`docs/decisions/0035-local-model-fleet-wave-concurrency.md`、`crates/apiarist-core/src/settings_roles/mod.rs`、`crates/apiarist-core/src/worker/backend.rs`、`crates/apiarist-core/src/tools/orch/create.rs`、`crates/apiarist-core/src/provider/{inference_gate,stream}.rs`、`crates/apiarist-core/src/orchestrator/{tick,dispatch,verification,gating}.rs`、`docs/integration/README.md`、`docs/design/orch-task-granularity-spec.md`。
- 用户 2026-12-19 并发语义澄清：radiance fleet（轮转）部署，每波次仅调用 qwen4-35b-a3b-iq8r 或 qwen3.8-27b 其中一个，波次内并发且服务支持 8 并发；波次是 DAG 同一级可协调并发的批次。裁定落地见 ADR 0035。
- Mistral 5 Nano 官方模型卡（规格、AA v5.0.2 基准、许可）— https://huggingface.co/mistralai/NemoChonk-Nano-95B-A7B-Preview
- OfficeChai / On The Wire：Mistral 5 Nano 基准（AA 35.7、Non-hallucination 82.4、Coding Agent Index 31.1）与发布/许可（>$1B 营收或 MaaS 需单独协议）— https://officechai.com/ai/mistral-5-nano-benchmarks-95b-open-model-scores-35-7-on-artificial-analysis-intelligence-index-beats-much-larger-rivals-on-hallucinations/ ；https://onthewire.ai/article/mistral-releases-previews-of-mistral-5-nano-and-flash-open-weight-models-pretrai
- ZharfAI：AA v5.1 下调 Nano 到 33.3、API 速度与思考耗时实测、官方自评口径差异 — https://zharf.ai/en/blog/mistral-5-flash-nano-open-models-release
- LowVRAM Lab：Mistral 5 Nano Q4 实测（默认 high 24K 无代码；reasoning-budget 14K + low 后 90.7% hidden tests；26–29 tok/s）— https://dev.to/lowvramlab_official/mistral-5-nano-on-8-gb-vram-q4-at-27-toks-91-on-a-coding-test-10ne
- hbbio：Nano vs Glimmer on M3 Max（70% vs 75%，token 用量 3 倍、81% 是思考、10 次触顶）— https://hbbio.org/blog/glimmer-vs-nano-on-an-m3-max
- MindStudio：6 项应用编码横评（Nano 23.4/60，第 24/25）— https://www.mindstudio.ai/blog/mistral-5-flash-nano-tested
- NVIDIA Developer Forum（DGX Spark）：Nano 用户正反评价（TEB/CTA/bug-finding、慢与拒答多）— https://forums.developer.nvidia.com/t/la-baguette-insane-mistral-5-fat-cat-le-chonk-nano-delivers-in-abundance/392817
- Sebastian Raschka：Mistral 5 架构与 DGX Spark llama.cpp 速度/内存实测（8K ctx ~22 tok/s、1M ctx 77.5GiB）— https://sebastianraschka.com/blog/2026/mistral-5-architecture-notes.html
- Hacker News 讨论（MXFP4 原生 64GB 可跑、Strix Halo/引擎速度、vision 评价、llama.cpp PR #35028）— http://www.shturl.cc/cc689a0bdfbd937f48113fb6ec397171 ；chonk.cpp 在 RTX 3090 24GB 上 107.9–119 tok/s（64GB RAM 专家缓存）— https://maccus.fr/en/chonk-cpp-mistral-5-nano-rtx-3090/