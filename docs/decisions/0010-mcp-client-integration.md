# ADR 0010：MCP 作为内核可选工具来源（用户裁定 2026-11-10）

**状态**：`USER` 裁定 2026-11-10。依据 [MCP 接入研究](../research/mcp-integration.md)（2026-11-10，第 7 节 M1–M8）与[标准体系收敛闭合](../research/agent-standards-closure.md) 的遗留项 F4 / T4。用户指令：「按照建议进行处理吧」＝**逐条采纳该报告第 1 节结论与第 7 节建议值**。

本 ADR 只记录**裁定**，实现与实测结果见 [P1 验证记录](../research/probes/2026-11-10-mcp/RESULT.md)。代理建议在本文件之前不得当作裁定引用（[README 状态纪律](../../README.md)）。

---

## 1. 范围

只做「apiarist 常驻内核作为 **MCP client**，把外部 MCP server 的工具接进现有工具循环」。对齐 [ADR 0002](0002-host-and-protocol.md)「MCP 仅作为内核可选的工具接入方式」与 [blueprint T-02](../blueprint.md)。

不触碰：ACP 单通道、`messages` 表结构、`session/update` / `tool/update` 通知形状、CLI 与 GUI 共用同一通道的格局。管理端点沿用 `_apiarist/*` 命名空间，不构成「与 ACP 并行的领域协议」；配置在 `apiarist.toml`，结果仍进既有 `messages` 表（[README 明确不做](../../README.md)）。

## 2. 逐条裁定

| # | 裁定（`USER`，2026-11-10） | 落地含义 |
|---|---|---|
| **M1 = F4** | **dual-era**：默认 `protocol_version = "auto"`，优先 `2026-07-28`（`server/discover` 无状态），探测失败回退 `2025-11-25`（`initialize` 握手） | F4 由 `OPEN` 转为 `USER`；钉死 `auto` 为默认值；允许按 server 显式指定单版 |
| **M2** | 接受引入官方 SDK **`rmcp 3.9.0`**（方案 A），`default-features = false` + `client` + `transport-child-process` | 不自研 JSON-RPC 线格式；依赖按 workspace 统一定版；实机编译须通过 |
| **M3** | **V1 只做 stdio**；Streamable HTTP、OAuth、`subscriptions/listen` 留到 P2 | 配置里 `transport = "http"` 明确报错，不静默忽略 |
| **M4** | 授权默认 **每次询问**（`allow_once`）；`allow_session` **只按单个 `<server>__<tool>`** 记忆，**不按整个 server**；`deny` 沿用现有文案 | 新增 `Need::Mcp` / `Grant::Mcp`；授权详情展示 server id + 工具名 + 完整参数 JSON；工具定义变更即撤销该 server 的全部 MCP 授权 |
| **M5** | 工具定义 pin 自 v15 起落 `mcp_pins` 表（原「只放内存、不落库」于 2026-11-30 被用户统一状态库裁定推翻）；数据契约 ADR 仍 `OPEN` | `tools/list` 结果做名称 + schema 快照，跨内核重启保留；变化标 `changed`、`revoke_mcp` 后要求重新确认 |
| **M6** | **V1 不支持** MRTR / `input_required` / elicitation / Resources / Prompts；遇到给明确可诊断错误 | 不伪造 `inputResponses`；不扩展授权面板三态 |
| **M7** | **新增本 ADR**（不修订 ADR 0002），并登记进 README 能力线与目录 | ADR 0002 的宿主/协议边界保持原样 |
| **M8** | 同步补强证据链：研究报告第 7 节转为已裁定、`F4` 状态改写、本轮实测结果落 `probes/`、UNKNOWN 逐条按实测收敛 | 未在实机跑过的项继续保留 `UNKNOWN`，**不得**因「代码写了」而改写为能力 |

## 3. 技术边界（`DESIGN` 定型，非产品裁定）

- 接入点在 `tools` 层：`tools::definitions()` 保持纯函数零改动；`run_prompt` 追加 MCP 定义；`tools::execute` 的未知工具分支转 `McpRegistry`。
- 对外工具名 = `<配置的 name>__<server 工具名>`。**不用 `serverInfo.name` 消歧**（规范：`SHOULD NOT rely on them for security decisions`）。与内建 6 个工具或彼此同名 → 硬排除该工具并告警。
- `inputSchema` 归一化：含解析到网络 URI 的 `$ref` 直接排除该工具（规范 `MUST NOT` 自动解引用）；V1 只放行 `type: object` + 一层 `properties` / `required`，复杂组合关键字先保守排除并给可诊断原因。
- `annotations` 一律不参与信任 / 授权判定；`description` 原样透传但视为不可信文本。
- 结果文本化：`content[].text` 依序拼接；非文本内容降级为一行占位；`structuredContent` 追加 JSON 文本；`isError` → `ToolOutcome::err`；JSON-RPC error 附 code / message；超时默认 120s 可配，取消接现有 `cancel_rx`。
- 停机：`axum::serve` 之后显式 `registry.shutdown()`（关 stdin → 限时等待 → 强杀），再删 `endpoint.json`。进程意外退出 V1 标 `unavailable`，不自动重启。

## 4. 安全边界（如实登记，**必须随实现一并引用**）

