---
doc: manual
kind: research
topic: ai/意图识别/HuggingFace模型
direction: 检索 Hugging Face 上是否存在专门的意图识别模型，分「通用任务」与「软件开发」两个方向核实，并给出对 hamburger 项目的选型判断。
session: research-20261112
turn: 2
model: handwrite+hf-api-verified+local-proxy
created: 2026-11-12
status: draft
---

# Hugging Face 意图识别模型检索：通用任务、软件开发与 MCP 路由

> 承接 `doc/intent-recognition-mcp-research.md`（2026-11-11）与 `doc/intent-model-scale-analysis.md`（2026-11-12）。本文只做检索与核实，**不改 `gov-data/`、不改治理状态、不新增 spec 或门禁、不改 MCP 服务端**。
> 标注纪律：**FACT** = HF API / 官方页面 / 模型卡片可回读；**作者自报** = 卡片数字但未经独立复现；**INFERENCE** = 基于读数的判断；**UNKNOWN** = 未验证。
> 检索通道：用户指定的本机代理 `http://localhost:7897`，复核 `http=200`、`time=0.78s`。所有 downloads / likes 为 **2026-11-12 快照**，会随时间变化。

---

## 0. 结论先行

1. **有专门模型，但 Hugging Face 没有「意图识别」一等任务。** 官方 `/tasks` 页面没有任何 `intent classification / intent recognition / intent detection` 任务；最近的是 `Text Classification`（127,983 模型）与 `Zero-Shot Classification`（982 模型）。`intent-classification` 只是**社区标签**，挂在 `text-classification` 或 `text-generation` 之下。因此「是否专门」不能看标签，必须逐份读模型卡片。（FACT）
2. **通用任务方向：数量多、形态成熟、高度同质化。** 全局精确标签 `intent-classification` 555 个、`intent-detection` 73 个、`intent-recognition` 19 个。主流是 BERT / DistilBERT / RoBERTa / SetFit / Model2Vec 在 CLINC150、Banking77、MASSIVE、SNIPS 上微调的**闭集单句分类器**，OOS 拒识几乎是标配。新形态有三类：schema-guided 结构化抽取、零样本动态标签决策、大标签空间静态嵌入。（FACT + INFERENCE）
3. **软件开发方向：几乎没有成体系的「通用软件开发意图识别」模型。** 关键词全局命中：`commit-intent` 21、`code-intent` 13、`software-intent` 1、`developer-intent` 0、`cli-intent` 10（但 10 个全部是 `clinc150` 的模糊匹配，真实 0）。唯一成体系的是 `aieng-lab/*_commit-intent` 21 个模型，把提交信息分为 `perfective / corrective / other`，全部来自 SELU benchmark，**下载量 2–21、likes 全为 0**。真正贴近「开发 Agent」的是编码 Agent 意图路由（如中文 `snival/intent-router-zh-setfit-v2`）。（FACT）
4. **MCP / Agent 路由方向：数量最少、体量最小，但设计最贴合本项目。** `mcp` 标签有 342 个模型，下载前二却是语言识别模型 `cis-lmu/glotlid`（659,784）和 `jhu-clsp/mmBERT-base`（360,099），与意图无关；`mcp-routing` 标签**只有 1 个模型**。真正相关的是少数几份写得很诚实的小体量模型：授权意图探测（IntentProbe）、0.6B 工具选择 + `NO_TOOL`（zlm-v1-tool-decisions）、候选工具校准打分（spark-s1-mcp-router）。（FACT）
5. **三处与本项目前两轮结论互相印证（不是我推断出来的，是模型卡片自己写的）**：① spark-s1 卡片明说「大目录下召回上限由候选 retriever 决定，不是本模型」→ 对应上一轮「MCP 规模化瓶颈是检索」；② 同一卡片测出「专用 4B router 跑 30 候选约 1.6s，反而慢于提示 26–27B 大模型的 0.75–0.9s」→ 对应规模分析「差异最确定的是延迟与工程可控性」；③ SELU 论文结论「代码预训练的领域适配对开发者沟通类任务无显著提升，甚至可能适得其反」→ 对应「更大 / 更专门不等于更准」。（FACT + INFERENCE）
6. **对 hamburger 的判断不变：当前不引入任何 HF 意图模型作为强制判据。** 本项目 `4 工具 / 10 operation` 远低于官方渐进发现阈值；已测到的两类主要失败（机器字段编造 24/24、合法工具越界 4/4）都不是分类准确率问题；本地确定性 CJK 短词路由的 89.5% 兜底是可修的工程缺陷，不是模型能力缺口。若要做研究性 A/B，只有 `snival/intent-router-zh-setfit-v2`（中文 + 编码 Agent + OOS，但 CC-BY-NC-4.0 不可商用）与 `mcpware/intentprobe-*`（Apache-2.0，但作者自己声明只是确定性授权状态机的**补充**）值得试，且都只能做 Host 侧 draft / 辅助信号。（INFERENCE）

---

## 1. 检索方法与口径

### 1.1 通道与规模

