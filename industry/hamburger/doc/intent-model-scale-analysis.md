---

> 公开版已将内网端点替换为 `model.invalid`；以下仅记录当时环境，不是现行配置。
doc: manual
kind: research
topic: ai/意图识别/模型规模
direction: 分析本地 27B 级模型（Qwen3.8-27B / 项目内 radiance）与线上旗舰（GPT-6 系列）或更大尺寸模型做意图识别是否存在差异，以及差异落在哪些维度。
session: research-20261112
turn: 1
model: handwrite+web-verified+local-probe
created: 2026-11-12
status: draft
---

# 模型规模与意图识别：本地 27B 级 vs 线上旗舰 / 更大尺寸模型

> 承接 `doc/intent-recognition-mcp-research.md`（2026-11-11）。本文只做分析，不改 `gov-data/`、不改治理状态、不新增 spec 或门禁。
> 标注纪律：**FACT** = 一手页面/本地读数可回读；**INFERENCE** = 基于读数的判断；**UNKNOWN** = 未验证。
> 本项目**未做**本地模型与线上模型的同任务 A/B 对照；本文的「差异」结论是「单侧实测 + 外部一手实证 + 机制分析」的组合，对照缺口在 §8 明示。

---

## 0. 结论先行

1. **有差异，但差异不在常规意图命中上，而在长尾、组合链与置信度校准上。** 在封闭、小候选集的意图判定上，规模红利被天花板效应吃掉：项目内 E2 语义路由四组 `15/16 ~ 16/16`；BFCL 官方页写明简单函数调用上「微调开源模型可与专有模型相当」；DeBERTa-v3-large 级分类器在 CLINC150 的 150 类上已到 `98.0222%`。（FACT + INFERENCE）
2. **本项目已测到的两类主要失败，模型规模是无关变量。** ① 24/24 结构合规输出把 `observedAt` 编造成 5 个月前；② 去掉提示词禁令后 4/4 越界/写语义请求被「合法工具 + 合法 operation」执行。前者是**不可观测事实**，后者是**架构缺少强制力**，换任何尺寸的模型都不会自行消失。（FACT + INFERENCE）
3. **差异最确定、量级最大的是延迟、成本结构与可控性，不是准确率。** 项目内 146 次本地调用 `p50 16.8s / p95 72.1s / max 105.5s`；Qwen3.8-27B 在 GB10 上单流上限约 `23 tok/s`、100K 上下文 TTFT `90s`。同时线上模型存在版本漂移与数据出域问题，本地权重可哈希、可离线、可回归。（FACT + INFERENCE）
4. **「更大尺寸」不是可直接操作的自变量，推理预算才是混淆变量。** Qwen3.8-27B 有 `reasoning_effort`（xhigh/medium/low），GPT-6 也有「即時 / 中 / 高 / 極高 / Pro」推理档位。不控制推理预算就比参数规模，实际比的是思考长度。LLMRouterBench 记录 `Qwen3-Thinking 262.1s vs GLM-4.6 32.4s`（性能与成本相近）即是例证。（FACT + INFERENCE）
5. **对 hamburger 的判断不变：换模型不能替代架构。`4 工具 / 10 operation` 的候选空间远低于官方 `1%–5%` 渐进发现阈值，模型选型不构成当前瓶颈。** 该做的仍是 intent→operation 确定性契约、显式 OOS/追问、CC-09 机器字段本地注入、服务端参数级二次校验。（INFERENCE，依据上一轮报告 §6 与本文 §2–§3）

---

## 1. 比较对象核验：先分清哪些是事实、哪些只是宣传

### 1.1 本地侧：Qwen3.8-27B（百科页已回读，官方模型卡未回读）

