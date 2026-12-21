# apiarist 对外集成指南

> 面向第三方工具与 agent IDE（Trae / Claude Code / Cursor / 自研编排器等）的统一入口：
> apiarist 的编排能力、RPC 接口、文档、skill 都在这里索引。
> 机器可读清单见同目录 [manifest.json](manifest.json)（由 `scripts/gen_integration_manifest.py`
> 生成；RPC 方法目录与 skill 索引自动提取，编排语义与文档目录需人工同步）。

## 1. apiarist 是什么

apiarist 是本地优先的 agent 工作台：**内核**（`apiarist-core`，唯一权威状态方）+ **桌面视图**
（`apiarist-view`，只读投影）+ **CLI**（`apiarist-cli`）。内核只暴露**一条** loopback WebSocket
RPC 通道（JSON-RPC 2.0 变体），CLI / GUI / 第三方共用同一套方法名。

**「编排」在 apiarist 里有两层，依据文档不同，别引错**（口径同 [AGENTS.md](../../AGENTS.md) §5）：

| 层 | 是什么 | 入口 | 权威文档 |
|---|---|---|---|
| **产品运行时编排** | 内核调度任务 / 定时作业：事件账本、收件箱审批、worktree 隔离 | `orchestration/*` 等 RPC | [tech/15 编排域](../design/tech/15-orchestration-domain.md)、[ADR 0019](../decisions/0019-worktree-multi-agent-collaboration.md)、[ADR 0020](../decisions/0020-agent-execution-api.md) |
| **开发工作流派卡** | apiarist 仓自身的开发任务派给本地模型执行 | `scripts/run_card.py` + `scripts/cards/*.json` | [协作指南](../../CONTRIBUTING.md) |

### 1.1 场景 → 关联读取（服务前按场景加载，不要只读本指南）

| 你要做的事 | 先读这些 |
|---|---|
| 改 / 重构本仓 Rust 代码 | [AGENTS.md](../../AGENTS.md)（红线与门禁）+ [rust-best-practices](../../.agents/skills/rust-best-practices/SKILL.md) + [apiarist-rust-patterns](../../.agents/skills/apiarist-rust-patterns/SKILL.md)（模式选型 / 拆文件） |
| **并发派发任务卡**（开发层） | [apiarist-worktree-isolation skill](../../.agents/skills/apiarist-worktree-isolation/SKILL.md)（git 分支 + worktree）+ 本指南 §4 + manifest `task_card.parallel_discipline`（冲突组分波、执行→反审串行接力、分支 `agent/<任务号>`） |
| **调用编排 RPC / 组 DAG 并行**（产品层） | 本指南 §2–§3（含 §3.1 并行与串行机制）+ manifest `rpc` / `orchestration_flows.parallel_and_serial` |
| **把任务派给本地模型 / 外部 Agent 提交本地任务** | [apiarist-local-model-delegation skill](../../.agents/skills/apiarist-local-model-delegation/SKILL.md) + [本地模型委派提示词](../design/local-model-delegation-prompt.md) + [ADR 0035](../decisions/0035-local-model-fleet-wave-concurrency.md)（先做难度识别与 G1–G7 闸门，再按 DAG 同层波次派发：同波同一模型，波次内可并发，跨模型分波串行） |
| **其他 Agent 接入 / 使用 apiarist（MCP / CLI）** | [apiarist-usage skill](../../.agents/skills/apiarist-usage/SKILL.md) + [使用说明](../design/agent-service-usage.md) + [MCP 接入](../design/agent-service-mcp.md)（10 个工具、调用闭环、错误重试与知识边界；外部 Agent 按需加载） |
| 设计 / 补测试用例 | [apiarist-test-case-design skill](../../.agents/skills/apiarist-test-case-design/SKILL.md) + [rust-test-authoring-spec](../design/rust-test-authoring-spec.md) |
| 界面观测 / 模拟点击 | [apiarist-ui-automation skill](../../.agents/skills/apiarist-ui-automation/SKILL.md) |
| 视觉走查 / 声称「UI 已验证」前 | [design-review-visual](../../.agents/skills/design-review-visual/SKILL.md) + [ui-visual-audit](../../.agents/skills/ui-visual-audit/SKILL.md) |

## 2. 三种接入路径（按成本排序）

