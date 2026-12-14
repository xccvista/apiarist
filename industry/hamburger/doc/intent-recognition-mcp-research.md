---
doc: manual
kind: research
topic: ai/意图识别
direction: 调研意图识别的代表性项目、论文与前沿理论，并给出 MCP 框架下做意图识别/工具路由的架构与本项目落地建议。
session: research-20261111
turn: 0
model: handwrite+web-verified
created: 2026-11-11
status: draft
---

# 意图识别调研：项目、论文、前沿理论与 MCP 落地

> 标注纪律：**FACT** = 一手页面/原文已回读；**INFERENCE** = 基于读数的判断或建议；**UNKNOWN** = 未验证。
> 本文只做调研，不改 `gov-data/`、不改治理状态、不新增 spec 或门禁。
> 来源清单见 §8；引用数字一律注明是否来自一手摘要/官方文档。

## 0. 结论先行

1. **「意图识别」有两套不同口径，混用会导致方案选错。** 传统 NLU 的意图识别是「封闭标签集上的单句分类」；MCP 场景下是「开放、动态、超大候选集上的工具/服务器路由」。后者本质是前者的开放域变体，但指标、失败模式、工程重心都不同（INFERENCE）。
2. **MCP 协议本身没有 intent 原语。** 2026-07-28 规范把编排、授权、上下文聚合明确划给 Host，Server 只暴露 resources / tools / prompts。因此意图识别是 **Host/Client 侧职责**，协议只提供工具发现、缓存、schema、协商这些「抓手」（FACT：规范 Architecture + Tools 页）。
3. **理论前沿已从「分类」转向「对隐藏目标的逆推理 + 带风险约束的决策」。** 四条主线：语用/言语行为（RSA）、目标识别/逆规划、开放集与选择性预测、不确定性建模（校准/保形/信念状态）。共同点是「显式承认不可消除的不确定性」（INFERENCE，依据 §4 所列综述与原始文献）。
4. **MCP 规模化的主瓶颈是检索而不是推理。** LiveMCPBench 摘要明确：检索错误占全部失败原因近一半；官方渐进式工具发现给出 1%–5% 上下文占比阈值与四种检索策略（FACT）。
5. **对本项目的判断：当前 4 工具 / 10 operation 的规模，不值得上向量检索式意图路由。** 真正缺口是「确定性 CJK 子串匹配兜底率过高」和「合法工具执行越界语义」，应做 intent→operation 的确定性契约 + 显式 OOS/追问 + 服务端参数级二次校验（INFERENCE，依据 §6 项目实测）。

**需求对齐状态（UNKNOWN）**：在本仓库（`doc/`、`plans/`、`research/`、`templates/`、`.trae/`、`src/`）及历史会话检索中，均未找到把「意图识别」列为一个需求领域/条目的原文，历史会话检索返回 0 条。本文按「通用领域调研 + 本项目语境（skill 路由、MCP 只读服务）」双线展开；若该需求另有文档，请提供后按 §6 重新对齐。

---

## 1. 概念边界与问题定义

| 维度 | 传统意图识别（Intent Classification / Detection） | MCP 下的意图识别 / 工具路由 |
|---|---|---|
| 输出空间 | 固定、封闭的意图标签表 | 开放、动态增长的工具 / server 候选集 |
| 输入 | 单句 utterance（常配槽位填充） | 用户请求 + 对话历史 + 会话状态 |
| 主要指标 | Accuracy / macro-F1 / OOS 检出 | Recall@k、工具选择正确率、任务成功率、token/延迟 |
| 典型失败 | 域外话语以高置信被塞进已知类（ID-OOS） | 工具 schema 挤爆上下文、描述重叠导致选错、组合链条排错 |
| 代表基准 | ATIS、SNIPS、BANKING77、CLINC150 | LiveMCPBench、MCP-RADAR、MCP-Universe、MCP-Mark |
| 强制力落点 | 分类器阈值 / 拒识 | **服务端参数级校验**（工具名白名单不够） |

**理论定义**（INFERENCE，综合 §4）：意图不是句子的字面属性，而是对说话人隐藏目标、信念与承诺的**溯因/逆推理**（abductive / inverse inference）。由此可推出三条工程含义：① 输出应是分布而非硬标签；② 必须有「都不是」的拒识分支；③ 正确性标准包含语用得体性与决策代价，而非仅准确率。

---

## 2. 代表性开源项目

### 2.1 传统意图识别侧（均已回读项目主页，FACT）

