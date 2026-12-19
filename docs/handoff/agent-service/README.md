# 对外 Agent 服务交接包

本目录面向接手运维或接入的工程师与外部 Agent。权威设计/契约在 `docs/`，这里只放最短可执行路径与验收清单。

## 1. 交付物索引

| 交付物 | 位置 |
|---|---|
| 决策记录（范围、边界、风险） | [ADR 0032](../../decisions/0032-external-agent-service.md) |
| 架构与生命周期 | [架构说明](../../design/agent-service-architecture.md) |
| 工具/错误码/信封契约 | [契约](../../design/agent-service-contract.md) |
| MCP stdio 接入 | [MCP 说明](../../design/agent-service-mcp.md) |
| 外部 Agent 调用闭环 | [使用说明](../../design/agent-service-usage.md) |
| 用例清单与符合性 | [用例清单](../../design/agent-service-test-cases.md) |
| 需求追踪 | [追踪表](../../design/agent-service-traceability.md) |
| 实测证据与门禁 | [验收记录](../../design/agent-service-acceptance.md) |
| 策略示例（复制到仓库外修改） | [agent-service.toml](../../examples/agent-service.toml) |
| 冒烟脚本 | [scripts/agent-service-smoke.ps1](../../../scripts/agent-service-smoke.ps1) |
| 外部 Agent 系统提示模板 | [external-agent-prompt.md](external-agent-prompt.md) |
| 外部 Agent 可执行使用 skill（总入口 + 10 个工具专项，按需加载） | [apiarist-usage](../../../.agents/skills/apiarist-usage/SKILL.md)（开头有专项索引；完整清单见 [manifest.json](../../integration/manifest.json) 的 `skills` 段） |
| 独立复核交接包（六列七状态追踪表、变更清单、实测记录） | [agent-service-review](../agent-service-review/README.md) |

## 2. 快速启动

1. 构建：`cargo build -p apiarist-cli`。
2. 启动内核：`apiarist serve`（或桌面版内置内核），确认 `<data_dir>/endpoint.json` 生成。
3. 在内核创建项目、登记模型端点；在内核配置中为知识任务所需端点提供足够 `context_window`（测试用 131072）。
4. 把 `docs/examples/agent-service.toml` 复制到仓库外，填入 `callerId`、`allowedProjects`、`localEndpoints`、`journalDir`（以及按需 `externalSpecs`/`grants`）。
5. 自检：

```powershell
pwsh scripts/agent-service-smoke.ps1 -Apiarist target/debug/apiarist.exe -Config <仓库外策略.toml>
```

6. MCP 客户端配置（Trae / Claude Code / Cursor 等）：

```json
{
  "mcpServers": {
    "apiarist": {
      "command": "apiarist",
      "args": ["mcp", "serve", "--config", "<仓库外策略.toml>"],
      "env": { "APIARIST_DATA_DIR": "<与内核一致的数据目录>" }
    }
  }
}
```

7. 重新验证：见[验收记录](../../design/agent-service-acceptance.md) 的“复跑命令”。

## 3. 验收清单

- [ ] `agent tools --config` 返回预期工具集（默认 6，全开 10），未知策略字段被拒绝。
- [ ] `apiarist_capabilities` 返回 callerId/能力/上限/授权名，不含 token、路径、URL、密钥。
- [ ] 默认策略下 submit/control/knowledge 写操作均 `POLICY_DENIED`；白名单外项目返回 `NOT_FOUND`。
- [ ] `task_submit` 同 requestId 同体重放返回同 workflowId；异体返回 `CONFLICT`；服务重启后可从内核恢复不重复建 scope。
- [ ] `localOnly` 在模型或默认端点解析到非 `localEndpoints` 时返回 `MODEL_NOT_LOCAL` 且不产生任务。
- [ ] 默认 allowExplicitModel=false：带 model 的提交返回 POLICY_DENIED 且不创建 scope；开启后显式 model 才被接受。
- [ ] 同项目不同调用方的 cancel/retry 返回 POLICY_DENIED（project 可见性）或 NOT_FOUND（caller 可见性）；本人编排的控制/重放正常。
- [ ] 终态需 `verified=true`；`task_result` 超限按“去 artifacts → 最小元数据”截断。
- [ ] 知识查询仅返回授权节点已发布句子且不含 origins/proof/hash；撤回发布后旧句不可见。
- [ ] `knowledgeRef` 任务实际发往模型的请求只含授权句；`knowledge_propose` 仅生成 draft。
- [ ] MCP stdout 无业务日志污染；错误为 `isError=true` 且连接不断。
- [ ] 提交由本地用户审阅；任务卡要求不 commit，改动留在工作区。