### 2.1 CLI 透传（agent IDE 推荐，零握手）

```bash
apiarist rpc project/list '{}'                    # params 可省略，默认 {}
apiarist rpc orchestration/status '{}'
apiarist rpc orchestration/task/list '{"projectId":"<pid>"}'
```

`apiarist rpc <method> ['<json>']` 是通用透传命令，建议先启动独立内核，透传命令打印响应。
另有专用子命令（`apiarist orch` / `apiarist orch task` / `apiarist schedule` / `apiarist permission` /
`apiarist events` 等），完整清单见 `apiarist --help`。

### 2.2 WebSocket 直连（深度集成）

1. 读运行期发现文件 `<data_dir>/endpoint.json`（含端口、令牌和进程信息；Unix 限制文件权限，Windows 注意 ACL）。
   **每次重连必须重读**——内核重启后端口与 token 都会变。
2. 连 `ws://127.0.0.1:<port>/ws`，首帧握手：

   ```json
   {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"token":"<token>"}}
   ```

3. 之后按 `{jsonrpc, id, method, params}` 发请求。注意：**错误码恒为 `-32000`**，
   没有稳定错误码枚举，只能按中文 `message` 文本判定；流式 / 工具 / 授权事件走通知帧。

帧格式、通知时序、方法契约细节见 [tech/03 协议与 API](../design/tech/03-protocol-api.md)（FACT 级）。

### 2.3 Rust 库集成

`apiarist_core::client`：`Client`（请求 / 响应）与 `EventClient`（多路复用订阅通知）。
内核不区分对端是 GUI 还是 CLI。

### 2.4 对外 Agent 服务（受控 MCP stdio / machine-readable CLI）

外部 Agent 不直接持有内核 token，而由本地策略文件授权后通过同一套 10 个工具调用（默认拒绝，按能力开关逐项放开）：

```bash
apiarist mcp serve --config <仓库外策略.toml>                  # MCP stdio server
apiarist agent tools --config <仓库外策略.toml>                # 查看允许工具与 schema
apiarist agent call apiarist_capabilities --json '{}' --config <仓库外策略.toml>
```

接入路径：其他 Agent 按需加载 [apiarist-usage skill](../../.agents/skills/apiarist-usage/SKILL.md)（可执行守则：发现 → 提交 → 跟踪 → 结果/控制/知识）；10 个对外工具各有专项 skill（位于 `.agents/skills/`，名称与工具同名，如 `apiarist-task-submit`；由 `apiarist-usage` 与 manifest 索引）。CLI 速查与调用闭环见[使用说明](../design/agent-service-usage.md)；MCP 客户端配置见 [MCP 说明](../design/agent-service-mcp.md)；工具/错误码见[契约](../design/agent-service-contract.md)；交接包见 [handoff/agent-service](../handoff/agent-service/README.md)。

> 外部 Agent 要通过本服务把任务交给本机本地模型时，先按需加载
> [apiarist-local-model-delegation skill](../../.agents/skills/apiarist-local-model-delegation/SKILL.md)：
> 用 `apiarist_capabilities` / `apiarist_models` 确认授权项目、本地端点与 `maxConcurrency` 后，
> 按 DAG 同一级=波次分层：同一波次所有 LLM 任务显式同一模型，波次内可用 `fanout` / `custom` + `deps` / `pipeline` 并发
> （`concurrency` ≤ min(本波任务数, 5, 策略 `maxConcurrency`)；内核 fleet 闸门同模型 ≤8 并发（`provider::inference_gate`，ADR 0035）是内核 Provider 层限制，不是对外服务上限）；不同模型分属不同波次，用 deps barrier 等上一波全部 `verified` 后放行，
> 不在同一波次混用或同时派发 `qwen3.8-27b`、`qwen4-35b-a3b-iq8r`、`nemochonk-ultra`（`local-lan-57` 单槽 `total_slots=1`，波次并发只能 1）。

## 3. 编排域调用流程