| 项目 | 定位 | 关键事实 |
|---|---|---|
| `RasaHQ/rasa` | 全栈对话框架（NLU + DM），Apache-2.0 | 已标注 **Maintenance Mode / Legacy**；官方转向 `Hello Rasa` + `CALM`，README 原话 "We have moved beyond intents"、"The LLM understands the user; the code enforces the rules." 是「意图枚举 → LLM 理解 + 代码强制业务规则」迁移的行业信号 |
| `huggingface/setfit` | 少样本文本分类 | 无 prompt/verbalizer，Sentence Transformer + 分类头；README 称每类 8 条标注即可与 RoBERTa-Large 全量微调竞争（该对比基于 Customer Reviews 情感数据集，非意图数据集） |
| `thuiar/TEXTOIR` | 开放意图识别实验平台（ACL 2021） | 区分 open intent **detection** 与 **discovery**；集成 12 个检测方法 + 15 个发现方法，含 BANKING / OOS(CLINC150) / StackOverflow；仓库含 LICENSE 但未回读条款类型 |
| `clinc/oos-eval` | CLINC150 / OOS 官方数据 | 150 个 in-scope 意图、10 个域，含 out-of-scope 查询（论文 arXiv:1909.02027 摘要已回读） |
| `aurelio-labs/semantic-router` | 语义路由库，MIT | `Route(name, utterances, description, confidence_threshold, metadata)` → 编码 utterance 一次，query 做向量最近邻；`None` 表示无路由命中，需 `fit` + `confidence_threshold` 才支持拒答；支持 DecisionRouter / Chain / Merge / hybrid search，生产索引 Pinecone / Qdrant / Postgres |
| `vllm-project/semantic-router` | 模型与算力的「意图感知路由层」 | 仅检索到仓库定位，未逐页回读（UNKNOWN） |

> **纠偏（FACT）**：中文百科与部分二手文章把 `AutoIntent` 描述为「基于 LLM 上下文学习的意图识别框架」。arXiv:2509.21138 实际标题为 **AutoIntent: AutoML for Text Classification**（EMNLP 2025 System Demonstrations），做的是嵌入模型选择、分类器优化、决策阈值调优，支持多标签与 out-of-scope，**不是** ICL 意图框架。引用时必须以 arXiv 摘要为准。
> **纠偏（FACT）**：`semantic-router` README 只说 "decides in milliseconds"，**未给官方精确延迟数字**；二手资料流传的「4ms vs 3860ms」不在 README 正文中，不应作为官方基准引用。

### 2.2 MCP 工具路由/评测侧

| 项目 | 状态 |
|---|---|
| `icip-cas/LiveMCPBench`（论文内公开链接） | 70 servers / 527 tools 的可部署工具套件 + LLM-as-Judge，代码数据已公开（摘要 FACT；仓库未逐页回读） |
| MCP Nexus / mcp-tool-router / OmniMCP / ToolFinder 等 | 二手聚合资料列出的一批个人/小团队路由中间件（启发式→语义→LLM 三级、BM25+embedding RRF、meta-tool 保 prompt 缓存、FAISS 阈值拒答等）。**均未回读仓库、无独立第三方评测**，仅作方案思路参考，不引用其自报性能数字（UNKNOWN） |

---

## 3. 论文脉络

### 3.1 经典基线（摘要已回读，FACT）

| 论文 | 出处 | 贡献 |
|---|---|---|
| *An Evaluation Dataset for Intent Classification and Out-of-Scope Prediction*（Larson et al.） | arXiv:1909.02027，EMNLP-IJCNLP 2019 | CLINC150：150 意图 / 10 域 + OOS；结论是「in-scope 分类表现好，但 OOS 识别困难」，把开放集问题正式带入意图识别 |
| *BERT for Joint Intent Classification and Slot Filling*（Chen et al.） | arXiv:1902.10909，2019 | 确立「共享编码器 + 意图/槽位双任务头」的预训练基线 |
| *Deep Open Intent Classification with Adaptive Decision Boundary*（Zhang, Xu, Lin） | arXiv:2012.10209，AAAI 2021 | ADB：为每类学习自适应**球形**决策边界，用新损失平衡经验风险与开放空间风险；无需未知样本、不改模型结构 |
| *A Survey on Multi-modal Intent Recognition: Recent Advances and New Frontiers*（Zhu et al.） | ACL Anthology `2025.findings-emnlp.823`，EMNLP 2025 Findings，pp.15223–15236 | 首个 MIR 综述：文本/视觉/声学统一分类法、评测协议、前沿方向（多任务/多域/多语言）与开源资源清单 |
| *A joint learning classification for intent detection and slot filling: a review* | Neural Computing and Applications, 2025-06 | 联合建模综述（仅检索到条目，未回读正文，UNKNOWN） |