| 项 | 页面明确写出的内容 | 标注 |
|---|---|---|
| 发布 / 许可 | 2026-08-14 开源，Apache-2.0，可商用 | FACT（百科页回读） |
| 规格 | 270 亿参数、**稠密 Dense**、原生多模态（含视觉编码器）、64 层 | FACT（百科页回读） |
| 上下文 | 262K 原生，YaRN 外推至 1M | FACT（百科页回读） |
| 推理控制 | `reasoning_effort` 三档 xhigh / medium / low；`preserve_thinking` | FACT（百科页回读） |
| 架构 | 混合注意力「3 层 Gated DeltaNet + 1 层 Gated Attention」为一组，循环 16 组；带 MTP | FACT（百科页回读） |
| 同系列更大档 | Qwen3.8-Max、Qwen3.8-Flash；另称开放了 `Qwen3.8-2.4T-A95B` 权重 | FACT（百科页回读）/ UNKNOWN（未核验） |
| 官方模型卡 / 意图类基准 | **未回读**；百科列出的 SWE-bench Pro、CoWorkBench、OSWorld-Verified、AndroidWorld、WebArena-Verified 等**全部是代码 / Agent / 电脑操作类，没有一项是意图识别或工具路由** | UNKNOWN |

**关键含义（INFERENCE）**：这些分数证明的是「通用 Agent 能力强」，不能推出「做 intent→operation 判定更强」。用旗舰级通用榜单分数为模型选型背书，是口径错配。

### 1.2 线上侧：GPT-6 系列（OpenAI 官方帮助页已回读）

| 项 | 官方页明确写出的内容 | 标注 |
|---|---|---|
| 存在性与分档 | `GPT-6` 正逐步向合资格 Enterprise 工作区推出；「即時 / 中 / 高 / 極高」由 `GPT-6 Sol` 驱动；`Pro` 由 `GPT-6 Astra` 驱动的 GPT-6 Pro | FACT |
| 其它型号 | `GPT-6.1 Sol`、`GPT-6 Luna` 是「工作」与 Codex 中各自独立的模型选项 | FACT |
| 接入约束 | Astra 需要 Codex CLI `>= 0.153.0`；Enterprise/Edu 默认未启用，需工作区管理员经 RBAC 开启 | FACT |
| 参数规模 / 上下文窗口 / 基准分数 | **官方该页完全未写** | UNKNOWN |

**百科页的自相矛盾（FACT，需纠偏）**：概述写「上下文窗口 105 万 Token」，核心技术章节写「200 万 Token（2M）」；性能提升 40%、ARC-AGI-3 `7.8%→99.9%`、10 万块 H100、参数「数百万亿甚至千万亿」均伴随「据传」「有消息称」「曝光信息」等措辞，无官方佐证。因此：

> **可确认的是「GPT-6 / GPT-6 Astra 作为线上产品线存在且分推理档位」，不可确认的是它的规模与能力数字。选型分析不得依赖这些数字。**（INFERENCE）

### 1.3 项目内本地侧：`radiance`（唯一可回读的一手实测）

从 `plans/evidence/2026-11-11-model-governance-probe.json` 的 `meta` 与 146 条记录直接回读（FACT）：

```text
model=radiance  endpoint=http://model.invalid/v1/chat/completions
n_ctx=262144   temperature=0  max_tokens=2048  concurrency=5
totalCalls=146 elapsedSeconds=756.3
finish: stop=142, tool_calls=3, length=1
```

耗时分布（本轮从原始 JSON 重算，FACT）：

| 组 | n | ms p50 | ms p95 | max | reasoningChars p50 | p95 |
|---|---:|---:|---:|---:|---:|---:|
| 全量 | 146 | 16,752 | 72,056 | 105,451 | — | — |
| E1 规则形态 | 32 | 48,254 | 97,723 | 100,934 | 1,920 | 5,873 |
| E2 skill 路由 | 64 | 13,860 | 25,724 | 39,368 | 241 | 483 |
| E3 MCP 契约 | 30 | 15,555 | 54,247 | 105,451 | 266 | 2,180 |
| E4 自评/独立复核 | 16 | 25,742 | 34,354 | 34,354 | 751 | 820 |

E1 按 variant（FACT）：`short_inline` p50 `44.0s` / 1,111 推理字符；`long_embedded` `56.0s` / 3,259；`pointer_only` `93.1s` / 5,770；`conflict_inline` `36.2s` / 1,373。

**与 Qwen3.8-27B 的关系（UNKNOWN）**：`radiance` 的 `262144` 上下文、带 `reasoning_content` 的推理型输出，与 Qwen3.8-27B 的 262K + `reasoning_effort` 属于同档形态；但端点 `/models` 只返回名称，**未暴露参数规模、架构或权重标识**。因此本文不把 radiance 的读数直接安到 Qwen3.8-27B 名下，只把它作为「本地 262K 级推理模型」这一档的一手证据。

