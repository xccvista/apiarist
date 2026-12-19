# Strata / Qwen3.8-Flash-Next 函数调用契约实机探测

> 公开版已将内网端点替换为 `model.invalid`；以下仅记录当时环境，不是现行配置。

- 时间：2026-12-09T14:30:22.743Z
- 端点：`http://model.invalid/v1` · 模型：`qwen3.8-27b`（PROBE_MODEL 可覆盖）
- 模式：完整；单场景超时 150s。
- 说明：共享部署 4 slots 且常有其他长请求占满，探测用 `reasoning_effort=low` 缩短思考；
  超时且服务端 `output_tokens=0 / first_engine_token=null` 属**排队未准入**，不得据此判定契约不兼容。
- 边界：只发 chat 请求，工具不执行；结论是「服务端请求/响应契约」，不是工具执行结果。

### S1 流式 · tools + tool_choice=auto（apiarist 当前请求形状）

HTTP 200 (855ms) · SSE 事件 14 个 · finish_reason="tool_calls"
  delta 键=["role","content","reasoning_content","reasoning","tool_calls"]
  合并 content=""
  合并 reasoning_content="用户要求查询北京天气，并且明确要求必须调用 get_weather 工具。我需要调用该工具，参数为 city: \"北京\"。\n"
  tool_calls 分片 4 个 → [{"index":0,"id":"call_de272ca693581481505c0e5a","type":"function","function":{"name":"get_weather","arguments":""}},{"index":0,"function":{"arguments":"{"}},{"index":0,"function":{"arguments":"\"city\":\"北京\""}},{"index":0,"function":{"arguments":"}"}}]
  SSE 原文前 900 字：`data: {"id":"chatcmpl-cc9d5820bc050ca19d1b706a","object":"chat.completion.chunk","created":1796826622,"model":"qwen3.8-27b","system_fingerprint":"radiance-2.6.0","choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":null}]}

data: {"id":"chatcmpl-cc9d5820bc050ca19d1b706a","object":"chat.completion.chunk","created":1796826622,"model":"qwen3.8-27b","system_fingerprint":"radiance-2.6.0","choices":[{"index":0,"delta":{"reasoning_content":"用户","reasoning":"用户"},"finish_reason":null}]}

data: {"id":"chatcmpl-cc9d5820bc050ca19d1b706a","object":"chat.completion.chunk","created":1796826622,"model":"qwen3.8-27b","system_fingerprint":"radiance-2.6.0","choices":[{"index":0,"delta":{"reasoning_content":"要求查询","reasoning":"要求查询"},"finish_reason":null}]}

data: {"id":"chatcmpl-cc9d5820bc050ca19d1b706a","object":"chat.completion.chunk","created":1796826622,"model":"qwen3.8-27b"`

### S6 reasoning_effort=off（apiarist /effort 允许值）

HTTP 200 (180ms) · content="OK" · tool_calls=null · err=-
  原始响应：`{"id":"chatcmpl-55f9e7f4ca14783a9571f3ca","object":"chat.completion","created":1796826623,"model":"qwen3.8-27b","system_fingerprint":"radiance-2.6.0","choices":[{"index":0,"message":{"role":"assistant","content":"OK"},"logprobs":null,"finish_reason":"stop"}],"usage":{"prompt_tokens":343,"completion_tokens":2,"total_tokens":345,"prompt_tokens_details":{"cached_tokens":0},"completion_tokens_details":{"reasoning_tokens":0}},"timings":{"cache_n":0,"prompt_n":343,"prompt_ms":113.856315,"prompt_per_token_ms":0.331942609329446,"prompt_per_second":3012.5689558809277,"predicted_n":2,"predicted_ms":32.4`

### S8 并行两个工具调用 + 两条 tool 结果回灌

HTTP 200 (987ms) · content="1. **get_weather**：北京当前气温为 21°C。\n2. **read_file**：文件 `a.txt` 的第一行内容为\"文件第一行\"。" · tool_calls=null · err=-

### S11 并行结果回灌 · 带 [工具 名 的结果] 前缀（apiarist strata 档实际形态）

HTTP 200 (1023ms) · content="以下是两个工具的结果：\n\n1. **get_weather 工具**：北京当前天气为**晴**，气温 **21°C**。\n\n2. **read_file 工具**：读取的文件第一行内容为\"**苹果**\"。" · tool_calls=null · err=-

### S12 并行结果回灌 · 无前缀对照组（验证前缀缓解的必要性）

HTTP 200 (1062ms) · content="以下是两个工具的结果：\n\n1. **get_weather 工具**（查询北京天气）：\n   - 温度：21°C\n   - 天气状况：晴\n\n2. **read_file 工具**（读取文件 `a.txt`）：\n   - 文件第一行内容为：苹果" · tool_calls=null · err=-

### S13 reasoning_effort=xhigh（apiarist strata 档默认值）

HTTP 200 (386ms) · content="OK" · tool_calls=null · err=-
  原始响应：`{"id":"chatcmpl-7e51a72aa331a3a4b16bde0d","object":"chat.completion","created":1796826626,"model":"qwen3.8-27b","system_fingerprint":"radiance-2.6.0","choices":[{"index":0,"message":{"role":"assistant","content":"OK","reasoning_content":"用户说“只回复 OK”。需要严格只回复 OK，不使用工具。\n","reasoning":"用户说“只回复 OK”。需要严格只回复 OK，不使用工具。\n"},"logprobs":null,"finish_reason":"stop"}],"usage":{"prompt_tokens":379,"completion_tokens":21,"total_tokens":400,"prompt_tokens_details":{"cached_tokens":0},"completion_tokens_details":{"reasoning_tokens":18}},"timings":{"cache_n":0,"prompt_n":379,"prompt_ms":118.196293,"prompt_per_`

## 汇总

| # | 场景 | HTTP |
|---|---|---|
| 1 | S1 流式 · tools + tool_choice=auto（apiarist 当前请求形状） | 200 |
| 2 | S6 reasoning_effort=off（apiarist /effort 允许值） | 200 |
| 3 | S8 并行两个工具调用 + 两条 tool 结果回灌 | 200 |
| 4 | S11 并行结果回灌 · 带 [工具 名 的结果] 前缀（apiarist strata 档实际形态） | 200 |
| 5 | S12 并行结果回灌 · 无前缀对照组（验证前缀缓解的必要性） | 200 |
| 6 | S13 reasoning_effort=xhigh（apiarist strata 档默认值） | 200 |