要调用本地模型，优先使用[可执行编排示例](../../CONTRIBUTING.md)：指定隔离项目、任务模型和材料，创建 scope 后查询，内核负责派发、心跳和核对。不要替内置 worker 发声明或写 verdict。CLI 创建作用域使用 `apiarist orch scope new`，批量带依赖用下面的 RPC。
若目标是本机本地模型（`qwen3.8-27b` / `qwen4-35b-a3b-iq8r` / `nemochonk-ultra`），先读 [apiarist-local-model-delegation skill](../../.agents/skills/apiarist-local-model-delegation/SKILL.md)：按 **DAG 同一级=波次** 分层，同一波次所有 LLM 任务显式同一模型，波次内可并发（`concurrency` 取 `1..=min(本波任务数, apiarist 上限 5, 策略 maxConcurrency)`（内核 fleet 闸门同模型 ≤8 并发（ADR 0035）只是 Provider 层限制，不写入对外服务并发公式；`local-lan-57` 单槽，波次并发上限为 1）；`mode` 单层并行用 `fanout`、线性链用 `pipeline`、多层多节点用 `custom` + 显式 `deps`）；不同模型放到下一层波次并用 deps barrier 串行放行，不在同一波次混用或同时派发不同模型；同一时刻只保留一个活跃 scope。外部 Agent 服务受策略 `maxConcurrency` / `maxTasksPerWorkflow` 约束，以 `apiarist_capabilities` 返回值为准。内核的进程级 fleet 闸门（`provider::inference_gate`，ADR 0035 修订 ADR 0033 D3）按 `base_url` 分组限制同模型 ≤8 并发、不同模型等待当前模型在途归零，但不读取 DAG，不替代派发层的同波同模型纪律。

完整方法目录见 [manifest.json](manifest.json) 的 `rpc` 与 `orchestration_flows` 段。
典型时序：

```text
orchestration/scope/create（可带 tasks[]）→ 按需 task/create → task/list
  → 调度执行 → task/heartbeat（续租，停跳视为失联）
  → task/artifact（交付产物）→ task/claim（提交完成声明 + 证据）
  → 内核机械验证 / LLM 核对 → task/verdict（verified | failed）
人工介入：task/await ↔ task/resume、task/answer
追状态：  orchestration/event/list（事件账本）、events/since（增量游标）
```

高频方法的关键参数（完整契约以 dispatch 源码为准）：

| 方法 | 关键参数 |
|---|---|
| `orchestration/scope/create` | `projectId`、`name`、`mode`（fanout\|pipeline\|copilot\|custom）、`joinSemantics`（all\|any\|quorum）、`isolation`、`maxTasks`、`concurrency`、`budget`、`tasks[]`（含 DAG 依赖） |
| `orchestration/task/create` | `scopeId`、`title`（必填）、`description`、`model`、`role`、`parentSessionId`、`kind`、`command` |
| `orchestration/task/list` | `scopeId` 或 `projectId` |
| `orchestration/task/heartbeat` | `taskId`（返回 `leaseUntil`） |
| `orchestration/task/artifact` | `taskId`、`artifact`（缺失即报错） |
| `orchestration/task/claim` | `taskId`、`claim`（完成声明）、`evidence[]` |
| `orchestration/task/verdict` | `taskId`、`verdict`（verified\|failed）、`actor`、`note` |

### 3.1 并行与串行机制（核心调度语义）

内核负责调度，并行与串行由 `orchestration/scope/create` 的参数决定，参见 manifest 的 `orchestration_flows.parallel_and_serial`。

**① mode 决定 DAG 边**（`orchestrator 域`）：

| mode | 依赖边 | 适用 |
|---|---|---|
| `fanout`（默认） | 无边，全部任务并行 | 任务彼此独立，吃满 `concurrency` 并行度 |
| `pipeline` | 线性链 0→1→2…，全串行 | 逐步深化的接力；**下游 worker 自动收到直接上游的完成声明与产物摘录**，上下文传递是机制内置的 |
| `copilot` | 暂等同 fanout（留位） | — |
| `custom` | `tasks[].deps` 显式声明上游下标，任意 DAG | 部分并行部分串行；入图前检环，成环整体拒绝（零写入） |

**② 依赖门控与失败传播**（`orchestrator/gating.rs`）：ready 集只含「**全部上游
verified**」的 pending 任务，无边任务恒 ready；上游 verified 才算活，
failed / cancelled / skipped（含传递闭包）算死——传递不可达的下游自动置 `skipped`
并落终态事件，保证 scope 必然收敛。**给模型的含义：并行度靠「少声明依赖 + 调大
concurrency」获得，串行靠 deps / pipeline 表达，不要自己 sleep 轮询等上游。**