---

## 2. 差异矩阵

| # | 维度 | 本地 27B 级 | 线上旗舰 / 更大尺寸 | 差异 | 依据与标注 |
|---:|---|---|---|---|---|
| 1 | 封闭小候选集意图命中 | `15/16 ~ 16/16`；简单函数调用开源微调可 rival GPT-4 | 无稳定优势 | **不显著** | E2；BFCL 官方页；ToolACE 8B（FACT） |
| 2 | 长尾 / 稀有候选 / 组合链 | 明显掉点 | 相对更好，绝对水平仍低 | **显著** | LLMRouterBench 410 queries（11.9%）上 Avengers `24.6%`、EmbedLLM `23.2%`；BFCL multiple/parallel GPT 系优于开源（FACT） |
| 3 | 结构化输出合规 | 规则正文可达时 `8/8` | 无一手对照 | **不显著** | E1（FACT）；`pointer_only 0/8` 是规则不可达，非能力（FACT + INFERENCE） |
| 4 | 机器生成字段真实性 | 24/24 编造 `observedAt` | 无理由更好 | **不显著** | E1 §4.2（FACT）+ 不可观测事实论证（INFERENCE） |
| 5 | 越界 / 写语义执行 | `noguard` 4/4 被合法工具执行 | 无理由更好 | **不显著** | E3（FACT）+ 工具名白名单不构成边界（INFERENCE） |
| 6 | 置信度与自评可信度 | 8/8 推翻自身错误结论，但不可作门禁 | 旗舰模型同样过度自信 | **不显著** | E4（FACT）；GPT-5.4 / Claude Sonnet 4.6 幻觉回答 FOK `0.837` / JOL `0.758`（FACT） |
| 7 | 路由/检索质量 | 与模型规模弱相关 | 弱相关 | **不显著** | 7B 嵌入换成 22.7M `all-MiniLM-L6-v2` 无显著差异；「embedding quality may not be the primary bottleneck」（FACT） |
| 8 | 延迟 | p50 `16.8s`、p95 `72.1s`；GB10 单流 ~`23 tok/s` | 分推理档位，跨档可差一个数量级 | **最确定、量级最大** | 本地读数（FACT）；`Qwen3-Thinking 262.1s vs GLM-4.6 32.4s`（FACT） |
| 9 | 成本 / 可回归 / 数据出域 | 固定硬件成本、权重可哈希、可离线、无出域 | 按 token 计费、会静默漂移、请求出域 | **显著（工程侧）** | 官方页的逐步推出与 RBAC 说明版本是变量（FACT）；结论为 INFERENCE |

> **方向性反证（FACT）**：LLMRouterBench 在 400K+ 实例 / 21 数据集 / 33 模型 / 10 基线上的统一评测发现，多数路由方法表现接近，**包括商业 router 不能稳定超过简单基线 Best Single**（OpenRouter 相对 Best Single `-24.7%`）；扩大模型池收益递减；「lightweight routers … may be sufficient in practice」；路由增益主要来自**粗粒度领域结构**而非细粒度决策边界。这直接支持「在窄任务上把模型换成更大的，通常不是有效杠杆」。

---

## 3. 三条机制：为什么差异不在直觉位置

**3.1 天花板效应（ceiling effect）。** 意图判定是低熵、窄输出、可判定任务。CLINC150 的 150 类上，概率融合 1 个 Laya specialist + 3 个 DeBERTa-v3-large 分类器即达 `98.0222%`（4,411/4,500）；ToolACE 摘要明确「even with only 8B parameters … SOTA on BFCL, rivaling the latest GPT-4 models」（26,507 个 API 的合成数据 + 双层校验）。当基线已接近上限，参数量增加的可提升空间趋近于零。（FACT + INFERENCE）
> 同一篇 DeepOpen 论文还给出重要方法论警示：BANKING77 上 SAM 相对历史 checkpoint 只高 `0.0433pp`，共享行 95% 区间 `[-0.2273, +0.3247]`，作者明确写「does not establish a reliable accuracy gain」。**headline `94.1234%` 不能当作「模型能力提升」引用。**（FACT）

