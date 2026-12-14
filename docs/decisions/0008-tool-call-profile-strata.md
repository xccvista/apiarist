# ADR 0008：工具调用契约档位（面向 Strata / Qwen3.8-Flash-Next）

状态：已接受 · 日期：2026-11-10
相关：[ADR 0006（Agent 工具与授权）](0006-agent-tools-and-permission.md) · [ADR 0002（宿主与协议）](0002-host-and-protocol.md)

## 1. 背景

apiarist 的工具循环自 ADR 0006 起已经跑通，但一直只用「标准 OpenAI 兼容」的请求体。
这在真正的模型服务端面前有个隐含假设：**OpenAI 兼容 = 只有外壳统一**。

实际部署推翻了它。当前部署：

| 项 | 值 | 来源 |
|---|---|---|
| 服务端 | Strata 0.1.58（llama.cpp 谱系） | `GET /props` → `build_info` |
| 模型 | `Qwen3.8-Flash-Next-UD-IQ4_XS`（Unsloth 量化） | `GET /props` → `model_path` |
| 对外模型名 | `radiance` | `GET /v1/models` |
| chat template | Qwen3 系（Unsloth 修复版），原生工具格式为 XML | `GET /props` → `chat_template` |
| 部署地址 | `http://localhost:8000/v1`（本地部署，共享，4 推理槽位） | 本机探测 |

`OpenAI-compatible` 只统一了请求/响应的**外壳**；chat template 对消息序列还有自己的
**硬约束**（思考字段、思考强度取值、工具结果的呈现方式、消息顺序），
同一份请求体在不同部署上行为并不一致。

原实现的三个隐患（都直接命中这个部署）：

1. **思考强度原样透传**：`/effort off` 会原样发出 `reasoning_effort: "off"`，
   而模板对取值有白名单，命中即 `raise_exception`。
2. **不设上限的思考预算**：模板默认 `xhigh`，而 apiarist `max_tokens` 默认仅 1024，
   思考可能吃光预算导致本轮**产不出工具调用**。
3. **并行工具结果无法归属**：模板把连续多条 `tool` 消息合并进同一块，
   且只读 `content`、忽略 `tool_call_id` / `name` → 多个结果首尾相接、模型分不清归属。

## 2. 决策

引入**工具调用契约档位**（`crates/apiarist-core/src/tool_profile.rs`），把这些部署差异
收敛到一个**可探测、可显式覆盖、按端点隔离**的档位里，不把补丁散落到
`provider` / `context` 的通用路径上。

### 2.1 档位取值

| 档位 | 适用 | 行为 |
|---|---|---|
| `generic`（默认兜底） | 标准 OpenAI 兼容 | 请求体与引入本模块**完全一致**：不回灌 `reasoning_content`、工具结果原样、`reasoning_effort` 原样透传、`max_tokens` 不抬下限 |
| `qwen3_strata` | Qwen3 系模板 + Strata/llama.cpp 系部署 | 见 2.3 |

### 2.2 档位如何确定

- **显式配置**优先：`apiarist.toml` 的 `[[provider]]` 块可写 `tool_profile = "generic" | "qwen3_strata"`；
  显式值**按端点生效**，只影响它所属的那一个端点。
- **自动探测**兜底：`GET {root}/props`（llama.cpp / Strata 系的自述端点），2s 超时，
  判定条件 = `chat_template_caps.supports_tool_calls == true`
  **且**（`model_path` 含 `qwen3` **或** `build_info` 含 `strata`）。
  探测结果按端点缓存于进程内，不会每轮都打一次 `/props`。
- **安静降级**：`/props` 404 / 超时 / 非 JSON 一律回落 `generic`，**绝不因探测失败影响正常对话**。

### 2.3 `qwen3_strata` 档的具体差异

| 维度 | 通用档 | qwen3_strata 档 | 依据 |
|---|---|---|---|
| 历史 assistant 的 `reasoning_content` | 不发送 | **回灌** | `chat_template_caps.supports_preserve_reasoning = true`，模板据此重建 `<think>` 块 |
| `reasoning_effort` | 原样透传 | 归一化：`off/none/minimal → low`；`high → high`（模板内部映射 `xhigh`）；白名单外 → **不发该字段** | 模板第 63-64 行 `raise_exception` |
| 未设 effort 时的默认值 | 不发 | 注入 `low` | 模板默认 `xhigh` + 小 `max_tokens` 预算 |
| `max_tokens` | 原样 | 下限 2048 | 给思考留空间，避免 `finish_reason=length` 截断工具调用 |
| 并行工具结果 | 原样 | 加 `[工具 <name> 的结果]` 前缀 | 模板合并 tool 消息、只读 `content` |

### 2.4 明确不做的事