**③ 并发上限**：同一 scope 内 running 任务数达到 `concurrency` 后，ready 任务留到
下一轮 tick 再启动；`kind=human` 决策节点不占并发额度。

**④ 双时钟**：租约 `budget.leaseMs` 靠心跳续期，进度预算 `budget.budgetMs` 用于判断进展。等待授权、人工节点、模型调用有不同挂起规则。不要把预算当成模型回答的整轮超时。参数可能被限幅，按实际回读和事件判断。

**⑤ joinSemantics 收敛阈值**：全部任务终态后判定——`all` 全部 verified 才 done
（默认）、`any` 至少 1 个、`quorum` 达 `budget.quorum` 个（未配置则多数决）。
不满足阈值 scope 判 failed。多候选采样 / 冗余执行场景用 `any` / `quorum`。

**⑥ 失败重试**：`orchestration/task/retry` 仅对 failed / cancelled 生效，epoch 推进
做 fencing（旧 worker 的迟到产物按 `late_artifact` 丢弃）。

custom 模式 DAG 示例（①②③⑤ 组合出「两并行 → 汇聚 → 验证」）：

```bash
apiarist rpc orchestration/scope/create '{
  "projectId": "<pid>", "name": "重构波次", "mode": "custom",
  "concurrency": 2, "joinSemantics": "all", "isolation": "worktree",
  "budget": {"leaseMs": 30000, "budgetMs": 18000, "windowMs": 1500},
  "tasks": [
    {"title": "拆纯函数层", "kind": "llm", "description": "…", "deps": []},
    {"title": "接线 RPC",   "kind": "llm", "description": "…", "deps": []},
    {"title": "跑全量回归", "kind": "command", "command": "cargo test --workspace", "deps": [0, 1]}
  ]
}'
```

前两项无边并行（受 concurrency=2 约束），第三项在两者 verified 后才具备运行条件。**依赖不会自动合并两个分支**，该命令只测它实际所在的工作树，不能替代显式合并后的全量回归。
`isolation=worktree` 时每个任务独享 worktree，并行任务互不踩文件，由内核记账提交到
任务分支（合并回主线仍须收件箱人工批准）。

配套域：**定时** `orchestration/schedule/*`（绑定行业包修订版本）；**审批**
`inbox/*` + `permission/*`；**隔离** `worktree/*`（合并必须进收件箱人工批准）；
**导出 / 混沌** `orchestration/export`、`orchestration/chaos*`。

## 4. 任务卡派发协议（开发工作流层）

这是仓外开发脚本 `scripts/run_card.py` 的协议，直接使用其自身端点环境变量，不等同于 §3 的内核编排或私有 provider 配置。以下为开发卡片字段（样例见 `scripts/cards/*.json`，
同步收录在 [manifest.json](manifest.json) 的 `task_card` 段）：

- **卡字段**：`id` / `crate` / `mode`（patch\|analysis）/ `title` / `goal` /
  `goal_constraints` / `facts` / `where` / `read`（源码窗口）/ `anchors`（逐字锚点，
  唯一命中否则整卡作废）/ `files_allow` / `forbid` / `must_contain` / `blocks_hint` /
  `max_blocks` / `spec` / `selfcheck` / `dispatch_channel`。
- **输出收据**（JSON）：`changed_files` / `edits`（SEARCH/REPLACE 块）/
  `verification`（自述，仅参考）/ `leftovers`。
- **端点环境变量**：`APIARIST_CARD_API` / `APIARIST_CARD_MODEL` / `APIARIST_CARD_MAX_TOKENS`
  （默认 32768，显式配置也须为 32768）。
- **并行 / 串行纪律**（同步收录在 manifest 的 `task_card.parallel_discipline`）：
  按**冲突组分波**派发——会改同一批文件的卡不在同一波；并发卡各自开独立 worktree 与任务分支
  （分支 `agent/<任务号>`，worktree 落 `<repo>/.worktrees/`，操作见
  [git-worktree-isolation-spec](../design/git-worktree-isolation-spec.md) 与
  `apiarist-worktree-isolation` skill）；**执行 → 反审是串行接力**，执行者与审查者必须
  是两个独立会话；不跨模型并发大批量（共享 GPU），卡间依赖用任务台账的依赖图表达。
