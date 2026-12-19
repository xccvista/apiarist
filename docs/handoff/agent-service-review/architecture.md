# 交接：架构摘要（2026-12-19 整改后）

完整设计见 [docs/design/agent-service-architecture.md](../../design/agent-service-architecture.md)（本文只给复核者速览；两者不一致时以设计文档 + 源码为准）。

## 1. 一条请求怎么走

```
外部 Agent / 编排器
  ├─ MCP stdio：apiarist mcp serve --config <policy.toml>（rmcp 3.9.0 ServerHandler，stdio 帧）
  └─ CLI JSON ：apiarist agent tools|call --config <policy.toml>（单 JSON 信封，失败 exit 2）
        │  新增：--json - 从 stdin 读参
        ▼
apiarist-core::agent_service（29 个模块，策略门禁 / 幂等日志 / 投影 / 脱敏 / metrics）
        │  loopback WebSocket JSON-RPC（Client::connect_endpoint 从 endpoint.json 取 port+token）
        ▼
apiarist 内核：既有 RPC + Orchestrator（Store SQLite / worker / provider / scheduler）
        │
        ├─ 本地模型端点（local-lan：qwen3.8-27b / qwen4-35b-a3b-iq8r，按 models.localEndpoints 判本地）
        └─ worker 交付目录（交付文件写入隔离目录，不直接写项目根）
```

- 内核仍是唯一权威状态方；适配层不直接写内核 SQLite、不新增内核 RPC、不改内核 JSON 字段/UI。
- 适配层自身不调用模型；模型调用发生在内核 worker 侧，usage 落在任务 evidence 里。

## 2. 既有 vs 本轮新增（能力面）

| 领域 | 既有（2026-12-18 四轮以内） | 本轮 2026-12-19 P1 整改新增/收紧 |
|---|---|---|
| 10 工具契约 | 固定 10 工具、严格入参、默认拒绝、策略白名单 | 不变 |
| 模型显式指定 | `tasks[].model` 只要解析得到就接受 | **`policy.allowExplicitModel` 默认 false**：未许可时任一任务带 `model` → `POLICY_DENIED`（内核写入之前） |
| 可见性/归属 | `taskVisibility=caller` 按 caller 过滤读写；`project` 全部共享 | `project`：读共享；**写（cancel/retry）仅提交者 callerId**，其他调用方 `POLICY_DENIED`；历史控制回执重放复验归属；归属缺失按拒绝 |
| 结果数据 | 去 `workerSessionId`；按整响应预算裁剪 | `task_result` 的 claim/evidence/artifacts **内容脱敏**（去 `workerSessionId/sessionId/parentSessionId/endpoint`、本地绝对路径 → `<redacted-path>`）+ 任务视图 **`metrics`**（token/调用/重试/耗时） |
| capabilities | 策略/能力/限额字段 | 加 `serviceVersion`、`policy.taskVisibility`、`policy.capabilities.explicitModel`、顶层 `taskKinds` |
| 幂等与恢复 | OS 独占文件锁 `<sha256>.lock`（无 15 秒陈旧期）、Grant 绑定恢复 | 不变（本轮修正文档中残留的 15 秒旧表述） |
| 知识投影 | externalSpecs/grants、草稿 provenance | 不变（`knowledge_query` 不返回 origins/proof/source） |
| MCP/CLI | rmcp 3.9.0 stdio server；CLI 信封 exit 0/2 | 不变；新增静态 schema、Python 示例、修复 smoke 脚本白名单路径 |

## 3. 10 工具 → 内核 RPC 映射

| 对外工具 | 主要内核 RPC / 路径 |
|---|---|
| `apiarist_capabilities` | 无 RPC（读策略 + `serviceVersion`/`taskKinds`） |
| `apiarist_project_list` | `project/list`（+ 策略白名单过滤/脱敏） |
| `apiarist_models` | `_apiarist/model/list`（+ `models.visibleEndpoints` 过滤、去 baseUrl/key） |
| `apiarist_task_submit` | 幂等日志 → `orchestration/scope/create` / `orchestration/scope/pause|resume|stop` / `orchestration/task/create`；知识路径另走 `knowledge/reader/get`、`knowledge/scope/get|set` |
| `apiarist_task_status` | `orchestration/scope/get`（+ 任务视图 + `metrics`） |
| `apiarist_task_result` | `orchestration/scope/get` / 任务结果读取（+ 脱敏 + `metrics` + 预算裁剪） |
| `apiarist_events` | `orchestration/event/list`（游标等待、前缀预算、归属过滤） |
| `apiarist_task_control` | 归属校验 → `orchestration/task/cancel` / `orchestration/task/retry`（+ 幂等回执） |
| `apiarist_knowledge_query` | `knowledge/reader/get`（externalSpecs 节点投影 + 白名单字段） |
| `apiarist_knowledge_propose` | `knowledge/card/create`（draft + provenance=external-agent） |

（具体 RPC 名以 `agent_service` 源码为准；复核时可用 `rg 'calls::|rpc('` 定位。）

## 4. 模型选择链（`resolve.rs`）

1. 任务显式 `model`（**仅当 `policy.allowExplicitModel=true`**；否则提交阶段在 `workflow.rs` 直接 `POLICY_DENIED`）；
2. `role` 绑定（内核角色配置）；3. 默认端点首模型。
- `localOnly=true`/`requireLocalOnly=true`：任务解析结果与默认端点都必须在 `models.localEndpoints`，否则 `MODEL_NOT_LOCAL`（内核写入之前）。
- 解析出的模型显式写进内核任务，避免内核静默回落；retry 前按提交期约束重新预检（回执缺 `localOnly` → 约束未知 → 解析到远端即 `POLICY_DENIED`）。

## 5. 数据存储

- 适配层幂等日志：`journalDir`（仓库外 JSON 文件 + `<sha256>.lock` OS 独占锁；不写内核 DB）。
- 内核：既有 SQLite（`<data_dir>/apiarist.db`）与 `<data_dir>/workspaces/`。
- 新增迁移：**无** DB schema 迁移；policy 配置新增字段 `allowExplicitModel`（布尔，默认 false；未知字段仍拒绝）。
