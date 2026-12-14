# vLLM 作为企业级推理服务商的 function calling 构建形式

日期：2026-11-09（第三轮，承接 2026-11-08 的 [标准体系调研](agent-standards-landscape.md) 与 [UNKNOWN 追查](agent-standards-unknown-followup.md)）· 状态：一手事实 `FACT/A` / `FACT/A-` + 适用性建议 `DESIGN` + `UNKNOWN` + 待裁定 `OPEN`。
标记体系见 [README](../../README.md)，证据等级定义见 [evidence.md](evidence.md)。

> **范围与方法**：只做 vLLM 官方一手来源的核实，检索截止 2026-11-09。取官方 docs、官方仓库 raw 源码、官方 examples / tests。`latest` 文档通道与 `main` 分支 raw **不是固定版本**，故源码类证据标 `FACT/A-`（官方仓库可回读、但引用时须固定 tag / commit）；`FACT/A` 只用于官方 docs 正文。中文技术博客、性能评测、第三方兼容性结论一律降为 `B`，**不作结论、不写进能力判断**。
> **本轮文件改动**：新建本文档；仅在既有两份报告开头各加一条交叉引用警示，**未改其正文结论**，未改 evidence.md / upstream.md / ADR 0002/0003/0004 / README 能力线。工作区中 `README.md` 现存的未提交改动来自更早的 goose 能力对照登记，与本轮无关。
> **未新增 `USER` 裁定，未改动既有 `DESIGN`**。第 6 节仅为代理建议。
>
> ✅ **系列收敛闭合（2026-11-09 第四轮）**：最终引用基准为 [收敛闭合与 provider 支撑裁定](agent-standards-closure.md)。**本文第 6.4 节第 4 项「是否把 vLLM 纳入 apiarist 未来 provider 适配设计」已由用户裁定为「是」**（U-2026-11-09-01：**开源 vLLM 为首要支撑目标**；U-2026-11-09-02：其他私有模型协议暂以 goose 原生实现为基础），裁定登记在闭合报告第 2 节；上方「未新增 `USER` 裁定」是第三轮当时的真实陈述，不追溯改写。另：本文 6.3 节的 **C1 逐字 docstring 已完全收口**（官方 API reference）、**C4 / V3 已终局化**（无跨厂商认证、官方仓库无 vLLM 跑过 compliance suite 的一手痕迹）、**V1a 最新发布版本已核实为 `v0.33.0`**（tag `v0.33.0rc3`，2026-11-02）；`latest` docs / `main` raw 与已发布版本的对应关系仍 `UNKNOWN`。本文正文按原文保留以便审计。

---

## 1. 结论先行

用户的问题可以拆成两半，答案不同：

**一半是「vLLM 的 function call 怎么构建」——已完整收口（`FACT/A` + `FACT/A-`）**。它不是「请求体里放一个 `tools` 字段」这么简单，而是 **四层叠加**：

| 层 | 由谁决定 | 关键物 | 是否属于「请求体契约」 |
|---|---|---|---|
| L1 部署配置 | 服务端操作员 | `--enable-auto-tool-choice`、`--tool-call-parser`、`--chat-template`、`--tool-server`、`--tool-strict-level`、`VLLM_ENFORCE_STRICT_TOOL_CALLING` | **否** |
| L2 请求契约 | 调用方 | `tools`、`tool_choice`、`parallel_tool_calls`（Chat Completions）／扁平 `type: "function"`（Responses） | 是 |
| L3 解码约束 | 服务端 | tool parser、`structured_outputs` / structural tag、strict schema、chat template | **否** |
| L4 执行边界 | 取决于路径 | caller 应用执行，或 vLLM 服务端作为 MCP client 执行 | **否** |

这正是「模型服务商提供工具调用标准」这个说法在**企业私有部署**里最不成立的地方：所谓「标准」实际是 **「兼容 OpenAI 请求形状 + 自家服务端解析器 + 自家解码约束」的实现契约**，其中 L1/L3/L4 全部在 OpenAI 的 API 规范之外。

**另一半是「解决上文未解决的 UNKNOWN」——C1 实现侧收口，C4 仍不成立**：

| 项 | 第二轮结局 | 第三轮结局 | 主要证据 |
|---|---|---|---|
| **C1** Chat Completions 字段级契约 | 已核实，但 `tools[]` / `parallel_tool_calls` 逐字 docstring 仍 `UNKNOWN`（`openai-openapi` raw 三次失败） | **vLLM 实现侧完整收口为 `FACT/A-`**（字段定义、默认值、`model_validator`、全部校验错误、`finish_reason` 映射、流式 delta 对象均已逐字回读）；**OpenAI `openai-openapi` 原始 docstring 仍 `UNKNOWN`** —— 前者是「一家实现」，不能替代后者「规范原文」 | S38 / S39 / S40 / S41 |
| **C4** OpenAI-compatible 跨厂商兼容矩阵 | 部分：只有各家自述，跨厂商正式矩阵 / 一致性测试未发现 | **仍 `UNKNOWN`，但边界精确化**。可确证的是三层：① 各家官方自述兼容（vLLM 逐字）；② 各家自家端点状态表与已知不兼容项；③ **Open Responses 自带自助 compliance suite**（17 项测试，含 Tool Calling）。**没有** provider / implementation 名单、**没有**已发布结果、**没有**认证；vLLM 是否跑过该 suite 仍 `UNKNOWN` | S36 / S37 / S45 |

