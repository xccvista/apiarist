# 对外 Agent 服务 · 独立复核交接包（2026-12-19 整改后）

本目录供**独立复核者**（换模型、干净会话）接手审查 `docs/design/agent-service-*.md` 所描述的外部 Agent 服务与 2026-12-19 整改结果。实现目录：`crates/apiarist-core/src/agent_service/`、`crates/apiarist-cli/src/{mcp_server.rs,commands/agent.rs}`。本轮**未 commit、未 push**，改动全部留在工作区。

## 1. 目录索引

| 文件 | 内容 |
|---|---|
| [README.md](README.md) | 本文件：基线、索引、复核顺序 |
| [architecture.md](architecture.md) | 交接用架构摘要与工具 → 内核 RPC 映射 |
| [capability-matrix.md](capability-matrix.md) | 五列能力矩阵（能力 / 需求 / 工具 / 落点 / 状态） |
| [change-inventory.md](change-inventory.md) | 本轮新增/修改文件清单与基线快照方法 |
| [test-results.md](test-results.md) | 本轮实跑测试与门禁结果、复跑命令 |
| [security-boundary.md](security-boundary.md) | 安全边界、信任假设与威胁缓解 |
| [known-limitations.md](known-limitations.md) | 已知限制、已关闭项与遗留项 |
| [reproduction.md](reproduction.md) | 最小复现步骤（构建/启动/调用/MCP/Python/门禁） |
| [review-checklist.md](review-checklist.md) | 复核逐项核对清单 |
| [traceability.md](traceability.md) | 六列七状态需求追踪表 |

设计基线文档：[架构](../../design/agent-service-architecture.md)、[契约](../../design/agent-service-contract.md)、[MCP](../../design/agent-service-mcp.md)、[使用说明](../../design/agent-service-usage.md)、[验收记录](../../design/agent-service-acceptance.md)、[用例清单](../../design/agent-service-test-cases.md)、[交接包（实现侧）](../agent-service/README.md)、[ADR 0032](../../decisions/0032-external-agent-service.md)、[效率实测](../../research/agent-service-efficiency.md)。

## 2. 开工基线（四项）

1. **分支 / HEAD**：分支 `refactor/V2-01-readonly-intake`，HEAD `8a955e56f09c17011202b9f4a413b6806da06df4`（`target/remediation-2026-12-19/baseline/branch.txt`、`head.txt`）。
2. **初始工作区状态摘要**：改动前工作区并不干净（`git status` 305 行，既有未提交改动 73 个已修改/删除文件）；本任务**不覆盖**这些改动，所有改前文件按路径编码备份到 `target/remediation-2026-12-19/backup/`。快照：`baseline/status-before.txt`、`baseline/diff-stat-before.txt`。
3. **全量文件哈希快照**：`baseline/file-hashes-before.txt`（1504 个文件 sha256），用于事后核对哪些文件被本轮改动。
4. **快照 diff**：改后以同一脚本对 `file-hashes-before.txt` 做对照（结果见 [change-inventory.md](change-inventory.md) 与 `target/remediation-2026-12-19/changes-inventory.json`）。

> 以上 `target/remediation-2026-12-19/**` 为构建目录（不提交、不属于交付物）。

## 3. 本轮整改概览（经 apiarist 编排派发本地模型）

整改输入：`target/review-2026-12-19/review-report.md`（10 项 P1、文档冲突 D-1..D-10、若干 P2）；需求基线：`target/original-requirement-2026-12-19.md`。通过 apiarist 自身的 `orchestration/scope/create` 把任务卡派给本地模型 `qwen3.8-27b`（隔离数据目录内核、`isolation=none`、worker 只写交付目录、协调者逐行复核后落回仓库）：

- **Wave 1（代码，3 任务）**：P1-1 显式模型许可门禁；P1-2 写操作归属校验 + capabilities 新字段；P1-3/P1-4 结果内容脱敏 + `metrics` 成本观测。交付 13 个文件，落回后单测 79 passed / 1 ignored、集成 40 passed。
- **Wave 2（文档/测试夹具，4 任务）**：契约 `agent-service-contract.md`、`agent-service-usage.md`、`handoff/agent-service/README.md` 重写；3 个既有测试文件补「提交归属夹具」修正；测试回归 40 passed。
- **Wave 3（示例）**：`docs/examples/agent-service-mcp-python.py`（纯标准库 MCP stdio 客户端，真实内核端到端跑通）。
- **协调者集成（依赖落回后）**：`agent-service-architecture.md` 重写、ADR 0032/test-cases/acceptance/integration README/Cargo.toml/mcp.md 冲突修正、`scripts/agent-service-smoke.ps1` 修复、`docs/integration/agent-service-tools.json` 静态 schema、`docs/research/agent-service-efficiency.md` 实测、本交接包。
- 编排记录（只读核查）：隔离数据目录 `C:\Users\dev\AppData\Local\apiarist\data-orch-20261219` 的 `apiarist.db`（scopes `d4aabbbe-…`、`96fd17f4-…`、`5c0066f0-…`）与 `target/remediation-2026-12-19/w1-body.json`/`w2-body.json`/`w3-body.json`。

## 4. 推荐复核顺序

1. [traceability.md](traceability.md)：六列七状态，逐条看状态与证据是否站得住；
2. [architecture.md](architecture.md) → `docs/design/agent-service-architecture.md`：链路/模块/新语义；
3. `docs/design/agent-service-contract.md`：错误码对照、`allowExplicitModel`、写归属、`metrics`、脱敏、预算口径；
4. [capability-matrix.md](capability-matrix.md) 与 [security-boundary.md](security-boundary.md)：能力/权限/威胁；
5. [change-inventory.md](change-inventory.md)：对照 `git diff` 核对范围与基线快照；
6. [test-results.md](test-results.md)：复跑门禁与定向测试（命令见 [reproduction.md](reproduction.md)）；
7. [known-limitations.md](known-limitations.md) 与 [review-checklist.md](review-checklist.md)：确认真实遗留项，不把未做写成完成。

## 5. 复核硬约束

- 全量测试前清空 `APIARIST_CONFIG`（本机 shell 环境变量会与 `paths::data_dir()` 候选重合导致配置测试假失败）。
- 不把台账/原型/对话中的数字当发布事实；一切结论以本轮实跑日志为准（日志在 `target/remediation-2026-12-19/`）。
- 生产 Rust 红线：零 `unwrap()`/`expect()`/`panic!`/`todo!`/`unimplemented!`、零新增 `unsafe`、单文件 < 300 行、`anyhow::Result`、不 `let _ =` 丢 must_use。
