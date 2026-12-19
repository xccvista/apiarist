# 交接：本轮变更清单（相对 2026-12-19 改前基线）

核对方法：改前对仓库（排除 `target/`、`.git/`、`dist/`）生成 `target/remediation-2026-12-19/baseline/file-hashes-before.txt`（1504 个文件 sha256）；改后用同法重算并与基线比对；改前每个被改写文件另存到 `target/remediation-2026-12-19/backup/<路径编码>`。原始比对结果：`target/remediation-2026-12-19/changes-inventory.json`。本轮**未 git commit / push**。

基线：分支 `refactor/V2-01-readonly-intake`，HEAD `8a955e56f09c17011202b9f4a413b6806da06df4`；`status-before.txt` 305 行（既有未提交改动保持原样，未被本轮覆盖）。

## 1. 生产代码（Wave 1 经编排派发 qwen3.8-27b 后落回）

| 文件 | 改动 |
|---|---|
| `crates/apiarist-core/src/agent_service/config.rs` | `PolicyConfig` 新增 `allow_explicit_model: bool`（默认 false） |
| `crates/apiarist-core/src/agent_service/workflow.rs` | 提交解析后加显式模型门禁：未许可且任一任务带 `model` → `POLICY_DENIED`（在任何内核写入与幂等日志之前） |
| `crates/apiarist-core/src/agent_service/service.rs` | 新增 `ensure_workflow_owned`（归属校验）；capabilities 增 `serviceVersion`/`policy.taskVisibility`/`policy.capabilities.explicitModel`/`taskKinds` |
| `crates/apiarist-core/src/agent_service/control.rs` | 取消/重试各分支统一走 `ensure_workflow_owned`；历史回执重放不再对非提交者早退 |
| `crates/apiarist-core/src/agent_service/inspect_output.rs` | 新增 `sanitize_result_content`（去 workerSessionId/sessionId/parentSessionId/endpoint；本地绝对路径 → `<redacted-path>`） |
| `crates/apiarist-core/src/agent_service/inspect.rs` | `task_result_view` 对 claim/evidence/artifacts 脱敏；新增 `metrics_view`（usage/endpoint/耗时/重试聚合，缺失 `"unknown"`） |
| `crates/apiarist-core/src/agent_service/queries.rs` | `task_status` 每任务项、`task_result` 单任务/工作流结果附加 `metrics` |
| `docs/examples/agent-service.toml` | 策略示例加 `allowExplicitModel = false` 注释 |

## 2. 测试（Wave 1 + Wave 2-1 后落回；夹具修正为本轮协调者按复核结果补的测试范本）

| 文件 | 改动 |
|---|---|
| `crates/apiarist-core/src/agent_service/tests/config_policy.rs` | 断言默认 `allow_explicit_model == false` |
| `crates/apiarist-core/src/agent_service/tests/inspect_output.rs` | 新增 `metrics_view_aggregates_usage_and_marks_missing_as_unknown`、`sanitize_result_content_redacts_paths_and_internal_fields` |
| `crates/apiarist-core/tests/agent_service/policy_and_queries.rs` | 新增 `explicit_model_requires_policy_permission` |
| `crates/apiarist-core/tests/agent_service/task_visibility.rs` | 新增 `project_visibility_restricts_control_to_the_submitting_caller` |
| `crates/apiarist-core/tests/agent_service/harness.rs` | 新增 `seed_submit_ownership` 夹具（给内核 raw RPC 手工建的历史编排补完成提交回执） |
| `crates/apiarist-core/tests/agent_service/control_and_limits.rs` | 在该用例调用控制前种入归属夹具 |
| `crates/apiarist-core/tests/agent_service/local_only_and_roles.rs` | 两个 retry 用例种入归属夹具，注释/描述同步为「回执缺 localOnly 字段（约束未知）」 |

## 3. 文档（Wave 2 编排 + 协调者集成）

| 文件 | 改动 |
|---|---|
| `docs/design/agent-service-contract.md` | 重写：错误码对照、`allowExplicitModel`、写归属、metrics/脱敏、可见性语义 |
| `docs/design/agent-service-usage.md` | 重写：并发公式去 8、显式模型开关、metrics/脱敏、写归属、场景 I |
| `docs/design/agent-service-architecture.md` | 重写：29 模块表、§3 1b 门禁、§4 新语义、§6 恢复判定（去 15 秒）、§7 生命周期核对 |
| `docs/design/agent-service-mcp.md` | §4 补写归属说明 |
| `docs/design/agent-service-test-cases.md` | 修 TC-I16/I19/I21；新增 TC-I36/I37/U33/U34/E04 + 副作用三列补充表 |
| `docs/design/agent-service-acceptance.md` | §1/§7.3.1 历史快照注记；§7.3.5 补复核实跑；新增 §7.3.6（整改后实跑）与 §2.10 生命周期核对记录；unwrap_scan 判断修正 |
| `docs/decisions/0032-external-agent-service.md` | 历史段注记、`from_kernel` 行、rmcp 表述、字面 `\n`、`allowExplicitModel`/归属/省略字段裁定、第七轮整改段 |
| `docs/handoff/agent-service/README.md` | 重写：复核交接包链接、两条新验收项、rmcp 复用、已知限制同步 |
| `docs/integration/README.md` | 对外并发公式去掉内核 fleet 闸门 `8`，注明 Provider 层限制 |
| `Cargo.toml` | rmcp 注释更正（workspace client；cli 加 server/transport-io） |
| `scripts/gen_integration_manifest.py` | DOCS_INDEX 登记 `docs/handoff/agent-service/external-agent-prompt.md`、`docs/handoff/agent-service-review/README.md`、`docs/research/agent-service-efficiency.md` |
| `docs/integration/manifest.json` | 重新生成（RPC 171 / skills 24 / 文档索引 63 条） |
| `docs/integration/README.md`（§5 文档索引） | 同步补 3 行索引（check_docs 门禁要求与 manifest 一致） |
| `scripts/agent-service-smoke.ps1` | 修复白名单计数：`result.policy.allowedProjects` + 空/缺失抛错；输出新增 serviceVersion/taskVisibility/explicitModel |

## 4. 新增文件

| 文件 | 说明 |
|---|---|
| `docs/integration/agent-service-tools.json` | 由 `apiarist agent tools --config docs/examples/agent-service.toml` 生成的静态 10 工具 schema 制品（含 `toolCount`/`tools`） |
| `docs/examples/agent-service-mcp-python.py` | 纯标准库 Python 3 最小 MCP stdio 客户端（真实内核实跑 exit 0） |
| `docs/research/agent-service-efficiency.md` | 需求 §14 成本与效率对照实测报告 |
| `docs/handoff/agent-service-review/*`（10 个文件） | 本交接包 |

## 5. 不属于本轮交付的噪声（基线差异里出现、勿计入）

- `.apiarist/project.json`：内核在项目根绑定项目时生成的本地状态文件（勿提交；与本轮业务代码无关）。
- `.claude/**`、`.workbuddy/**`、`.workbuddy-ai/**`：环境/工具既有目录（或早于本轮），不属于本轮改动。
- `target/remediation-2026-12-19/**`：构建目录下的整改过程物（基线快照、备份、编排 body、实验原始输出、日志）。
- 改前工作区已有 73 个修改/删除文件保持未动；若 `git status` 中数量变化请以 `baseline/file-hashes-before.txt` 对照为准。