- **纪律**：代码交付按 AGENTS §1 过固定与条件门禁，
  不以模型自述为准；协调、校对与验收见 [协作指南](../../CONTRIBUTING.md)。

## 5. 文档索引

与 [manifest.json](manifest.json) 的 `docs` 段同源。先按问题选择入口；技术参考仅还原当时设计，DEMO 不是发布证据。

| 路径 | 职责 | 状态 |
|---|---|---|
| [README.md](../../README.md) | 项目说明、私有配置与启动 | 入口 |
| [docs/README.md](../README.md) | 文档地图与冲突裁决 | 入口 |
| [CONTRIBUTING.md](../../CONTRIBUTING.md) | 协作与编排校对模板 | 约定 |
| [docs/operations.md](../operations.md) | 使用与排障 | 运行 |
| [docs/requirements/development-guide.md](../requirements/development-guide.md) | 现行 FR / NFR 与开发追溯 | 基线 |
| [docs/requirements/ui-specification.md](../requirements/ui-specification.md) | 原生界面与既有场景 | 现状快照 |
| [docs/requirements/ui-v2-contract.md](../requirements/ui-v2-contract.md) | V2 目标与验收 | DESIGN |
| [docs/requirements/ui-v2.20.md](../requirements/ui-v2.20.md) | V2.20 设计定稿与操作步骤 | DESIGN |
| [docs/design/apiarist-ui-v2.20.html](../design/apiarist-ui-v2.20.html) | V2.20 离线交互稿 | DEMO |
| [docs/requirements/ui-v2-handoff.md](../requirements/ui-v2-handoff.md) | UI 与知识投影开发交接 | 入口 |
| [docs/architecture.md](../architecture.md) | 内核与客户端职责 | 基线 |
| [docs/design/tech/README.md](../design/tech/README.md) | 技术分册适用范围 | 入口 |
| [docs/decisions/0021-knowledge-verdict-w1.md](../decisions/0021-knowledge-verdict-w1.md) | 知识裁决范围 | 裁定 |
| [docs/decisions/0022-model-pairing.md](../decisions/0022-model-pairing.md) | 模型配对 | 裁定 |
| [docs/decisions/0023-portable-portal-form.md](../decisions/0023-portable-portal-form.md) | 便携形态和分阶段平台 | 裁定 |
| [docs/decisions/0024-knowledge-current-tree.md](../decisions/0024-knowledge-current-tree.md) | 当前知识树目标与实施边界 | DESIGN |
| [docs/decisions/0025-knowledge-identity.md](../decisions/0025-knowledge-identity.md) | 问题身份、出处与采纳 | 裁定 |
| [docs/decisions/0026-knowledge-publication.md](../decisions/0026-knowledge-publication.md) | 当前版发布与恢复 | 裁定 |
| [docs/decisions/0027-knowledge-visibility.md](../decisions/0027-knowledge-visibility.md) | 共享读取与模型可见范围 | 裁定 |
| [docs/decisions/0028-knowledge-sharing.md](../decisions/0028-knowledge-sharing.md) | 多 Spec 引用、拆并与导出 | 裁定 |
| [docs/design/tech/18-knowledge-current-tree.md](../design/tech/18-knowledge-current-tree.md) | 知识投影开发流程与回放验收 | DESIGN |
| [docs/research/knowledge-k05-acceptance.md](../research/knowledge-k05-acceptance.md) | 本机知识回读、采纳与发布 RPC | 实测 |
| [docs/research/knowledge-k06-acceptance.md](../research/knowledge-k06-acceptance.md) | 会话知识授权 RPC 与出站复验 | 实测 |
| [docs/research/knowledge-k07-acceptance.md](../research/knowledge-k07-acceptance.md) | 编排知识授权 RPC 与多轮复验 | 实测 |
| [docs/research/knowledge-k08-acceptance.md](../research/knowledge-k08-acceptance.md) | 知识候选来源、会话授权与自动回放 | 实测 |
| [docs/research/knowledge-k09-acceptance.md](../research/knowledge-k09-acceptance.md) | 多 Spec 发布、引用与导出复验 | 实测 |
| [docs/research/knowledge-native-acceptance.md](../research/knowledge-native-acceptance.md) | 原生知识工作流与授权复验 | 实测 |
| [docs/research/knowledge-live-acceptance.md](../research/knowledge-live-acceptance.md) | 原生视图与真实内核联调 | 实测 |
| [docs/research/knowledge-reshape-acceptance.md](../research/knowledge-reshape-acceptance.md) | 原生知识节点拆分与合并复验 | 实测 |
| [docs/research/knowledge-inbox-contract.md](../research/knowledge-inbox-contract.md) | 未归类候选基线与反例 | 实测 |
| [docs/research/requirement-sources-acceptance.md](../research/requirement-sources-acceptance.md) | 需求来源手动标记与关联复验 | 实测 |
| [docs/research/requirement-sources-native.md](../research/requirement-sources-native.md) | 原生需求来源与失效回包复验 | 实测 |
| [docs/research/workbench-v2-baseline.md](../research/workbench-v2-baseline.md) | 原生工作台切换与窄窗基线 | 实测 |
| [docs/design/tech/19-knowledge-k01.md](../design/tech/19-knowledge-k01.md) | 知识投影兼容矩阵与迁移预演 | DESIGN |
| [docs/design/tech/03-protocol-api.md](../design/tech/03-protocol-api.md) | 线协议：传输 / 帧 / 握手 / 方法契约 / 通知 / 错误 | 技术参考 |
| [docs/design/tech/07-tools-and-mcp.md](../design/tech/07-tools-and-mcp.md) | 内建工具与 MCP 接入契约 | 技术参考 |
| [docs/design/tech/15-orchestration-domain.md](../design/tech/15-orchestration-domain.md) | 编排域：对象与表 / 状态机 / 双时钟 / 调度 / outbox | 技术参考 |
| [docs/decisions/0002-host-and-protocol.md](../decisions/0002-host-and-protocol.md) | 宿主与协议裁定（ACP 单通道） | 裁定 |
| [docs/decisions/0010-mcp-client-integration.md](../decisions/0010-mcp-client-integration.md) | MCP 客户端集成裁定 | 裁定 |
| [docs/decisions/0019-worktree-multi-agent-collaboration.md](../decisions/0019-worktree-multi-agent-collaboration.md) | 产品运行时 worktree 多 agent 协作裁定 | 裁定 |
| [docs/decisions/0020-agent-execution-api.md](../decisions/0020-agent-execution-api.md) | agent 执行 API 统一裁定（run_turn 唯一实现） | 裁定 |
| [docs/design/git-worktree-isolation-spec.md](../design/git-worktree-isolation-spec.md) | 开发工作流层 worktree 隔离规范（仓外派卡用） | DESIGN |
| [docs/design/worktree-collab-spec.md](../design/worktree-collab-spec.md) | 产品运行时层 worktree 实现契约 | DESIGN |
| [docs/design/worker-execution-spec.md](../design/worker-execution-spec.md) | worker 执行规范 | DESIGN |
| [docs/design/orch-task-granularity-spec.md](../design/orch-task-granularity-spec.md) | 编排任务粒度规范 | DESIGN |
| [docs/design/local-model-delegation-prompt.md](../design/local-model-delegation-prompt.md) | 本地模型社区发现与专项任务委派提示词（v2.3，DAG 波次并发） | DESIGN |
| [docs/decisions/0033-local-model-delegation-routing-and-single-flight.md](../decisions/0033-local-model-delegation-routing-and-single-flight.md) | 本地双模型委派：角色绑定优先 / 内置 prompt / 推理闸门（D3/D4 由 ADR 0035 修订） | 裁定 |
| [docs/decisions/0035-local-model-fleet-wave-concurrency.md](../decisions/0035-local-model-fleet-wave-concurrency.md) | 本地模型 fleet 波次并发：每波单模型 / 同模型 8 并发 / 按网关模型互斥 | 裁定 |
| [docs/design/rust-test-authoring-spec.md](../design/rust-test-authoring-spec.md) | Rust 测试编写规范（分层 / 命名 / 反模式） | DESIGN |
| [docs/plugin-and-capability-boundary.md](../plugin-and-capability-boundary.md) | 插件 / Skill / MCP 能力边界设计稿 | DESIGN |
| [docs/decisions/0032-external-agent-service.md](../decisions/0032-external-agent-service.md) | 对外 Agent 服务（本地 MCP stdio + machine-readable CLI）裁定 | 提案 |
| [docs/design/agent-service-architecture.md](../design/agent-service-architecture.md) | 对外 Agent 服务架构、生命周期与安全边界 | DESIGN |
| [docs/design/agent-service-contract.md](../design/agent-service-contract.md) | 对外 Agent 服务 10 工具、信封、错误码契约 | DESIGN |
| [docs/design/agent-service-mcp.md](../design/agent-service-mcp.md) | MCP stdio 接入与客户端配置 | 入口 |
| [docs/design/agent-service-usage.md](../design/agent-service-usage.md) | 外部 Agent 调用闭环与运行限制 | 入口 |
| [docs/design/agent-service-acceptance.md](../design/agent-service-acceptance.md) | 对外 Agent 服务实测验收与门禁记录 | 实测 |
| [docs/design/agent-service-test-cases.md](../design/agent-service-test-cases.md) | 对外 Agent 服务用例清单与符合性 | 实测 |
| [docs/design/agent-service-traceability.md](../design/agent-service-traceability.md) | 对外 Agent 服务需求追踪 | 基线 |
| [docs/handoff/agent-service/README.md](../handoff/agent-service/README.md) | 对外 Agent 服务交接包与验收清单 | 入口 |
| [docs/handoff/agent-service/external-agent-prompt.md](../handoff/agent-service/external-agent-prompt.md) | 外部 Agent 接入提示词（可直接投喂） | 入口 |
| [docs/handoff/agent-service-review/README.md](../handoff/agent-service-review/README.md) | 对外 Agent 服务独立复核交接包（基线/能力矩阵/追踪表） | 入口 |
| [docs/research/agent-service-efficiency.md](../research/agent-service-efficiency.md) | 对外 Agent 服务成本与效率对照实测（需求 §14） | 实测 |
| [AGENTS.md](../../AGENTS.md) | agent 工作约定：红线 / 提交门禁 / 编码惯例 | 约定 |