## 4. 已知限制（交付时须向使用方说明）

- `localOnly` 是适配层模型/端点预检，不是内核或网络层隔离；覆盖 llm 执行模型与 command/human 的显式模型/角色绑定，并把解析结果写进内核任务；`retry` 会重新预检，但持有本机 Shell 的进程仍可绕过适配器。
- `knowledgeRef` v1 只支持全部 `llm` 任务：同模型、同端点、无 deps、`mode` 仅 `fanout`/`copilot`。
- 幂等日志在“内核已受理、日志尚未 done”间掉电时，依赖日志里的 `scopeId` 与期望任务数恢复；同一 requestId 的提交/恢复持有操作系统独占文件锁，原持有者存活时同键请求只返回 `IDEMPOTENCY_IN_PROGRESS`，持锁者退出后立即按记录与存活编排恢复（不再等待 15 秒陈旧期）。删除日志会失去旧回执回放能力（内核任务仍在），也会让 `taskVisibility=caller` 失去归属依据。
- 事件按「连续前缀」交付：`cursor` 只推进到实际返回的最后一条，`hasMore=true` 表示还有未交付的匹配事件；按 `cursor` 续拉不会跳事件。`resyncRequired=true` 是保守信号：探测最新 5001 条且内核实返满 5001、首条 seq 晚于 `afterSeq+1` 时置位（恰好 5000 条完整历史不误报），表示窗口外可能有历史；窗口外历史当前不可达。
- 知识任务依赖端点 `context_window` 足够容纳基础请求 + 32768 输出预算；不足时内核失败，不会截断知识或切换模型。
- 策略修改需重启 MCP 进程；工具清单启动时固定。MCP 每次工具调用独立连接内核（事件长等待不阻塞其他工具，内核重启后自动重连）。
- 复用 workspace 既有 `rmcp 3.9.0`（features `client`、`transport-child-process`），本任务仅在 `crates/apiarist-cli/Cargo.toml` 增加 `server`、`transport-io` 特性，不新增 crate；仅用于生成本地 MCP stdio 服务。
- 知识 Grant JSON 必须为 camelCase；内核该契约由 serde `rename_all` 决定，已在实现与单测中锁定。
- 多调用方共用一个项目时默认互相可见；设 `policy.taskVisibility = "caller"` 后按日志记录的 `callerId` 隔离，共用一个日志目录也成立。
- **已知限制**：跨机器或不同 OS 用户之间无法通过本地项目准入锁互斥（内核 `scope/create` 非事务、无容量预留）；`maxOpenWorkflowsPerProject` 是非严格预检；未实现单调用方总配额与递归委派限制；事件日志目录全量扫描、无索引缓存；窗口外历史不可达（内核只提供最新窗口）；`perf_gate.py --gate` 未跑；整机掉电后底层存储损坏的持久性未覆盖；真实本地模型端到端（场景 D/F/G/H 的审批分支）为人工验收项。已由真实内核集成用例覆盖的故障注入：TC-I26（多快照歧义）、TC-I27（5000/5002 事件探测）、TC-I28（4096 字节结果）、TC-I29（半成品恢复）、TC-I30（摘锁后立即恢复）、TC-I31（human model 透传）、TC-I33/I34 与 E02/E03 等，详见[验收记录 §7.3.5](../../design/agent-service-acceptance.md)。

## 5. 未自动验证、需人工验收的场景

真实本地模型跑真实项目（场景 D）、本地模型停摆/断网（F）、协调者退出后批量任务继续（G）、审批等待与拒绝（H 审批分支）目前只有协议层与 mock Provider 覆盖，验收方式见[验收记录 §6](../../design/agent-service-acceptance.md)。经复核，以上场景仍缺真实本地模型端到端自动化，状态为人工验收项。