### 3.2 LLM 时代与开放意图前沿（摘要已回读，FACT）

| 论文 | 出处 | 要点 |
|---|---|---|
| *AutoIntent: AutoML for Text Classification* | arXiv:2509.21138，EMNLP 2025 Demo | 端到端自动化：嵌入选型 + 分类器优化 + 阈值调优，支持多标签与 OOS；强调效果/资源可权衡 |
| *Ellipsoid-Based Decision Boundaries for Open Intent Classification*（EliDecide） | arXiv:2511.16685，2025-11 | 指出 ADB 一类方法假设已知类各向同性、边界只能是球；改用可学习矩阵参数化**椭球边界** + 监督对比学习 + 扩张/收缩对偶损失，多个意图基准 SOTA |
| *DiscoverLLM: From Executing Intents to Discovering Them* | arXiv:2602.03429，ICML 2026 | 前提反转：用户常**尚未形成意图**，追问「你要什么风格」无效。用带层级意图的用户模拟器，以「具体化程度」为奖励，训练模型自适应**发散/收敛**；任务表现 +10% 以上、对话长度最多 -40%、75 人用户研究 |
| *DSRAG: A Double-Stream RAG Framework for Countless Intent Detection* | NAACL 2025 Industry Track（二手检索到题名与作者，未回读原文） | 方向性线索：意图数由「指标 × 维度」组合爆炸时用 query-to-query + query-to-metadata 双流检索（UNKNOWN） |

### 3.3 MCP 工具路由主线（全部 arXiv 摘要或官方页已回读，FACT）

| 论文 / 文档 | 机制 | 一手可读的关键数字 |
|---|---|---|
| **RAG-MCP** arXiv:2505.03275 | 外置索引语义检索，先选 MCP 再交 LLM | prompt token 减少 >50%；工具选择准确率 **43.13% vs 13.62%** 基线 |
| **ScaleMCP** arXiv:2505.06416 | agent 自主调用「MCP Retrieval Tool」；以 MCP server 为单一事实源做 CRUD 自动同步；TDWA 加权嵌入（对 name/description/params/合成问题分别加权） | 自建 **5,000** 个金融指标 MCP server 数据集，跨 10 LLM / 5 嵌入 / 5 检索器评测。二手汇总的「94.4% / 140K 查询」不在摘要中，需回读正文 |
| **MCP-Zero** arXiv:2506.01056 | **主动工具请求**（模型自述能力缺口）+ 两级层次语义路由（server→tool）+ 迭代能力扩展 | MCP-tools 数据集 **308 servers / 2,797 tools**；APIBank 上 **token -98%** 且保持精度；摘要称多轮表现随工具生态增长仍稳定（二手的「池扩 40× 精度仅降 3%」需回读正文） |
| **LiveMCPBench** arXiv:2508.01780（v2 2026-02） | 真实多服务器路由基准 + LLM-as-Judge | **95 任务 / 70 servers / 527 tools**；Claude-Sonnet-4 **78.95%**，多数模型 30–50%；**检索错误占失败近一半**，主动工具组合与成功率强相关 |
| **MCP-RADAR** arXiv:2505.16700 | 多维 MCP 工具使用评测 | **507 任务 / 6 域**，同时量化答案正确性与操作准确性，强调精度—效率权衡 |
| **Tool-to-Agent Retrieval** arXiv:2511.01854 | 工具与父 agent 嵌入同一向量空间，用元数据关系上溯，避免「先选 agent 再选工具」的 context dilution | LiveMCPBench 上跨 8 个嵌入模型，**Recall@5 +19.4%、nDCG@5 +17.7%** |
| **ACE-Router** arXiv:2601.08276（v2 2026-04） | 训练**历史感知**专用 router：候选图 → 合成多轮轨迹 → 即插即用 Light Routing Agent | 摘要只称在 MCP-Universe / MCP-Mark 上优于基线并具备抗噪、规模化；二手汇总的具体分数（53.44% / 60.00% 等）需回读正文 |
| **Semantic Tool Discovery** arXiv:2603.20313 | 稠密向量索引工具能力，按 query 动态选 3–5 个工具 | **140 queries / 121 tools / 5 servers**；K=3 时工具相关 token **-99.6%**、hit rate **97.1%**、MRR **0.91**、检索 <100ms。自述局限：单嵌入模型、单轮、依赖工具描述质量、未做线上 A/B |
| **Tool Attention** arXiv:2604.21816 | ISO 意图-schema 重叠打分 + 状态感知门控 + 两阶段惰性 schema 加载 | 模拟 120 工具 / 6 server：每轮工具 token **47.3k→2.4k（-95.0%）**、有效上下文利用率 24%→91%。**原文明确声明端到端任务成功率/延迟/成本是投影值，非真实 LLM 实测** |
| **MCP at First Glance** arXiv:2506.13538（v5 2026-04） | 1,899 个开源 MCP server 的大规模安全/可维护性实证 | **7.2%** 存在通用漏洞、**5.5%** 存在 MCP 特有的 tool poisoning、66% 有 code smells |
| **Scaling LLM Agent Tool Access: The MCP Gateway** arXiv:2607.15593（v2 2026-11） | 云规模网关：把访问控制、工具推荐、会话感知路由、协议变体收敛下沉到网关 | 混合检索 **~98% Top-15 recall**、支持 **3,000+** 工具、转换模块支持 **315** 个 OpenAPI 服务；ATC 2026 已录用。注意 v1 题名不同、二手的「8.9× / 23.8×」不在 v2 摘要 |
| **Benchmarking the Benchmarks** arXiv:2607.02577 | 对 BFCL v4 / τ²-Bench / LiveMCPBench / MCP-Atlas 做评测器效度审计 | 496 任务中 92 处评测器—人类不一致（**18.5%**）；LiveMCPBench 同配置 23 次重跑分数 **57.9%–76.8%**（跨度 18.9pp）。**所有单点榜单数字都应打折看待** |