## 6. skill 索引

仓内 skill 位于 `.agents/skills/`（frontmatter 的 `description` 即触发条件，
下表只列常用项，完整清单及描述见 [manifest.json](manifest.json) 的 `skills` 段）：

| skill | 用途 | 路径 |
|---|---|---|
| rust-best-practices | Rust 新写、重构与审查前必读 | [.agents/skills/rust-best-practices/SKILL.md](../../.agents/skills/rust-best-practices/SKILL.md) |
| apiarist-rust-patterns | Rust 设计模式选型、模块重构与大文件拆分 | [.agents/skills/apiarist-rust-patterns/SKILL.md](../../.agents/skills/apiarist-rust-patterns/SKILL.md) |
| apiarist-test-case-design | 测试用例设计与自动化落地（先清单后代码） | [.agents/skills/apiarist-test-case-design/SKILL.md](../../.agents/skills/apiarist-test-case-design/SKILL.md) |
| apiarist-ui-automation | GPUI 界面无头观测与点击模拟 | [.agents/skills/apiarist-ui-automation/SKILL.md](../../.agents/skills/apiarist-ui-automation/SKILL.md) |
| apiarist-worktree-isolation | 多 agent 并发派卡的 git 分支 + worktree 隔离操作手册（含主线同步、冲突裁定、push/PR 边界） | [.agents/skills/apiarist-worktree-isolation/SKILL.md](../../.agents/skills/apiarist-worktree-isolation/SKILL.md) |
| apiarist-local-model-delegation | 本地模型派发原则：难度识别、角色/模型路由、粒度闸门、DAG 同级波次单模型并发（同波同模型、波次内可并发、跨模型分波）与失败诊断（外部 Agent 按需加载） | [.agents/skills/apiarist-local-model-delegation/SKILL.md](../../.agents/skills/apiarist-local-model-delegation/SKILL.md) |
| apiarist-usage | 其他 Agent 使用 apiarist：MCP/CLI 10 工具调用闭环、幂等与错误处理、本地模型波次约束、知识边界（外部 Agent 按需加载；并索引下列 10 个工具专项 skill） | [.agents/skills/apiarist-usage/SKILL.md](../../.agents/skills/apiarist-usage/SKILL.md) |