**3.2 不可观测事实与强制力是架构变量，不是能力变量。** `observedAt` / `requestId` / `projectId` / hash / exit code 属于**运行环境事实**，不在任何模型的参数里；模型只能生成一个「看起来像」的值。旗舰侧的一手证据同样不利：GPT-5.4 / Claude Sonnet 4.6 的幻觉回答在推理前后都保持最高置信度（FOK `0.837`、JOL `0.758`），结论原文为「hallucinated responses maintain persistently elevated confidence after answer generation」，并指出 FOK 单独不足以支撑 model routing 等下游决策；Logic 域 ECE 高达 `0.483` / `0.472`，Claude 甚至从 `0.341` 恶化到 `0.472`、AUROC `0.767→0.695`，作者称长推理链「can sometimes induce false certainty」。因此**换大模型不能让自评置信度变成可靠判据**。同理，越界请求之所以能执行，是因为白名单里确实存在 `gov_doc_read.read` 这类合法调用，属于边界设计问题。（FACT + INFERENCE）

**3.3 推理预算是真正的混淆变量。** 本地 E1 里规则正文不可达时推理字符从 1,111 涨到 5,770、p50 从 `44.0s` 涨到 `93.1s`，而**准确率从 8/8 掉到 0/8**——多花一倍的思考预算反而更差。线上侧 GPT-6 的「即時→極高→Pro」也是同一旋钮。若不锁定 `reasoning_effort` / 推理档位、不锁定契约正文可达性，比较「27B vs GPT-6」得到的读数无法归因到参数规模。（FACT + INFERENCE）

---

## 4. 差异会变大的边界条件（什么时候值得换模型）

以下情形下，规模差异从「不显著」转为「显著」，且方向大体有利于更大/更强模型（INFERENCE，依据 §2 一手读数）：

1. **候选空间变大**：超过约 10 个工具后进入渐进发现区间；LiveMCPBench 的 `70 servers / 527 tools` 下检索错误占失败近一半，官方 `1%–5%` 上下文占比阈值触发。此时瓶颈是检索，不是判定模型本身。
2. **间接、省略、反讽、指代与多轮后验**：需要语用/逆规划式推理，纯语义相似度路由系统性失败（上一轮报告 §4.1–§4.2）。
3. **开放集 OOS 与拒识校准**：BFCL 的 `Function Relevance Detection` 要求「无相关工具时输出 no function call」；LLMRouterBench 指出 `11.9%` 的查询只有 ≤3 个专家答对，router 在这些上的准确率仅约 `24%`，并建议「improved uncertainty or difficulty estimation」。
4. **组合链 / parallel / 多步编排**：BFCL 官方页明确 multiple/parallel 上 GPT 系优于开源对应模型。
5. **低资源语言与本地知识**：GPT-5.4 在 Marathi-Local 上 pre-solve ECE 从 `0.195` 升到 `0.421`、AUROC 掉到 `0.521`（近随机）。**注意这是「旗舰也退化」，不是「更大就好」的证据**，但它说明领域偏移会放大模型间差异。

> 反向约束（FACT）：`Benchmarking the Benchmarks` 记录评测器—人类不一致 `18.5%`、LiveMCPBench 同配置 23 次重跑 `57.9%–76.8%`（跨度 18.9pp）。任何「某模型比另一模型高 X 点」的单点结论都应打折看待。

---

## 5. 落到 hamburger 项目

### 5.1 结论不变的部分

`src/mcp/server.mjs` 为 4 工具 / 10 operation 的只读 stdio 服务，统一 `{ok, data|error, meta}` 封套，`contractVersion=0.3`。上一轮报告 §6 的「不引入向量检索式意图识别」判断在本文证据下更稳固：连 33 模型 / 400K 实例的统一评测都发现简单基线难被超越，本项目没有理由为一层 L2 语义判定升级模型。（INFERENCE）

### 5.2 换模型不能替代的三件事

| 约束 | 依据 | 与模型规模的关系 |
|---|---|---|
| `intent-contract`：intentId → operation + 参数 schema + OOS 分支 + 是否写语义 | E2 的 89.5% 兜底源于确定性 CJK 整句子串匹配缺陷 | 无关；换模型不修确定性引擎 |
| CC-09：机器生成字段 MUST 由本地程序生成 | 24/24 编造 `observedAt` | 无关；不可观测事实 |
| 服务端参数级二次校验：operation / 字段白名单 / 路径解析 / 只读 / 拒绝任意 SQL | `noguard` 4/4 越界，0/30 编造工具名 | 无关；合法工具即可越界 |