### 3.4 官方/工业界事实标准（页面已回读，FACT）

- **MCP Client Best Practices（2026-07-28）**：渐进式工具发现 = `tools/list` 照常取、延迟注入、只给一个轻量 `search_tools` 元工具、按需加载完整定义；建议在工具定义占上下文 **1%–5%** 时切换；四种检索策略 = 关键词(BM25/regex) / 嵌入向量 / 子代理小模型 / 混合；三层 **Catalog → Inspect → Execute**；按 server 分组、`list_changed` 后重建索引、遵循 `ttlMs` / `cacheScope`；增删工具会使 prompt 前缀缓存失效，建议追加在缓存断点之后或走稳定的 `call_tool({name,args})` 元工具。图注对比：前置加载 ~150,000 tokens vs 按需 ~2,000 tokens。
- **Programmatic Tool Calling / Code Mode**：模型写脚本、沙箱执行、host broker 转发 `tools/call`；直接调用中间结果 ~100K+ tokens vs ~200-token 脚本 + ~15-token 摘要。安全要求：批准脚本 ≠ 批准运行时每一次调用、broker 逐次授权、跨服务器结果视为不可信输入、沙箱无直连网络、凭证只留在 host、超时/内存限制、输出过滤截断。
- **Anthropic *Introducing advanced tool use*（2025-11-24）**：Tool Search Tool（`defer_loading: true`，regex/BM25/自定义；保留 3–5 个常用工具常驻）、Programmatic Tool Calling（`allowed_callers`）、Tool Use Examples（`input_examples`，建议每工具 1–5 个）。官方数字：工具库场景 token **-85%**（~77K→~8.7K）；MCP 评测 Opus 4 **49%→74%**、Opus 4.5 **79.5%→88.1%**；复杂参数处理 **72%→90%**；PTC 在复杂研究任务上 **43,588→27,297 tokens（-37%）**。
- **MCP Tools 规范（2026-07-28）**：tool definition = `name/title/description/inputSchema/outputSchema/annotations`；`tools/list` 支持分页与缓存、要求确定性顺序以保 prompt cache 命中；`tools/call` 的协议错误用 JSON-RPC error、执行错误用 `isError: true`。安全条款：Server **MUST** 校验所有输入、做访问控制、限流、消毒输出；Client **SHOULD** 保持 human-in-the-loop、调用前展示参数、结果入 LLM 前校验；**`annotations` MUST 被视为不可信**（页面并未明文写 `description` 不可信，也未定义 tool poisoning 一词，引用时不要改写）。
- **MCP Architecture（2026-07-28）**：协议为**无状态**、每请求自包含并携带协议版本与能力；Host 负责连接权限、安全策略、用户授权、LLM/sampling 协调与跨 client 上下文聚合；Server 只暴露原语、可借 `InputRequiredResult` 请求补输入；能力经 `server/discover` 协商。

---

## 4. 前沿理论：四条主线与一条转向链

> 本节为理论脉络梳理。经典理论（Austin / Searle / Grice / RSA / Ramírez-Geffner）属教科书级共识；标注「二手综述」的具体系统与数字**未逐篇回读原文**，引用前需核对最终版本。