**本轮新增一条对原报告的事实性更正（X9）**：原调研第 5 节把「模型只产调用、应用执行并回传结果」写成三家共同底座，在 vLLM 的 **Responses API + `type: "mcp"` / `--tool-server` 路径下被反证** —— vLLM 服务端会作为 MCP client 连外部 MCP server 并执行工具（S42 / S44）。准确说法必须按第 4 节分层。原报告正文按原文保留以便审计，是否回填由用户裁定。

---

## 2. function calling 的四层构建形式

### 2.1 L1 · 部署配置层（`FACT/A`）

官方 `tool_calling` 页逐字给出启用 automatic tool choice 的四个 flag 及其必要性：

```text
To enable this feature, you should set the following flags:

- `--enable-auto-tool-choice` -- **mandatory** Auto tool choice. It tells vLLM that you want to enable the model to generate its own tool calls when it deems appropriate.
- `--tool-call-parser` -- select the tool parser to use (listed below). ...
- `--tool-parser-plugin` -- **optional** tool parser plugin used to register user defined tool parsers into vllm ...
- `--chat-template` -- **optional** for auto tool choice. It's the path to the chat template which handles `tool`-role messages and `assistant`-role messages that contain previously generated tool calls. ...
```

Quickstart 原文：

```bash
vllm serve meta-llama/Llama-3.1-8B-Instruct \
    --enable-auto-tool-choice \
    --tool-call-parser llama3_json \
    --chat-template examples/tool_chat_template_llama3.1_json.jinja
```

支持范围与默认行为（逐字）：

```text
vLLM currently supports named function calling, as well as the `auto`, `required` (as of `vllm>=0.8.3`), and `none` options for the `tool_choice` field in the chat completion API.
```
```text
vLLM supports named function calling in the chat completion API by default. ... You are guaranteed a validly-parsable function call - not a high-quality one.
```
```text
vLLM supports the `tool_choice='required'` option in the chat completion API. Similar to the named function calling, it also uses structured outputs, so this is enabled by default and will work with any supported model.
```
```text
When tool_choice='required' is set, the model is guaranteed to generate one or more tool calls based on the specified tool list in the `tools` parameter.
```

→ **关键分界**：`named` 与 `required` 走 structured outputs，**默认可用**；`auto` 需要操作员在服务端显式加 `--enable-auto-tool-choice` + 指定 parser。也就是说，同一个请求体在不同部署配置下行为不同 —— 这是「实现契约」而非「标准」的直接证据。

named tool choice 的形态（逐字）：`tool_choice={"type": "function", "function": {"name": "get_weather"}}`；官方同时注明首次使用会有 FSM 编译延迟：`there will be several seconds of latency (or more) as the FSM is compiled for the first time before it is cached for subsequent requests`。

### 2.2 L2 · 请求契约层，Chat Completions（`FACT/A-`）

`vllm/entrypoints/openai/chat_completion/protocol.py`：

```python
    tools: list[ChatCompletionToolsParam] | None = None
    tool_choice: (
        Literal["none"]
        | Literal["auto"]
        | Literal["required"]
        | ChatCompletionNamedToolChoiceParam
        | None
    ) = "none"
    parallel_tool_calls: bool | None = True
```

字段默认值是 `"none"`，但 `model_validator` 会改写。完整 `check_tool_usage` 逐字：

```python
    @model_validator(mode="before")
    @classmethod
    def check_tool_usage(cls, data):
        if isinstance(data, ValueError):
            raise data
        if not isinstance(data, dict):
            return data

        # OpenAI treats an empty tools array like an omitted one: "auto" and
        # "required" have nothing to call and fall back to "none". A named
        # tool keeps the empty list so the lookup below reports the mismatch.
        if data.get("tools") == [] and not isinstance(data.get("tool_choice"), dict):
            data["tools"] = None
            if data.get("tool_choice") in ("auto", "required"):
                data["tool_choice"] = "none"

        # if "tool_choice" is not specified but tools are provided,
        # default to "auto" tool_choice
        if "tool_choice" not in data and data.get("tools"):
            data["tool_choice"] = "auto"

        # if "tool_choice" is "none" -- no validation is needed for tools
        if "tool_choice" in data and data["tool_choice"] == "none":
            return data
        # ...（后续为 tools 必须存在、取值白名单、named tool 名称匹配校验）
```

校验错误（`VLLMValidationError`）逐字，共 8 条，此处列与 C1 直接相关的 4 条：

```python
"When using `tool_choice`, `tools` must be set."
```
```python
raise VLLMValidationError(
    f"Invalid value for `tool_choice`: {data['tool_choice']}! "
    'Only named tools, "none", "auto" or "required" '
    "are supported.",
    parameter="tool_choice",
)
```
```python
f"The tool `{function_name}` specified in `tool_choice`"
" does not match any of the specified `tools`"
```
```python
"You can only either use constraints for structured outputs "
"or tools, not both."
```

named tool 的参数类型（同文件）：

```python
class ChatCompletionToolsParam(OpenAIBaseModel):
    type: Literal["function"] = "function"
    function: FunctionDefinition
    defer_loading: bool | None = None

class ChatCompletionNamedFunction(OpenAIBaseModel):
    name: str

class ChatCompletionNamedToolChoiceParam(OpenAIBaseModel):
    function: ChatCompletionNamedFunction
    type: Literal["function"] = "function"
```

`correct_usage_message` 逐字：