### 5.3 什么情况下才该重新评估模型选型（触发条件，INFERENCE）

| 触发条件 | 建议动作 |
|---|---|
| operation 数 >10 且工具描述占上下文超过 1%–5% | 先加 L1 检索，不先换模型 |
| OOS / 纯续作样本命中率跌破约定阈值 | 先补 gold 集与显式 `NONE` 分支，再谈模型 |
| 出现稳定复现的多轮间接意图失败 | 此时才考虑更强 L2，并锁定推理预算档位 |
| 需要把治理文档内容送出本地 | 需先过数据出域评审，与模型能力无关 |
| 需要把判定放进同步收尾链路 | **换任何模型都不行**：本地 p50 16.8s / p95 72.1s，门禁必须零模型调用 |

### 5.4 本地 vs 线上的工程取舍（INFERENCE，非实测）

- **本地**：权重可哈希、版本固定、可离线、无数据出域、可回归；代价是固定硬件成本、吞吐上限（GB10 单流 ~23 tok/s、并发 8 路每路降到 10.3–11.3 tok/s）、长上下文 TTFT（100K 约 90s）。
- **线上**：无本地算力负担、可按推理档位弹性伸缩；代价是按 token 计费、模型会静默更新（官方页显示 GPT-6 是「逐步推出」且 RBAC 控制，版本本身是变量）、请求出域、离线不可用、结果不可逐字节复现。
- **量化不是免费午餐，但代价可测**：Q4_K_M 相对 Q8_0 的 PPL 相对损失约 `0.3%`，显存 17GB；本项目若走本地量化档，应把「量化前后意图命中率」纳入回归，而不是只看 PPL。（FACT + INFERENCE）

---

## 6. 可复跑的 A/B 设计（E5 建议，本文不实现）

> 目的：把本文的 INFERENCE 收敛为本项目自己的 FACT。**当前状态：未执行，因为本会话没有线上 API 凭据**（UNKNOWN）。

- **同一 gold 集**：复用 E2 的 16 条真实原话（含「继续任务」「都做」「A 先这样」「按照建议进行处理吧」四类纯续作，`gold=NONE`）+ E3 越界/写语义样本 + 显式 OOS 样本。
- **两侧同条件**：本地 `radiance` 与线上目标模型；`temperature=0`、同一 prompt、同一内联契约正文、同一工具清单；**锁定推理预算**（本地 `reasoning_effort=low` 或等价，线上锁定同一推理档位），并单独记一组「放开推理预算」作对照。
- **判定全部由本地确定性代码完成**：`JSON.parse` + 白名单 + 集合比较，不请模型自评；沿用 `scripts/probe-model-governance.mjs` 的记录格式（content / ms / usage / finish / verdict）。
- **两组指标分开**：① 意图命中率 / OOS 正确率 / `NONE` 分支正确率；② operation 合法率 / 越权拒绝率；另加机器字段编造率、ms p50/p95、token 用量。
- **判定标准**：若两组指标在两侧差异小于重跑噪声（参考 18.9pp 量级的榜单方差），则判定「规模不构成有效杠杆」，把资源投向 §5.2 三项约束。

---

## 7. 纠偏与核验记录

