# 交接：需求追踪表（六列七状态）

列：**需求 | 实现位置 | 自动化测试 | 实测证据 | 当前状态 | 剩余风险**。
状态只允许：`已实现且实测通过`、`已实现且自动化测试通过`、`已实现但尚未验证`、`部分实现`、`尚未实现`、`等待决策`、`环境阻塞`。需求编号按原始需求章节块（`target/original-requirement-2026-12-19.md` §4–§19）。

| 需求 | 实现位置 | 自动化测试 | 实测证据 | 当前状态 | 剩余风险 |
|---|---|---|---|---|---|
| §2.1 复用内核能力（不新增 RPC、不改字段、不写 SQLite） | `crates/apiarist-core/src/agent_service/` 全层 | `cargo test --workspace`（1467 passed） | 复核报告与源码核查；契约/架构 | 已实现且自动化测试通过 | 适配层仍随内核 RPC 语义变化而需同步 |
| §2.10 GUI/内核生命周期（外部 serve 不被误杀；自拉内核随视图退出） | `crates/apiarist-core/src/client/ensure.rs`、`client/job.rs` | `runtime/tests.rs::plan_startup` 单测 | 代码核对；验收 §2.10 核对记录 | 部分实现 | Windows Job Object 回收与 Linux PDEATHSIG 无头未自动化，需人工验收 |
| §3.4 幂等提交与半成品恢复 | `idempotency*.rs`、`journal_ops.rs`、`workflow_recover.rs` | `idempotency_recovery.rs`、`scope_partial_failure.rs`、`transport_faults.rs` 等（TC-U15/16/17、TC-I06/16/19/21/23/29/30/33/34/35） | 验收 §7.3.5/§7.3.6；本轮 40 passed | 已实现且自动化测试通过 | 整机掉电/磁盘持久性未验证 |
| §5.1 能力发现（capabilities 及新字段） | `service.rs`、`schemas.rs` | `policy_and_queries.rs`、`config_policy.rs` | smoke 实跑（allowedProjects=1/toolCount=8/explicitModel=true）、Python 实跑、TC-E04 | 已实现且实测通过 | 无 |
| §5.2 MCP stdio 服务 | `crates/apiarist-cli/src/mcp_server.rs`（rmcp 3.9.0） | `mcp_agent_service` 3 项（TC-E01–E03） | Python 示例真实内核握手/调用 exit 0 | 已实现且实测通过 | stdout 协议帧依赖 rmcp；内核重启重连仅 TC-E03 场景 |
| §5.3 CLI JSON 信封、静态 schema、Python/TS 示例 | `commands/agent.rs`；`docs/integration/agent-service-tools.json`；`docs/examples/agent-service-mcp-python.py` | `mcp_agent_service` | smoke/Python 实跑；`agent tools` 输出生成静态 schema（10 工具） | 部分实现 | TS 示例未提供；CLI 退出码仅 0/2；`--arg` 未实现 |
| §6.1/6.2 默认拒绝、未知字段拒绝、项目白名单 | `config.rs`、`input.rs`、`ask_shape.rs`、`service.rs` | `config_policy.rs`、`policy_and_queries.rs`（TC-U01–U08/U26） | 验收 §7.3.6 | 已实现且自动化测试通过 | 策略为快照，改配置需重启/重调 |
| §6.3 模型/项目投影脱敏 | `inspect_output.rs` | `models_view_is_sanitized_and_marks_local_policy`、TC-U13 | 真实 capabilities/models 实跑 | 已实现且自动化测试通过 | 无 |
| §6.4 任务可见性（project/caller）与写归属 | `service.rs::ensure_workflow_owned`、`control.rs`、`queries*.rs` | `task_visibility.rs` 4 项（含 `project_visibility_restricts_control_to_the_submitting_caller`、TC-I37） | 验收 §7.3.6（40 passed） | 已实现且自动化测试通过 | 删除 journalDir 日志会失去归属依据（契约已写明） |
| §7.1 模型解析链、localOnly 预检、显式模型许可 | `resolve.rs`、`workflow.rs`、`workflow_receipt.rs`、`config.rs` | `routing.rs`、`policy_and_queries.rs::explicit_model_requires_policy_permission`、TC-I36、TC-I12/I24 | 验收 §7.3.6（79 单测/40 集成） | 已实现且自动化测试通过 | 策略 `models.localEndpoints` 运行期被改不再复检（已文档化） |
| §7.2 任务提交（单/多任务、DAG、mode/budget） | `workflow_parse.rs`、`workflow_scope.rs`、`workflow.rs` | `workflow_lifecycle.rs`（TC-I01–I03） | 真实编排（本轮 W1/W2/W3 卡片与 TC-E04） | 已实现且实测通过 | 内核 scope+tasks 创建非事务（部分失败恢复由 TC-I35 覆盖） |
| §7.3 状态/结果/事件/控制闭环 | `queries*.rs`、`inspect*.rs`、`control.rs` | `control_and_limits.rs`、`workflow_lifecycle.rs`（TC-I04–I08） | 验收 §7.3.6 | 已实现且自动化测试通过 | events 窗口外历史不可达 |
| §7.4 成本观测（metrics） | `inspect.rs::metrics_view`、`inspect_output.rs`、`queries.rs` | `metrics_view_aggregates_usage_and_marks_missing_as_unknown`（TC-U34） | TC-E04 真实本地模型：input 11583 / output 3621 / total 15204 / localModelCalls 1 / elapsedMs 52262，缺失为 `"unknown"` | 已实现且实测通过 | `verificationTokens` 内核暂无字段，恒为 `"unknown"` |
| §8 输出预算、审批等待、错误契约 | `inspect_output.rs`、`inspect_events.rs`、`error.rs`、契约错误码对照表 | TC-U11/12/18/19–21/33、TC-I06/11 | 验收 §7.3.6 | 已实现且自动化测试通过 | 无 summary/evidence/full 三级结果选择器 |
| §9 知识投影/授权/候选 | `knowledge*.rs`、`workflow_grant.rs` | `knowledge_flow.rs`、`knowledge_propose_recovery.rs`（TC-I26/33/34） | 验收 §7.3.5/§7.3.6 | 已实现且自动化测试通过 | 不返回 origins/proof/source 证据引用 |
| §10 安全边界（写开关、无透传、密钥/路径不外泄） | 全层 + `security-boundary.md` | policy/visibility/inspect 测试；`sanitize_result_content_redacts_paths_and_internal_fields`（TC-U33） | 真实能力输出脱敏 | 已实现且自动化测试通过 | `localOnly` 非网络隔离；本机 Shell 可绕过 |
| §11 交付文档（设计/契约/使用/验收/用例/交接包/示例） | `docs/design/*`、`docs/handoff/*`、`docs/integration/*`、`docs/examples/*`、`docs/research/*` | `scripts/check_docs.py --gate`、`gen_integration_manifest.py --check` | 门禁通过（76 entries, 1367 links） | 部分实现 | 三级结果、TS 示例、知识证据引用未做（P2） |
| §14 成本对照实验 | `docs/research/agent-service-efficiency.md` | TC-E04（真实本地模型端到端） | A/B/C 实测数据（eff-*.json） | 部分实现 | 无真实云端模型账单；C 未做知识投影臂 |
| §17 文档冲突修正（D-1..D-10） | architecture/contract/usage/mcp/test-cases/acceptance/ADR 0032/Cargo.toml/integration README | `check_docs.py --gate` | 见 change-inventory §3 | 已实现且自动化测试通过 | 无 |
| §18 交接包（基线四项、六列七状态、五列矩阵、清单） | `docs/handoff/agent-service-review/*`（10 文件） | `check_docs.py --gate` | 本目录 | 已实现且自动化测试通过 | 无 |
| §19 最终回复格式 | 协调者最终回复（11 节） | 不适用 | 回复正文 | 已实现且实测通过 | 无 |