```python
correct_usage_message = (
    'Correct usage: `{"type": "function",'
    ' "function": {"name": "my_function"}}`'
)
```

**工具定义与响应对象已迁到 `vllm/entrypoints/generate/base/protocol.py`**（本轮路径重构的核实结果，上一轮的旧路径 `vllm/entrypoints/openai/protocol.py` 已 404）：

```python
class FunctionDefinition(OpenAIBaseModel):
    name: str
    description: str | None = None
    parameters: dict[str, Any] | None = None
    strict: bool | None = None
    defer_loading: bool | None = None

class FunctionCall(OpenAIBaseModel):
    # Internal field to preserve native tool call ID from tool parser.
    # Excluded from serialization to maintain OpenAI API compatibility
    # (function object should only contain 'name' and 'arguments').
    id: str | None = Field(default=None, exclude=True)
    name: str
    arguments: str

class ToolCall(OpenAIBaseModel):
    id: str = Field(default_factory=make_tool_call_id)
    type: Literal["function"] = "function"
    function: FunctionCall

class DeltaFunctionCall(BaseModel):
    name: str | None = None
    arguments: str | None = None

class DeltaToolCall(OpenAIBaseModel):
    id: str | None = None
    type: Literal["function"] | None = None
    index: int
    function: DeltaFunctionCall | None = None

class ExtractedToolCallInformation(BaseModel):
    tools_called: bool
    tool_calls: list[ToolCall]
    content: str | None = None

class DeltaMessage(OpenAIBaseModel):
    role: str | None = None
    content: str | None = None
    reasoning: str | None = None
    tool_calls: list[DeltaToolCall] = Field(default_factory=list)
```

> `FunctionCall` 的 `id` 注释是本轮最有说服力的一条兼容证据：vLLM 为兼容 OpenAI 的「function 对象只含 `name` / `arguments`」而**主动把 id 从序列化里排除**。这是「照着私有契约逆向对齐」的实现细节，不是规范条文。

`parallel_tool_calls` 的语义在官方 docs 逐字给出（S36 / S37）：

```text
Setting the `parallel_tool_calls` parameter to `false` ensures vLLM only returns zero or one tool call per request. Setting it to `true` (the default) allows returning more than one tool call per request. There is no guarantee more than one tool call will be returned if this is set to `true`, as that behavior is model dependent and not all models are designed to support parallel tool calls.
```

源码侧对应 `vllm/entrypoints/serve/utils/tool_calls_utils.py` 的 `maybe_filter_parallel_tool_calls`：

```python
def maybe_filter_parallel_tool_calls(
    item: _ToolCallsContainerT,
    request: ChatCompletionRequest | ResponsesRequest,
) -> _ToolCallsContainerT:
    """Filter to first tool call only when parallel_tool_calls is explicitly False."""
```

### 2.3 L2 · 请求契约层，Responses API（`FACT/A-`）

官方 example `examples/tool_calling/openai_responses_client_with_tools.py` 逐字。工具定义是**扁平**结构，与 Chat Completions 的 `{"type":"function","function":{...}}` 嵌套不同：

```python
tools = [
    {
        "type": "function",
        "name": "get_weather",
        "description": "Get current temperature for provided coordinates in celsius.",
        "parameters": {
            "type": "object",
            "properties": {
                "latitude": {"type": "number"},
                "longitude": {"type": "number"},
            },
            "required": ["latitude", "longitude"],
            "additionalProperties": False,
        },
        "strict": True,
    }
]
```

调用与结果回传：

```python
response = client.responses.create(
    model=model, input=input_messages, tools=tools, tool_choice="required"
)

for out in response.output:
    if out.type == "function_call":
        print("Function call:", out.name, out.arguments)
        tool_call = out
...
input_messages.append(tool_call)  # append model's function call message
input_messages.append(
    {  # append result message
        "type": "function_call_output",
        "call_id": tool_call.call_id,
        "output": str(result),
    }
)
```

→ 这条路径与 OpenAI Responses API 形状一致，**且工具在此例中由 caller 执行**（`get_weather(...)` 在客户端 Python 里）。第 4 节会说明这不是唯一路径。

### 2.4 L3 · 解码约束层（`FACT/A`）

核心声明逐字：

```text
vLLM will use structured outputs to ensure the response matches the tool parameter object defined by the JSON schema in the `tools` parameter.
```

`strict` 的适用范围（逐字，覆盖三种 API surface）：

```text
The `strict` field is supported across all three API surfaces: Chat Completion, Responses, and Anthropic Messages.
```
```text
For best compatibility with strict schema enforcement, define tool parameter schemas in the OpenAI strict-schema style:
- Set `additionalProperties` to `false` for each object in `parameters`.
- Mark all fields in `properties` as required.
- Represent optional fields by allowing `null`, for example `{"type": ["string", "null"]}`.
```

**`VLLM_ENFORCE_STRICT_TOOL_CALLING` 的精确作用域（本轮比上一轮更精确的收口）**：

```text
vLLM also provides a global toggle via the `VLLM_ENFORCE_STRICT_TOOL_CALLING` environment variable (defaults to `true`). When set to `false`, vLLM does not attach structural tags for tool calling regardless of the per-tool `strict` field. This environment variable only affects structural-tag based tool calling; it does not change schema-derived structured outputs used by named function calling or `tool_choice="required"`.
```

**`--tool-strict-level` 是服务端「最低约束线」，三档**（逐字）：

| 值 | 行为 |
|---|---|
| `auto` | Follow the request's tool choice and per-tool strictness. Required/named choices activate structural tags; `tool_choice="auto"` activates them when at least one tool sets `strict: true`. |
| `function` | Constrain the tool-call envelope (markup and the function name) for every request with tools, leaving argument contents free unless the client marked the tool `strict: true`. |
| `parameter` | Additionally pin argument schemas for every tool, as if every tool had `strict: true`. |

补充约束（逐字）：

```text
When the option is unset, the tool parser's default level applies: `function` for `glm47`, `auto` for the other parsers. Passing `--tool-strict-level auto` overrides a parser default.
```
```text
The floor never relaxes a constraint the request would already receive: tools the client marked `strict: true` keep their schemas at every level. With `tool_choice="auto"`, the grammar does not force a tool call; a plain text response stays valid. `VLLM_ENFORCE_STRICT_TOOL_CALLING=false` disables structural tags entirely and takes precedence over this option.
```
```text
Most OpenAI-compatible clients and agent frameworks never set `strict` on their tools, so with `tool_choice="auto"` the model generates tool calls without any grammar and malformed markup can leak into the response.
```

→ 官方自己点明了「**大多数 OpenAI-compatible 客户端与 agent 框架不会传 `strict`**」，因此服务端才提供 `--tool-strict-level` 兜底。这条对 apiarist 之类的客户端最有价值：「兼容」不等于「约束由客户端可移植地表达」。

### 2.5 L3 · tool parser 抽象（`FACT/A-`）

`vllm/tool_parsers/abstract_tool_parser.py`。类名是 **`ToolParser`**，不是旧文档里的 `AbstractToolParser`：

```python
class ToolParser:
    """Abstract ToolParser class that should not be used directly. ..."""

    supports_required_and_named: bool = True
    structural_tag_model: str | None = None
    default_tool_strict_level: ToolStrictLevel = ToolStrictLevel.AUTO
    engine_based_streaming: bool = False