| 项 | 读数 | 标注 |
|---|---|---|
| 代理连通性 | `curl -x http://localhost:7897 https://huggingface.co/api/models?...` → `http=200`、`size=1468`、`time=0.81s`；复核 `time=0.78s` | FACT |
| API 检索文件 | 90 份 JSON：49 份 `search=` / `filter=` 初筛 + 9 份全局 `filter=` + 6 份软件开发关键词 + 26 份单模型 `/api/models/{id}` 元数据 | FACT |
| 去重模型池 | 49 份初筛文件合并去重 **957 个**模型（此前会话中途读数 809，是第二轮 `s2_*` 补检索前的中间态，以 957 为准） | FACT |
| 模型卡片 | 34 份 `README.md` 逐份解析 frontmatter 与正文 | FACT |
| 辅助来源 | HF `/tasks` 任务页、`aieng-lab/senlp-benchmark` GitHub README、SELU 论文题录检索 | FACT |

初筛词（49 组）覆盖：`intent`、`intent-classification`、`intent-detection`、`intent-recognition`、`intent-classifier`、`out-of-scope`、`oos-intent`、`zero-shot-intent`、`setfit-intent`、`clinc150`、`banking77`、`dialogue-act`、`nlu-intent`、`function-calling`、`function-call`、`tool-calling`、`tool-use`、`tool-routing`、`tool-router`、`intent-router`、`semantic-router`、`code-intent`、`agent-router`、`llm-router`、`toolace`、`xlam`、`hammer-tool`，以及第二轮的 `code-intent`、`software-intent`、`developer-intent`、`cli-intent`、`command-intent`、`agent-intent`、`tool-intent`、`router-classifier`、`granite-function-calling`、`hammer2`。

### 1.2 三层判定（关键方法）

单纯按标签或按模型名筛会大量误判，因此按三层收敛：

1. **API 层**：`search=` 模糊匹配 → `filter=<exact tag>` 精确匹配 → `sort=downloads|likes` 双排序取头部。
2. **元数据层**：`/api/models/{id}` 回读 `pipeline_tag` / `cardData.license` / `downloads` / `likes` / `createdAt`。
3. **卡片层**：读 frontmatter（`base_model` / `datasets` / `metrics` / `tags`）与正文（任务定义、标签集、评测口径、限制、安全边界）。只有第 3 层能判定「是否专门」。

> **去噪（FACT）**：`tool-calling`、`function-calling`、`tool-use` 标签的下载头部几乎全是 `orcarouter/Qwen3.8-27B-Uncensored-*`、`mradermacher/*GGUF`、`openbmb/MiniCPM5-*` 这类**通用 LLM 的量化 / 微调副本**。例：软件开发关键词粗匹配得到 558 个模型，下载前 45 名全部是此类噪声，与意图识别无关。因此本报告不引用粗匹配数字做结论。

### 1.3 数字分级

模型卡片里的 accuracy / F1 / latency 一律标为**作者自报**：不同模型使用不同 split、不同置信阈值、不同测试集，甚至同数据集不同 checkpoint，**不可横向比较**。本报告只在「卡片确实写了这个数字」这件事上是 FACT，不对数字真实性背书。

---

## 2. 平台层事实：HF 没有「意图识别」一等任务

HF `/tasks` 页面（2026-11-12 回读）在 *Natural Language Processing* 下列出 13 类任务，**没有任何 intent 相关任务**：

| 最接近的官方任务 | 页面模型数 |
|---|---:|
| Text Classification | 127,983 |
| Text Generation | 436,667 |
| Zero-Shot Classification | 982 |
| Token Classification | 31,493 |
| Sentence Similarity | 20,830 |

全局精确标签计数（`GET /api/models?filter=<tag>&limit=1000`，`full=false`）：

| 精确标签 | 命中数 | 说明 |
|---|---:|---|
| `intent-classification` | 555 | 主流社区标签 |
| `intent-detection` | 73 | 含 Agent 边界探测 |
| `intent-recognition` | 19 | 几乎被 `Xing4.0-29B-Intent` 一家及其量化副本占满 |
| `agent-routing` | 51 | 多为个人实验 |
| `mcp` | 342 | **语义最杂**，见下 |
| `mcp-routing` | 1 | 仅 `IntentRouter/informant-67M-automotive` |
| `function-calling` | ≥1,000（截断） | 大量通用 LLM 副本 |
| `tool-calling` | ≥1,000（截断） | 同上 |
| `setfit` | ≥1,000（截断） | 少样本分类框架，非意图专用 |

> **「标签 ≠ 专门化」的硬证据（FACT）**：`filter=mcp` 下载前二是 `cis-lmu/glotlid`（659,784 dl，语言识别）与 `jhu-clsp/mmBERT-base`（360,099 dl，多语言编码器），都与 MCP 工具路由无关；`filter=mcp` 且带 `intent` / `routing` 标签的只有 24 个，下载量最高的是 `zgpu-ai/zlm-v1-tool-decisions`（621 dl）。
>
> **判定口径（INFERENCE）**：本文说「专门模型」，指卡片明确给出 ①任务定义 ②固定或可配置标签集 ③训练数据 ④用途边界，且不是通用 LLM 的量化副本。

---

## 3. 通用任务方向：有哪些专门模型

### 3.1 五类形态