**4.1 语用与言语行为：意图是「语力」而非字面语义。** Austin 三分说（locutionary / illocutionary / perlocutionary），Searle 以 `F(p)` 表示同一命题附加不同语力，并给出五类以言行事行为与间接言语行为理论；Grice 的合作原则与四准则解释「言外之意」如何由遵守/故意违反准则产生。计算化落点是 **Rational Speech Act（Frank & Goodman, Science 2012；Goodman & Frank, TiCS 2016）**：字面听者 `P_L0`、`语用说话人 P_S1 ∝ exp(α·log P_L0 − C(u))`、语用听者再做贝叶斯反演。RSA 把「意图」变成对理性说话人选择的概率解释，天然支持意图先验与不确定性，但要求候选话语集固定、递归层数有限、精确推断指数复杂。**工程含义**：间接请求、反讽、省略、指代必须靠语境与推理，纯语义相似度路由会系统性失败。

**4.2 目标识别与逆规划：意图是可反演的隐藏变量。** IJCAI 2021 综述 *A Survey on Goal Recognition as Planning* 给出标准形式 `Π = ⟨Ξ, s0, G, Ω⟩`：由观测序列 Ω 溯因推断目标后验 `P(G_i | Ω)`。Ramírez & Geffner（2009）的 plan-recognition-as-planning 给成本似然 `P(O|G_i) ∝ exp[−β(C_O(G_i) − C*(G_i))]`——观测与最优路径偏离越小越可信；与 RSA 的效用—成本结构数学同源。前沿变体：有界理性逆规划（SIPS 粒子滤波）、模型自由 RL/度量学习（GRAML，新目标约 1.5s 适配）、LLM 作假设生成器与似然近似器（LAIP）、层次 HTN 概率目标识别、可解释 XGR（Weight of Evidence）。AAMAS 2024 的 Sokoban 人类实验显示：动作信息权重最大，但**思考时长与目标可解性**在动作不足时显著影响判断（该论文 PDF 已回读）。**工程含义**：多轮 Agent 的意图应随观测做后验更新，而不是每轮重新做单句分类。

**4.3 开放集与选择性预测：承认「这一类不存在」。** OSR 同时存在三类错误：误收（false acceptance）、误拒（false rejection）、错识（misidentification），不能用单一置信度统一排序。方法谱系：分数阈值（MSP/DOC/OpenMax）→ 表示几何（原型/马氏距离、ADB、椭球边界 EliDecide）→ EVT 开放空间风险 → 对比学习/合成伪未知 → 「拒识 + 新类发现」（RAD、NID）。评测必须用**风险—覆盖曲线与 PRR**，而不是单点准确率。核心警示（二手综述，MPRisk 等）：**不确定性 ≠ 风险**，把 KL 散度分量线性融合可能与决策风险非单调，甚至得到负的过滤质量；应对所选决策对应的错误事件直接打分。

**4.4 不确定性建模：从概率分布到可保证的预测集。** 三条路径语义不同、不可互相替代：贝叶斯/深度集成给认知不确定性；校准（ECE、温度缩放）给置信度的频率学语义（**softmax 分数未经校准不是置信度**）；保形预测在可交换性下给分布无关的有限样本覆盖保证 `P(Y ∈ C) ≥ 1−α`。在对话/Agent 中的形态：POMDP 信念状态替代一次性槽位锁定、按熵减选澄清问题、SToM/ UPS 一类「预测集基数 → 执行 / 追问 / 求助」三分决策（二手综述，具体增益数字未核验）。

**4.5 意图并非预先存在。** DiscoverLLM（§3.2，已回读）把问题从「识别已存在的意图」改写为「帮助用户形成意图」，是 HCI 侧对「固定意图本体」假设的直接挑战。

**统一转向链（INFERENCE）**：

> 语义解码 → 封闭集意图分类 → 对隐藏目标的逆推理 → 对隐藏目标的信念分布 → 带风险约束的信念—决策联合体

每一次跃迁都是「承认一类不可消除的不确定性并显式纳入计算」。优化对象从「正确答案」变成「决策的期望代价」。

---

## 5. 在 MCP 框架下如何做意图识别

### 5.1 先定边界：协议不提供意图，Host 才提供

**FACT**：规范 Architecture 页把「协调 AI/LLM 集成与 sampling、上下文聚合、安全策略与用户授权」全部列为 Host 职责；Server 只暴露 resources / tools / prompts。协议中不存在 `intent` 字段、意图分类方法或路由器原语。**因此「MCP 下做意图识别」= 在 Host/Client 侧实现一个决策层，并把决策结果翻译成 `tools/call` 的 `name + arguments`；Server 侧只负责拒绝非法调用。**

可用协议抓手（均为 2026-07-28 规范，FACT）：

