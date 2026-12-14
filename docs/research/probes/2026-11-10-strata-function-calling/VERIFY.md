# 工具调用契约档位（Qwen3.8-Flash-Next / Strata）· 端到端验证

日期：2026-11-10 · 结果：**全部通过** · 断言 25/25

## 方法

`scripts/verify-tool-profile.mjs`：Node 标准库起 mock 服务（`/props` 复刻 Strata 自述、
`/v1/chat/completions` 按剧本返回 SSE），以独立 `APIARIST_DATA_DIR` + `APIARIST_CONFIG` 启动真实内核，
通过 loopback WS / JSON-RPC 发 prompt，抓取每次模型请求的**完整请求体**逐条断言。

- mock 服务：http://127.0.0.1:61901/v1（/props 可切 strata / missing）

四个场景：`auto`（探测 `/props` → qwen3_strata）、`generic`（配置显式指定通用档）、
`props-missing`（`/props` 404 → 安静降级）、`multi-endpoint`（同一内核挂两个端点，档位互不污染）。

## 断言结果

| # | 断言 | 结果 | 观察 |
|---|---|---|---|
| 1 | A1 自动探测命中 qwen3_strata 档 | PASS | 端点 main 工具调用档位：qwen3_strata（自动探测） |
| 2 | A2 默认注入 reasoning_effort=low（避开 xhigh 吃光预算） | PASS | "low" |
| 3 | A3 max_tokens 提升到 ≥2048 | PASS | 2048 |
| 4 | A4 /effort off 被归一化为 low（模板白名单外的值不会发出） | PASS | ["low"] |
| 5 | A5 历史 assistant 回灌 reasoning_content（preserve_thinking） | PASS | "需要同时看目录和环境变量名，可以一次发两个调用。" |
| 6 | A6 并行工具结果各带工具名标签（模板会合并 <tool_response>） | PASS | ["[工具 list_dir 的结果]\nD:\\codes\\apiarist\\tmp\\veri","[工具 list_env 的结果]\n环境变量名（共 217 个，值需 get_e"] |
| 7 | A7 finish_reason=length 报出 max_tokens 而非静默 end_turn | PASS | "max_tokens" |
| 8 | B1 显式 generic 跳过自动探测 | PASS | 端点 main 工具调用档位：generic（配置显式指定） |
| 9 | B2 未设置 effort 时不发送该字段 | PASS |  |
| 10 | B3 max_tokens 保持默认 1024 | PASS | 1024 |
| 11 | B4 /effort off 原样透传（通用档不做归一化） | PASS | ["off"] |
| 12 | B5 历史 assistant 不带 reasoning_content | PASS | null |
| 13 | B6 工具结果不加标签（保持原文） | PASS | ["D:\\codes\\apiarist\\tmp\\verify-profile-2026-11","环境变量名（共 217 个，值需 get_env 授权读取）：\nACC_PROD"] |
| 14 | C1 /props 404 时降级为 Generic 且不中断对话 | PASS | {"stop":"max_tokens"} |
| 15 | D1 CRLF 分隔 + id/name/arguments 分片被正确累积并执行工具 | PASS | D:\codes\apiarist\tmp\verify-profile-2026-11-10T15-36-39-688Z\auto\data\workspaces\cf9bcd84-157c-4fde-a769-7fb3971439fc： （空目 |
| 16 | D2 arguments 为对象时自动转成 JSON 字符串，不静默丢参 | PASS | 环境变量名（共 217 个，值需 get_env 授权读取）： ACC_PRODUCT_CONFIG ACC_PRODUCT_CONFIG_PATH ACC_PRODUCT_CONFIG_V2 ACC_PRODUCT_CONFIG_V3 A |
| 17 | E1 自动探测端点走 qwen3_strata 档 | PASS | {"effort":"low","max":2048} |
| 18 | E2 同一内核内显式 generic 的端点不受影响 | PASS | {"max":1024} |
| 19 | E3 两个端点各自按自己的档位回灌 reasoning_content | PASS | {"main":"需要同时看目录和环境变量名，可以一次发两个调用。","plain":null} |
| 20 | E4 两个端点的工具结果标签策略互不干扰 | PASS | plain 端点工具结果应保持原文 |
| 21 | F1 qwen3_strata 档回报档位名 | PASS | "qwen3_strata" |
| 22 | F2 qwen3_strata 档把 /effort off 归一化为 low 并如实回报 | PASS | {"req":"off","eff":"low"} |
| 23 | F3 归一化时给出提示文案（界面不能假装 off 已生效） | PASS | "该端点模板不接受 off，实际按 low 生效" |
| 24 | F4 generic 档回报档位名且不归一化 | PASS | {"p":"generic","req":"off","eff":"off"} |
| 25 | F5 回报的 max_tokens 反映档位下限 | PASS | {"qwen3":2048,"generic":1024} |

## 内核启动日志（摘）

```
端点 main 已加载: http://127.0.0.1:61901/v1（默认=true）
端点 main 工具调用档位：qwen3_strata（自动探测）
端点 main 工具调用档位：generic（配置显式指定）
端点 main 已加载: http://127.0.0.1:61901/v1（默认=true）
端点 main 已加载: http://127.0.0.1:61901/v1（默认=true）
端点 main 工具调用档位：generic（标准 OpenAI 兼容）
端点 main 已加载: http://127.0.0.1:61901/v1（默认=true）
端点 plain 工具调用档位：generic（配置显式指定）
端点 plain 已加载: http://127.0.0.1:61901/v1（默认=false）
端点 main 工具调用档位：qwen3_strata（自动探测）
```

## 边界

- 本脚本用 **mock 服务复刻** Strata 的请求/响应契约；真实内网服务的流式 `tool_calls` 分片形态
  因共享部署 4 slots 满载、多次请求排队未准入，**尚未实机取证**（见 PROBE-QUICK.md / PROBE.md）。
- 结论覆盖「apiarist 发出的请求体是否符合该部署的模板约束」与「通用档零回归」，
  不覆盖「真实模型能否稳定产出符合预期的调用」。