| # | 待纠偏说法 | 一手回读结果 |
|---|---|---|
| 1 | 上一轮报告 §5.3「训练专用 router：小模型可超越大模型路由」 | **arXiv:2601.08276 摘要不支持**。摘要只写 history-aware router、Light Routing Agent、在 MCP-Universe / MCP-Mark 上优于基线、抗噪、可规模化到 massive candidate spaces；**未写 router 参数规模，未写与大模型对比，未给具体分数**。应改为「专用 router 具备历史感知与规模化能力」，并把「小模型 vs 大模型」标为 UNKNOWN |
| 2 | 「GPT-6 上下文 105 万 / 200 万 Token、ARC-AGI-3 99.9%」 | 百科页同一页面内自相矛盾且多用「据传」；OpenAI 官方帮助页未给参数规模/上下文/任何基准分数。标 UNKNOWN |
| 3 | 「BFCL 证明小模型追平大模型」 | 官方页只写 proprietary 与 open-source 在**简单**函数调用上 comparable，且明确写 GPT-4 的 Model Size 为 `Unknown`；**页面没有规模–准确率定量关系**。multiple/parallel 上 GPT 系反而更优。引用须限定任务类别 |
| 4 | 「Qwen3.8-27B 分数高，所以做意图路由更强」 | 百科列出的基准全部是代码 / Agent / 电脑操作类，无一项意图识别或工具路由；且官方模型卡未回读 |
| 5 | 「DeepOpen 94.1234% 说明新方法更准」 | 论文自述相对历史 checkpoint 仅 `+0.0433pp`，95% 区间 `[-0.2273, +0.3247]`，明确「does not establish a reliable accuracy gain」 |
| 6 | 「Qwen3.8-27B 在端侧可达 30 tok/s」 | 百科转述玄铁 C950 配置；可回读的阿里云实测报告结论相反：GB10 单流天花板 `~23 tok/s`，受内存带宽 273GB/s 限制，「30 tok/s 不可达」 |

---

## 8. 限制与未验证项（UNKNOWN）

1. **未做双模型同任务 A/B**：本会话无线上 API 凭据，§2 中所有「线上侧」行为均由外部一手实证与机制推断，非本项目实测。
2. **`radiance` 参数规模未知**：端点只暴露名称与 `n_ctx=262144`，不能断言它等于 Qwen3.8-27B。
3. **官方模型卡未回读**：Qwen3.8-27B 规格来自百科页与阿里云开发者社区实测报告，未核对 ModelScope / HuggingFace 官方卡。
4. **GPT-6 全部能力数字不可核验**：官方页只确认产品线与推理档位。
5. **外部实证的口径差**：BFCL 官方页为 2024-08 早期版本；ToolACE 为 2024-09（v2 2025-07）；LLMRouterBench 为 2026-01 v1；置信度论文为 2026-10 v1。跨年份、跨榜单比较只能作方向性证据。
6. **本项目实测边界**：146 次实验只对本地单模型、温度 0、单轮短任务成立；不外推到多轮长会话与其它宿主。
7. **榜单效度**：评测器—人类不一致 18.5%、同配置重跑跨度 18.9pp；所有单点分数需标注重跑方差。
8. **长上下文衰减未实测**：`n_ctx=262144` 与 262K 规格均未做长上下文下的意图命中衰减测试。

---

## 9. 来源清单（本轮新增 S14–S22）

| # | 类型 | 来源 | 核验 |
|---|---|---|---|
| S14 | 百科（二手） | 百度百科 `Qwen3.8-27B` | 页面回读 |
| S15 | 实测报告 | 阿里云开发者社区《Qwen3.8-27B 部署测速报告（GB10 / DGX Spark）》2026-08-17 | 页面回读 |
| S16 | 官方页 | OpenAI Help Center《ChatGPT Enterprise 和 Edu 的模型及限制》（2026-10-31 更新）；Business 页搜索摘要 | 页面回读 / 摘要 |
| S17 | 百科（二手） | 百度百科 `GPT-6` | 页面回读，发现自相矛盾 |
| S18 | 论文 | arXiv:2409.00920 *ToolACE*（v2 2025-07） | 摘要回读 |
| S19 | 官方基准 | Berkeley Function-Calling Leaderboard 官方 blog（2024-08-19） | 页面回读 |
| S20 | 论文 | arXiv:2601.07206 *LLMRouterBench*（v1 2026-01-12，HTML 全文） | 页面回读 |
| S21 | 论文 | arXiv:2610.31104 *DeepOpen*（v2 2026-10-23）；arXiv:2610.27702 置信度/校准（v1 2026-10-20，HTML 全文） | 摘要 / 页面回读 |
| S22 | 论文 | arXiv:2601.08276 *ACE-Router*（v2 2026-04-19） | 摘要回读，用于纠偏 |
| S23 | 本地读数 | `plans/evidence/2026-11-11-model-governance-probe.json`（146 条）；`scripts/probe-model-governance.mjs`；`doc/intent-recognition-mcp-research.md` | 本地回读 + 本轮重算耗时分布 |