| 抓手 | 用途 |
|---|---|
| `server/discover` + 每请求 `_meta` 能力声明 | 预先获知能力、做路由分级 |
| `tools/list`（分页、`ttlMs` / `cacheScope`、确定性顺序） | 建离线索引的权威来源；确定性顺序保 prompt cache |
| `notifications/tools/list_changed` | 工具集变化后重建索引（MCPEvol 类研究显示 server 演化会显著掉点） |
| `description` / `inputSchema` / `outputSchema` / `input_examples` | 检索文档与「何时该用我」的最小契约；examples 提升参数正确率 |
| `annotations` | 只作提示，MUST 视为不可信，不得据此扩权 |
| `search_tools` 元工具 / 渐进发现 | 把「意图 → 候选能力」外显为一次可观测调用 |
| `InputRequiredResult` / elicitation | 低置信时把「追问」做成协议内动作，而不是模型自由发挥 |
| 无状态 + 请求头路由 | 决策层可放网关、可水平扩展；但会话级工具缓存假设失效 |

### 5.2 推荐的分层决策架构

```mermaid
flowchart TD
  U[用户请求 + 对话历史] --> L0{L0 确定性层<br/>命令/枚举/正则/短词}
  L0 -- 命中白名单 --> C[意图契约表 intentId → operation + 参数 schema]
  L0 -- 未命中 --> L1{L1 候选召回<br/>BM25 + 向量 / RRF / top-k}
  L1 -- 无候选或低分 --> R[OOS 拒识 → 追问或人工升级]
  L1 -- 有候选 --> L2[L2 语义判定<br/>小模型 router 或 LLM 出 draft]
  L2 -- 置信不足 --> R
  L2 -- 意图 + 槽位 draft --> C
  C --> L3[L3 本地程序填机器字段<br/>时间/ID/哈希/版本/退出码]
  L3 --> S[Server 二次强制校验<br/>operation / path / 字段白名单 / 只读]
  S -- 通过 --> X[tools/call 执行]
  S -- 拒绝 --> E[封套错误 + retry 语义]
```

各层要点（INFERENCE，依据 §3–§4 与本项目实测）：

- **L0 必须存在且优先。** 高频、可枚举、带明确动词/命令形态的请求走确定性匹配：零模型调用、零延迟、可回归、可审计。本项目实测「CJK 整句 `includes` 永不命中」的教训是：**确定性层要用短词化/归一化后的触发词，不能用散文长句做子串匹配**。
- **L1 只在候选空间大时启用。** 官方阈值 1%–5% 上下文占比；工具数 <10 时全量注入更简单（Anthropic 亦建议 <10 工具不必用 Tool Search）。
- **L2 只出 draft，不出事实。** 输出结构固定 `{intentId | NONE, confidence, argsDraft, reason}`，机器生成字段一律由本地程序注入。置信度须校准后再设阈值；阈值下的分支必须是「拒识/追问」，不能是「选一个最像的」。
- **L3/L4 分离。** 参数级校验、路径解析、只读 operation、拒绝任意 SQL 全部留在 Server；模型侧提示词不承担强制力。
- **多轮与组合**：把意图建模成后验分布，历史进入 router 输入（ACE-Router 的核心主张）；单工具选择之外单列「组合链」指标。

### 5.3 两条主流路线的取舍

| 路线 | 代表 | 优点 | 局限 |
|---|---|---|---|
| **检索/渐进发现**（官方默认） | MCP Client Best Practices、Anthropic Tool Search、RAG-MCP、ScaleMCP、MCP Gateway | 无需训练、即插即用、token 收益明确、兼容协议演进 | 把问题外包给检索器；工具描述质量决定上限；单轮无状态匹配；检索错误成主瓶颈 |
| **训练专用 router** | ACE-Router / ToolACE-MCP | 显式建模对话历史与细微工具差异；小模型可超越大模型路由 | 需要合成轨迹与训练管线；随工具集演化需持续再训练；缺少独立复现 |

**评测口径（FACT + INFERENCE）**：按 LiveMCPBench 的提示，把「检索质量（Recall@k / MRR / 拒识率）」与「调用正确性（参数、operation、任务成功率）」分开度量；按 Benchmarking the Benchmarks 的审计结论，任何榜单单点分数都要标注重跑方差；生产侧另加 token / P95 延迟 / 缓存命中率 / 越权拒绝率四类运营指标。

### 5.4 安全是一等约束，不是事后补丁