```

两个抽象方法逐字：

```python
    def extract_tool_calls(
        self, model_output: str, request: ChatCompletionRequest
    ) -> ExtractedToolCallInformation:
        """... Used for non-streaming responses where we have the entire model response
        available before sending to the client. Static because it's stateless."""
        raise NotImplementedError(
            "AbstractToolParser.extract_tool_calls has not been implemented!"
        )

    def extract_tool_calls_streaming(
        self,
        previous_text: str,
        current_text: str,
        delta_text: str,
        previous_token_ids: Sequence[int],
        current_token_ids: Sequence[int],
        delta_token_ids: Sequence[int],
        request: ChatCompletionRequest,
    ) -> DeltaMessage | None:
        """... Has to be an instance method because it requires state -
        the current tokens/diffs ..."""
        raise NotImplementedError(
            "AbstractToolParser.extract_tool_calls_streaming has not been implemented!"
        )
```

`adjust_request()` 把工具 schema 转成结构化输出约束，且**同时处理 Chat 与 Responses 两种请求**：

```python
        json_schema_from_tool = get_json_schema_from_tools(
            tool_choice=request.tool_choice,
            tools=request.tools,
            parallel_tool_calls=request.parallel_tool_calls,
        )
        if json_schema_from_tool is not None:
            if isinstance(request, ChatCompletionRequest):
                request.structured_outputs = StructuredOutputsParams(
                    json=json_schema_from_tool
                )
                request.response_format = None
            if isinstance(request, ResponsesRequest):
                request.text = ResponseTextConfig(
                    format=ResponseFormatTextJSONSchemaConfig(
                        type="json_schema",
                        name="tool_calling_response",
                        schema=json_schema_from_tool,
                        strict=True,
                    )
                )
```

另有 `ToolParserManager`（eager / lazy 注册表、`register_lazy_module`、`import_tool_parser` 插件加载）与 `get_structural_tag()`（`strict_level: ToolStrictLevel` 参数）。

**官方 docs 列出的 parser 清单**（S35，按页面顺序）：`llama3_json`、`llama4_pythonic`、`hf`、`beam`、`hermes`、`mistral`、`granite4`、`granite_toolcall_parser`、`granite` / `granite-20b-fc`、`internlm`、`jamba`、`xlam`、`deepseek_v3`、`deepseek_v31`、`openai`、`kimi_k2`、`hunyuan_a13b`、`cohere_command3` / `cohere_command4`、`longcat`、`glm45`、`glm47`、`functiongemma`、`qwen3_xml`、`mimo`、`step3p5`、`olmo3`、`gigachat3`、`apertus`、`muse` / `musespark1x` / `muse_glimmer`、`zaya` / `zaya_xml`、`ripple`、`pythonic`。

→ **三十余个 parser 对应不同模型的原生输出格式**（JSON / XML / Pythonic / 各家 markup）。这从实现层面证明：所谓「function calling 标准」在模型侧根本不统一，统一只发生在「对外暴露的 OpenAI-compatible 请求/响应形状」这一层，靠 parser 把各异的模型输出翻译回来。

### 2.6 输出层：`finish_reason` 与流式（`FACT/A-`）

`vllm/entrypoints/serve/utils/tool_calls_utils.py`（**不在** protocol.py，本轮定位修正）：

```python
def resolve_finish_reason(
    engine_finish_reason: str | None,
    request: ChatCompletionRequest | None,
    tool_calls_made: bool,
) -> str:
    """Map the engine finish reason to the OpenAI chat ``finish_reason``.

    ``tool_calls`` is reported only when the choice actually carries tool
    calls, the engine stopped on its own (a ``length`` cut stays visible so
    clients can tell a truncated call from a complete one) and the caller did
    not force a single named tool, for which OpenAI reports ``stop``.
    """
    finish_reason = engine_finish_reason or "stop"
    forced_named_tool = request is not None and isinstance(
        request.tool_choice, ChatCompletionNamedToolChoiceParam
    )
    if tool_calls_made and finish_reason == "stop" and not forced_named_tool:
        return "tool_calls"
    return finish_reason