| 形态 | 代表模型 | 底座 / 数据 | 关键读数 | 许可 | 下载 / 喜欢 / 创建 |
|---|---|---|---|---|---|
| **闭集单句分类器** | `Xyphitos/distilbert-clinc25-intent` | DistilBERT / `clinc_oos` | 26 类（25 意图 + OOS）；作者自报 in-scope 95.1%、OOS recall 98.1%、macro-F1 0.957（阈值 0.5） | Apache-2.0 | 33 / 0 / 2026-10-20 |
| | `yuashi/voiceassistant-intent-distilbert-clinc150` | DistilBERT / `clinc/clinc_oos` | 作者自报 accuracy 0.8818、F1 macro 0.9090；卡片注明「More information needed」 | Apache-2.0 | 9 / 0 / 2026-08-16 |
| | `qanastek/XLMRoberta-Alexa-Intents-Classification` | XLM-R / `MASSIVE` | 多类意图分类，2022 年的老牌卡片 | CC-BY-4.0 | 101 / 53 / 2022-05-04 |
| | `tanaos/tanaos-intent-classifier-v1` | `roberta-base` / 合成数据 | 12 类聊天意图（greeting / farewell / clarification / feedback …） | MIT | 871 / 1 / 2025-11-10 |
| | `boltuix/bert-lite` | `bert-base-uncased` | `intent-detection` 标签，主打端侧 / IoT / CPU 推理；卡片堆了大量标签但无严谨评测 | MIT | 2,395 / 28 / 2025-04-04 |
| | `Danswer/intent-model` | DistilBERT / 自建小数据 | 3 类：`Keyword Search` / `Semantic Search` / `Question Answer`；卡片自述「数据集非常小」 | MIT | 1,891 / 9 / 2023-06-06 |
| | `c41/deepopen-banking77-sam13-v1` | Laya / `PolyAI/banking77` | 作者自报 94.1234% (2899/3080)，但**卡片自己声明**「最好观察种子、非独立验证选出；配对 CI 含零；不确立显著增益」，并给出权重 SHA256 与复现脚本 | Apache-2.0 | 1,048 / 223 / 2026-10-21 |
| **零样本 / 动态标签决策** | `ai-forever/FRIDA-Decisions` | FRIDA（T5 encoder, 823M） | 选项写在请求里 → **换标签 = 换 JSON，不用重训**；不生成 token、不解析输出；243 意图目录 0.44s vs 逐选项 4.65s；28–34ms/请求（RTX 5060 Ti）；razvilka 0.893 vs 商业 API 0.897（McNemar p=0.84） | MIT | 1,187 / 57 / 2026-10-02 |
| **大标签空间静态嵌入** | `OpenVoiceOS/ovos-m2v-intents-multilingual` | `potion-multilingual-128M` / `ovos-intents` | 221 个 `<skill_id>:<intent_name>` 标签；向量查表 + 平均 + 线性层，纯 CPU；float32 532MB / int8 148MB；gold 12,908 行 0.8464 | Apache-2.0 | 1,443 / 1 / 2026-09-01 |
| **Schema-guided 结构化抽取** | `XingChen-AGI/Xing4.0-29B-Intent` | `Xing4.0-29B-A4B`（29B 总 / 4B 激活 MoE） | 中英；用 `category + args` 统一表达，一次完成意图识别+槽位填充 / NER / 关系抽取 / 事件抽取；候选类别、类别描述、字段定义全部由请求侧 schema 给出；输出 JSON 数组 | Apache-2.0 | 5,962 / **327** / 2026-10-15 |
| **检索 / 广告信号意图** | `zgpu-ai/zlm-v1-signal-extract` | `flan-t5-small` / ONNX 量化 | `intent-classification` + `user-intent` + `search-intent`，端侧关键词抽取用于 contextual targeting / ad-tech | Apache-2.0 | **44,745** / 1 / 2026-08-07 |

> `Xing4.0-29B-Intent` 是 `intent-recognition` 标签里唯一有社区热度的模型（327 likes）；该标签 19 个模型中其余多数是它的 GGUF / FP8 / ROCm 量化副本。`zlm-v1-signal-extract` 是全部 intent 标签里下载最高的，但用途是广告信号抽取而非对话意图路由——**下载量不能当「意图模型代表性」的代理指标**。（FACT + INFERENCE）

### 3.2 通用方向的小结

- **事实标准数据集**：CLINC150（含 OOS）、Banking77、MASSIVE、SNIPS、Bitext。CLINC150 系列普遍带显式 OOS 分支，这与上一轮报告「开放集拒识是必备分支」一致。（FACT）
- **主流参数量在 66M–355M**，9B / 29B 级是少数例外。这从供给侧印证了规模分析里的「天花板效应」：闭集意图判定并不需要旗舰模型。（INFERENCE）
- **作者自报数字不可横向比较**：同样是 CLINC，`Xyphitos` 用 26 类 + 阈值 0.5 报 95.1%，`yuashi` 报 0.8818；`c41` 卡片甚至主动披露选择偏差。任何「某模型 98% 所以够用」的推论都不成立。（FACT + INFERENCE）
- **值得注意的形态创新是 FRIDA-Decisions 与 Xing4.0-29B-Intent**：前者把标签集从权重里挪到请求里（动态标签），后者把「意图」统一为 schema 驱动的 `category + args` 结构化抽取。这两者才接近 MCP 工具路由需要的「开放候选集」形态，固定 12 类聊天意图分类器反而不接近。（INFERENCE）