- Server **MUST** 校验所有工具输入、实施访问控制、限流、消毒输出；Client **SHOULD** 保持 human-in-the-loop、调用前展示参数（FACT，Tools 规范）。
- 生态实测 5.5% server 存在 tool poisoning（FACT，arXiv:2506.13538）；「全部 schema 常驻上下文」同时扩大对抗面。
- Code Mode 的 broker 必须逐次授权，跨服务器结果视为不可信输入（FACT，Client Best Practices）。
- **本项目实证（FACT）**：去掉提示词禁令后 4/4 越界或写入请求都被「合法工具 + 合法 operation」执行（绝对路径塞进 `read.path`、写台账走 `ledger_read.claims`），全实验 0/30 编造工具名。**工具名白名单不构成边界，服务端参数级校验才是。**

---

## 6. 落到 hamburger 项目

### 6.1 现状读数（FACT，来自仓库与 `plans/2026-11-11-code-cli-governance-model-probe.md`）

| 项 | 读数 |
|---|---|
| MCP 服务 | `src/mcp/server.mjs` stdio 只读；4 工具 / 10 operation；`{ok, data\|error, meta}` 封套；`contractVersion=0.3` |
| 服务端边界 | 未知工具 `-32602`；非法 operation / 字段 `SCHEMA`；绝对路径与 `..` `PROJECT_SCOPE`；注入 `sql` 字段被拒。5 类拒绝链实测有效 |
| 路由现状 | 项目内 89.5% 兜底源于**确定性 CJK 子串匹配**问题（22/59 的 `when` 是散文长句）；与 LLM 语义路由是两种机制，不可混引 |
| 模型路由实测 | E2 四组 15/16 ~ 16/16，描述风格与候选数无显著影响，0 次名称幻觉；但 E3 显示合法工具可被用于越界/写语义 |
| 模型事实值 | 24/24 结构合规输出把 `observedAt` 编造成 5 个月前；因此 CC-09 规定机器生成字段 MUST 由本地程序生成 |
| 测试基线 | `node --test tests/*.mjs` → 73 pass / 0 fail（文档里的「33 项」是治理断言口径） |
| 协议版本 | 本地服务声明 `2025-06-18 / 2025-03-26 / 2024-11-05`，仍走 `initialize` 握手；而现行 2026-07-28 规范为**无状态**、以 `server/discover` 做能力发现（版本差 = UNKNOWN 的兼容风险） |

### 6.2 建议（INFERENCE，待评审）

**结论：不要引入向量检索式意图识别。** 4 工具 / 10 operation 的候选空间远低于官方 1%–5% 切换阈值；引入嵌入索引只会增加依赖、延迟与不可回归性，却不解决已测到的两类失败。建议做三件事：

1. **`intent-contract`（新增目标合同，不写现状清单）**：每条稳定 ID，字段 = `{intentId, 触发短词/正则（归一化后）, tool, operation, 参数 schema, OOS 分支, 错误码, 是否为写语义}`。短词化理由写「确定性子串匹配引擎的可命中性」，**不得**写成「提高 LLM 语义路由命中率」——实测已否定后者。
2. **双通道判定 + 显式拒答**：确定性层优先；未命中才交给模型，模型只输出 `{intentId|NONE, argsDraft}`，`meta` 全部本地生成；低于阈值走 `NONE` → 追问/人工升级，不强行映射。把本项目 16 条真实原话形态（含「继续任务」「都做」「按照建议进行处理吧」等纯续作）作为 gold 集，显式验证 `NONE` 分支。
3. **服务端二次强制 + 双指标回归**：把「越界/写语义」样本（绝对路径、`..`、任意 SQL、写台账）纳入回归；指标分「意图命中/OOS 正确率」与「operation 合法率/越权拒绝率」两组，门禁保持零模型调用的确定性脚本（实测单次模型调用 10–90s，不适合做同步收尾门禁）。

**分期**：一期先做 intent-contract + 确定性层 + 回归集；二期再加语义兜底与置信度校准；三期才评估是否需要 `resources` 暴露契约回读、`elicitation` 追问、以及是否跟随 2026-07-28 无状态规范。**任何阶段都不扩 MCP 写路径、不暴露 shell/任意 SQL。**

### 6.3 可直接借鉴的官方做法（即使不上检索层）

- 工具 description 用「动宾 + 何时该用我 + 关键参数名」写，命名加命名空间前缀（官方建议按 server 分组）；本项目 4 个 `*_read` 工具已符合形态。
- 用 `input_examples` 或等价的固定用例降低参数错误（官方 72%→90%）。
- `tools/list` 保持确定性顺序、`listChanged` 后重建缓存；契约版本变更（0.3→0.4）走 ADR 与回归。
- 把「意图调用」本身留痕（intentId / 命中层 / 阈值 / 最终 operation / 服务端判定），与既有证据链 `argv/cwd/exit/hash/time/actor` 对齐。

