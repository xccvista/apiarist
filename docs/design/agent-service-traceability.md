# 对外 Agent 服务需求追踪

本表把任务卡要求映射到设计、实现、自动化用例与可复核实跑证据；具体测试断言见[用例清单](agent-service-test-cases.md)，命令输出见[验收记录](agent-service-acceptance.md)。

| 需求 | 来源（任务卡） | 设计 | 实现 | 测试用例 | 证据 |
|---|---|---|---|---|---|
| R1 不重复造内核，复用现有 RPC/编排/知识能力 | 阶段一、总体要求 | [架构 §1–§2](agent-service-architecture.md)、[契约 §3](agent-service-contract.md) | `agent_service/{service,inspect,workflow,queries,control,resolve}.rs`；仅给 `Client` 增加 `connect_endpoint` | TC-U17 等全部集成用例 | 真实内核 WS + 真实 Store 集成测试 15/15 |
| R2 默认拒绝与最小权限策略 | 阶段二 | 架构 §4、ADR 0032 | `config.rs`、`parse_submit.rs`、`inspect_output.rs` | TC-U01–U04、U21 | 单元 + 集成策略用例通过 |
| R3 本地 MCP stdio 适配器 | 阶段三 | [MCP §1–§4](agent-service-mcp.md) | `crates/apiarist-cli/src/mcp_server.rs`、`commands/mcp.rs`、`Cargo.toml`（rmcp server/transport-io） | TC-E01 | 真实 `rmcp` 客户端对真实 `apiarist serve` 通过 |
| R4 machine-readable CLI | 阶段三 | 契约 §1、[使用说明 §3](agent-service-usage.md) | `commands/agent.rs`、`args/command.rs`、`args/runtime.rs`、`main.rs` | TC-E01 | CLI 退出码 0/2、stdout 单 JSON 信封 |
| R5 项目/模型/任务/编排/知识查询工具 | 阶段三、四 | 契约 §2 10 工具表 | `service.rs`、`schemas.rs`、`queries.rs`、`inspect.rs`、`inspect_output.rs`、`resolve.rs` | TC-U05–U14、U17–U21、U25 | 单元 50 + 集成 15 通过 |
| R6 幂等与可靠性（replay/并发/恢复/取消重试/上限） | 阶段四 | 架构 §3 幂等键与恢复 | `idempotency.rs`、`journal_ops.rs`、`workflow_recover.rs`、`workflow_scope.rs`、`control.rs` | TC-U15–U16、U22–U24 | 8 线程原子日志单测；并发两服务仅 1 scope；pending 日志恢复 |
| R7 知识投影授权与候选沉淀 | 阶段五 | 架构 §5、契约 §2.4–2.5 | `knowledge.rs`、`knowledge_grant.rs`、`inspect_output.rs` | TC-U13–U14、U25–U27 | Provider 真实请求含授权句、不含撤回句，云端 0 请求 |
| R8 全面测试（设计清单、单测/集成/E2E、回归） | 阶段六 | [用例清单](agent-service-test-cases.md)、[Rust 测试规范](rust-test-authoring-spec.md) | `agent_service/tests/`、`core/tests/agent_service/`、`cli/tests/mcp_agent_service/` | 全部 TC-* | unit 50、core IT 15、CLI E2E 1；全量结果见验收记录 |
| R9 文档、ADR、示例与交接包 | 阶段七 | ADR 0032 + 架构/契约/MCP/使用/验收/用例/追踪 | `docs/examples/agent-service.toml`、`docs/handoff/agent-service/`、`scripts/agent-service-smoke.ps1` | 文档门禁、manifest 校验 | `check_docs.py --gate`、`gen_integration_manifest.py --check` 输出 |
| R10 质量门禁与风险审计 | 阶段八 | ADR 边界风险、使用说明 §5 | 见验收记录门禁章节 | fmt/clippy/行数/unwrap/全量测试 | 新增目标 clippy 绿；既有工作区失败单独列明 |

## 与内核既有能力的对应关系

- `orchestration/scope/create|task/list|task/cancel|task/retry`：对外服务只做参数收窄、模型解析、幂等与投影，不新增平行调度器。
- `knowledge/reader/get`、`knowledge/scope/set`、知识候选/发布接口：对外服务只做节点白名单、字段白名单与授权 Grant 组装；Grant 严格使用内核 serde camelCase 字段。
- `_apiarist/model/list`、`project/list` 等：输出经 `inspect_output.rs` 脱敏，不暴露 URL、密钥或本地路径。