---

## 4. 软件开发方向：稀少且不成体系

### 4.1 关键词全局命中（FACT）

| `search=` 关键词 | 命中数 | 实际内容 |
|---|---:|---|
| `commit-intent` | 21 | 全部是 `aieng-lab/*_commit-intent` 同一 benchmark 家族 |
| `code-intent` | 13 | 7 个仍是 `aieng-lab` 提交意图模型，余下 6 个为零散个人实验 |
| `software-intent` | 1 | `software-si/change-language-intent`（7 dl），与软件工程意图无关 |
| `developer-intent` | **0** | — |
| `cli-intent` | 10 | **全部是 `clinc150` 的模糊匹配**（`…amazon-massive-intent-finetuned-clinc150` 等），真实命中 0 |
| `intent-router` | 48 | 绝大多数 0–20 dl、0–3 likes，个人实验长尾 |

### 4.2 唯一成体系的一族：SELU 提交意图分类

`aieng-lab/*_commit-intent` 共 21 个模型，卡片内容一致：把代码仓库提交信息分为 **`perfective` / `corrective` / `other`** 三类，底座从 `codet5p-220m` / `codet5p-770m` 覆盖到 `bert-large` / `roberta-large` / `ModernBERT` / `gpt2-xl` / `t5-3b` / `Llama-3.2-3B` / `codebert-base` / `CodeLlama-7b` / `starcoder2-7b`。许可 MIT，创建于 2025-06-12。**全部下载量 2–21、likes 全 0**。（FACT）

来源已回读（GitHub `aieng-lab/senlp-benchmark` README）：

> F. C. Peña and S. Herbold, *SELU: A Software Engineering Language Understanding Benchmark*, **IEEE Transactions on Software Engineering, 2026**, DOI `10.1109/TSE.2026.3741144`。首个面向**非代码**软件工程文本的综合 benchmark，**22 个 SE 文本 NLU 任务**（分类 / 回归 / NER / MLM），微调 22 个开源 LLM，在 8×A100 上完成。

论文摘要里有两条与本项目直接相关的结论（FACT）：

1. **微调模型（各种尺寸与架构）整体最好，且跨任务平均表现高、方差低**；
2. **「通过代码预训练做领域适配」没有带来显著提升，在开发者沟通类任务上甚至可能适得其反**（"might even be counterproductive for developer communication tasks"）。

> **含义（INFERENCE）**：这一族是「软件开发意图识别」在 HF 上最扎实的存在，但它识别的是**提交信息的类型**，不是「用户想让 Agent 做什么」。而且论文自己否定了「代码专用底座天然更懂开发文本」这一假设——与规模分析里「参数规模 / 领域专用不是有效杠杆」同向。

### 4.3 零散且未验证的代码意图实验（UNKNOWN）

`codefactory4791/qwen_dd_query_intent_detector`（5 dl）、`codefactory4791/intent-classification-qwen`（6 dl）、`zhensuuu/deepseek-coder-6_7b-intent_v3-pmsi`（10 dl）、`gianghoang/intentdetect_codebert_v1`（6 dl）、`codesj/roberta-large-vira-intents-live`（11 dl）、`kdunee/IntentGuard-1-qwen2.5-coder-1.5b-gguf`（139 dl）等，均无 likes、未回读卡片。另有两份只有 15 bytes 的空卡片：`vmikhailov77/code-intent`、`onyx-dot-app/hybrid-intent-token-classifier`——**只能算 API 命中，不纳入已核验清单**。（FACT + UNKNOWN）

### 4.4 真正贴近开发 Agent 的：编码 Agent 意图路由

| 模型 | 形态 | 关键读数 | 许可 | dl / lk |
|---|---|---|---|---|
| `snival/intent-router-zh-setfit-v2` | SetFit，`jina-embeddings-v5`（Qwen3-0.6B backbone），中英混合，**面向 AI coding-agent 流量** | **21 意图**：`coding`(9) / `ops`(8) / `general_control`(3) + `out_of_scope`；gold_test n=695：closed/routed **0.699** · macro-F1 0.554 · domain 0.875；独立短指令 coding OOD n=360：0.783；弱类长尾 n=180：0.694；action–object probe n=45：1.000。卡片主动写明：OOS 金标只有 7 行、`general_control` 最弱 0.500、最佳输入 ≤1024 token、**不是通用 NLU router** | **CC-BY-NC-4.0（不可商用）** | 20 / 3 |
| `ENTUM-AI/AgentRouter` | MiniLM 33M，10 类含 `code_generation` / `code_debugging` | 自报 <5ms GPU；卡片自述 English only、10 个固定类别 | Apache-2.0 | 2,668 / 0 |
| `tripathyShaswata/AgentIntentRouter` | DistilBERT 66M，8 类含 `code_generation` / `file_operation` / `api_call` | 自报 ~10ms CPU / ~2ms GPU；卡片给出 **`score < 0.5` 回退 LLM 路由**；带 `mcp` / `agent-routing` 标签 | Apache-2.0 | 100 / 1 |
| `Gramscii-IT/ToolChooser-0.8B` | Qwen3.5-0.8B LoRA，只在 embedding router 犹豫时做 tie-break | 蒸馏自 Qwen3.8-27B（34× 教师）；201 条留出 tie-break 上「与教师同选 91.5% / 错选 1.0%」；卡片原话：**「host application decides what runs: a model's output alone never authorizes an operation」** | Apache-2.0 | 59 / 0 |

