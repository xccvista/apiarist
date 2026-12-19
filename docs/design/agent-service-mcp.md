# MCP stdio 接入说明

> 外部 Agent 调用工具的可执行守则见 [apiarist-usage skill](../../.agents/skills/apiarist-usage/SKILL.md)；本文说明服务启动、客户端配置与协议核对。

## 1. 启动

```powershell
apiarist mcp serve --config "<仓库外路径>/agent-service.toml"
```

配置解析优先级：`--config` → 环境变量 `APIARIST_AGENT_SERVICE_CONFIG` → `<data_dir>/agent-service.toml`。启动时要求内核已运行（`apiarist serve` 或桌面版内置内核）；连接失败会在 stderr 给出中文错误并非零退出。

- 传输：MCP stdio（父进程 stdin/stdout 管道）。**stdout 只输出 MCP 协议帧**；日志由 `apiarist_core::logging` 走 stderr。
- 工具清单在启动时按策略固定（`list_tools` 返回当前允许工具及 schema）。修改策略文件后需重启进程。
- 每个工具调用返回文本 JSON 信封；错误时 `isError=true`，不会断连。`apiarist_task_submit` 回执不代表完成。

## 2. 客户端配置示例（通用）

```json
{
  "mcpServers": {
    "apiarist": {
      "command": "apiarist",
      "args": ["mcp", "serve", "--config", "C:/path/outside/repo/agent-service.toml"],
      "env": { "APIARIST_DATA_DIR": "C:/Users/<you>/AppData/Local/apiarist" }
    }
  }
}
```

Trae / Claude Code / Cursor 等使用相同 `command/args/env` 形态；若内核对端使用非默认数据目录，确保客户端与内核传入相同的 `APIARIST_DATA_DIR`。

## 3. 协议能力核对

- `initialize`：返回协议版本、`tools` 能力与使用说明（先查 `apiarist_capabilities`）。
- `tools/list`：返回名字、描述、`inputSchema`、标题与 `annotations.readOnlyHint`（写工具为 false）。
- `tools/call`：参数必须匹配 schema；工具结果文本为 JSON 信封。

实测记录见 [验收记录](agent-service-acceptance.md) 与 [用例清单](agent-service-test-cases.md)：真实 `rmcp` 客户端已完成握手、`tools/list`、能力查询、项目查询、未知工具 `isError`、提交幂等重放、状态查询。

### 连接与并发语义

- **每次工具调用独立建立内核连接**：`apiarist_events` 的 `waitSeconds` 长等待不会阻塞同一 MCP 会话里的其他工具；内核重启后下一次调用会自动重连，不会整条会话持续失败。
- 启动时仍会先连一次内核：连不上直接给出 `[KERNEL_UNAVAILABLE]` 与「请确认内核已运行」提示。
- 代价是每次调用多一次本地 WS 握手（毫秒级）；适配层不做跨调用缓存，避免持有半死连接。

## 4. 安全注意

- MCP 进程继承内核 token 与本地策略文件权限：**适配器本身持有完整内核连接能力**，工具白名单只约束外部 Agent 能调用哪些入口，不是 OS 级隔离。
- 如果外部 Agent 同时拥有本机 Shell 权限，它可以绕过适配器直接读本地数据与内核 token；信任边界必须包含「本机进程可信」。
- stdout 不得被业务代码打印污染（服务层错误一律封装为信封）；排障看 stderr。
- 外部 Agent 的权限上限完全由策略文件决定；默认只读。需要写能力时逐项开启并限制 `allowedProjects`；多调用方共用一个项目时把 `policy.taskVisibility` 设为 `caller`。即使 `taskVisibility=project` 读共享，`cancel`/`retry` 仍仅允许提交该编排的 callerId 执行，其他调用方返回 `POLICY_DENIED`。
- 知识查询/授权只暴露 externalSpecs/grants 登记节点，不返回 evidence/origin/hash。