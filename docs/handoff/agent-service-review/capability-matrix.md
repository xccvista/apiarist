# 交接：五列能力矩阵

| 能力 | 需求出处（原始需求） | 对外接口/工具 | 实现落点 | 状态与证据 |
|---|---|---|---|---|
| 能力发现与服务版本 | §5.1、§6 | `apiarist_capabilities`（含 `serviceVersion`、`policy.taskVisibility`、`policy.capabilities.explicitModel`、`taskKinds`） | `service.rs`、`schemas.rs` | 已实现-已验证：`policy_and_queries.rs`、smoke 实跑输出、效率实验 capabilities 输出 |
| 项目列举（白名单） | §5.1、§6.2 | `apiarist_project_list` | `queries.rs`、`inspect_output.rs` | 已实现-已验证：`policy_and_queries.rs`、TC-I04/I05 |
| 模型与端点脱敏 | §6.3、§7.1 | `apiarist_models` | `inspect_output.rs`、`schemas.rs` | 已实现-已验证：`models_view_is_sanitized_and_marks_local_policy` |
| 任务提交（单/多任务、DAG、mode、budget） | §7.2、§7.3 | `apiarist_task_submit` | `workflow.rs`、`workflow_parse.rs`、`workflow_scope.rs` | 已实现-已验证：`workflow_lifecycle.rs`、TC-I01/I02/I03 |
| 显式模型许可门禁 | §7.1（修订） | `apiarist_task_submit`（`policy.allowExplicitModel`，默认 false） | `config.rs`、`workflow.rs`、`agent-service.toml` | 已实现-已验证：`explicit_model_requires_policy_permission`、`config_policy.rs` 默认 false |
| 模型解析链与 localOnly 预检 | §7.1、§8 | `apiarist_task_submit` / `apiarist_task_control(retry)` | `resolve.rs`、`workflow_receipt.rs` | 已实现-已验证：`routing.rs`、TC-U09/U10/I12/I24 |
| 幂等提交与恢复 | §3.4、§9 | `apiarist_task_submit`（requestId、requestHash） | `idempotency*.rs`、`journal_ops.rs`、`workflow_recover.rs` | 已实现-已验证：TC-U15–U17、TC-I06、TC-I16/I19/I21/I23/I29/I30/I33/I34/I35 |
| 任务状态查询 + 成本 metrics | §7.4、§8 | `apiarist_task_status`（每任务 `metrics`） | `queries.rs`、`inspect.rs`、`inspect_output.rs` | 已实现-已验证：`metrics_view_aggregates_usage_and_marks_missing_as_unknown`、TC-E04 真实 usage 实测 |
| 任务结果 + 脱敏 + 预算 | §6.4、§7.3、§8 | `apiarist_task_result`（claim/evidence/artifacts 脱敏） | `inspect.rs`、`inspect_output.rs` | 已实现-已验证：`sanitize_result_content_redacts_paths_and_internal_fields`、TC-U11/U33、TC-E04 实测 |
| 事件查询（游标/预算/归属过滤） | §8 | `apiarist_events` | `queries_events.rs`、`inspect_events.rs` | 部分实现-已验证：TC-U12、TC-I27；窗口外历史事件不可达，过滤晚于窗口（见 known-limitations） |
| 任务取消/重试 + 写归属 | §8 | `apiarist_task_control` | `control.rs`、`service.rs` | 已实现-已验证：`project_visibility_restricts_control_to_the_submitting_caller`、`control_and_limits.rs` |
| 任务可见性（project/caller） | §6.4 | 策略 `taskVisibility` | `service.rs`、`queries.rs`、`queries_events.rs`、`control.rs` | 已实现-已验证：TC-I04、`task_visibility.rs` 4 项 |
| 知识投影查询 | §9 | `apiarist_knowledge_query` | `knowledge.rs` | 已实现-已验证：`knowledge_flow.rs`、TC-K 系（用例清单）；不返回 origins/proof/source（见限制） |
| 知识授权提交（knowledgeRef/Grant） | §9 | `apiarist_task_submit(knowledgeRef)` | `knowledge_grant.rs`、`workflow_grant.rs` | 已实现-已验证：`knowledge_flow.rs`、TC-I33/I34 |
| 知识候选草稿与恢复 | §9 | `apiarist_knowledge_propose` | `knowledge_propose.rs`、`knowledge_propose_recover.rs` | 已实现-已验证：`knowledge_flow.rs`、`knowledge_propose_recovery.rs`、TC-I26 |
| MCP stdio 服务 | §5.2、§6 | `apiarist mcp serve --config` | `crates/apiarist-cli/src/mcp_server.rs` | 已实现-已验证：`mcp_agent_service` 3 项（TC-E01–E03）、Python 示例实跑 |
| CLI JSON 封装 | §5.3 | `apiarist agent tools|call [--json -]` | `crates/apiarist-cli/src/commands/agent.rs` | 已实现-已验证：`mcp_agent_service`、本轮多次实跑；退出码仅 0/2（见限制） |
| 静态 Schema 与 Python/TS 示例 | §5.3、§11 | `docs/integration/agent-service-tools.json`、`docs/examples/agent-service-mcp-python.py` | 由 `apiarist agent tools` 生成 | 已实现-已验证：Python 示例真实内核实跑 exit 0；TS 示例未提供（见限制） |
| 默认拒绝与严格入参 | §6.2、§10 | 全部工具 | `config.rs`、`input.rs`、`ask_shape.rs` | 已实现-已验证：`config_policy.rs`、`policy_and_queries.rs`、TC-U01–U08/U26 |
| 预算与截断 | §8 | `task_status`/`task_result`/`events`/`knowledge_query` | `inspect_output.rs`、`inspect_events.rs`、`knowledge.rs` | 已实现-已验证：TC-U11/U12/U19–U21/U33、TC-I06/I11 等 |
| 审批/人工等待状态 | §8 | `task_status` 的 `waitingFor` | `inspect_output.rs` | 已实现-已验证：TC-U18 |
| 安全边界与文档一致性 | §10、§17、§18 | 文档 + 门禁 | `docs/design/*`、`docs/handoff/*` | 已实现-已验证：check_docs / manifest / 本轮修正 D-1..D-10（见 test-results） |
| 效率对照实验 | §14 | — | `docs/research/agent-service-efficiency.md` | 部分实现-已验证：A/B/C 实测（无真实云端模型与知识投影臂） |