> `snival` 这一份是全表最贴近本项目语境的：中文 + 编码 Agent + 显式 OOS + 长尾/OOD/动作—对象三类独立压力集，且**公开承认 own weakness**。但它的 closed-set 0.699 并不高、OOS 金标仅 7 行、许可证禁止商用，不能当生产门禁。（FACT + INFERENCE）

---

## 5. MCP / Agent 路由方向：模型最少，但与本项目红线最对齐

### 5.1 标签层的空旷

`mcp-routing` 标签全局只有 1 个模型：`IntentRouter/informant-67M-automotive`（MIT，DistilBERT，4 类汽车意图 → 4 个 `localhost:800x` MCP server，自报 validation accuracy 93.3%、~10ms；**8 dl / 1 like**；卡片里 `Parameters: 0.0M (0 total)` 明显是元数据错误）。`openmcp-hf/openmcp-router`（MIT，基于 `functiongemma-270m-it`，97 dl）只有 frontmatter、无正文，标 UNKNOWN。（FACT）

### 5.2 四份值得读的卡片

**① `mcpware/intentprobe-minicpm5-1b-authorization`（Apache-2.0，33 dl / 4 likes，2026-10-17）**
28 KB 的**激活探针**，冻结 `MiniCPM5-1B` 底座，读 hidden outputs 13–14，加一个类别加权 logistic head。任务是判断「一个拟议的结构化动作是否被用户请求与对话历史支持」，用于 MCP / function-calling / 自动化运行时的**动作授权前检查**。作者自报：六个冻结底座中 AUPRC 最优 0.9228；独立测试 AUROC 0.8137 vs 等预算 TF-IDF 0.7897；1,600 条银标、192 token 上限、28,708 bytes、权重 SHA 与数据 revision 全部钉死。卡片原话：

> *"The score is designed to complement an exact, deterministic authorization state machine rather than replace it."*

**② `mcpware/intentprobe-qwen2.5-0.5b-memory-write`（Apache-2.0，24 dl）**
同一机制换成「这句话是否值得写入长期记忆」的门控，15 KB 探针，作者自报 AUPRC 0.8897 / AUROC 0.9030，比较了 216 种表征后选 output 11。→ **「意图」在这里被拆成 Agent 边界上一个又一个二分类门控，而不是一个统一分类器**。（INFERENCE）

**③ `zgpu-ai/zlm-v1-tool-decisions`（Apache-2.0，621 dl）**
Qwen3-0.6B 微调，只做「这一轮需要哪些工具、参数是什么」，输出 `tool_calls` 或 **`NO_TOOL`**，约 100ms（笔记本 GPU，1,300 token 请求）。自带 **follow-up verifier**：工具输出里植入的指令不能变成后续动作。作者自报：100 条标注路由行 / 4 个工具目录上 tool-set accuracy 0.89（bf16）/ 0.88（Q8_0），verifier accuracy 1.0（仅 9 条标注）。卡片把边界写得很清楚：

> *"The model selects tools and generates arguments; the calling application validates and executes them."*
> *"Argument validation is the caller's job."*（要按工具 JSON schema 校验、去重、限制轮次、follow-up 调用先过 verifier）
> *"Prompt injection in tool output is largely ignored … but not reliably enough to skip the verifier request."*

**④ `abhishek085/spark-s1-mcp-router-4b-r1`（Apache-2.0，348 dl）**
Qwen3.5-4B 派生的**候选工具打分器**：给定 top-30（bge-small retriever 召回）候选，一次前向给每个候选一个校准概率，只输出概率、不生成文本，目的是把 42 工具的 catalog 缩成「小而准的工具列表」。作者自报（development data，10,000 次 bootstrap）：complete recall +10.1pts `[+3.8, +17.7]`；达到 95% recall 只需 2.5–2.6 个工具；未见过的 server / 任务族 recall 1.00（但阈值 ≥0.2 会掉到 0.80，建议阈值 0.01）。卡片里三条**自曝的限制**尤其重要：

- **「在 200 / 2,000 工具时，召回等于 retriever 的天花板 0.65 / 0.44——大目录下限制召回的是候选检索器，不是本模型。」**
- **延迟不占优**：串行 42 工具、单 GB10，30 候选约 **1.6s**，而提示一个 26–27B LLM router 同一决策只要 **0.75–0.9s**；GGUF 版反而 6–18s。
- **决策层收益有边界**：Gemma-4-26B code mode 下任务成功率 0.864→0.932（+6.8pts, 95% CI `[+1.7,+12.7]`），但 Qwen3.8-27B 与 code mode 打平（0.966 vs 0.975）；无界「再要更多工具」回退要 223s / 370K tokens，全目录 code-mode 回退只要 16s / 34K。卡片自述：仅开发集、无封存测试集、阈值在同一数据上选定、CI 宽、English only、训练世界是合成的、每格一次运行。

### 5.3 函数调用模型不是意图判据