1. MCP server 是**独立进程**，能力不受 `tools.rs` 的 `gate_fs` / `working_dir` 约束；与 `run_script` 一样，**获批后可读写工作目录之外、读环境变量、发起网络请求**。
2. 因此本轮验证的是**协议与内核行为**，**不是隔离强度**；[security.md](../security.md) 第 8 节「Job Object 非安全边界」、第 2 节残余风险条款原样适用。授权回答的是「这次要不要问」，不是「进程能做什么」。
3. [ADR 0006](0006-agent-tools-and-permission.md) 的**纪律偏离条款继承**：ADR 0004 资产治理（冷归档 / 写意图仲裁 / 软删除 / 结构化审计 / 配额）仍未实现，OS 级沙箱机制与档位仍 `OPEN`。不得把本轮成果读作「治理已完成」或「隔离已生效」。
   > **2026-11-29 更新**：资产治理已大部分落地（schema v13）：冷归档 / 软删除 / 回收区 / 审计 / 文件级写意图仲裁；配额与 lease 数值仍 `OPEN`。OS 级沙箱仍未实现。
4. 规范只给 `SHOULD` 级人工介入（`there SHOULD always be a human in the loop...`），安全强制点必须在宿主侧；`Authorization` 为 `OPTIONAL` 且 stdio `SHOULD NOT` 走该规范。
5. 端到端验证用的是 mock 模型服务与 Node 写的 stdio mock MCP server；**真实模型 function calling 兼容性、真实第三方 MCP server、Windows 中文路径 UTF-8 stdio、Job Object 继承行为**在实测前一律 `UNKNOWN`。

## 4A. 延迟披露增补（mcode 吸收 B1，登记 2026-12-10）

依据 [mcode 吸收规格](../design/mcode-absorption-spec.md) §5 B1（证据见
[minimax-mcode harness 调研](../research/minimax-mcode-harness-analysis.md)）。
本增补只扩展「工具定义如何进入请求」与「延迟工具如何被调用」，§2–§4 的裁定
（dual-era、rmcp、仅 stdio、按 `<server>__<tool>` 授权、pin 落库、安全边界）**全部原样有效**。

| # | 增补裁定 | 落地含义 |
|---|---|---|
| **L1** | **整池延迟阈值**：MCP 工具定义超过双阈值（数量 > 64 **或** schema 序列化体积 > 110 000 字符，约合 27.5k tokens 粗估）即整池延迟；任一阈值未超则维持全量内联（现状行为零变化） | 阈值是常量不做配置项；估算用字符数不用分词器（本地无分词依赖），粗估即可 |
| **L2** | **延迟形态**：内建工具恒内联；延迟期每请求只注入 ≤2k 字符的 server 分组目录（名称 + 描述，**部分列表绝不暗示工具缺失**），另加两个内建代理工具 `tool_search`（关键词检索延迟池，返回完整 schema）与 `mcp_invoke`（按 `<server>__<tool>` 执行延迟工具） | `tool_search` 用关键词打分（BM25 退化形态，零新依赖）；目录由 `McpRegistry` 生成，随窗口冻结 |
| **L3** | **安全语义不变**：`mcp_invoke` 走与内联 MCP 工具**同一套**授权门（`Need::Mcp` 按单个 `<server>__<tool>` 记忆）、同一 schema 校验、同一审计（参数只记 sha256）、同一超时/取消 | 不得为延迟路径新开授权旁路；`tool_search` 只读、免授权 |
| **L4** | **与 B2 窗口冻结联动**：目录与代理工具定义随 `ToolWindow` 冻结；延迟池内工具的增删改沿用既有「尾部系统注记 + 压缩后生效」通道 | 防止 MCP 抖动击穿前缀缓存吃掉 B1 收益 |
| **L5** | **pin / 撤销 / 停机语义不变**：延迟池只是展示形态变化，`tools/list` 指纹、`revoke_mcp`、shutdown 回收全部照旧 | 延迟期被撤销授权的工具经 `mcp_invoke` 调用时按既有「未知工具/未授权」路径显式报错 |

验收：延迟阈值判定、目录生成、关键词检索、`mcp_invoke` 授权与执行、冻结联动
进单测；真实 mock MCP server 端到端不在自动化范围（与 §5 既有口径一致），如实登记。

## 5. 验收口径

新增 `scripts/verify-mcp.mjs`：mock 模型服务 + 一个 Node 写的 stdio mock MCP server + 真实内核。断言覆盖发现与版本、白名单、名称冲突、schema 排除、`allow_once` / `allow_session` / `deny`、结果回灌、`isError`、超时与取消、停机无残留子进程、**通用档零回归**（复用 `verify-tool-profile.mjs`）。N/N 断言结果落 `docs/research/probes/2026-11-10-mcp/RESULT.md`。

## 6. 关联

[ADR 0002](0002-host-and-protocol.md) · [ADR 0006](0006-agent-tools-and-permission.md) · [blueprint](../blueprint.md) · [security](../security.md) · [MCP 接入研究](../research/mcp-integration.md) · [标准体系收敛闭合](../research/agent-standards-closure.md) · [evidence](../research/evidence.md) · [README](../../README.md)