```

→ 三条对齐 OpenAI 的细节：确实产出了 tool call 才报 `tool_calls`；`length` 截断保持可见、不伪装成完整调用；forced named tool 报 `stop`。这也是 C1 收口所需的行为级证据。

---

## 3. 「企业级推理服务商」的 OpenAI-compatible 形态（`FACT/A`）

### 3.1 兼容声明（逐字，`openai_compatible_server` 子页）

```text
Our Chat API is compatible with OpenAI's Chat Completions API; you can use the official OpenAI Python client to interact with it.
```
```text
Our Responses API is compatible with OpenAI's Responses API; you can use the official OpenAI Python client to interact with it.
```
```text
Our Completions API is compatible with OpenAI's Completions API; you can use the official OpenAI Python client to interact with it.
```

总览页另有：`vLLM provides an HTTP server that is compatible with many interfaces!`、`We currently support the following OpenAI APIs:`。

**注意文档路径已重构**：本轮最初抓 `.../serving/openai_compatible_server/` 得到的是总览页；逐字兼容句、`Extra Parameters`、`--api-key` 警告均在 `docs.vllm.ai/en/latest/serving/online_serving/openai_compatible_server/` 子页。上一轮记录的旧路径需按此更新。

### 3.2 端点清单（逐字，`Supported APIs`）

OpenAI APIs：`/v1/completions`、`/v1/chat/completions`、`/v1/chat/completions/batch`、`/v1/responses` + `/v1/responses/{response_id}` + `/v1/responses/{response_id}/cancel`、`/v1/decisions`、`/v1/embeddings`、`/v1/audio/transcriptions`、`/v1/audio/translations`。

明确的不支持 / 忽略项（逐字）：

```text
*Note: `suffix` parameter is not supported.*
*Note: `user` parameter is ignored.*
```

**`/v1/messages` 不属于 OpenAI APIs 清单**，它在 `## Anthropic APIs` 下：

```text
- Anthropic messages API (`/v1/messages`, `/v1/messages/count_tokens`)
```

引用时不应混写成「vLLM 把 Anthropic 接口也做成 OpenAI-compatible」。

`/invocations` 出现在 `### SageMaker APIs`：

```text
- `/invocations` - SageMaker-compatible endpoint (routes to the same inference functions as `/v1` endpoints)
```

### 3.3 非 OpenAI 参数（`FACT/A`，逐字）

```text
vLLM supports a set of parameters that are not part of the OpenAI API. In order to use them, you can pass them as extra parameters in the OpenAI client. Or directly merge them into the JSON payload if you are using HTTP call directly.
```
```text
Tip

vLLM supports some parameters that are not supported by OpenAI, `top_k` for example. You can pass these parameters to vLLM using the OpenAI client in the `extra_body` parameter of your requests, i.e. `extra_body={"top_k": 50}` for `top_k`.
```
```text
In addition to the OpenAI request fields, the Responses API forwards vLLM sampling parameters such as `top_k`, `min_p`, `repetition_penalty`, `seed`, `stop`, and `ignore_eos` to the engine.
```
```text
The `X-Request-Id` HTTP request header can be enabled with `--enable-request-id-headers`.
```
```text
The Completions, Chat Completions, and Responses APIs also support the `X-Vllm-Priority` request header. Its value must be an integer and overrides the `priority` value in the JSON request body. Non-zero priorities require the server to use priority scheduling.
```

→ 官方自己划出了「**不属于 OpenAI API 的参数**」这一层，与第 1 节 L1/L3 的判断一致。

### 3.4 认证边界（`FACT/A`，完整警告逐字）

```text
API key authentication does not protect every endpoint

The `--api-key` option (or `VLLM_API_KEY` environment variable) only authenticates requests to endpoints under the `/v1`, `/v2`, `/inference`, and `/cohere` path prefixes. Other endpoints on the same HTTP server are **not** authenticated — most notably `/invocations`, which exposes the same inference capabilities as the `/v1` endpoints. Do not rely on `--api-key` alone to secure vLLM. See API Key Authentication Limitations for the full list of protected and unprotected endpoints and recommended hardening, such as deploying behind a reverse proxy.
```

→ 这是企业级部署最关键的一条：`--api-key` **不是**全端点边界，`/invocations` 暴露等价推理能力且不受认证。

---

## 4. 执行边界：X9 更正（`FACT/A-`）

### 4.1 服务端确实会作为 MCP client 执行工具

`vllm/entrypoints/mcp/tool_server.py` 逐字：

```python
async def list_server_and_tools(server_url: str):
    from mcp import ClientSession
    from mcp.client.sse import sse_client

    async with (
        sse_client(url=server_url) as streams,
        ClientSession(*streams) as session,
    ):
        initialize_response = await session.initialize()
        list_tools_response = await session.list_tools()
        return initialize_response, list_tools_response
```

```python
class MCPToolServer(ToolServer):
    async def add_tool_server(self, server_url: str):
        tool_urls = server_url.split(",")
        ...
        for url in tool_urls:
            url = f"http://{url}/sse"
            initialize_response, list_tools_response = await list_server_and_tools(url)
            list_tools_response = post_process_tools_description(list_tools_response)
            tool_from_mcp = ToolNamespaceConfig(
                name=initialize_response.server_info.name,
                description=initialize_response.instructions,
                tools=[
                    ToolDescription.new(
                        name=tool.name,
                        description=tool.description,
                        parameters=tool.input_schema,
                    )
                    for tool in list_tools_response.tools
                ],
            )
            ...
    @asynccontextmanager
    async def new_session(self, tool_name, session_id, headers=None):
        from mcp import ClientSession
        from mcp.client.sse import sse_client
        url = self.urls.get(tool_name)
        ...
        async with (
            sse_client(url=url, headers=request_headers) as streams,
            ClientSession(*streams) as session,
        ):
            await session.initialize()
            yield session
```