| 模型 | 定位 | 关键读数 | 许可 | dl / lk |
|---|---|---|---|---|
| `Team-ACE/ToolACE-8B` | LLaMA-3.1-8B-Instruct 微调，工具调用**生成** | 卡片自报 BFCL SOTA「rivaling GPT-4」；26,507 API 自动合成 + 双层校验；论文 ICLR 2025 / arXiv:2409.00920；`new_version: ToolACE-2-8B` | Apache-2.0 | 456 / 77 |
| `Salesforce/Llama-xLAM-2-8b-fc-r` | xLAM-2 系列，多轮工具使用 | 卡片自报 BFCL / τ-bench 超 GPT-4o、Claude 3.5；**「This model release is for research purposes only」**；APIGen-MT 合成数据 | **CC-BY-NC-4.0** | 96,179 / 66 |
| `MadeAgents/Hammer2.1-7b` | 0.5B/1.5B/3B/7B 系列，Qwen2.5-Coder 微调 | function masking；多步 / 多轮调用；**无关函数识别**（无函数时拒绝调用）；已接入 Google AI Edge | **CC-BY-NC-4.0** | 168 / 35 |
| `llmware/slim-intent-tool` | SLIM 系列 4_K_M GGUF，小型 function-call 模型 | 名字带 intent，实际是函数调用生成 | Apache-2.0 | 103 / 4 |
| `RinggAI/ringg-router-e2b` | `gemma-4-E2B-it` 底座的语音 Agent 决策模型 | 训练数据混了 MASSIVE / Banking77 / CLINC-OOS / BFCL-Hi / ToolACE / xLAM-irrelevance 等 27 个数据集 | Apache-2.0 | 419 / 8 |

> **口径提醒（INFERENCE）**：这些模型产出的是 `name + arguments`（执行草稿），不是「该不该执行」的判据。把它们接到 `tools/call` 前当门禁是范畴错误；上一轮报告 §6 与项目内 CC-09 已明确这一步必须由本地确定性契约与服务端参数级校验承担。

---

## 6. 与前两份报告的交叉印证

| # | 本次 HF 卡片 FACT | 对应前两轮结论 |
|---|---|---|
| 1 | spark-s1-mcp-router：「200/2,000 工具时召回等于 retriever 天花板 0.65/0.44，大目录下限制召回的是候选检索器」 | 第一轮报告 §0 结论 4：**MCP 规模化的主瓶颈是检索而不是推理**（LiveMCPBench 检索错误占失败近一半） |
| 2 | spark-s1-mcp-router：专用 4B router 30 候选 1.6s vs 提示 26–27B 大模型 0.75–0.9s；GGUF 6–18s；且在 Qwen3.8-27B agent 上与 code mode 打平 | 第二轮报告 §0 结论 3/4：**差异最确定的是延迟、成本结构与可控性，不是准确率**；「更大尺寸」不是可直接操作的自变量 |
| 3 | SELU（IEEE TSE 2026）：微调模型跨尺寸表现最好且方差低；代码预训练领域适配无显著提升、对开发者沟通任务可能反效果 | 第二轮报告 §0 结论 1：**闭集意图判定存在天花板效应**，规模 / 领域专用不构成有效杠杆 |
| 4 | ToolChooser-0.8B「模型输出本身从不授权操作」、zlm-v1「调用方校验并执行」、IntentProbe「补充而非替代确定性授权状态机」 | 项目内实测红线：**强制力只能落在本地确定性门禁与服务端参数校验**；E3 `noguard` 4/4 合法工具越界 |
| 5 | 多张卡片显式 `NO_TOOL` / `out_of_scope` / `score < 0.5 回退 LLM` / 阈值 0.01 | 第一轮报告 §6：**显式 OOS 拒识 + 追问**，而不是让模型硬选一个工具 |
| 6 | `snival` 中文编码 Agent router 自报 closed 0.699、macro-F1 0.554、`general_control` 0.500、OOS 金标仅 7 行 | 项目内 E2：确定性 CJK 子串短词化后 15/16~16/16；**专门训练的小模型并不天然优于规则的确定性路由** |

这六条不是「我拿 HF 资料去附会自己的结论」，而是**多份独立作者在同一时期、不同任务上写出的同向观察**；它们同时也说明：本项目前两轮的架构判断并非孤例，但也**没有**因为 HF 上有这些模型就变得可以直接照搬。（FACT + INFERENCE）

---

## 7. 对 hamburger 的落地判断

### 7.1 结论：当前不引入

理由按强度排序（INFERENCE，依据前两轮报告 §6、项目内 `plans/2026-11-11-code-cli-governance-model-probe.md` 与本文 §2–§6）：

1. **候选空间不匹配**：本地 `4 工具 / 10 operation`，远低于 Anthropic 官方给出的「工具定义占上下文 1%–5% 时再切渐进发现」阈值。检索式 / 打分式 router 解决的问题在这里不存在。
2. **主要失败不是分类问题**：结构合规输出 24/24 编造 `observedAt`（不可观测事实），`noguard` 下 4/4 越界 / 写语义请求被合法工具执行（架构缺少强制力）。换任何意图模型都不会自行消失。
3. **89.5% 兜底是工程缺陷**：来自确定性 CJK 子串匹配未短词化，修正词表即可，不需要引入模型。
4. **新增成本明确**：外部权重依赖、许可证（`CC-BY-NC-4.0` 不可商用、`CC-BY-4.0` 署名、NVIDIA Nemotron 输出许可提示）、版本漂移、不可哈希回归；与项目「本地权重可哈希、可离线、可回归」的优势相冲突。
5. **HF 供给侧不成熟**：`mcp-routing` 标签仅 1 个模型；`intent-router` 48 个命中几乎全是 0–20 dl 的个人实验；「专门」模型里作者自报数字普遍无封存测试集。

