# 交接：独立复核逐项核对清单

复核者（换模型、干净会话）逐项勾选并记录证据行号/实跑输出：

## A. 代码红线

- [ ] `python scripts/unwrap_scan.py --gate` 为 0 判定合理（可按 test-results §4 做法用临时探针验证脚本仍能报警）
- [ ] 本轮改动文件无生产 `unwrap()/expect()/panic!/todo!/unimplemented!`；无新增 `unsafe`
- [ ] 本轮改动 Rust 文件 < 300 行（`bash scripts/check_rs_lines.sh` 通过）
- [ ] 错误处理走 `anyhow::Result`（未引入 thiserror）；无 `let _ =` 吞 must_use
- [ ] 未改内核 RPC 方法名/JSON 字段/UI 行为；无新增内核依赖

## B. P1-1 显式模型许可

- [ ] `PolicyConfig` 默认 `allow_explicit_model == false`（`config.rs` / `config_policy.rs`）
- [ ] `allowExplicitModel=false` 时带 `model` 提交 → `POLICY_DENIED`，且内核 scope 数保持 0（不创建数据/不写 done）
- [ ] `allowExplicitModel=true` 时显式 `model` 被接受；`role` 绑定路径不受影响
- [ ] 契约/使用/架构/ADR/示例 toml 均写明默认值与语义

## C. P1-2 写操作归属与 capabilities

- [ ] `ensure_workflow_owned`：owned→Ok；`taskVisibility=caller` 且不可见→`NOT_FOUND`；`project` 且非归属→`POLICY_DENIED`
- [ ] cancel/retry 的 pending 分支、fresh 分支、历史回执重放分支全部调用归属校验；重放不会把拒绝洗成成功
- [ ] `project` 可见性下同项目其他调用方可读（status/result/events），但写被拒（`project_visibility_restricts_control_to_the_submitting_caller`）
- [ ] `capabilities` 含 `serviceVersion`、`policy.taskVisibility`、`policy.capabilities.explicitModel`、`taskKinds`

## D. P1-3 / P1-4 结果脱敏与成本观测

- [ ] `sanitize_result_content` 递归去除 `workerSessionId/sessionId/parentSessionId/endpoint`；路径 token 变 `<redacted-path>`；不误伤普通文本
- [ ] `task_result` 的 claim/evidence/artifacts 均经脱敏；预算截断在脱敏后计量
- [ ] `metrics` 字段完整（inputTokens/outputTokens/totalTokens/modelCalls/localModelCalls/attempts/retries/elapsedMs/verificationTokens）
- [ ] 缺失 usage → `"unknown"` 不伪造 0；`localModelCalls` 只计 `localEndpoints` 命中；`task_status` 与 `task_result` 都带 metrics
- [ ] TC-E04 真实本地模型实测：verified 且 metrics 与 evidence usage 一致（input 11583 / output 3621 / total 15204 / localModelCalls 1）

## E. 既有契约回归

- [ ] `agent_service` 单测 79 passed / 1 ignored；集成 40 passed
- [ ] MCP 端到端测试（`cargo test -p apiarist-cli --test mcp_agent_service`）通过
- [ ] 默认拒绝、未知字段拒绝、跨项目 `NOT_FOUND`、幂等/恢复（OS 文件锁、无 15 秒陈旧期）、知识投影（externalSpecs/grants/draft）行为未回退
- [ ] 审计日志/事件脱敏与输出预算行为未回退

## F. 文档与交付

- [ ] `docs/design/agent-service-architecture.md` 29 模块齐全；无「15 秒陈旧期」残留表述
- [ ] 契约错误码/字段与代码行为一致；错误码候选类对照表存在
- [ ] `docs/design/agent-service-test-cases.md` 含 TC-I36/I37/U33/U34/E04 与副作用/证据列补充
- [ ] ADR 0032 历史注记、rmcp 表述、字面 `\n`、第七轮整改/省略字段裁定已修
- [ ] `docs/integration/README.md` 对外并发公式不含 8；`Cargo.toml` 注释与 cli 特性一致
- [ ] `scripts/agent-service-smoke.ps1` 用 `result.policy.allowedProjects` 并实跑输出 `allowedProjects=1`
- [ ] `docs/integration/agent-service-tools.json` 为 10 工具；`docs/examples/agent-service-mcp-python.py` 实跑成功
- [ ] 交接包基线四项、六列七状态追踪表、五列能力矩阵齐全（本目录）
- [ ] `scripts/check_docs.py --gate`、`scripts/gen_integration_manifest.py --check` 通过
- [ ] `docs/research/agent-service-efficiency.md` 数字与原始输出一致（不夸大）

## G. 如实登记

- [ ] `known-limitations.md` 中「部分关闭/未完成」项与实际源码一致（不把未做写成完成）
- [ ] 全量测试数字与 `docs/design/agent-service-acceptance.md` §7.3.6 一致（以实跑为准）
- [ ] git status 未出现本轮工作流外的意外改动（对照 `change-inventory.md`）