- **不**修改 `arguments` 的形态：apiarist 继续发 **JSON 字符串**（OpenAI 标准）。
  模板层要求的是 mapping，但那是 `apply_chat_template` 的直接调用契约；
  服务端的 OpenAI 兼容层负责把字符串解析成对象（**S3 实测 200 成功**证实）。
  反过来发对象属于自造非标准形态，收益为负、风险未知。
- **不**引入「关闭思考」的假象：`off` 降级为 `low`，GUI 侧必须如实显示当前实际生效的强度。
- **不**把档位做成全局单值：一个内核挂多个端点时，各端点档位必须互不影响。

## 3. 证据与边界

证据包：`docs/research/probes/2026-11-10-strata-function-calling/`
（`PROBE-QUICK.md` 静态契约、`VERIFY.md` 端到端断言、`raw/` 一手响应）。

**已实机证实**：
- `GET /props` 自述内容（`build_info` / `model_path` / `chat_template_caps` / 完整 template 源码）；
- **标准 OpenAI 装配形态可用**：回灌 assistant `tool_calls`（`arguments` 为 JSON 字符串）
  + tool 结果 → HTTP 200，模型正确依据工具结果作答；
- `/props` 的模板约束（白名单、`raise_exception` 点位、tool 消息合并逻辑）为**模板源码静态证据**。

**未实测**（如实登记）：
- **真实模型下的 function calling 全链路**：部署侧触发 **429 频率限制**
  （重置时间 2026-11-11 13:36），`/chat/completions` 无法完成推理。
  服务端指标显示被取消的请求 `output_tokens=0`、首个引擎 token 为 `null`
  → **从未进入引擎**，属排队被取消，**不能据此归因于流式或参数问题**。
- 因此「`reasoning_effort=off` → 4xx」「流式 `tool_calls` 分片形态」
  「`arguments` 为对象时的服务端行为」**只有静态证据，没有实机响应码**。
- 端到端断言跑在 **mock 服务**上（`scripts/verify-tool-profile.mjs`，
  mock 复刻该部署的 `/props` 与 SSE 剧本），验证的是 **apiarist 侧的请求体整形**，
  不是模型侧的生成质量。

**2026-12-09 补测（部署已升级为 radiance 2.6.0 多模型网关，qwen3.8-27b）**：
`scripts/probe-strata-function-calling.mjs --retest` 六场景全 HTTP 200，
上面「未实测」三条全部拿到实机结果（证据 `PROBE-RETEST.md` + raw/s1/s6/s8/s11/s12/s13）：

- 真实工具调用链路：流式 `finish_reason=tool_calls`，tool_calls 分片 `index` 恒 0、
  `arguments` 按 token 切多片；
- **并行调用归属正确**：带 `[工具 <name> 的结果]` 前缀（本节 2.3 的缓解形态）与
  无前缀对照组**都能正确归属**——radiance 2.6.0 模板比旧 Strata 0.1.58 宽松，
  隐患 3 在新部署未复现；前缀保留为对其他 strata 系部署的必要兜底；
- `reasoning_effort=off` → **200**（非预测的 4xx）且 `reasoning_tokens=0`，
  off 实际生效；`xhigh` → 200（白名单收 xhigh、拒 high 的 v7 结论不变）。
  注意：本补测在**新一代部署**上完成，旧 Strata 0.1.58 的静态约束结论仍按其
  模板源码成立，两代模板行为以各自证据为准。

## 4. 后果

**正面**：
- 同一份 apiarist 代码可同时服务标准 OpenAI 端点与 Qwen3/Strata 端点，无需分叉；
- 部署差异集中在单一模块，新增端点类型只需加一个档位分支；
- 通用档请求体**零改动**，既有端点与回归用例不受影响。

**代价 / 风险**：
- 档位判定依赖 `/props` 这个**非标准端点**：只有 llama.cpp / Strata 系才有；
  其他服务端一律回落 `generic`（安全但可能用不上优化）。
- 探测是一次额外 HTTP（2s 超时，进程内缓存）。
- `qwen3_strata` 档的 `max_tokens` 下限会让小上下文场景的实际输出变长。

**回滚**：把 `[[provider]]` 的 `tool_profile` 显式写成 `"generic"` 即可；
删掉该行则回到自动探测。

## 5. 待办

- ~~429 限制解除后，用真实部署补一次**完整 function calling 链路**实测：
  触发一次真实工具调用、验证 `finish_reason=tool_calls`、验证并行调用归属、
  验证 `effort=off` 的实际响应码。~~
  **已完成（2026-12-09）**：radiance 2.6.0 / qwen3.8-27b 复测六场景全 200，
  三条断言全部落地，见 §3「2026-12-09 补测」与 `PROBE-RETEST.md`。
- 档位目前只在**内核日志**里可见；GUI 侧应显示当前端点的实际档位与实际生效的
  思考强度（`off` 已被降级为 `low`，界面不能继续显示 `off`）。