### 7.2 若要做研究性验证，三档可选（均不进门禁）

| 档 | 动作 | 约束 |
|---|---|---|
| **A（推荐，零模型）** | 修确定性短词表 → 显式 OOS/追问 → CC-09 机器字段本地注入 → Server 侧 `operation` / 字段 / 路径 / 只读二次校验 | 无新增依赖；可直接用 `scripts/probe-model-governance.mjs` 复跑对照 |
| **B（可选辅助信号）** | `mcpware/intentprobe-minicpm5-1b-authorization` 用作「拟议动作是否被用户请求支持」的辅助打分，对应 E3 `noguard` 越界场景 | Apache-2.0；但需另跑 1B 底座、192 token 上限、1,600 银标、作者自报数字未经本项目验证；**卡片自己声明不能替代确定性授权状态机** |
| **C（仅研究 A/B）** | `snival/intent-router-zh-setfit-v2` 在 E2 框架下做中文编码 Agent 意图 draft 对照 | CC-BY-NC-4.0 **不可商用**；gold OOS 仅 7 行、`general_control` 0.500、≤1024 token、closed 0.699；只能出 draft，机器字段仍由本地程序生成 |

### 7.3 明确不建议

- 把 `intent-classification` 标签下的闭集小模型（12 类聊天意图 / Banking77 / CLINC150）接到 `tools/call` 前当门禁：标签集与本项目 `operation` 不对齐，无 OOS 校准保证，且「分数高」不等于「该调用」。
- 把 `function-calling` / `tool-calling` 模型当意图判据：它们产出执行草稿，不产出授权判据（§5.3）。
- 用任何作者自报 accuracy / latency 做验收基线：口径不一、未封存、部分卡片主动披露选择偏差（§3.2、§5.2）。

---

## 8. 可信度、限制与未验证

- **快照性**：downloads / likes / `createdAt` 为 2026-11-12 单次读数；`limit=1000` 对 `function-calling` / `tool-calling` / `setfit` 已截断（表中标 ≥1,000），这三个数字是**下界**而非总数。（FACT）
- **召回完整性**：`search=` 是模糊字符串匹配，长尾模型可能漏检；已用 `filter=` 精确标签 + downloads / likes 双排序 + 第二轮软件开发关键词做三角补检，但不宣称穷尽。（UNKNOWN）
- **匹配噪声**：`cli-intent` 10 个命中全部来自 `clinc150` 误匹配；`mcp` 标签语义混杂（§2）。所有粗匹配结果均未用于结论。
- **未下载权重、未跑推理、未做本项目数据集上的 A/B**：本文是模型供给侧调研，不是评测报告。所有 accuracy / F1 / latency 为**作者自报**；不同 split / 阈值 / 数据集不可横向比较。（UNKNOWN）
- **卡片缺失**：`vmikhailov77/code-intent`、`onyx-dot-app/hybrid-intent-token-classifier` 只有 15 bytes；`deepseek-ai/ESFT-gate-intent-lite` 只有一句「参考 ESFT 仓库」；`openmcp-hf/openmcp-router` 只有 frontmatter；`Danswer/intent-model` 沿用 HF 模板占位文字。这些只列为 API 命中。（FACT + UNKNOWN）
- **许可证未做法律级核验**：SetFit 中文 router 底座 `jina-embeddings-v5` 为 CC-BY-NC-4.0；`xLAM-2` / `Hammer2.1` 为 CC-BY-NC-4.0；`qanastek` 为 CC-BY-4.0；spark-s1 卡片还提示训练文本含 NVIDIA Nemotron 输出并附 `licenses/`。商用前需逐仓库复核权重与底座许可传染。（UNKNOWN）
- **SELU 检索**：题录与 DOI 来自 GitHub README 一手回读；论文正文未逐页回读，22 个任务中「提交意图分类」的具体指标未核实。（FACT 题录 / UNKNOWN 正文）
- **本报告与前两份报告均为 `status: draft`**，未进入 spec / 门禁 / 治理状态流转；未改 `gov-data/`、未改 MCP 服务端。

---

## 9. 来源核验表（承接前两轮 S1–S23）