---

## 7. 限制与未验证项（UNKNOWN）

1. **需求出处**：「当前需求中的意图识别领域」未在仓库或近一周历史会话中定位到；§6 的对齐基于项目语境推断。
2. **2026 年论文**多为预印本或新近录用（如 Tool Attention、MCP Gateway v2、Benchmarking the Benchmarks），部分题名/版本在 v1→v2 间已变化；引用前需核对最终版本与附录。
3. **二手数字**：ScaleMCP 94.4%、MCP-Zero 40×/3%、ACE-Router 53.44% / 60.00%、MCP Gateway 8.9× / 23.8×、CLINC150 leaderboard 97.3%、semantic-router 4ms 等，均**不在已回读的一手摘要/正文中**，本文未作为事实引用。
4. **基准效度**：Benchmarking the Benchmarks 显示评测器—人类不一致 18.5%、LiveMCPBench 重跑跨度 18.9pp；所有「SOTA 分数」仅作方向性证据。
5. **小项目成熟度**：§2.2 的路由中间件多为个人项目，自报 benchmark 无第三方复现；生产选型须自建验证。
6. **本项目实测边界**：146 次实验只对本地单模型 `radiance`、温度 0、单轮短任务成立，不外推到其他宿主模型或多轮长会话。
7. **协议版本差**：本地 MCP 服务仍为有状态 `initialize` 协商，与 2026-07-28 无状态规范的兼容影响未实测。

---

## 8. 来源清单与核验状态

| # | 类型 | 来源 | 核验 |
|---|---|---|---|
| S1 | 官方规范 | MCP Architecture 2026-07-28 `modelcontextprotocol.io/specification/2026-07-28/architecture` | 页面回读 |
| S2 | 官方规范 | MCP Tools 2026-07-28 `.../server/tools` | 页面回读 |
| S3 | 官方文档 | Client Best Practices 2026-07-28 `.../develop/clients/client-best-practices` | 页面回读 |
| S4 | 官方文档 | Build with Agent Skills 2026-07-28 | 页面回读 |
| S5 | 官方博客 | Anthropic, *Introducing advanced tool use*, 2025-11-24 `anthropic.com/engineering/advanced-tool-use` | 页面回读 |
| S6 | 论文 | arXiv:1909.02027 / 1902.10909 / 2012.10209 / 2511.16685 / 2509.21138 / 2602.03429 | 摘要回读 |
| S7 | 论文 | arXiv:2505.03275 / 2505.06416 / 2506.01056 / 2508.01780 / 2505.16700 / 2511.01854 / 2601.08276 / 2603.20313 / 2604.21816 / 2607.15593 / 2607.02577 / 2506.13538 | 摘要回读 |
| S8 | 论文 | ACL Anthology `2025.findings-emnlp.823`（多模态意图识别综述） | 条目回读 |
| S9 | 项目 | `RasaHQ/rasa`、`huggingface/setfit`、`thuiar/TEXTOIR`、`aurelio-labs/semantic-router`、`clinc/oos-eval` | 主页/README 回读 |
| S10 | 理论 | IJCAI 2021 *A Survey on Goal Recognition as Planning*；AAMAS 2024 *Human Goal Recognition as Bayesian Inference*（PDF）；Frank & Goodman 2012 / Goodman & Frank 2016（经计算语用学综述页转引） | 条目/部分 PDF 回读 |
| S11 | 理论（二手） | RSA 递归式、MPRisk / DROID / SToM / UPS / BALAR / RAD、LLM 语用能力评测等 | 综述性检索结果，未逐篇核对原文 |
| S12 | 仓库内部 | `doc/software-development-governance-plan.md`、`plans/README.md`、`plans/2026-11-11-code-cli-governance-model-probe.md`、`src/mcp/{server,governance}.mjs`、`.mcp.json` | 本地回读 |
| S13 | 检索 | 历史会话检索（意图识别需求出处） | 0 条结果 |

---

## 9. 建议的下一步

1. 请确认「意图识别领域」对应的需求文档或条目编号，据此把 §6 的建议收敛成一份带 MUST/不得 的目标合同。
2. 若要继续深挖，优先回读四篇一手 PDF：RAG-MCP、MCP-Zero、ScaleMCP、ACE-Router，补齐二手数字的实验条件。
3. 若要验证「检索 vs 推理」判断在本项目是否成立，可复用 `scripts/probe-model-governance.mjs` 的框架加一组 E5：固定 10 operation，比较确定性短词路由 / 语义路由 / 二者级联在三组样本（正常、纯续作、越界写语义）上的命中率与拒绝率，判定全部由本地代码完成。
