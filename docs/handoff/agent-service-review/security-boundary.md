# 交接：安全边界与威胁缓解

## 1. 外部 Agent 能做什么（全部由策略布尔与白名单决定，默认拒绝）

- 发现：`apiarist_capabilities`、`apiarist_project_list`（仅 `allowedProjects`）、`apiarist_models`（可按 `visibleEndpoints` 过滤并去 baseUrl/apiKey/本地路径）。
- 只读：`apiarist_task_status` / `apiarist_task_result`（同项目可见性下读共享；结果脱敏）、`apiarist_events`（前缀预算 + 归属过滤）、`apiarist_knowledge_query`（仅 externalSpecs 登记节点已发布句子）。
- 写（需逐项开启）：`apiarist_task_submit`（可选 `allowExplicitModel`；`localOnly`/`requireLocalOnly`）、`apiarist_task_control`（**仅本人提交的编排**）、`apiarist_knowledge_propose`（仅 draft）。
- 受控开关：`allowCommands`、`allowHumanTasks`、`allowWorktreeIsolation` 默认 false。

## 2. 不能做什么（硬边界）

- 不能调用任意内核 RPC（无透传）；不能改内核 DB；不能传权限字段（`callerId` 只来自策略文件）。
- 不能读内核 token/`endpoint.json`/baseUrl/apiKey；不能读未授权项目；不能读他人 `caller` 可见性下的编排（`NOT_FOUND`）。
- 不能在 `allowExplicitModel=false`（默认）时指定 `model`（`POLICY_DENIED`，内核无写入）。
- 不能在 `taskVisibility=project` 下取消/重试他人提交的编排（`POLICY_DENIED`）；重放历史控制回执同样复验归属。
- 不能自动发布知识：候选只能 `status=draft` + `provenance.source=external-agent`，需本地用户裁定才进入树/发布。
- 不能扩大知识授权：`knowledge.grants` 由操作员定义，ref 不可伪造；`knowledgeQuery.nodeIds` 必须 ⊆ externalSpecs 节点。

## 3. 信任假设

- 策略文件、适配器进程与内核在同一台受信主机、同一 OS 用户权限下；**持有本机 Shell 的进程可绕过适配器直接读数据/内核 token**——信任边界包含「本机进程可信」。
- `localOnly` 是适配层+内核预检策略，不是内核级网络隔离；固定本地模型配置并限制配置写权限才能防运行期被改。
- `taskVisibility=project` 的“同项目共享读”是单用户本机语义；多租户场景需设 `caller` 并保护 `journalDir`（删除日志=失去归属依据）。
- 策略文件为进程启动/每次 CLI 调用时的快照，改配置需重启 `apiarist mcp serve` / 重新调用 CLI。

## 4. 威胁与缓解

| 威胁 | 缓解（落点） |
|---|---|
| 伪造 callerId | `callerId` 只来自本地策略文件；工具参数不接受权限字段（`config.rs`/`service.rs`） |
| 跨项目越权 | `allowedProjects` 精确匹配 + 空=全拒；跨项目 taskId/workflowId 返回 `NOT_FOUND`（`service.rs`、`queries.rs`） |
| 同项目跨调用方取消/重试 | `ensure_workflow_owned`（日志已完成提交记录 caller+projectId+workflowId）；project→`POLICY_DENIED`，caller→`NOT_FOUND`；重放复验（`control.rs`、`service.rs`） |
| 未许可指定模型 | `policy.allowExplicitModel` 默认 false，`workflow.rs` 提交阶段拒绝（先于任何内核写入） |
| 信息泄漏（模型/事件/结果） | `apirist_models`/`project` 脱敏；`task_result` 递归去 `workerSessionId/sessionId/parentSessionId/endpoint`、本地路径→`<redacted-path>`（`inspect_output.rs`） |
| 知识内容越权泄漏 | externalSpecs 节点过滤、白名单字段、剔除 origins/proof/sources/hash；输出整响应预算（`knowledge.rs`） |
| 重复副作用 / 重放 | 幂等 key=(callerId, projectId, requestId)、`requestHash`、OS 独占文件锁（`idempotency*.rs`）、半成品恢复（`workflow_recover.rs`） |
| 部分失败残骸 | 期望任务数核对；仅 `scope/stop` 成功后重来；paused 只恢复 `phase=paused_for_grant`（TC-I35/I34） |
| stdout 污染/协议帧伪造 | MCP stdout 只输出协议帧，日志走 stderr；工具业务错误 `isError=true` 保连接（`mcp_server.rs`） |
| 项目准入并发超限 | 同机同用户的项目级 OS 准入锁（`apiarist-agent-service-locks/`）；跨机器/跨用户无互斥（见限制） |

## 5. 数据流

```
外部 Agent
  │（MCP stdio 管道 / CLI 进程参数+stdin；无新 TCP 端口）
  ▼
apiarist mcp serve / apiarist agent    ← 读取策略文件（仓库外，deny_unknown_fields）
  │  幂等日志（journalDir，仓库外，OS 独占文件锁）
  │  WebSocket loopback（endpoint.json 的 port+token，不对外）
  ▼
apiarist 内核 ── Store(SQLite) ── Orchestrator ── worker ── 本地模型端点（local-lan）
  │
  └─ 知识 Grant（knowledge/scope/set）→ 任务上下文受控注入
```

## 6. 残余风险

- 整机掉电/磁盘持久性未验证；`localOnly` 非网络隔离；跨机/跨用户无准入互斥；单调用方无总配额与递归委派限制（子任务/子 Agent 是否绕过策略上限未建模）；human 分支 model 字段仅优先级；`events` 窗口外历史不可达；`perf_gate.py` 未跑。见 [known-limitations.md](known-limitations.md)。