| # | 类型 | 来源 | 核验方式与边界 |
|---|---|---|---|
| S24 | 官方 API | `https://huggingface.co/api/models?search=…&filter=…&sort=…`，本机代理 `http://localhost:7897` | 连通性 `http=200 / 0.78s`；90 份 JSON、957 个去重模型、49 组初筛词；§1.1 |
| S25 | 官方页面 | `https://huggingface.co/tasks` | 页面回读：13 类 NLP 任务，无 intent 任务；Text Classification 127,983 / Zero-Shot 982 / Text Generation 436,667；§2 |
| S26 | 官方 API | `filter=intent-classification / intent-detection / intent-recognition / agent-routing / mcp / mcp-routing / function-calling / tool-calling / setfit`，`limit=1000` | 逐项计数 555 / 73 / 19 / 51 / 342 / 1 / ≥1000 / ≥1000 / ≥1000；§2 |
| S27 | 官方 API | `GET /api/models/{id}` × 26 | 回读 `pipeline_tag` / `license` / `downloads` / `likes` / `createdAt`；§3–§5 表格 |
| S28 | 官方 API | `search=commit-intent / code-intent / software-intent / developer-intent / cli-intent / intent-router`，`limit=100` | 21 / 13 / 1 / 0 / 10（全为 clinc150 误匹配）/ 48；§4.1 |
| S29 | 模型卡片 | 34 份 `https://huggingface.co/{id}/raw/main/README.md` | 逐份解析 frontmatter + 正文；2 份为 15 bytes 空卡片；§3–§5 |
| S30 | 一手仓库 | `https://github.com/aieng-lab/senlp-benchmark` README | SELU: A Software Engineering Language Understanding Benchmark，Peña & Herbold，IEEE TSE 2026，DOI `10.1109/TSE.2026.3741144`，22 个非代码 SE NLU 任务、22 个开源 LLM、8×A100；§4.2 |
| S31 | 检索（二手） | SELU / 论文题名检索结果 | 仅用于定位 S30 的一手仓库；不作为事实引用 |
| S32 | 模型卡片 | `snival/intent-router-zh-setfit-v2` | 21 意图、gold n=695 closed 0.699 / macro-F1 0.554、OOS 仅 7 行、`general_control` 0.500、CC-BY-NC-4.0；§4.4 |
| S33 | 模型卡片 | `abhishek085/spark-s1-mcp-router-4b-r1` | 检索天花板 0.65/0.44、1.6s vs 0.75–0.9s、0.864→0.932、223s/370K tokens、自述限制；§5.2 |
| S34 | 模型卡片 | `zgpu-ai/zlm-v1-tool-decisions` | `NO_TOOL` + verifier、tool-set 0.89/0.88、「调用方校验并执行」、注入不能完全跳过 verifier；§5.2 |
| S35 | 模型卡片 | `mcpware/intentprobe-minicpm5-1b-authorization` / `…-qwen2.5-0.5b-memory-write` | 28KB / 15KB 探针、AUPRC 0.9228 / 0.8897、「补充而非替代确定性授权状态机」；§5.2 |
| S36 | 模型卡片 | `XingChen-AGI/Xing4.0-29B-Intent`、`ai-forever/FRIDA-Decisions`、`OpenVoiceOS/ovos-m2v-intents-multilingual`、`c41/deepopen-banking77-sam13-v1`、`Xyphitos/distilbert-clinc25-intent`、`yuashi/…clinc150` | schema-guided / 动态标签 / 221 标签静态嵌入 / 自报数字与自曝选择偏差 / CLINC OOS；§3.1 |
| S37 | 模型卡片 | `Gramscii-IT/ToolChooser-0.8B`、`tripathyShaswata/AgentIntentRouter`、`ENTUM-AI/AgentRouter`、`IntentRouter/informant-67M-automotive`、`RinggAI/ringg-router-e2b` | 「模型输出从不授权操作」、`<0.5` 回退 LLM、10 类固定意图、`mcp-routing` 唯一命中；§4.4 / §5.1 |
| S38 | 模型卡片 | `Team-ACE/ToolACE-8B`、`Salesforce/Llama-xLAM-2-8b-fc-r`、`MadeAgents/Hammer2.1-7b`、`llmware/slim-intent-tool` | 函数调用生成模型定位与许可；§5.3 |
| S39 | 本地回读 | `doc/intent-recognition-mcp-research.md`、`doc/intent-model-scale-analysis.md`、`plans/2026-11-11-code-cli-governance-model-probe.md`、`.workbuddy-ai/memory/MEMORY.md` | 交叉印证表 §6 与落地判断 §7；沿用 FACT / INFERENCE / UNKNOWN 纪律 |

---

## 10. 下一步建议

1. **若要推进 A 档**：把确定性 CJK 短词表短词化后用 `scripts/probe-model-governance.mjs --suite e2 -j 5` 复跑，与 2026-11-11 的 `15/16 ~ 16/16` 对照，观察兜底率是否从 89.5% 下降；这是零模型、零外部依赖的收益。
2. **若要推进 B/C 档**：先定义本项目自己的评测集（中文、`4 工具 / 10 operation`、含 OOS 与越界请求），再跑 E2/E3 风格的 A/B；不要直接采信任何作者自报分数。C 档须先解决 CC-BY-NC-4.0 许可问题。
3. **若要补检索完整性**：回读 SELU 论文正文确认「提交意图分类」在 22 任务中的具体指标；逐仓库核验权重文件与底座许可；对 `function-calling` / `tool-calling` 突破 `limit=1000` 截断做分页计数。
4. **需求出处仍是 UNKNOWN**：第一轮报告已标出，仓库全文与历史会话检索均未找到把「意图识别」列为一个需求领域/条目的原文。若用户能提供需求文档或条目编号，三份报告的「本项目落地」章节应统一重新对齐。
