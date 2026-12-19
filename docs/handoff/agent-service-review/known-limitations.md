# 交接：已知限制与未完成项（如实登记）

## 1. 本轮 P1 关闭情况（对应 `target/review-2026-12-19/review-report.md`）

| P1 | 内容 | 状态 | 证据 |
|---|---|---|---|
| P1-1 | 显式 `model` 无策略许可门禁 | **已关闭** | `config.rs` `allow_explicit_model`（默认 false）+ `workflow.rs` 门禁；`explicit_model_requires_policy_permission`；文档契约/使用/架构/ADR 同步 |
| P1-2 | `taskVisibility=project` 下写操作不核验归属（另含 capabilities 字段不全） | **已关闭** | `service.rs::ensure_workflow_owned` + `control.rs` 三分支；`project_visibility_restricts_control_to_the_submitting_caller`；capabilities 增 serviceVersion/taskVisibility/explicitModel/taskKinds |
| P1-3 | `task_result` 的 claim/evidence/artifacts 原样透传 | **已关闭** | `inspect_output.rs::sanitize_result_content` + `inspect.rs` 包装；`sanitize_result_content_redacts_paths_and_internal_fields` |
| P1-4 | §7.4 成本观测缺失 | **已关闭** | `inspect.rs::metrics_view` + `queries.rs` 附加 `metrics`；`metrics_view_aggregates_usage_and_marks_missing_as_unknown`；TC-E04 真实本地模型 usage 实测 |
| P1-5 | 缺静态 schema 制品与 Python/TS 示例 | **部分关闭** | 静态：`docs/integration/agent-service-tools.json`（10 工具，由 `apiarist agent tools` 生成）；Python：`docs/examples/agent-service-mcp-python.py`（真实内核实跑通过）；**TS 示例未提供** |
| P1-6 | §14 成本对照实验缺失 | **部分关闭** | `docs/research/agent-service-efficiency.md`：A 材料体积估算、B 经外部服务真实本地模型执行（usage/metrics/字节）、C 最小消费实测；**未接真实云端模型账单，C 未做知识投影臂** |
| P1-7 | §18 交接包缺 4 项基线/六列七状态/自查表/工具映射/五列矩阵 | **已关闭** | 本目录 10 个文件（README 基线四项、architecture 映射表、capability-matrix、traceability 六列七状态、review-checklist、test-results 等） |
| P1-8 | 多处文档陈旧冲突（D-1..D-10） | **已关闭** | architecture（去 15s/补模块表）、handoff README、ADR 0032（历史注记/字面 `\n`/rmcp）、test-cases TC-I16/I19/I21、acceptance §1/§7.3.1/§7.3.5、usage/integration README 并发 8、Cargo.toml 注释、smoke 脚本路径 |
| P1-9 | 冒烟脚本 `allowedProjects` 路径错误致恒通过 | **已关闭** | `scripts/agent-service-smoke.ps1` 改 `result.policy.allowedProjects` + 空/缺失抛错；真实内核实跑通过（allowedProjects=1） |
| P1-10 | §2.10 GUI/内核生命周期核对未入证据 | **部分关闭** | code audit（ensure.rs:27-42 Reuse 借用态/51-56 Refuse/67-113 Spawn；job.rs:14-48 KILL_ON_JOB_CLOSE）+ `runtime/tests.rs::plan_startup` 单测；**Job Object/PDEATHSIG 实际回收无头未自动化**（人工步骤见 acceptance §2.10） |

## 2. 本轮 P2 处理情况

- **已处理**：capabilities 字段补全（P2-5）；契约增错误码候选类对照表（P2-9 部分：映射表已加，错误码名未改）；test-cases 增 TC-I36/I37/U33/U34/E04 与副作用三列补充表（P2-13 部分：补充表覆盖 P0/P1/整改用例，非全表逐列）；ADR 0032 增省略字段裁定（P2-4 部分）；`unwrap_scan.py` 经正向对照证明有效，复核 P2-14「空跑」判断撤回（脚本未改）；`docs/handoff/agent-service/external-agent-prompt.md` 拟登记进 manifest（见 `docs/README.md` 索引）。
- **仍遗留（P2 未处理/部分）**：
  - 无 `summary/evidence/full` 三级结果选择器（P2-6）；知识查询不返回来源/证据引用（P2-7）；
  - CLI 错误退出码细分（现仅 0/2，P2-10）；`agent call` 无 `--arg key=value`（P2-11）；
  - 单调用方总配额/递归委派限制未建模（P2-11 部分）；跨机器/不同 OS 用户无准入互斥（P2-12）；
  - 事件窗口外历史不可达、按 workflow/task 过滤晚于窗口获取（P2-12/P1-05）；
  - 测试缺口：真实审批分支（场景 D/F/G/H 的真实本地模型端到端）、MCP 并发/重启以外仍依赖人工；`perf_gate.py --gate` 未跑（P2-15）；
  - human 分支 `model` 仅优先级选择而非独立校验（P2-11 部分）；整机掉电/磁盘持久性未验证。

## 3. 环境/交付口径说明

- 本轮未 commit、未 push；pre-commit 钩子未触发，门禁为手动实跑（见 [test-results.md](test-results.md) 与 acceptance §7.3.6）。
- 本地模型编排中 `qwen3.8-27b` 在超长任务卡（架构全文重写、交接包长文）上出现「会话未绑定端点，无法调用模型做压缩」的 worker 失败（内核 worker 压缩路径限制，非本服务适配层）；相应文档由协调者在复核落回代码后手工补齐并如实登记。该现象可作为内核侧后续改进项，不在本轮改动范围。
- 真实模型地址、策略文件、journal 与构建目录产物留在仓库外 / `target/`，不入库。