```python
async def init_tool_server(args: "Namespace") -> ToolServer | None:
    tool_server = getattr(args, "tool_server", None)
    if tool_server == "demo":
        demo_server = DemoToolServer()
        await demo_server.init_and_validate()
        return demo_server
    if tool_server:
        mcp_server = MCPToolServer()
        await mcp_server.add_tool_server(tool_server)
        return mcp_server
    return None
```

`post_process_tools_description()` 还会把 MCP 的 JSON Schema 转成 Harmony 变体（`trim_schema`：去 `title`、去 `default: null`、`anyOf` 压成 `type` 数组），并按 `meta["include_in_prompt"]` 过滤工具。

测试 `tests/entrypoints/openai/responses/test_mcp_tools.py` 逐字：

```python
MODEL_NAME = "openai/gpt-oss-20b"

_BASE_SERVER_ARGS = [
    "--enforce-eager",
    "--tool-server",
    "demo",
    "--max_model_len",
    "5000",
]
```
```python
    tool: dict = {
        "type": "mcp",
        "server_label": "code_interpreter",
        "server_url": "http://localhost:8888",
    }
```
```python
            expected_tool_type="mcp_call",
```
并断言 `tool_call_found` / `tool_response_found`（`author.role == "tool"`）、`response.status == "completed"`。测试名 `test_mcp_tool_calling_streaming_types` 还检查事件栈含 `"mcp_call"`。

### 4.2 一条需要克制表述的交叉观察（`UNKNOWN`）

vLLM 该路径使用 `session.initialize()` 与 `mcp.client.sse`；而原调研已核实 MCP **2026-07-28** 移除了 `initialize` 握手、并将 HTTP+SSE 传输列入 Deprecated（见 [原报告 3.1](agent-standards-landscape.md)）。两者形态不一致。

但本轮**未**核实 vLLM 所依赖的 MCP SDK 版本、是否同时支持新版 stateless 传输、以及 `--tool-server` 路径是否仅面向特定模型（测试固定 `openai/gpt-oss-20b`）。因此：

> **只能写「形态差异已观察到」**。不得写成「vLLM 仅支持旧版 MCP」「vLLM 不符合 MCP 规范」或「vLLM 实现了 2026-07-28」。所依赖 MCP SDK 版本、多版本兼容策略、`type: "mcp"` 与 OpenAI Responses remote MCP 的字段级一致性 → 全部 `UNKNOWN`。

### 4.3 分层结论（`FACT/A-` + `DESIGN` 表述建议）

| 路径 | 工具定义来源 | 谁产出调用 | 谁执行工具 | 证据 |
|---|---|---|---|---|
| Chat Completions / 普通 Responses `type: "function"` | 请求体 `tools` | 模型（经 parser 翻译） | **caller / 应用** | S43、S41 |
| Responses `type: "mcp"` + `--tool-server`（含 `demo`） | 外部 MCP server 的 `list_tools()`，经 `trim_schema` 转 Harmony | 模型（Harmony 格式） | **vLLM 服务端作为 MCP client** | S42、S44 |

→ 原报告第 5 节的「共同底座：模型只产调用、应用执行并回传结果」对**第一条路径**成立，对**第二条路径**不成立。这是本轮唯一新增的事实性更正（X9），不改动原报告正文。

---

## 5. C1 / C4 逐条收口

### C1 · Chat Completions 工具调用字段级契约 → **实现侧已收口，规范原文仍 UNKNOWN**

| 缺口（第二轮） | 第三轮结局 | 证据 |
|---|---|---|
| 请求字段 `tools` / `tool_choice` / `parallel_tool_calls` 的形状与默认值 | **已核实** `FACT/A-` | S38 |
| 未传 `tool_choice` 但传 `tools` 的行为 | **已核实**：`model_validator` 显式改为 `"auto"`；空 `tools: []` 按 OpenAI 语义回落 `"none"` | S38 |
| `tool_choice` 取值、named tool 形状与校验错误 | **已核实**，含 8 条 `VLLMValidationError` 与 correct usage 提示 | S38 |
| 响应 `tool_calls` / `function` 对象形状 | **已核实** `FACT/A-`：`FunctionCall.id` 为 `exclude=True`，注释明写为维持 OpenAI API compatibility | S39 |
| `finish_reason: "tool_calls"` 的触发条件 | **已核实**：`resolve_finish_reason` docstring + 三条判定 | S40 |
| 流式 delta 对象 | **已核实**：`DeltaToolCall` / `DeltaFunctionCall` / `DeltaMessage` | S39 |
| `parallel_tool_calls` 精确语义 | **已核实**：官方 docs 逐字「`false` → 0 或 1 个；`true` 默认允许多个但不保证」+ 源码 `maybe_filter_parallel_tool_calls` | S36 / S40 |
| **OpenAI `openai-openapi` raw 中 `tools[]` / `parallel_tool_calls` 的逐字 docstring** | **仍 `UNKNOWN`**（该仓库 raw 此前三次 fetch failed，本轮未重试） | — |

