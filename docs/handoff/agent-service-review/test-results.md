# 交接：本轮实跑测试与门禁结果

日期：2026-12-19。环境：Windows 本机，仓库 `D:\codes\apiarist`；全量/门禁命令前清空 `APIARIST_CONFIG`。日志：`target/remediation-2026-12-19/test-*.log` 与 `gate-*.log`。**最终数字以 `docs/design/agent-service-acceptance.md` §7.3.6 为准**（本文末尾会同步）。

## 1. 定向测试（代码落回后）

| 命令 | 结果 |
|---|---|
| `cargo test -p apiarist-core --lib agent_service` | **79 passed / 0 failed / 1 ignored**（基线 77 passed / 1 ignored，新增 2 个单测：metrics、sanitize；config_policy 默认 false 断言并入既有测试） |
| `cargo test -p apiarist-core --test agent_service -- --test-threads=1` | 首轮 39 passed / 1 failed（`task_control_requires_capability_and_cancel_retry_follow_kernel_state`：内核 raw 创建的任务无提交归属）；补 `seed_submit_ownership` 夹具后 **40 passed / 0 failed**（67.77s） |
| `cargo test -p apiarist-core --test agent_service -- --test-threads=1`（夹具落回后复跑） | **40 passed / 0 failed** |

## 2. 整改前基线（2026-12-19 独立复核实跑，见 review-report.md）

- `cargo test --workspace`：1463 passed / 0 failed / 4 ignored（19 个测试目标，545.5s）；core lib 965 passed / 2 ignored。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`scripts/check_rs_lines.sh`、`scripts/check_docs.py --gate`、`scripts/gen_integration_manifest.py --check`：通过。
- 复核指出「`unwrap_scan.py` 0 文件是空跑」——本轮正向对照证明脚本有效（见 §4 与 acceptance §3）。

## 3. 整改后最终门禁（2026-12-19，协调者在改动落回后统一复跑）

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 退出 0（25.73s） |
| `cargo test -p apiarist-core --lib agent_service` | 79 passed / 0 failed / 1 ignored |
| `cargo test -p apiarist-core --test agent_service -- --test-threads=1` | 40 passed / 0 failed |
| `cargo test -p apiarist-cli --test mcp_agent_service` | 3 passed / 0 failed（4.76s） |
| `cargo test --workspace` | **1467 passed / 0 failed / 4 ignored（19 个测试目标，约 8.7 分钟）**；core lib 967 passed / 2 ignored、view 371 passed / 1 ignored、doc-tests 2 passed。相对复核基线 1463 +4 passed（+2 单测、+2 集成） |
| `bash scripts/check_rs_lines.sh` | PASS（全部 crates/**/*.rs < 300 行） |
| `python scripts/unwrap_scan.py --gate` | 退出 0（0 个生产 panic 点）；正向对照见 §4 |
| `python scripts/check_docs.py --gate` | 退出 0（76 entries, 1367 local links, 102 FR, 40 NFR, 15 V2 targets, 102 RPC references） |
| `python scripts/gen_integration_manifest.py --check` | 通过（manifest 与源码一致 + 引用路径自检） |

日志：`target/remediation-2026-12-19/gate-clippy.log`、`gate-workspace-test.log`、`test-integration-w2.log`。

## 4. 专项实跑证据

| 项 | 结果 |
|---|---|
| `unwrap_scan.py --gate` 正向对照 | 临时探针 `crates/apiarist-core/src/scan_probe_tmp.rs` 含 1 处 `.unwrap()` → 输出「1 个文件 / unwrap=1」并 exit 1；删除后输出「0 个文件」exit 0。脚本扫描 641 个生产文件，「0 个文件」= 生产零 panic 点而非空跑 |
| Python MCP 示例 | `python docs/examples/agent-service-mcp-python.py --apiarist dist/apiarist-new.exe --config <仓库外策略>` → initialize 成功（serverInfo rmcp 3.9.0）、8 工具（该策略开启的写工具）、capabilities ok、项目数 1，exit 0 |
| 冒烟脚本 | `pwsh scripts/agent-service-smoke.ps1 -Apiarist dist/apiarist-new.exe -Config <仓库外策略>` → `allowedProjects=1, toolCount=8, explicitModel=true, serviceVersion=0.1.0`，exit 0 |
| 真实本地模型端到端 + metrics（TC-E04） | `apiarist agent call apiarist_task_submit` 提交单任务 → `status=verified`；metrics：attempts=1、retries=0、modelCalls=1、localModelCalls=1、inputTokens=11583、outputTokens=3621、totalTokens=15204、elapsedMs=52262、verificationTokens=`"unknown"`；结果 2,519 B 且无内部会话/端点字段与本地路径（详见 `docs/research/agent-service-efficiency.md`） |

## 5. 未覆盖/未验证

- 场景 D/F/G/H 的审批/人工分支真实本地模型端到端仍为人工验收项；
- `perf_gate.py --gate` 未跑（本轮未改根 Cargo 清单/内核源码，不由 pre-commit 触发）；
- GUI/内核生命周期（§2.10）：`plan_startup` 决策有单测；Windows Job Object 回收与 Linux PDEATHSIG 无头未自动化（复现步骤见 acceptance §2.10）；
- 代码未提交：`cargo test --workspace` 与 clippy 为手动实跑，pre-commit 钩子未触发（未 commit）。