对外 Agent 服务的 10 个工具各有一份专项 skill，按需加载：`apiarist-capabilities`、`apiarist-project-list`、`apiarist-models`、`apiarist-task-submit`、`apiarist-task-status`、`apiarist-task-result`、`apiarist-events`、`apiarist-task-control`、`apiarist-knowledge-query`、`apiarist-knowledge-propose`（位于 `.agents/skills/` 同名目录，说明见 [manifest.json](manifest.json) 的 `skills` 段）。
| design-review-visual | 七维视觉质量走查与严重度分级 | [.agents/skills/design-review-visual/SKILL.md](../../.agents/skills/design-review-visual/SKILL.md) |
| ui-visual-audit | 声明「UI 已验证」前的二次全屏扫描纪律 | [.agents/skills/ui-visual-audit/SKILL.md](../../.agents/skills/ui-visual-audit/SKILL.md) |

`scripts/run_card.py` 自动附加[派卡规则](../../.agents/skills/rust-best-practices/references/card.md)。直接调用编排 RPC 时由调用方按[协作指南 §3](../../CONTRIBUTING.md)显式加入任务描述。

### 6.1 跨宿主发现与适配

`.agents/skills/` 是仓内**唯一真相源**（Agent Skills 规范约定的跨工具目录，理由见
[ADR 0034](../decisions/0034-host-neutral-agent-skills.md)）。外部宿主的默认技能目录各自专有，
按宿主加一层本地适配即可，不复制第二份真相源：