> ⚠️ **不可替换**：vLLM 源码是「一家实现如何对齐」，不是「OpenAI 规范原文」。C1 的剩余缺口必须继续标 `UNKNOWN`，不得因为本轮补齐实现侧就写成「字段级契约已由规范确认」。

### C4 · 跨厂商 OpenAI-compatible 兼容矩阵 → **仍 UNKNOWN，边界精确化**

可确证的三层（`FACT/A`）：

1. **各家自述兼容**：vLLM 的三条 "Our ... API is compatible with ..." 逐字句（S36）；第二轮已登记的 Ollama、Together、Groq 自述（S25）。
2. **各家自家状态表 / 已知不兼容项**：vLLM 端点清单与 `suffix` not supported、`user` ignored；Together 的 "Endpoint compatibility matrix" 与 "Known incompatibilities"。**这些是单厂商自检表，不是跨厂商矩阵**。
3. **跨厂商规范的载体确实存在**：Open Responses 的 `https://www.openresponses.org/compliance` —— 页面标题 `Integration Tests` / `## Acceptance Tests`，逐字说明 `Test any API endpoint for Open Responses specification compliance. Configure your connection details and run the test suite to validate responses against the OpenAPI schema.`，配置项为 Base URL / Model / API Key / Auth Header Name / Use Bearer prefix / Run Browser Tests。测试共 **17 项**：Browser Runnable 10 项（含 `### Tool Calling` — `Define a function tool and verify function_call output`）、CLI Only 7 项（WebSocket 系列）。

仍 `UNKNOWN`：

- 跨厂商**正式**兼容矩阵 / conformance certification / 认证名单 → 未发现（沿用第二轮结论）。
- Open Responses compliance 页面**没有** provider / implementation 清单、**没有**已发布测试结果、**没有** certified 标识；它是自助测试器，不是认证。
- **vLLM 是否跑过 `bin/compliance-test.ts` 或该 `/compliance` 套件 → `UNKNOWN`**；本轮在 vLLM 官方仓库与 docs 中未发现引用。
- vLLM `latest` docs 与 `main` 分支源码对应的**数字版本号** → 官方页面未标注 → `UNKNOWN`；因此本报告所有源码结论引用时须固定 commit / tag。

---

## 6. 已知限制与对 apiarist 的适用性（代理建议 `DESIGN`，不改动既有 ADR）

### 6.1 官方明示的限制（`FACT/A`，逐字摘录）

```text
Mistral 7B struggles to generate parallel tool calls correctly.
```
```text
Parallel tool calls are not supported for Llama 3, but it is supported in Llama 4 models.
```
```text
The model can generate parameters in an incorrect format, such as generating an array serialized as string instead of an array.
```
```text
Other tool calling formats like the built-in python tool calling or custom tool calling are not supported.
```
```text
The model must not generate both text and tool calls in the same generation.
```
```text
Response templates currently provide parsing, not format-specific constrained decoding. The parser therefore rejects requests for strict tools, required or named tool choice, or `parallel_tool_calls=false`.
```
```text
You are guaranteed a validly-parsable function call - not a high-quality one.
```
```text
When streaming, each tool call is emitted whole once its region parses. ... a call that does not parse is dropped.
```
另：`hf` parser 需 checkpoint 自带 `response_template`，`cohere_command3/4` 需额外安装 `cohere_melody`，`beam` 需 `xgrammar` backend。

### 6.2 代理建议（`DESIGN`）

1. **「OpenAI-compatible」不能当能力契约用**。vLLM 官方逐字承认 `suffix` 不支持、`user` 忽略、`parallel_tool_calls=true` 不保证多个调用、部分 parser 直接拒绝 `strict` / `required` / named / `parallel_tool_calls=false`。若 apiarist 未来做 provider 适配，应有**显式能力探测 + 回归用例**，而不是按「兼容」二字假设字段全覆盖。
2. **把 L1/L3 写进部署清单，不写进请求构造层**。`--tool-call-parser`、`--chat-template`、`--tool-strict-level`、`--tool-server`、`VLLM_ENFORCE_STRICT_TOOL_CALLING` 都是服务端配置；同一份请求体在不同配置下结果不同。客户端代码无法单靠请求字段保证行为。
3. **工具执行边界要在 apiarist 侧显式建模**。若启用 `--tool-server` / `type: "mcp"`，执行点从应用侧下沉到推理服务端（X9）。这与 [evidence.md](evidence.md) 已登记的 ACP「Permission requests are advisory」、ADR 0004「平台侧强制、不依赖模型自觉」形成新的边界问题：**平台侧的强制点是否覆盖推理服务端发起的工具调用**，需用户裁定。
4. **`--api-key` 不是安全边界**。官方逐字警告 `/invocations` 不受认证且暴露等价推理能力。若做企业私有部署，须按官方建议置于反向代理之后，并由 apiarist 侧自行定义隔离边界。
5. **引用上游源码要固定版本**。本报告源码证据来自 `main` 分支 raw（`A-`）；前两轮已吃过一次「`LATEST` 常量 ≠ 协议版本」的亏（X3），此处同理：不得据 `main` 快照反推任何已发布版本行为。
6. **MCP 版本形态差异只登记、不下结论**（4.2 节）。vLLM 的 `initialize()` + SSE 与 MCP 2026-07-28 的无状态化方向不一致，但缺 SDK 版本与兼容策略证据，保持 `UNKNOWN`。

### 6.3 仍 `UNKNOWN`（本轮未解决，含承接前两轮的剩余项）

