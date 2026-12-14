# apiarist MCP client 端到端验证（2026-11-10）

断言：**28/28 通过**

## 环境

- mock 模型服务：http://127.0.0.1:50134/v1
- 内核端口：50135
- 内核：D:\codes\apiarist\target\debug\apiarist.exe
- mock MCP server：D:\codes\apiarist\scripts\fixtures\mcp-mock-server.mjs（modern / legacy 两种时代）
- 配置：`tmp/verify-mcp-2026-11-10T15-36-33-964Z/apiarist.toml`（protocol_version = auto）

## 断言明细

| # | 断言 | 结果 | 细节 |
|---|---|---|---|
| 1 | 内核启动并加载 2 个 MCP server | PASS | ["probe","legacy"] |
| 2 | modern server 走 server/discover（era=modern, 2026-07-28） | PASS | status=ready era=modern version=2026-07-28 |
| 3 | legacy server 回退 initialize（era=legacy, 2025-11-25） | PASS | status=ready era=legacy version=2025-11-25 |
| 4 | schema 排除 + 名称冲突：probe 只放行 2 个工具 | PASS | 工具 2 个，排除 3 个：danger：inputSchema 含不支持的关键字 `$ref`（V1 不解引用 $ref / 不支持组合关键字） \| nested：inputSchema 含不支持的关键字 `anyOf`（V1 不解引用 $ref / 不支持组合关键字） \| probe__echo：与内建工具或已注册工具同名，硬排除 |
| 5 | 排除原因含网络 $ref / 组合关键字 / 同名三类 | PASS |  |
| 6 | 白名单生效：legacy 只放行 echo / sum | PASS | 工具 2 个 |
| 7 | MCP 工具前缀化注入请求体 | PASS | 共 10 个工具：read_file, write_file, list_dir, run_script, get_env, list_env, probe__echo, probe__sum, legacy__echo, legacy__sum |
| 8 | 被排除的工具不进请求体 | PASS |  |
| 9 | 用户拒绝时不执行外部工具 | PASS | 用户拒绝了此操作（调用 MCP 工具 probe__echo）。请改用会话工作目录内的方式完成任务，或向用户说明为何需要该权限。 |
| 10 | 授权详情展示 server id + 工具名 + 完整参数 JSON | PASS | MCP server：probe 工具：echo 完整参数： {   "text": "SHOULD_NOT_RUN" } |
| 11 | allow_once 调用成功且结果回灌 | PASS | MCP_ECHO:HELLO_MCP |
| 12 | allow_once 不记忆：同一工具再次调用仍需询问 | PASS |  |
| 13 | allow_session 批准后本会话免问 | PASS | MCP_ECHO:SESSION_ONE |
| 14 | allow_session 记住该工具：后续调用不再询问 | PASS | MCP_ECHO:SESSION_TWO |
| 15 | 授权不按整个 server 记忆：换工具仍要询问（M4） | PASS | MCP_SUM:7 structuredContent：{"result":7} |
| 16 | structuredContent 以 JSON 文本追加 | PASS | MCP_SUM:7 structuredContent：{"result":7} |
| 17 | isError=true 转成执行错误并交给模型自纠正 | PASS | MCP 工具返回执行错误： MOCK_ERROR：这是工具执行错误 |
| 18 | legacy server 的 tools/call 实机跑通（resultType 缺省按 complete） | PASS | MCP_ECHO:LEGACY_OK |
| 19 | tools/call 超时按错误收尾（不挂起工具循环） | PASS | MCP 工具 probe__echo 调用超时（2s），已取消请求；可调大 timeout_secs |
| 20 | reload 重算 pin：新增工具被放行且状态标 changed | PASS | status=changed 工具 3 个 |
| 21 | 工具定义变化撤销该 server 的全部 MCP 授权 | PASS | 授权请求 1 次 |
| 22 | enable(false) 停用 server 并撤下其工具 | PASS | mcpToolCount=3 |
| 23 | enable(true) 重新连接并恢复工具 | PASS | mcpToolCount=5 |
| 24 | /mcp 内置命令列出 server 与工具 | PASS | MCP server（2 个）： - probe [changed] era=modern version=2026-07-28 工具 3 个（有排除项） - legacy [ready] era=legacy version=2025-11-25 工具 2 个（有排除项）  当前可用 MCP 工具（5 个）： pro |
| 25 | 无 MCP 配置时请求体零回归（通用档仍为 6 个内建工具） | PASS | 工具 6 个 |
| 26 | 内核停机后所有 MCP 子进程均已回收 | PASS | 曾启动 4 个，残留 0 个（） |
| 27 | 停机清理 endpoint.json | PASS |  |
| 28 | 工具调用契约档位回归（verify-tool-profile.mjs） | PASS | PASS  F5 回报的 max_tokens 反映档位下限 —— {"qwen3":2048,"generic":1024} /  / 断言 25/25 通过；证据已写入 D:\codes\apiarist\docs\research\probes\2026-11-10-strata-function-calling\VERIFY.md |

## 边界（如实登记）

- 本轮验证的是**协议与内核行为**：mock 模型服务、Node 写的 stdio mock MCP server。
- **不是隔离强度**：MCP server 是独立进程，获批后可绕过 `gate_fs` / 工作目录门控；ADR 0006 纪律偏离条款原样适用。
- 真实第三方 MCP server、真实模型 function calling、Windows 中文路径 UTF-8 stdio、Job Object 继承行为、`outputSchema` 严格校验、MRTR / elicitation 均未实测。

## 内核日志（摘录）

```
已读取配置文件: D:\codes\apiarist\tmp\verify-mcp-2026-11-10T15-36-33-964Z\apiarist.toml
MCP server 配置：2 个（见 ADR 0010）
[mcp-mock:modern] 已启动
MCP server probe 已连接：era=modern, version=2026-07-28, 放行 2 个工具（排除 3 个）
[mcp-mock:legacy] 已启动
MCP server legacy 已连接：era=legacy, version=2025-11-25, 放行 2 个工具（排除 3 个）
apiarist-core 已启动： ws://127.0.0.1:50135/ws
[mcp-mock:modern] 已启动
MCP server probe 已连接：era=modern, version=2026-07-28, 放行 3 个工具（排除 3 个）
[mcp-mock:legacy] 已启动
MCP server legacy 已连接：era=legacy, version=2025-11-25, 放行 2 个工具（排除 4 个）
已读取配置文件: D:\codes\apiarist\tmp\verify-mcp-2026-11-10T15-36-33-964Z\apiarist-no-mcp.toml
apiarist-core 已启动： ws://127.0.0.1:61892/ws
MCP server probe 子进程已回收
MCP server legacy 子进程已回收
```