| 宿主 | 项目级技能目录 | 本仓处理 |
|---|---|---|
| Codex | `.agents/skills/` | 原生命中真相源，无需适配 |
| Trae | `.agents/skills/`（启用 `.agents` 技能目录开关）或 `--host trae` 生成的适配目录 | 原生命中；旧版或需要覆盖时运行同步脚本 |
| Claude Code | `.claude/skills/` | 运行同步脚本生成 `.claude/skills/` 适配副本 |
| WorkBuddy | `.workbuddy/skills/` | 运行同步脚本生成 `.workbuddy/skills/` 适配副本 |

```bash
python3 scripts/sync_agent_skills.py --host all              # copy 适配副本（默认，跨平台）
python3 scripts/sync_agent_skills.py --host claude --mode link  # 符号链接 / Windows 目录联接
python3 scripts/sync_agent_skills.py --host all --check      # 校验适配副本是否漂移
```

适配目录只作本地缓存（已列入 `.gitignore`），不提交副本，也不要直接编辑副本；
其它宿主用 `--dest <目录>` 扩展。外部 Agent 若不做原生目录扫描，可直接按
[manifest.json](manifest.json) 的 `skills[].path` 发现并读取真相源。

## 7. 安全红线（调用前必读）

- **审批超时排序**：内核授权审批超时 300s（`permission::ask::APPROVAL_TIMEOUT_SECS`）。
  任何覆盖审批等待的客户端超时（fetch / 心跳 / 轮次）必须**严格大于**它，
  否则会把仍在等待的请求渲染成假终态。
- **不得绕过门禁**：`git commit --no-verify` 仅限用户明确要求；固定与条件门禁见
  [AGENTS.md](../../AGENTS.md) §1。
- **项目作用域隔离**：编排、定时、资产、会话、审计日志均按项目隔离，跨项目操作先切作用域。
- **审计只追加**：事件账本与审计日志不可更新 / 删除。
- **写意图单写者**：共享路径写操作先登记 write intent，冲突直接拒绝。
- **合并走审批**：worktree 合并、资产删除等敏感动作一律进收件箱，人工批准后才执行。

## 8. 防漂移

`manifest.json` 的 `rpc` / `skills` 段由脚本从源码提取。改了 dispatch 域文件或
`.agents/skills/` 后重新生成：

```bash
python3 scripts/gen_integration_manifest.py          # 重新生成
python3 scripts/gen_integration_manifest.py --check  # 只校验漂移（CI / 派发前自查）
```

脚本同时自检本指南与 manifest 引用的仓库内路径是否存在。`--check` 不进 pre-commit
（五条门禁保持不变）。
