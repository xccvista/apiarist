# Strata / Qwen3.8-Flash-Next 函数调用契约实机探测

> 公开版已将内网端点替换为 `model.invalid`；以下仅记录当时环境，不是现行配置。

- 时间：2026-11-10T07:05:57.136Z
- 端点：`http://model.invalid/v1`
- 模式：**quick**（仅模板渲染期可判定的契约场景）；单场景超时 25s。
- 说明：共享部署 4 slots 且常有其他长请求占满，探测用 `reasoning_effort=low` 缩短思考；
  超时且服务端 `output_tokens=0 / first_engine_token=null` 属**排队未准入**，不得据此判定契约不兼容。
- 边界：只发 chat 请求，工具不执行；结论是「服务端请求/响应契约」，不是工具执行结果。

### S0 服务端自述（/props 关键字段）

- build_info: `Strata 0.1.58`
- model_path: `/home/sutai/soft/Strata-data/models/unsloth-UD-IQ4_XS-v31/Qwen3.8-Flash-Next-UD-IQ4_XS-00001-of-00004.gguf`
- model_alias: `radiance` · total_slots: 4 · n_ctx: 262144
- chat_template_caps: `{"supports_tools":true,"supports_tool_calls":true,"supports_system_role":true,"supports_parallel_tool_calls":true,"supports_preserve_reasoning":true}`
- chat_template 长度 9993；原生工具格式片段：
```text
<tool_call>\n<function=example_function_name>\n<parameter=example_parameter_1>\nvalue_1\n</parameter>\n<parameter=example_parameter_2>\nThis is the value for the second parameter\nthat can span\nmultiple lines\n</parameter>\n</function>\n</tool_call>\n\n<IMPORTANT>\nReminder:\n- Function calls MUST follow the specified format: an inner <function=...></function> block must be nested within
```

### S3 回灌 assistant.tool_calls（arguments 为 JSON 字符串，OpenAI 标准形态）

HTTP 200 (13317ms) · content="北京今天晴天，气温21°C。" · tool_calls=null · err=-
  请求中的 tool_calls：`{"id":"call_6e0eced0e11247f1b8cdaad5","type":"function","function":{"name":"get_weather","arguments":"{\"city\":\"\\u5317\\u4eac\"}"}}`

### S4 回灌 assistant.tool_calls（arguments 为对象，模板要求的形态）

HTTP 0 (25012ms) · content="" · tool_calls=null · err=-

### S6 reasoning_effort=off（apiarist /effort 允许值）

HTTP 0 (25014ms) · content="" · tool_calls=null · err=-
  原始响应：`ERROR: TimeoutError: The operation was aborted due to timeout`

### S10 模板异常对照组（system 不在开头）

HTTP 0 (25012ms) · content="" · tool_calls=null · err=-
  原始响应：`ERROR: TimeoutError: The operation was aborted due to timeout`

## 汇总（quick 模式：仅模板契约场景）

| # | 场景 | HTTP |
|---|---|---|
| 1 | S0 服务端自述（/props 关键字段） | - |
| 2 | S3 回灌 assistant.tool_calls（arguments 为 JSON 字符串，OpenAI 标准形态） | 200 |
| 3 | S4 回灌 assistant.tool_calls（arguments 为对象，模板要求的形态） | 0 |
| 4 | S6 reasoning_effort=off（apiarist /effort 允许值） | 0 |
| 5 | S10 模板异常对照组（system 不在开头） | 0 |

## 后续：429 频率限制（2026-11-10 15:0x 之后）

探测后期服务端返回 **429**（`您的使用量已超出频率限制，将在 2026-11-11 13:36:09 UTC+8 重置`），
`/chat/completions` 一律无法完成推理；`/v1/models` 与 `/props` 仍正常（`/models` 200，17ms）。

**对结论的影响（必须按此解读上表）**：

- 表中 `HTTP 0` 的三个场景（S4 / S6 / S10）**不能读作「参数不被支持」**。
  服务端指标显示被取消的请求 `output_tokens = 0`、首个引擎 token 为 `null`
  → 请求**从未进入推理引擎**，属**排队未准入**（共享部署 4 slots 被占满）。
- 因此以下三条**只有静态证据（chat template 源码分析），没有实机响应码**：
  1. `reasoning_effort` 白名单外取值 → `raise_exception` → 4xx（模板第 63-64 行）；
  2. `arguments` 为对象时的服务端行为（模板第 141-153 行要求 mapping）；
  3. 流式 `tool_calls` 分片的到达形态。
- **已实机证实的只有一条**：标准 OpenAI 装配形态（assistant `tool_calls` 的 `arguments`
  为 JSON 字符串 + tool 结果）→ **HTTP 200，模型正确依据工具结果作答**。
  这条直接支撑了「apiarist 继续发字符串、不改成对象」的决策（ADR 0008 第 2.4 节）。

**限流解除后的复测清单**（`node scripts/probe-strata-function-calling.mjs`）：

1. 触发一次真实工具调用，确认 `finish_reason = tool_calls` 与 `tool_calls` 字段结构；
2. 并行两次调用，确认服务端是否正确归属结果（对应 apiarist 侧的标签化处理）；
3. `reasoning_effort = off` / `xhigh` 各发一次，记录**实际响应码**；
4. 流式请求跑一次，记录 `tool_calls` 分片的 `index` / `id` / `arguments` 到达形态；
5. 复测后把本文档的「HTTP 0」条目替换为真实结果，并更新 ADR 0008 第 3 节的证据边界。

**复测结果（2026-12-09）**：已执行，但部署已升级为 radiance 2.6.0 多模型网关
（qwen3.8-27b / qwen4-35b-a3b-iq8r），与本文档的 Strata 0.1.58 单模型部署**不是同一代**，
故本文档的「HTTP 0」条目保留原样（它们记录的是旧部署的排队事实，不得篡改），
新结果独立成文：`PROBE-RETEST.md`（`node scripts/probe-strata-function-calling.mjs --retest`）。
六场景全 200：`finish_reason=tool_calls` ✅、并行归属（带前缀/无前缀）均正确 ✅、
`effort=off` → 200 且 reasoning_tokens=0、`xhigh` → 200。ADR 0008 §3/§5 已同步。