| 主题 | 剩余缺口 |
|---|---|
| vLLM | `latest` docs / `main` 源码对应的数字版本号；所依赖 MCP SDK 版本与多版本兼容策略；是否跑过 Open Responses compliance suite |
| C1 | OpenAI `openai-openapi` raw 中 `tools[]` / `parallel_tool_calls` 逐字 docstring |
| C4 | 跨厂商正式兼容矩阵 / conformance certification；Open Responses compliance 的 provider 名单与已发布结果 |
| 承接第二轮 | MCP DPoP 全生态；Server Cards identifier 与阶段冲突；Registry 两版 schema 何者生效；AAIF 一致性认证（只能写「官方未提及」）；AG-UI 唯一 maintainer；GB/Z 185 全文条款；goose 1.58.0 来源；Open Responses 成熟度标签与正式贡献组织名单；调度生态是否绝无 scheduling 扩展；同一条定时规则跨平台导入导出 |
| 时效 | 2026-11-09 之后的任何版本更新 |

### 6.4 属 `OPEN` / `USER` 裁定，本轮不解决

1. 是否把 X1–X9 回填 [原报告](agent-standards-landscape.md) 正文，以及是否把 C1 / C4 新进展回填 [追查报告](agent-standards-unknown-followup.md) 第 3.3 节。
2. 是否把本报告的新证据登记进 [evidence.md](evidence.md) / [upstream.md](upstream.md)，或补强 ADR 0004 的证据链。
3. 是否把三份报告登记进 README 能力线 / 目录树。
4. 是否把 vLLM 作为企业级私有部署模型服务商纳入 apiarist 未来 provider 适配设计；若纳入，工具执行边界是否包含「推理服务端发起的工具调用」。
5. 沿用第二轮：apiarist 若实现 MCP 选 `2026-07-28` 还是兼容 `2025-11-25`；是否提供定时任务 / 调度能力，以及是否触碰 README「明确不做：任务/步骤状态库」与 ADR 0002「不与 ACP 并行的领域协议」。

---

## 7. 本轮新增一手来源（S35–S45）

| # | 来源 | 用于 | 等级 |
|---|---|---|---|
| S35 | `docs.vllm.ai/en/latest/features/tool_calling/`（启用 flags、named/required/auto、strict mode、`--tool-strict-level`、parser 清单、Known issues） | 2.1 / 2.4 / 2.5 / 6.1 | `A` |
| S36 | `docs.vllm.ai/en/latest/serving/online_serving/openai_compatible_server/`（兼容声明、Supported APIs、Extra Parameters / Headers、`--api-key` 警告） | 3.1 / 3.2 / 3.3 / 3.4 / C4 | `A` |
| S37 | `docs.vllm.ai/en/latest/serving/online_serving/`（OpenAI APIs / Anthropic APIs / SageMaker APIs 总览、`parallel_tool_calls` 说明） | 2.2 / 3.2 | `A` |
| S38 | `github.com/vllm-project/vllm` raw `vllm/entrypoints/openai/chat_completion/protocol.py`（`ChatCompletionRequest` 字段、`check_tool_usage`、`check_structured_outputs_count`、`ChatCompletionNamedToolChoiceParam`、`ChatCompletionToolsParam`） | 2.2 / C1 | `A-` |
| S39 | 同仓库 `vllm/entrypoints/generate/base/protocol.py`（`FunctionDefinition`、`FunctionCall`、`ToolCall`、`Delta*`、`ExtractedToolCallInformation`、`DeltaMessage`） | 2.2 / 2.6 / C1 | `A-` |
| S40 | 同仓库 `vllm/entrypoints/serve/utils/tool_calls_utils.py`（`resolve_finish_reason`、`maybe_filter_parallel_tool_calls`） | 2.2 / 2.6 / C1 | `A-` |
| S41 | 同仓库 `vllm/tool_parsers/abstract_tool_parser.py`（`ToolParser`、`adjust_request`、`get_structural_tag`、`ToolParserManager`） | 2.5 | `A-` |
| S42 | 同仓库 `vllm/entrypoints/mcp/tool_server.py`（`list_server_and_tools`、`MCPToolServer`、`trim_schema`、`init_tool_server`、`DemoToolServer`） | 4.1 / X9 | `A-` |
| S43 | 同仓库 `examples/tool_calling/openai_responses_client_with_tools.py` | 2.3 / 4.3 | `A-` |
| S44 | 同仓库 `tests/entrypoints/openai/responses/test_mcp_tools.py`（`MODEL_NAME`、`_BASE_SERVER_ARGS`、`type: "mcp"`、`expected_tool_type="mcp_call"`） | 4.1 / X9 | `A-` |
| S45 | `www.openresponses.org/compliance`（Integration Tests / Acceptance Tests，17 项，含 Tool Calling） | C4 | `A` |

> `B` 级线索（**不作结论**）：第三方 vLLM 性能评测、中文博客对「OpenAI-compatible」的转述、各类「MCP 与 function calling 区别」综述。原报告第 6.5 节与第二轮第 7 节的排除规则同样适用于本轮。
> **版本口径**：S35–S37 为 `latest` 通道、S38–S44 为 `main` 分支 raw，均未标注 vLLM 数字版本号；具体对应版本 `UNKNOWN`，引用须固定 commit / tag。

---

## 8. 关联与待裁定

[原调研报告](agent-standards-landscape.md) · [UNKNOWN 追查与更正](agent-standards-unknown-followup.md) · [README](../../README.md) · [evidence.md](evidence.md) · [upstream.md](upstream.md) · [ADR 0002](../decisions/0002-host-and-protocol.md) · [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md)
