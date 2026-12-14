# apiarist 编排完成路线：审计化权限 + DAG 调度 + 角色路由（任务卡台账）

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 日期：2026-12-06。
> 用法：每张任务卡是一次完整的「模型会话」单元——输入卡片 + 卡内列出的文件，输出一次可过门禁的改动。
> 派发口径见 README「本地模型任务派发」：可派 = 机械搬移 / ≤3 源文件 / ≤400 行；禁派 = 改 RPC 语义、
> 改 UI 行为、内核逻辑、DB 迁移、unsafe、并发语义、>5 文件 / >600 行。
> 交付门禁五条：`cargo test --workspace`（基线 **652**，2026-12-07 worktree 隔离波收口后口径
> （636 + worktree 隔离波净增 16；期间该模块曾被并行会话临时移除 −12，后按 ADR 0019 重新实现））、
> `cargo fmt --all -- --check`、
> `cargo clippy --workspace --all-targets -- -D warnings`、`bash scripts/check_rs_lines.sh`、
> `python3 scripts/unwrap_scan.py --gate`。

---

## 0. 决策记录（用户四条，2026-12-06）

1. **权限拦截 → 审计**。事前拦截绝大部分情况拦不住，反而限制模型能力；worker 会话改为
   「免确认 + 全程审计」。**主会话审批门原样不动**，本次只放开无人值守的 worker 会话。
2. **大任务块的表达是 DAG，不是运行中递归裂变**。模型派发一个包含调研、开发、审核、review、
   重构等流程性任务的大块时，应构建有向无环图（串行 + 并行），用生产-消费模型从 DAG 遍历出
   待执行队列。**worker 不再获得 `orch_create`**（原 C14 generation 递归防护整卡作废）。
3. **角色 → 模型路由**。参考 oh-my-opencode 的角色定位（Sisyphus 主编排 / Oracle 架构评审 /
   Librarian 文档检索 / Explore 快速搜索，各角色配置模型与权限），由人基于配置指定哪些模型
   做哪些事；支持行业角色包导入细分。
4. **不做工期评估**。只按最合理的技术路线与实现方式推进。

---

## 1. 基线事实（2026-12-06 实测，证据 = 文件:行）

| 项 | 现状 | 证据 |
|---|---|---|
| 调度主循环 | ticker 500ms（`TICK_MS`），单 tick 推进单 scope | `orchestrator/consts.rs:7`、`lifecycle.rs:73-95`、`tick.rs:15` |
| 候选挑选 | `list_tasks` 全量拉出后 Rust 侧过滤 pending | `tick.rs:160-166`、`state/orchestration_schedules.rs:243-260` |
| 原子 claim | `start_task`：`UPDATE tasks SET status='running' … WHERE id=?1 AND status='pending'` | `orchestration_schedules.rs:263-272` |
| 并发限流 | 无信号量/channel，纯内存计数 `running >= scope.concurrency` 即 break | `tick.rs:162-166` |
| 依赖边 | **不存在**。`scope.mode` 仅创建时校验 + `orch_status` 展示，调度器从不消费 | `tools/orch/create.rs:26`、`tools/orch/status.rs:52` |
| schema | `SCHEMA_VERSION = 23`（v23 加 `tasks.kind`/`tasks.command`）；迁移机制 = `schema_version` 表 + `if current < N` 链 | `state/schema_base_migrations.rs:1,106-109`、`state/migrations.rs:9-158` |
| 终态收敛 | 全终态判定 → done/failed；终态集在 policy 纯函数 | `tick.rs:195-226`、`policy.rs:11-32` |
| 重启恢复 | `status=="awaiting"` **一律转 failed**（授权只在内存），并写 dedupe_key `restart-awaiting-{id}` | `orchestrator/lifecycle.rs:97,117,127` |
| status 取值面 | `tasks.status` **有 CHECK**（v7 建表即有 8 值白名单，此后未重建）→ 新增状态值**需重建表扩 CHECK**；`tasks.kind` 也有 CHECK（`llm`/`command`，v23）→ 扩值同样需重建。两项可合并进 v24 同一次重建 | `schema_migrations_v7_v10.rs:28-29`、`schema_base_migrations.rs:107` |
| worker 执行 | 单次补全：`tools: None`、tool_calls 被 `_ => {}` 丢弃、120s 超时；跑在临时 `worker: {title}` 会话（执行完 close，**永无消息历史**） | `worker/complete.rs:29,41`、`orchestrator/dispatch.rs:37-50,61` |
| worker 上下文 | 仅 project_id / scope.name / mode / concurrency / task.title 五字段 | `worker/prompts.rs:9-29` |
| command worker | 已「免确认 + 审计」：直接 spawn + `orch.command` 审计 + 有界捕获（头 64KB/尾 16KB/600s） | `worker/command.rs:22-25,61-74,164-172` |
| fs 工具审批门 | `gate_fs → authorize → broker.ask`；免确认唯一依据 `covers_path(working_dir)` | `tools/fs/gate.rs:22,34`、`tools/auth.rs:26`、`permission/path_scope.rs:45` |
| 审批超时 | 内核 `APPROVAL_TIMEOUT_SECS = 300`（AGENTS.md §4：等审批通道超时须严格大于它） | `permission/ask.rs` |
| 通知 | 拉模式：调度 tick 把终态计数写成父会话 kind="system" 消息；仅计数无明细；无 parent_session_id 静默跳过；重启建基线不回补 | `orchestrator/notify.rs:24-29,60,71-100` |
| 工具创建面 | `orch_create` 支持 `tasks[{title,kind,command,model}]`，`MAX_TASKS=5` | `tools/orch/mod.rs:23-25`、`tools/orch/create.rs:98-105` |
| RPC 创建面 | `orchestration/scope/create` **不解析 tasks、source 硬编码 "manual"**；`orchestration/task/create` **kind 硬编码 "llm"** | `endpoint/dispatch/orchestration_scope_edit.rs:70-124`（:105）、`orchestration_scope_lifecycle.rs:177` |
| 事件过滤 | 前端筛最近 50 条快照，无服务端过滤 | `ui/app/orch_event_log.rs`（Phase 2 交付） |
| 模型注册 | `model_endpoints` 单表（models 清单在 `models_json`），无独立 models 表；解析 `resolve_for(model)` 按清单含名 → 默认端点首模型 | `schema_base_migrations.rs:28-37`、`models.rs:21-117`、`worker/backend.rs:55-80` |
| 角色配置面 | **完全没有**。只有 `tasks.model` 一列 | 全仓 grep role 零命中 |
| settings KV | `settings(key, value_json, updated_at)` + 类型化校验层 specs | `schema_base_migrations.rs:193-197`、`state/settings_kv.rs:9,21`、`settings.rs:38` |
| 编排 skill | 内嵌常量 `ORCH_SKILL_MD`，`ORCH_SKILL_VERSION = "1.1.0"`，运行时落盘 `<data_dir>/skills/orchestration/SKILL.md` | `capability/builtin_skill.rs:20,25-63,66-80` |
| 主对话工具循环 | loop{build→stream→collect_round→persist→判停→run_tool_batch}，上限 `MAX_TOOL_ROUNDS` | `endpoint/prompt.rs:208-289`（:285） |
| 多模态 | 全仓 `image/multimodal/base64` 零命中；`ChatMessage.content: String`；messages 表无图片字段 | `provider/types.rs:8-10` |

---

## 2. 技术路线

### 2.1 worker 权限审计化（决策 1）

command worker 已经是目标形态（免确认 + `orch.command` 审计），只有 fs 类工具还卡在
`gate_fs → broker.ask`，而 worker 会话无人应答，必然等满 300s 判否。路线：

- `ToolEnv` 增加审批旁路标志（如 `audit_only: bool`），构造点在 worker 派发路径；
  `gate_fs` 见旁路标志跳过 `broker.ask`，改为每次工具调用落 **`orch.worker.tool` 审计事件**
  （工具名、截断 args 摘要、task_id / scope_id / worker_session_id、结果摘要）。
- **主会话审批门一行不改**；AGENTS.md §4 超时排序在 worker 侧自然消失（不再有审批等待）。
- `working_dir` 保留为 `run_script` 的 cwd 与审计字段，不再是放行判据。
- 事后完整回溯替代事前干预；审计与 command 审计同库同表体系（`audit::record`）。

### 2.2 编排 DAG 化（决策 2）

调度骨架不动（tick 即生产者、`start_task` 原子 claim 即领取、`executing` 集即消费去重），
只补「边」这一层：

- **v24 迁移**新表：

  ```sql
  CREATE TABLE task_deps (
    scope_id   TEXT NOT NULL,
    task_id    TEXT NOT NULL,   -- 下游
    depends_on TEXT NOT NULL,   -- 上游 task id
    PRIMARY KEY (task_id, depends_on)
  );
  CREATE INDEX idx_task_deps_upstream ON task_deps(depends_on);
  ```

  登记点三处：`schema_base_migrations.rs`（SCHEMA_VERSION=24 + MIGRATION_V24）、
  `state/migrations.rs` 的 `if current < 24` 链、`state/backup_maintenance.rs` 副本登记。
- **新终态 `skipped`**（上游失败/跳过 → 下游传递不可达）：内核终态集
  `orchestrator/policy.rs:11-13` 与视图白名单 `ui/app/orch_labels.rs::task_is_terminal`
  两份同步加，**互指注释**（沿用 C6 成对约定）。
- **创建校验**：入图前 Kahn 拓扑排序检环，成环即拒，校验文案列出环上任务标题；
  `deps` 用 tasks 数组下标引用（模型最易生成、无歧义）。
- **mode 语义落地**（从纯展示字符串变成真实调度语义）：

  | mode | 边生成 |
  |---|---|
  | pipeline | 自动线性链 `0→1→2…` |
  | fanout | 无边，全并行 |
  | custom | `tasks[].deps:[i,…]` 显式给边 |
  | copilot | 暂等同 fanout，留位 |

- **调度**：tick 候选筛选加依赖门控（存在未终态-非 verified 上游的 pending 任务不进 ready）；
  `start_task` / `executing` / worker 派发不动。上游失败时在**同一事务**里把传递不可达的下游
  置 `skipped` 并逐个落 `category="terminal"` 事件——收敛判定只看「全终态」，无需改。
  事件驱动下轮 tick（≤500ms）自然重扫出新 ready 集，不引入新唤醒通道。
- **递归处理**：worker 工具白名单 = `tools::definitions()` 全集 + MCP，**排除 `orch_create`**；
  `orch_status`（读编排状态）保留给 worker。原 C14 generation 深度防护作废。
- **上限**：工具面 `MAX_TASKS=5` 对 DAG 太小，随 C2 放开到 `scope.max_tasks`
  （schema CHECK 已允许 1..=64）。

### 2.3 角色 → 模型路由（决策 3）

不建新表，复用 settings KV。参考 oh-my-opencode 的 `agents: {role: {model, prompt}}` 形态：

- 键 `orch.roleBindings`，value_json：

  ```json
  { "version": 1, "roles": [
    { "role": "research", "name_zh": "调研", "model": "…", "prompt": "…", "source": "builtin" }
  ]}
  ```

  内置起步四档：`research` 调研 / `implement` 实现 / `review` 审查 / `refactor` 重构；
  行业角色包 = 同构 JSON 经 RPC 导入落同一键（`source:"imported"`）。
- 解析链（扩 `worker/backend.rs::resolve_for`）：
  **`task.model` 显式 > `task.role → 角色绑定模型` > 建编排会话模型 > 默认端点**；
  绑定的模型名在 `models_json` 清单找不到时 `log::warn` 回落，不硬失败。
- `TaskSpec` 加 `role` 字段（`orch_create` / RPC `tasks[]` 同步接受）；
  角色 prompt 片段拼进 `worker/prompts.rs` 上下文——worker 从「只知道标题」变成
  「知道扮演什么角色、交付标准是什么」。
- vlm 顺带解一半：角色绑定天然允许把 `vision` 角色绑到 vision 模型；图片字节传输仍需
  provider `content: String` 改造（见 C16，独立工程，不阻塞其余）。

### 2.4 通知 / 事件过滤 / 创建面对齐（既有缺口）

- 通知消息带最多 3 条终态明细（标题 + 状态），其余只给计数；DAG 上线后再带 ready/skipped。
- **收件人路由（§5 第 2 条已裁定）**：scope 加 `notify_session`（并入 v24），手动创建取父会话、
  schedule 创建取"建规则的会话"；为空 → 进收件箱 + warn，**不再静默跳过**；路由只看该字段不看
  `source`。「收敛即自动起一轮」= **D9**（推送唤醒，本期唯一唤醒触发点）。
- 事件日志改服务端按 category 过滤（新增带过滤方法，不动既有 17 处调用签名）。
- RPC 创建面补齐 tasks/kind/command，与 `orch_create` 对齐——P0 三项缺口的根源就是
  「建的能力只有模型面做了，RPC 面没跟上」。

### 2.5 人机决策节点与后续节点动态派生（append-only，2026-12-06 追加）

流程性 DAG 里有些节点天然需要用户拍板（技术方案选型、业务规则确认）。语义：

- `kind="human"` 节点到 ready 后进入 **`awaiting_input`**（新状态）——向用户呈现**问题 + 选项**
  （编排页抽屉 + 收件箱冒泡，走审批卡/plan 卡同一条冒泡通路），调度不派发 worker；
  用户作答并确认后，以决策节点为起点**向下派生后续节点**（新 task + 新边），
  审计走 `dag.derived` 事件，**不引入 dag_epoch 列**。
- **A1 · 为什么是新的 `awaiting_input` 而不是复用 `awaiting`**：`awaiting` 现在是「等内存授权」——
  `recover_on_start` 见它一律转 failed（`orchestrator/lifecycle.rs:97,117,127`）、审批超时 300s
  判否、视图文案「等授权」（`ui/app/orch_labels.rs:32`）。而「等人」必须**跨重启存活**
  （否则进程一崩用户的问题凭空蒸发）、无超时、文案「待用户」。两者在**重启恢复 / 超时 /
  冒泡 / 收敛判定**四处行为完全相反，复用即每处 `if kind=="human"`。业界无先例混用：Camunda
  用独立 user task、Argo 有独立 `Suspended` phase、Temporal 的 signal-wait 与 worker 重启无关。
  `tasks.status` **有 CHECK 约束**（`schema_migrations_v7_v10.rs:28-29` 的
  `CHECK(status IN ('pending','running','awaiting','paused','verifying','verified','failed','cancelled'))`，
  v7 建表时就在，此后从未重建过 tasks 表）→ 新增 `awaiting_input` **不是零迁移**，必须随 D3 的
  v24 一并重建 tasks 表扩这条 CHECK（与 `kind` 扩值同一次重建，边际成本近零）。
  ⚠️ 2026-12-06 更正：本文早先写的「status 无 CHECK、零迁移」是错的——当时只 grep 到 v23 的
  `kind` CHECK 就下了结论，漏了 v7 建表语句。**以本条为准。**
  代码侧的代价是四处同步：`policy.rs:11-13` 与 `orch_labels.rs:91`
  （两份互指注释，沿用 C6 成对约定）、`tick.rs:154` 的审批过滤、`recover_on_start`
  （`awaiting_input` **原样保留**，不写 dedupe 判否）。
- **A2 · 审计不落列，只落事件**：`tasks` 已有 `epoch` 列且另有其用（`state/orchestration_schedules.rs:202`），
  不再叠 `dag_epoch`。溯源天然由 `task_deps`（派生节点的上游 = 决策节点）承载；批次信息全进
  `dag.derived` 事件 payload：`{decision_task_id, choice, note, task_ids:[…], reason:"answer"|"timeout"}`。
  对标 Prefect「retries 不新建 task run，只在原 run 的 state history 追加 state」、
  Airflow clear 的 `try_number` 递增、n8n 重试的 `retrySuccessId`——审计一律 append。
- **append-only 不变式（是"长图"，不是"改图"）**：跑过的与已终结的一律不动——
  `running` / `verified` / `failed` / `skipped` / `cancelled` 节点及其入边出边冻结，
  既有 `pending` 节点也不删不改；唯一被写入的既有行是决策节点自身（答案 claim + verified）。
  分支的候选任务在创建期只是 `ask_json` 里的**模板**，从不进 tasks 表，因此作答时
  根本不存在"删除未选分支节点"这一步。派生后成环即拒、保持原图。
- **数据模型**（并入 v24，与 D3 同一次迁移）：`tasks.kind` CHECK 扩为
  `('llm','command','human')`——SQLite CHECK 不可原地改，需**重建 tasks 表**
  （12 步法，字段对齐 v23 + kind/command）；另加 `ask_json TEXT` 列存
  `{question, options:[…], multi:bool, default_choice?, human_timeout_ms?, branches:{选项文案:[tasks…]}}`。
  `status` 的 CHECK 扩值（新增 `awaiting_input`）与 `kind` 扩值同属 D3 的 v24 tasks 表重建（见 A1）。
  答案写回后置 verified。
- **B5 · 作答校验（校验在内核，UI 不猜）**：单选必填且 `choices ⊆ options`（多选按 `multi`）；
  仅 `awaiting_input` 可答；`note` 是自由文本，**只随答案落库、不参与分支路由**
  （对齐 LangGraph「resume 输入是任意 JSON、框架不校验、校验放节点内」）。
  选了「其他」而 `branches` 无对应项且无 `default_choice` → 内核拒绝 + 中文报错
  「该选项没有预设后续任务，请改选，或在路线 (b) 下由模型派生」。答错重问（回环）一期不做。
- **A3 · 超时与收敛**：`is_terminal` 不含 `awaiting_input`，用户不答 scope 就不收敛——**有意为之**：
  Temporal 官方明确 Execution Timeout「只作基础设施硬上限，不要用于业务截止」，LangGraph 与
  Argo Workflows 干脆没有"等人超时"字段。因此**不做超时判 failed**，改为：
  配了 `default_choice` + `human_timeout_ms` → 到点自动按该分支**放行派生**
  （`dag.derived.reason="timeout"`；Argo `suspend.duration` 的语义就是超时放行而非判死）；
  未配 `default_choice` 就一直等，scope 保持「⏳ 待用户」可见 + 收件箱持续冒泡，
  **不判 done、不判 failed**。硬取消是唯一终局：cancel / 暂停 scope 时 `awaiting_input`
  转 `cancelled`，问题卡以「已取消」退场（对标 Camunda `cancelActivityInstance` 只作用于
  **当前活动**实例）。防误用：单 scope `kind="human"` ≤ 2，超出创建期拒绝。
- **B6 · 上游失败时**：human 与 llm/command 走**完全相同**的 `skipped` 传递（D4），不加特例、
  **不弹卡**；卡已先弹出而后被 skipped → 同样以「已跳过」退场。失败上游的问题没有可决策前提。
- **B4 · 问题文本一期只支持静态**：`ask_json` 在创建期定稿，ready 时不由模型生成
  （动态生成的可复现性与快照代价见 §5 第 4 条）。
- **调度**：human 节点无进度预算、租约照续、看门狗不误杀；阻塞的只是该子树，其余并行分支
  照常派发（tick 的依赖门控天然不派发未 ready 的后继，无需新唤醒通道）。
- **派生路线（先 (a) 后 (b)，两条都是 append-only）**：
  - **(a) 分支预声明（确定性，先落地）**：创建编排时 ask 节点带
    `branches:{选项文案:[tasks…]}`（只是模板，不落 tasks 表）；作答时单事务把所选分支
    **物化**为新 task + `task_deps` 边（上游 = 决策节点），落 `dag.derived`（control）事件。
  - **(b) 模型派生（时机已定：D9 之后，见 §5 第 3 条）**：答案写进父会话并唤醒建编排的会话，模型经新工具
    `orch_append` 在决策节点下游追加节点——**只有增权限，没有删改权限**，任何试图改动
    既有节点/边的入参一律拒绝并中文报错。**B7 · 归属**：`orch_append` 只挂在建编排的
    父会话（编排者），worker 工具面照排除 `orch_create` 的方式**一并排除 `orch_append`**——
    与 AutoGen「turn order 由 Group Chat Manager 维护」、CrewAI 只有开 `allow_delegation`
    才注入委派工具、OpenCode `permissions:{action:"subagent", effect:"deny"}` 同构；
    §2.3 的角色配置把「编排类工具」做成一个权限位（对齐 OpenCode `effect: ask|allow|deny`），
    角色包可声明。**派生节点计入 `scope.max_tasks`**（Dagster dynamic 也仍受 limit 约束），
    超限整事务回滚 + 中文报错。
- **B8 · 人工「修改」的边界（口径）**：跑过的和正在跑的不动，图的结构只增不改。不变式分两层：
  **内核自动派生事务 = 绝对 append-only**（事务内零 DELETE、零其它行 UPDATE）；
  **人工编辑通道 = 可改尚未进入调度的东西**（scope 名称/并发/预算/加入会话，`pending` 节点的
  标题/模型/角色），**禁改结构**与 `running`/终态行及其边、决策节点已生效的答案；要改图就新建编排。
  对标 n8n「定义侧走版本历史、执行侧只读」与 Airflow「DAG 定义即代码 vs dag_run 历史」。
- **UI**：节点胶囊形 + `?` + caramel 色条；`awaiting_input` 琥珀呼吸 + 「⏳ 待用户」；
  抽屉切答题面板（选项 + 补充 + 确认）；确认后 toast「已在决策点下游派生 N 个后续节点 ·
  已执行节点不变」，控制日志同口径。
  **B9 · 派生节点的溯源标记不引入新颜色**（AGENTS.md §3：颜色须先入语义 token 表）：
  虚线边框 + `＋派生` 文本徽标（复用 `--dim`/`--faint`），决策节点出边 dashed；抽屉一行
  「由「〈决策节点〉」按分支「〈选项〉」派生」。对标 GitHub Actions matrix 的 `×N` 徽标
  与 Dagster `mapping_key`「继承父身份」。
  设计稿已演示此交互（o9-t8 退款策略决策）。

**调研口径（2026-12-06 检索，同类开源项目对照，逐条可核查）**

| 结论 | 项目 · 机制 | 出处 |
|---|---|---|
| 「等人」是持久化状态，重启不丢 | LangGraph checkpointer + `interrupt()`（重启后 `get_state().tasks[].interrupts` 复原问题卡） | https://docs.langchain.com/oss/python/langgraph/checkpointers |
| 同上 | Temporal signal-wait / Event History = 「append-only log」；崩溃靠重放恢复等待 | https://docs.temporal.io/workflow-execution/event |
| 同上 | n8n Wait（数据 offload 到 DB + `resumeUrl` 续跑同一条 execution）、Activepieces Waitpoints「Durable Pause & Resume」 | https://docs.n8n.io/integrations/builtin/core-nodes/n8n-nodes-base.wait/ |
| 实例不可变、定义可编辑 | Airflow clear → `try_number` 递增且历史保留；Prefect「retries 不新建 task run，只追加 state history」；Dagster 重算走 backfill 新 run；n8n execution 只读 | https://airflow.apache.org/docs/apache-airflow/stable/core-concepts/dag-run.html · https://docs-2.prefect.io/2.20.4/concepts/tasks/ |
| 修改指令只作用于当前活动实例 | Camunda Process Instance Modification 指令集封闭（`startBefore/AfterActivity`、`cancelActivityInstance`），无任何改写已完成活动的指令 | https://docs.camunda.org/manual/latest/user-guide/process-engine/process-instance-modification/ |
| 不把基础设施超时当业务截止 | Temporal Approval 模式（signal 先到继续 / timer 先到走降级分支）+ Execution Timeout 默认 ∞；Argo 只有 `suspend.duration` 与 `activeDeadlineSeconds` | https://docs.temporal.io/design-patterns/approval |
| 只有编排者有分派权 | AutoGen GroupChatManager 选人；CrewAI `allow_delegation` 才注入委派工具；OpenCode `permissions:{action:"subagent",effect:"deny"}`；oh-my-opencode `agents.<role>.tools/permission` | https://opencode.ai/docs/agents/ · https://docs.crewai.com/concepts/collaboration |
| 运行期展开子节点是成熟范式 | Dagster `DynamicOut/map/collect`（「determined at runtime」+ `mapping_key`）；Prefect Dynamic Task Discovery | https://docs.dagster.io/guides/build/ops/dynamic-graphs |
| 答案载荷框架不校验 | LangGraph `interrupt`/resume 输入任意 JSON，官方建议每节点只 interrupt 一次 + 条件边回环 | https://docs.langchain.com/oss/python/langgraph/interrupts |

**第二轮检索（2026-12-06，对应 §5 裁定）**

| 结论 | 项目 · 机制 | 出处 |
|---|---|---|
| 写消息即唤醒有官方先例，但默认终止而非默认续跑 | Letta（MemGPT）`request_heartbeat`（工具跑完重启 agent 循环；官方已宣布 heartbeat 废弃，反复自跑需自行实现）；Letta background subagents「完成通知自动注入对话」 | https://docs.letta.com/guides/agents/heartbeats · https://docs.letta.com/letta-agent/subagents |
| 推送语义自带防自环 | AutoGen core `publish_message` + `TypeSubscription`（runtime 队列驱动订阅者）；原文「agent 收不到自己发布的消息，This is to prevent infinite loops」 | https://microsoft.github.io/autogen/stable/user-guide/core-user-guide/framework/message-and-communication.html |
| 同会话并发轮次的官方合并开关 | LangGraph Platform background runs `multitask_strategy=reject/interrupt/rollback/enqueue`（默认 enqueue）；`recursion_limit` 定位是安全网、业务循环应在 state 自带计数 | https://docs.langchain.com/langsmith/agent-server-api/thread-runs/create-background-run |
| 空转/循环防护的实测做法 | OpenHands `max_iterations` 默认 10 + StuckDetector（重复 action/observation 判卡死）；Aider `--watch-files` 只在显式 `AI!` 标记才起轮 | https://docs.openhands.dev/sdk/guides/agent-stuck-detector · https://aider.chat/docs/usage/watch.html |
| 事务与投递解耦 | Transactional Outbox（同事务落 outbox 行 + 独立 relay，at-least-once）+ Idempotent Consumer（稳定 dedup key 跳过重复）；singleflight（同 key 仅一次 in-flight，重复调用等同一结果） | https://microservices.io/patterns/data/transactional-outbox.html · https://learn.microsoft.com/en-us/azure/architecture/patterns/idempotent-consumer |
| 后台 agent 的可见性与授权开关 | Claude Code permission modes（可被 managed settings 全局封禁）+ SubagentStop hook + `/tasks`；OpenCode subagent 全后台跑、父侧 `subagent` 权限 allow/ask/deny | https://code.claude.com/docs/en/permission-modes · https://opencode.ai/docs/agents |
| 通知按 owner/订阅者解析，不看调用来源 | Airflow `owner` **不自动收件**（只取 task `email`）、SMTP 未配静默不发、DagRun 级失败无内置通道只剩 Listener；n8n Error Workflow 写在**被监听对象**的 Settings；Prefect Automation 独立于创建者；Temporal「Nobody catches those for you」 | https://airflow.apache.org/docs/apache-airflow/2.0.1/_api/airflow/models/baseoperator/index.html · https://docs.n8n.io/flow-logic/error-handling/error-workflows/ · https://docs.prefect.io/v3/concepts/automations · https://docs.temporal.io/best-practices/worker-alerting |
| 运行时表达式失败即 Error，无降级 | Argo `{{tasks.x.outputs.result}}` 求值失败的 hook 直接判 Error；Airflow Jinja 在 worker 执行**前**渲染且结果落 `RenderedTaskInstanceFields` 供 UI 读（= 先持久化再呈现） | https://argoproj.github.io/argo-workflows/variables/ · https://airflow.apache.org/docs/apache-airflow/3.1.0/administration-and-deployment/dag-serialization.html |
| 「看图」走工具结果而非用户消息 | Claude Code 自定义工具 `return {content:[{type:"image",data,mimeType}]}`（**无 URL 字段**，非支持格式才落盘回路径）；OpenAI Computer Use 截图是 `computer_call_output` 的 item | https://code.claude.com/docs/en/agent-sdk/custom-tools · https://learn.microsoft.com/en-gb/Azure/foundry-classic/openai/how-to/computer-use |
| 不支持的模态要显式降级提示 | OpenCode attachments：模型不支持该类型时**发一句占位说明**而非静默丢弃；Anthropic 视觉成本 `⌈w/28⌉×⌈h/28⌉` + 超限自动 downsize；Aider 按 `tiles×170+85` 估图 token | https://opencode.ai/docs/attachments/ · https://platform.claude.com/docs/en/build-with-claude/vision |

---

## 3. 任务卡

> 每卡结构：目标 / 现状证据 / 操作 / 验收 / 禁改 / 派发判定。
> 「可派」= 按 README 口径可交本地模型（radiance）；「编排者」= 本人做。

### C1 — parse_task_specs 搬出工具层 ✅可派（纯搬移）

- **目标**：`TaskSpec` / `parse_task_specs` 从 `tools/orch/mod.rs` 搬到
  `crates/apiarist-core/src/orchestrator/task_spec.rs`，使 RPC 创建面（C2/C3）可复用同一套校验，
  不再反向依赖 tools 层。
- **证据**：`tools/orch/mod.rs`（TaskSpec 定义、parse_task_specs、`MAX_TASKS=5`:25、
  `DEFAULT_BUDGET_MS=18_000`:23）。
- **操作**：目录模块形态（`orchestrator/task_spec.rs` + 在 `orchestrator/mod.rs` 声明）；
  tools 层改为 `pub use` 或 `use crate::orchestrator::task_spec::…`。校验文案
  （「参数不合契约：tasks 第 {i} 项 kind 仅支持 llm / command。」等）**一字不改**。
- **验收**：编译过 + 既有校验测试全绿；`git show HEAD:crates/apiarist-core/src/tools/orch/mod.rs`
  抽函数体逐行比对「丢失 0 / 内容变化 0」；五条门禁全绿。**改前先快照到 `target/`**
  （AGENTS.md §4 回滚纪律）。
- **禁改**：校验语义、文案、MAX_TASKS 取值。
- **依赖**：无。**C1 → C2 → C3 → C4 串行，不可并行。**

### C2 — RPC `orchestration/scope/create` 接受 tasks ✅可派

- **目标**：RPC 面支持 `tasks:[{title,kind,command,model,role,deps}]` 一次建 scope+N 任务；
  上限用 `scope.max_tasks`（≤64），不再沿用工具面的 5。`source` 仍为 "manual"。
- **证据**：`endpoint/dispatch/orchestration_scope_edit.rs:70-124`（只解析
  mode/join/maxTasks/concurrency/budget/name；**:105 硬编码 source**；不建 task）。
- **操作**：解析可选 `tasks` 数组 → 复用 C1 的 `parse_task_specs`（扩展 kind/role/deps 字段解析，
  扩展部分见 D3——C2 阶段先只收 `{title,kind,command,model}`，deps 由 D3 卡加）→
  逐条 `store.create_task(&scope.id, title, model, None /*parent*/, kind, command)`。
  注意 `create_task` 形参序：**parent_session_id 在 kind 前**
  （`state/orchestration_schedules.rs:157-165`）。
- **验收**：新集成测试：RPC 建 scope+3 任务（含 1 个 kind=command）→ `list_tasks` 断言
  kind/command 落库；`tasks` 超 maxTasks 时报中文错误；不带 tasks 的旧调用行为不变
  （旧测试全绿）。RPC 方法名与既有 JSON 字段不改，只**新增**字段。
- **禁改**：既有响应结构；`orch_create` 工具行为。
- **依赖**：C1。

### C3 — RPC `orchestration/task/create` 接受 kind/command ✅可派

- **目标**：向已有 scope 追加任务时可指定 `kind`/`command`，与 C2 同一套解析。
- **证据**：`endpoint/dispatch/orchestration_scope_lifecycle.rs:177`：
  `create_task(&scope.id, &title, model, None, "llm", None)` 硬编码。
- **操作**：解析可选 `kind`（默认 "llm"，白名单 llm|command）、`command`（kind=command 必填、
  kind=llm 禁止——复用 C1 校验文案）。
- **验收**：新测试覆盖 command 任务经 RPC 追加并可被调度；缺 command / 错配时中文报错。
- **禁改**：既有请求字段语义；调度器。
- **依赖**：C2。

### C4 — source/parent 配对约束 + 端到端通知测试 ⚠️半派 ✅已落盘（2026-12-06）

- **落盘记录**：校验落在 `Store::create_task` 入口（scope 查询带出 `source`，
  带父会话即断言 `source == "session"`，中文报错「只有会话创建的编排才能挂父会话」），
  全调用面（RPC/工具/capability）一次性受控；负向测试 `test_orchestration.rs::parent_session_id_requires_session_source`。
  端到端测试由本地模型落 `orchestrator/tests/notify_tool_e2e.rs`（走真实 `orch::execute("orch_create")` 路径，
  前置改动：`tools/orch/mod.rs::execute` 与 `tools::orch` 模块升 `pub(crate)`）；
  适配：`task_flow.rs::dispatch_keeps_parent_session_for_notifications` 夹具改用 session 来源 scope。
- **目标**：`parent_session_id` 只允许出现在 source="session" 的编排任务上（防 UI 编排
  混入父会话后 notify 误发）；补一条「工具建编排 → 子任务终态 → 父会话收到通知」端到端测试。
- **证据**：`orchestrator/notify.rs:60,71-77`（无 parent 静默跳过）；notify 测试仅单点
  （`notify.rs` tests 模块三个用例）。
- **操作**：`create_task` 入口或 dispatch 层校验配对；端到端测试参照
  `notify.rs::terminal_event_notifies_parent_session` 扩展为走 `orch_create` 工具路径。
- **验收**：新测试绿；非法配对返回中文错误。
- **禁改**：notify 拉模式本身（推送唤醒是决策项，见 §5）。
- **依赖**：C3。⚠️ 校验点位属内核语义，模型只做测试部分，校验由编排者落。

### C5a — OrchCreateDraft 字段收编 ✅编排者（2026-12-07 落盘）

- **目标**：`apiarist_view.rs` 的 8 个 `orch_create_*` 字段收进 `OrchCreateDraft` 子结构
  （形态照 `inspector_data.rs`）。**先做这步**，因为 `apiarist_view.rs` 现 299 行零余量，
  C5b 的编辑器字段必然溢出。
- **证据**：`crates/apiarist-view/src/ui/apiarist_view.rs`（299 行）；`init_state.rs` 初始化点。
- **验收**：视图测试全绿（基线 198 view 测试只增不减）；行数门禁过。
- **禁改**：任何 UI 行为与 selector。❌ 本地模型在行数余量下典型劣化为删注释/塞
  `rustfmt::skip`，此卡自己做。
- **依赖**：无（可与 C 链并行）。
- **落盘记录（2026-12-07）**：编排者直写（GUI 结构收编，未组卡）。
  - 新增 `ui/app/orch_create_draft.rs`：`OrchCreateDraft` 收编 **7 个** `orch_create_*`
    字段（open / name / mode / join / max_tasks / concurrency / error）——卡面「8 个」是
    计数误差；`orch_edit_*` 三个是参数坞编辑缓冲（消费方 `scope_chaos` /
    `orchestration_control`），非新建面板字段，留在 `ApiaristView` 未动。
  - 构造器 `OrchCreateDraft::new(window, cx)` 自持三个 `InputState`（照
    `OrchRowState::new` 先例），placeholder 文案逐字保留；`init_inputs::Inputs`
    相应删去三字段。`init_state` 一行组装 `orch_create_draft`。
  - `create_panel` / `orchestration_setup` 读写路径改 `orch_create_draft.*`；
    selector、RPC 参数、默认值（mode=fanout / join=all）零变化。
  - 行数：`apiarist_view.rs` 299→294（C5b 余量 5 行 + 新文件自持）；view 测试 **244 全绿**
    （计数持平，纯搬移）；五条门禁全绿——全仓 test 584（580 基线 + 并行 industry 波
    lib +4 未落盘），fmt / clippy `-D warnings` / 行数 / unwrap 全过，
    `ui_test_inventory --gate` 过。快照在 `target/c5a-snap/`。

### C5b — 新建面板子任务编辑器 ✅编排者（2026-12-07 落盘）

- **目标**：`create_panel.rs` 面板补子任务编辑区（标题 / kind / model / command 行 +
  增删行），提交走 C2 后的 RPC `tasks` 字段。
- **操作**：新文件 `ui/app/orch_create_tasks.rs`（面板文件已 200 行，塞进去必爆门禁）；
  selector 照 chips 模板 kebab-case（如 `orch-task-row-kind-{i}`），**同步登记
  `ui/test_selectors.rs` 契约表**；无头场景脚本放 `tests/ui/scenarios/`。
- **验收**：`bash scripts/ui_test_inventory.sh --gate` 过；新场景脚本断言「加 2 行任务 →
  提交 → scope 卡片出现 2 子任务 + kind 徽标」。
- **依赖**：C2、C5a。
- **落盘记录（2026-12-07）**：编排者直写（GUI，未组卡）。
  - 新文件 `ui/app/orch_create_tasks.rs`（179 行）：`OrchTaskRow`（title/kind/model/command
    四输入 + kind 只有 **llm / command**——human 需 ask 对象，平铺面板表达不了，暂不提供）
    + `add_create_task` / `remove_create_task` / `toggle_create_task_kind` + 行渲染。
    `OrchCreateDraft` 加 `tasks: Vec<OrchTaskRow>` 字段（C5a 的草稿结构直接承载）。
  - 提交序列化在 `orchestration_setup::create_orchestration`：行 → `tasks[]`，
    **空标题行跳过、空 model 省略、command 仅 kind=command 时带上**；全空则不发
    `tasks` 字段（与无子任务旧行为逐字节一致）。**校验权在内核** `parse_task_specs`
    （与 `orch_create` 同源），UI 不猜（B5 原则）——kind=command 缺 command 由内核
    报错落回面板错误条。
  - selector：固定名 `orch-task-add`（登记契约表常量 `ORCH_TASK_ADD`）；动态键
    `orch-task-row-{i}` 及后缀 `-title/-kind/-model/-command/-del`（前缀 `orch-task-row-`
    登记进 `DYNAMIC_PREFIXES`）。`reveals.rs` 的 orch-create-toggle 条目 appears/gone
    加 `orch-task-add`；`observe.rs` 状态快照加 `orch_create_tasks`（行数）。
  - 验收场景 `tests/ui/scenarios/22-orch-create-tasks-flow.json`（37 步全过）：加 2 行
    （第 2 行切 command 后才出现 command 输入）→ 加第 3 行再删 → 提交 →
    `assert_rpc scope/create` 带精确 `tasks[]` → 刷新后 scope 卡 + 2 条 task 行
    （pending → 终止钮 `task-cancel-*`）+ kind 徽标 `task-kind-*` 出现。
  - 门禁：五条全绿 + `ui_test_inventory --gate` 过（selector 常量 22→**23**、
    debug_selector 挂点 252→**259**、JSON 场景 21→**22**）。view 测试 **244 持平**
    （场景跑在既有 `scenario_runner` 单测内，净增 0 个 `#[test]`）；全仓 **584**
    （580 基线 + 并行 industry 波 lib +4 未落盘）。行数：新增文件 179、
    `orchestration_setup` 237、`create_panel` 202，均 < 300。快照在 `target/c5b-snap/`。

### C5c — deps/role/human 编辑 UI ✅编排者（2026-12-07 落盘）

- **背景**：W6 收口复核发现 C5b 只做了「标题/kind(llm|command)/model/command」四列，
  D3 检环生边（deps）、D5 角色（role）、D7 human（ask）的内核能力全在，GUI 却建不了
  这种任务。**用户裁定（2026-12-07）：补一张 GUI 卡**，不裁定放弃。
- **目标**：新建面板任务行补 deps / role 子行与 kind 三态（llm/command/human），
  human 行附 ask 三输入（question / options / branches）。**内核零改动**——
  `parse_task_specs` 与 RPC `orchestration/scope/create` 已全支持（B5：校验权在内核，
  GUI 只做「文本 → JSON」整形）。
- **落盘记录（2026-12-07）**：编排者直写（GUI，未组卡）。
  - 新文件 `ui/app/orch_create_ask.rs`：human 行 ask 子行渲染（selector
    `orch-task-row-ask-question/-options/-branches-{i}`）+ `build_ask`（branches 留空
    = `{}` 合法；JSON 解析失败带面板行号报中文错）+ `split_list`（中/英文逗号切分，
    选项与 deps 共用）。
  - 新文件 `ui/app/orch_create_submit.rs`：提交序列化从 `orchestration_setup` 内联抽出，
    `serialize_create_tasks` 在 C5b 语义（空标题跳过/空 model 省略/command 仅 command 行）
    上加 role / deps（逗号分隔下标，`parse_deps` 去重保序，越界与自引用留给内核）/
    human 附 ask；整形错误落面板错误条不发 RPC。
  - `orch_create_tasks.rs`：`OrchTaskRow` 加 5 字段（deps/role/ask_question/ask_options/
    ask_branches）；kind 钮改**三态循环** llm→command→human→llm，三色（llm=ACCENT /
    human=WARN / command=BORDER）；deps/role 子行常显，ask 三输入仅 kind=human 渲染。
  - selector：全部走既有前缀 `orch-task-row-`（`DYNAMIC_PREFIXES` 已登记）；
    `ORCH_TASK_ADD` 注释补后缀清单；新场景 `24-orch-create-dag-flow.json`（46 步全过）：
    3 行任务（role=research / deps="0" / 两击切 human + ask 三输入）→ 提交 →
    `assert_rpc scope/create` 精确 `tasks[]` → scope 卡 + 3 条 task 行 + kind 徽标。
    负路径（deps 非整数、branches 非法 JSON）由 `tests_create_serialize.rs` 单测覆盖。
  - 踩坑登记：`ui/app/` 源文件带 `use crate::ui::*` glob 时**就地放 `#[cfg(test)]` 模块
    会爆 recursion limit**——glob 带进 gpui-kit 的 `test` 宏顶掉内置 `#[test]`
    （`tests_real_view.rs` 头注早有警示）。纯函数测试挪顶层 `ui/tests_create_serialize.rs`
    （显式导入），`parse_deps` 升 `pub(crate)`。
  - 门禁：五条全绿 + `ui_test_inventory --gate` 过（基线上调 gpui 34→**35**、
    契约常量 16→**23**、场景 18→**24**）。view 测试 244→**247**（deps 解析 2 + 切分 1）；
    全仓 586→**615**（含并行 web_search 波 +17、web_fetch 波 +9）。
    clippy 期间两次瞬红均为并发会话在途的 `tools/web/*`（fetch/html），非本卡文件，
    待其落定后复跑全绿。

### C6 — 通知带终态明细 ✅可派

- **目标**：`notify_scope_progress` 摘要追加最多 3 条终态明细（任务标题 + 中文状态），
  其余仍以计数概括。
- **证据**：`orchestrator/notify.rs:80-100`（summary 只有计数）。
- **操作**：终态白名单**两份**：内核 `policy.rs:11-13` 与视图
  `ui/app/orch_labels.rs::task_is_terminal`——本卡不改白名单内容，只在两份处加**互指注释**
  （「另一份在 xxx，改这里必须同步」）。明细行取 `list_tasks` 中 terminal 任务前 3 条。
- **验收**：扩展 notify 测试断言消息含子任务标题；DAG 上线后（D4）再把 ready/skipped 计数
  加进摘要（归 D4 验收，不在本卡）。
- **依赖**：无，可与 C 链并行。

### C7a — 服务端事件按 category 过滤 ✅已落盘（2026-12-06）

- **目标**：新增 `Store::list_task_events_filtered(project_id, limit, category: Option<&str>)`。
- **证据**：`state/orchestration_task_lifecycle.rs:226` `list_task_events` 有 **15 个调用点**
  ——因此**新增方法，不改签名**。RPC **`orchestration/event/list`**（⚠️ 单数 `event`，
  台账早先写成 `events` 是笔误；实现见 `endpoint/dispatch/orchestration_status.rs:78-88`）
  增加可选 `category` 参数，缺省行为与现在逐字节一致。
- **落地**：`category` 白名单复用既有 `EVENT_CATEGORIES`（`state/types_core.rs:233`
  = terminal / control / suspect / fence / scheduler），白名单外的值报中文错误
  「非法事件分类: {category}」，与 `append_task_event` 同口径。
- **验收**：新单测覆盖 category 过滤 + 缺省回退 + 非法值报错。
- **依赖**：无。

### C7b — UI 事件日志改走服务端过滤 ✅编排者（2026-12-07 落盘）

- **目标**：编排页事件日志从「前端筛 50 条快照」改为带 category 拉取（配合 `orch_event_category`
  字段），翻页/条数上限语义保持。
- **证据**：Phase 2 交付的 `ui/app/orch_event_log.rs`（过滤纯前端）+ `orchestration_render.rs`。
- **验收**：既有 5 个过滤守门测试保持绿；新无头场景断言切过滤档后请求带 category 且行数变化。
- **依赖**：C7a ✅（已落地）。
- **落盘记录（2026-12-07）**：编排者直写（GUI，未组卡）。
  - 新增 `reload_orch_events`（`orch_event_log.rs`）：筛选档非空时调 C7a 的 RPC
    `orchestration/event/list`（`projectId + limit=50 + category`），结果落新字段
    `orch_event_log`；「全部」档**不发 RPC**——渲染直读 `orch_events` 快照（status 自带
    最近 50 条）。条数上限语义保持：拉取窗口 50 对齐 status 事件窗口，展示层仍 `take(40)`。
  - chips 点档从「只改内存态」改为「改档 + 按档拉取」；`refresh_orchestration` 在筛选档
    生效时随 status 刷新重拉一次，避免刷新后日志与筛选档脱节。
  - 渲染源切换：档非空读 `orch_event_log`、档空读快照；`orch_event_matches` 保留为
    过渡期客户端过滤（拉取在途时旧档行立即收窄），5 个守门测试原样绿。
    `dag_derived_traces` 仍读全量快照 `orch_events`，派生徽标不受筛选档影响。
  - 场景：新 `23-orch-event-log-category-fetch.json`（切 terminal 档 →
    `assert_rpc event/list` 带 `category` + 快照外的 seq 9 出现 + 其它档行消失 →
    切回全部还原）。**场景 19 适配**：其事件过滤尾段原按「前端筛快照」语义写，
    补 `replies_when`（terminal → seq 1）照实模拟内核服务端过滤，断言不变。
  - 门禁：五条全绿 + `ui_test_inventory --gate` 过（JSON 场景 22→**23**）。
    view 测试 **244 持平**（场景跑在既有 `scenario_runner` 内，净增 0 个 `#[test]`）；
    全仓 **584**（580 基线 + 并行 industry 波 lib +4 未落盘）。`orch_event_log.rs`
    156 行 < 300。快照在 `target/c7b-snap/`。

### C8+D6 — 编排 skill 升级 1.3.0 ✅可派（纯文案）

- **目标**：`ORCH_SKILL_MD` 升 **1.3.0**（合并不再单独发 1.2.0），新增三节：
  ①DAG/deps 用法与 mode→边语义；②角色清单（`orch.roleBindings`，任务 `role` 字段用法）；
  ③「worker 免确认但有审计」+「通知的边界」（拉模式、只到终态、重启不回补、无父会话不通知）。
- **证据**：`capability/builtin_skill.rs:20`（版本）、`:25-63`（正文）、`:70-80`（幂等落盘：
  文件已存在则以文件为准——**升版本时同步检查落盘覆盖逻辑是否会跳过更新**，若按版本号
  覆盖则无需改；若按存在即跳过则本卡需加版本比较，验证方式：删 `SKILL.md` 前后内容比对）。
- **验收**：`ORCH_SKILL_VERSION` = "1.3.0"；新增段落含 orch_create `tasks[].deps` 示例 JSON；
  门禁全绿。
- **依赖**：内容依赖 D3/D5 定稿，**最后合入**。
- **裁定（用户，2026-12-07）**：解除汇总表「等 C5a/C5b/C7b 收口」闸门——本卡三新节内容全部
  依赖内核侧已落盘事实（D1/D3/D4/D5/C6），与 UI 卡无耦合，按卡面口径先行合入。拆分执行：
  **OD6B 纯文案派本地模型**（`scripts/cards/od6b.json`：三新节 + 版本常量 + 文末标记行，
  禁碰既有节与函数逻辑）；**OD6A 落盘版本比较 ❌编排者直写**——`ensure_orch_skill` 现行为
  = 存在即跳过（builtin_skill.rs:77），升版本后存量安装读不到新内容；加版本标记比较，
  过期覆盖前备份 `SKILL.md.bak`（保护用户修改，覆盖可回溯）。
- **落盘记录（2026-12-07）**：OD6B + OD6A 均已落，`ORCH_SKILL_VERSION = 1.3.0`。
- **修订记录（2026-12-07，1.3.1）**：编排 tab 完整性复查发现 1.3.0 正文把 `tasks[].deps`
  写成「字符串数组引用标题」，而内核 `parse_task_specs` 只接受**非负整数下标**
  （字符串直接契约报错）——属 W6 关口明禁的「未实现语义」。已改为下标口径 +
  示例改 `[0]` / `[1]`，对象字段清单补 `role` / `deps`；版本升 **1.3.1**
  （种子比较机制会自动覆盖存量 1.3.0 种子），`tests/orch_skill_seed.rs` 同步。
  - **OD6B**（radiance，`scripts/cards/od6b.json`）：一次通过——2 块命中、check+test 绿、
    must_contain 全 present。编排者人工读验收：既有七节零字改动；三新节
    （依赖图与模式边 / 角色绑定 / worker 审计与通知边界）逐条对照落盘事实
    （mode→边语义、deps 门控与 skipped 传递、四档角色、解析链、orch.worker.tool /
    orch.command、拉模式通知边界）全部准确；deps 示例 JSON 满足验收；净增 +37 行。
    编排者顺手修一处历史时态措辞（「DAG 上线后含」→「含跳过 / 待启动」，对齐
    notify.rs 实际摘要口径）。
  - **OD6A**（编排者直写）：`ensure_orch_skill` 从「存在即跳过」升为版本标记比较——
    标记缺失（1.3.0 前的存量种子 / 用户手建）或标记版本更低 → 以内置全文覆盖，
    覆盖前备份 `SKILL.md.bak`；用户改过的文件（标记 ≥ 内置）不动。版本比较按段
    数值（测试覆盖 "1.10.0" > "1.3.0"，字符串比较会误判）。行为验收 4 条落
    `tests/orch_skill_seed.rs`（builtin_skill.rs 行数余量被 1.3.0 正文用满，不内联）。
  - **门禁口径**：fmt / 行数 / unwrap 全绿；apiarist-core 定向 clippy `-D warnings` 零警告；
    全仓 `cargo test --workspace` **573 passed / 0 failed**（含本卡 4 条；573 口径含并行
    「industry-brief」波次在途增量，基线口径记 569=565+4）。⚠️ 全仓 clippy 暂红在并行波
    的 apiarist-view `ind_pack_detail.rs` lint（在途代码未跑 clippy，非本卡改动），
    该波收口时复核。（**2026-12-07 复核**：并行波收口，全仓 clippy `-D warnings` 已绿，
    暂红消除；五条门禁全量重跑全绿，基线定稿 584。）

### D1 — worker 审批旁路 + `orch.worker.tool` 审计 ✅已落盘（2026-12-06）❌编排者

- **落盘记录**（编排者直写）：
  - `ToolEnv` 加三字段：`audit_only: bool`、`orch_task_id: Option<&'a str>`、
    `orch_scope_id: Option<&'a str>`（`tools/mod.rs`）。8 个构造点全补默认值：
    `endpoint/prompt_round.rs`（主会话恒 false）、`tools/orch/tests.rs`、
    `tools/fs/tests/write.rs` ×4、`tools/fs/tests/gate.rs` ×2、
    `orchestrator/tests/notify_tool_e2e.rs`。task/scope 由 D2 的 worker loop 填充。
  - `gate_fs` 顶部旁路：目录内确认模式与目录外授权全免批（`Authz::Allowed(Approval::Auto)`），
    **跨会话目录硬边界不豁免**（写其他会话目录仍直接 Denied）。
  - ⚠️ **偏离卡内「`gate_fs` 分支落审计」**：审计实际落在 `tools::execute` 出口
    （新文件 `tools/worker_audit.rs`），对**全部**工具（含 MCP 兜底）逐调用记录——detail 要
    `result: ok|err` 只能在执行后取，gate 层拿不到结果。
  - 审计契约：`AuditEvent::new(Some(session_id), "orch.worker.tool")`，detail =
    `{tool, task_id, scope_id, args_excerpt(≤500 字符 + "…(截断)"), result:"ok"|"err"}`；
    `audit::record` 失败降级 `warn`，不阻断 worker 主流程。
  - 验收测试：`tools/fs/tests/gate.rs::audit_only_worker_skips_approval_and_records_audit`
    ——目录外 write_file 免批成功、`out_rx` 零帧、审计恰 1 条且五字段齐全、跨会话目录 Denied。
  - 默认档位零回归：既有 fs gate/write 断言逐条通过（五条门禁全绿，493 passed）。
  - 卡内证据行 `tools/fs/gate.rs:22-34` 引的是脏树重构前版本（现签名已带 `dir_op` 形参与
    确认模式分支），落点仍准确；复核以磁盘现版为准。
- **目标**：worker 会话内 fs 工具免审批、全程审计（决策 1 落地）。
- **证据**：`tools/fs/gate.rs:22-34`、`tools/auth.rs:26`、command 审计模板
  `worker/command.rs:164-172`、`ToolEnv` 字段 `tools/mod.rs:50-60`。
- **操作**：`ToolEnv` 加 `audit_only` 标志；`gate_fs` 旁路分支落
  `AuditEvent::new(worker_session, "orch.worker.tool")`，detail 含 tool/task_id/scope_id/
  args 截断摘要/结果 ok|err；主会话路径零改动。
- **验收**：新单测：audit_only env 下 write_file 不产生审批请求、审计表出现
  `orch.worker.tool` 行；默认 env 下审批行为与现在逐断言一致。
- **禁改**：主会话审批门、`permission/path_scope.rs`。
- **依赖**：无（D1 → D2）。

### D2 — worker 工具循环 ✅已落盘（2026-12-06）❌编排者

- **落盘记录**（编排者直写）：
  - 新目录模块 `worker/loop_chat/`：`mod.rs`（循环主体 + ToolEnv 构造 + `orch_create`
    拦截 + `ensure_session_dir`）、`collect.rs`（单轮流式收集，分片按 index 累积、
    兜底 id `wcall_{i}`、单次调用 120s 超时常量化）。
  - **trait 变更**：`WorkerBackend::execute` 加第 4 参 `ExecCtx<'a>`
    （`worker/types.rs`，持 `worker_session: Option<&SessionRow>`）；`dispatch.rs` 传入
    worker 子会话；`RoutingWorker` 透传（command 路径忽略）；FakeWorker 补参。
  - **构造链**：`LlmWorker` 持 `broker: Arc<Broker>` + `mcp: Option<Arc<McpRegistry>>`
    （`_store` 转正为 `store`）；`Orchestrator::with_workers` 加同两名参数，5 个构造点
    同步（`server/mod.rs` + `endpoint_ws` / `permission_notify` / `intent_bypass` /
    `intent/tests/common` 四处测试基座）。
  - **工具面** = `tools::definitions()` − `orch_create` + MCP definitions；`orch_create`
    在 `run_one` 拦截并返回中文拒绝（不进 `tools::execute`，故不产工具审计——审计语义
    = 实际执行了什么）；`orch_status` / `orch_cancel` 保留。
  - **审批旁路补全**：D1 只旁路了 `gate_fs`；本卡把旁路加在 `tools/auth.rs::authorize`
    入口（run_script / get_env / MCP 不再各挂 300s 等超时判否）。跨会话硬边界仍由
    gate_fs 更先拦截，不受影响。
  - `Sandbox::from_store(&Store)` 新增（`tools/mod.rs`，worker 无 App 路径共用）；
    `endpoint/session.rs::build_sandbox` 改为委托。
  - **历史落库**：user / assistant / tool 全走 `add_message_full`，tool_json 镜像主对话
    约定（assistant=`{toolCalls:[{id,name,arguments}]}`、tool=`{toolCallId,name,arguments,ok}`）；
    一律 best-effort `.ignore_with_log("worker 会话历史落库失败")`。
  - **预算**：总预算 600s 包整个循环（对齐 command worker）；轮次上限 8（与
    `endpoint` 的 MAX_TOOL_ROUNDS 同值，互指注释成对）；轮次用尽后追加一轮**无工具
    收尾**，避免最后一轮只有工具调用时正文为空被误判失败。
  - **降级**：`ctx.worker_session = None`（dispatch 建会话失败）走原 `complete()`
    单次补全路径；complete.rs 同时保留给 verify / verify_window。
  - 验收：`tests/worker_tool_loop/`（main.rs + fakes.rs 假 SSE 服务端，`/props` 恒 404
    降 Generic、`/chat/completions` 脚本化应答并记录请求体）2 用例：
    ① read_file 被执行 + 结果回填第二轮请求 + `orch.worker.tool` 审计（tool/task_id/
    scope_id/result）+ 会话历史 4 行 + 工具面排除 orch_create 保留 orch_status；
    ② orch_create 中文拒绝回填 + 零工具审计。
  - 测试夹具不 set `APIARIST_DATA_DIR`（env 进程级、并行测试互相污染）：worker 会话预绑
    临时工作目录使 `ensure_session_dir` 短路。
  - 五条门禁全绿，493→**495**（+2 验收）。
- **目标**：worker 从单次补全升级为多轮工具循环（决策 2 的前置：模型有工具才能取足上下文
  执行流程性子任务）。
- **证据**：`worker/complete.rs:29`（tools:None）、`:41`（丢弃 tool_calls）；循环骨架
  `endpoint/prompt.rs:208-289` + `MAX_TOOL_ROUNDS`:285；`tools::execute(env, cancel_rx, name,
  args)` `tools/mod.rs:216-241`；worker 会话构造 `orchestrator/dispatch.rs:37-50`。
- **操作**：新文件 `worker/loop_chat.rs`（complete.rs 保留作单次路径）；工具集 =
  `tools::definitions()` **− `orch_create`**（+运行时 MCP）；ToolEnv 用 D1 的 audit_only；
  每轮 assistant/tool 消息落 worker 会话（close 前保留为可查历史）；总预算与调度侧
  lease(30s)/budget(18s) 对齐重评，120s 硬编码进常量；轮次上限复用 MAX_TOOL_ROUNDS 值。
- **验收**：假 provider 注入 tool_calls → 断言 read_file 被执行、结果回填、终帧产出
  TaskResult；audit 表逐调用有行；`orch_create` 传入时返回中文拒绝。
- **禁改**：主对话循环；TaskResult 抽象（Phase 1 已交付）不回退。
- **依赖**：D1。

### D3 — v24 迁移单（task_deps + tasks 重建 + ask_json + notify_session + wake_outbox）+ 检环 + mode 生边 ✅编排者

- **目标**：**v24 的全部 DDL 由本卡一次做完**（下游 D7/D9 不再自带迁移），外加 DAG 数据层
  （§2.2 DDL、Kahn 检环、mode→边、`tasks[].deps` 解析入 `orchestrator/task_spec.rs`）。
- **v24 DDL 清单（一次事务链跑完，顺序固定）**：
  1. `task_deps(scope_id, task_id, depends_on)` + `idx_task_deps_upstream`（§2.2）；
  2. **重建 tasks 表**（SQLite CHECK 不可原地改）：`kind` CHECK 扩为
     `('llm','command','human')` + **`status` CHECK 扩为
     `('pending','running','awaiting','awaiting_input','paused','verifying','verified','failed','cancelled','skipped')`**
     + 新增 `ask_json TEXT` + 新增 `role TEXT`（D5 角色透传的落点：`TaskSpec.role` → `create_task` →
     `resolve_for` 读它查角色绑定；重建表是唯一加列机会，边际成本近零——2026-12-06 编排者裁定，
     原清单漏列）（12 步法：建新表→拷数据→drop→改名→重建索引，
     字段对齐 v7 建表 + v23 的 kind/command + role）。⚠️ `status` **必须带 CHECK** ——
     v7 建表时就有 8 值白名单（`schema_migrations_v7_v10.rs:28-29`），本次重建是**唯一**
     能扩它的机会；`skipped`（D4）与 `awaiting_input`（D7）两个新状态都靠这一条，
     漏了则运行时 INSERT/UPDATE 直接被 SQLite 拒绝。
  3. `orchestration_scopes` 加 `notify_session TEXT`（单列可 ALTER）；
  4. `wake_outbox`（DDL 见 D9 卡）+ `idx_wake_outbox_pending`。
  登记三处：`schema_base_migrations.rs`（`SCHEMA_VERSION=24` + MIGRATION_V24）、
  `state/migrations.rs` 的 `if current < 24` 链、`state/backup_maintenance.rs` 副本登记。
- **操作**：`create_scope_with_tasks` 收口三处创建面（orch_create / RPC scope/create / RPC task/create）
  统一走 task_spec 校验后落 `task_deps`；检环失败列出环上标题。
- **验收**：迁移升级测试（**v23 旧库含数据** → v24 后 tasks 行/状态/command、schedules、settings
  逐项完好；`wake_outbox`/`task_deps` 存在且空；`notify_session` 列为 NULL）；
  环 `0→1→2→0` 报错含三个标题；
  pipeline 自动链、custom 显式边、fanout 无边各一测试；`skipped` 进内核终态集且与
  视图白名单互指注释成对。
- **禁改**：既有列语义（重建表必须**逐列等值搬移**，不得顺手改名/加默认值）；`orch_status` 既有 JSON 字段。
- **依赖**：C1–C3（创建面收口在其上）。**D3 → D4 →（D7 / D9）。**
- **落盘记录**（2026-12-06，OD3A/OD3B 两卡 radiance 一回过卡 + 编排者直写）：
  - OD3A ✅：新文件 `orchestrator/dag.rs`（`build_edges` mode 生边 / `find_cycle` DFS 三色检环，
    只报环上节点不含下游 / `ensure_acyclic` 成环拒 + 文案列环上标题），单测 6。
  - OD3B ✅：`orchestrator/task_spec.rs` 加 `TaskSpec.deps: Vec<usize>` + `tasks[].deps` 解析
    （非负整数 / 越界拒 / 自引用拒 / 去重保序），单测 5。
  - 编排者直写：`state/schema_migrations_v24.rs` 新文件（`schema_base_migrations.rs` 已 253 行，
    按 v7_v10/v11_v16 先例拆分）承载 MIGRATION_V24 四件套（task_deps+索引 / tasks 12 步重建
    ——kind 扩 human、status 扩 awaiting_input+skipped、新增 ask_json+role / scopes.notify_session /
    wake_outbox+部分索引）；`SCHEMA_VERSION` 23→24；`migrations.rs` v24 链（`role` 列做哨兵）；
    `backup_maintenance.rs` 台账登记 (24, V24)。
  - 收口：`state/orchestration_task_deps.rs` 新文件（`add_task_deps` 下标→id 翻译落库 +
    `list_task_deps` 读回）；`orch_create` 与 RPC `scope/create` 在**建 scope 之前**
    build_edges+ensure_acyclic（成环零写入）、任务落库后 add_task_deps；RPC `task/create`
    单任务面无 deps 语义，维持现状。
  - skipped 配对：`policy.rs::is_terminal` 与 `orch_labels.rs::task_is_terminal` 各加 `skipped`，
    互指注释同步更新；视图测试断言补 skipped（终态）与 awaiting_input（非终态）。
    skipped 的中文 label 留 D4（D3 不顺带改 UI 行为）。
  - 验收测试：v23 含数据旧库升级测试（`test_migrations.rs`，V2–V23 常量手工搭库→升级后
    tasks 行/状态/command/verdict、sessions、settings、schedules 逐项完好，task_deps/wake_outbox
    空，notify_session NULL，human/skipped/awaiting_input 可写、weird/robot 被拒）；
    pipeline/custom/fanout 生边与检环在 dag 单测；`dag_edges_land_in_task_deps` 集成测试
    （线性链两条边 + 越界下标拒）。
  - 五条门禁全绿：500→**513**（+6 dag、+5 deps、+1 升级、+1 集成）。

### D4 — 调度器依赖门控 + skipped 传播 ✅编排者

- **目标**：tick 候选筛选加依赖门控；上游失败同事务置传递不可达下游 `skipped` +
  逐条 terminal 事件；收敛判定复用不改。
- **证据**：`tick.rs:160-166`（过滤点）、`tick.rs:195-226`（收敛）、终态事件统一入口
  `outbox.rs::emit → append_task_event`（同事务写 outbox，`orchestration_task_lifecycle.rs:211-221`）。
- **操作**：`Store` 加两个查询：`unsatisfied_task_ids(scope_id)`（存在未 verified 终态上游的
  pending 任务）、`mark_skipped(tx, ids)`；tick 过滤与失败传播两处接入。
- **验收**：链式 DAG（0→1→2，1 失败）断言 2 变 skipped、scope 收敛 failed、notify 摘要含
  ready/skipped 计数（此处并入原 C6 的后续）；并发 1 时链上严格串行；无环前提由 D3 保证。
- **依赖**：D3。
- **落盘记录（2026-12-06）**：编排者直写（内核调度语义，未组卡）。
  - `orchestrator/gating.rs` 新模块：`propagate_skipped`（死上游 → 传递不可达 pending 下游
    置 skipped + 逐条 `task.skipped` terminal 事件，dedupe `skipped-{id}`）与 `ready_ids`
    （ready = 全部上游 verified 的 pending；无边任务恒 ready）。
  - **传播挂载点 = tick 每 scope 一遍（候选挑选前，幂等）**，不逐失败收口点挂钩：
    失败收口分散在 worker 线程 / RPC / 工具面（都走 `finish_task`），tick 是唯一调度驱动，
    在此收口才能覆盖全部路径；同 tick 内新 skipped 不占并发额度。
  - **cancelled 上游同样传播**（与 failed 同等）：取消与失败一样让下游永远跑不成，
    只传播 failed 会让下游卡到 scope 不收敛。skipped 自身也是死上游（传递闭包）。
  - Store：`unsatisfied_task_ids`（递归 CTE 反查死上游闭包）+ `mark_skipped`（单事务、
    只动 pending、幂等）归 `state/orchestration_task_deps.rs`；`finish_task` 的终态吸收
    WHERE 补 `skipped`（迟到的 worker 完成不得翻回）。
  - notify 摘要：收敛文案加「跳过 N」，进行中文案「进行中」改「待启动 pending / 跳过 skipped」；
    终态明细与 `status_zh` 收 skipped。
  - 五条门禁全绿：513→**519**（+5 gating 验收 `orchestrator/tests/dag_gate.rs`、+1 Store 查询
    `state/test_dag_deps.rs`；notify skipped 口径由 `notify_summary_includes_skipped_count` 断言，不另增数）。

### D5 — `orch.roleBindings` 角色路由 ✅

- **目标**：settings 层角色表 + `resolve_for` 解析链 + worker 角色 prompt（§2.3）。
- **操作拆分**：
  - ✅可派：`settings.rs::specs()` 加 `orch.roleBindings` 键 + 校验/默认值（内置四档）+
    单测（卡 OD5A：新模块 `settings_roles.rs` 承载默认值/校验/读写，settings.rs 只接线；
    **`schema()` 投影过滤掉 Json 类**——视图设置页把非 int/bool 一律渲染成数值步进器，
    放进 schema 就是坏行；角色表只走 RPC 维护）。
  - ❌编排者：`worker/backend.rs::resolve_for` 解析链改动（model > role 绑定 > 会话模型 >
    默认端点）与 `worker/prompts.rs` 角色 prompt 拼接。
  - RPC `orchestration/roles/get|set`（含导入角色包；台账早先写的 `orch/` 是速记，
    实际方法名按全前缀惯例）：新增方法，⚠️可派（机械 JSON 透传 + 校验，卡 OD5C）。
  - ⚠️ **`TaskSpec`/创建面 `role` 透传改判 ❌编排者（2026-12-06）**：`tasks` 表没有 role 列，
    而 D3 是「唯一开口的 DDL」——role 列已并入 D3 v24 的 tasks 重建清单；透传
    （TaskSpec.role → create_task → 三处创建面）与 resolve_for 读取链**同批**在 D3 之后做，
    避免落一条建了没人读的 dead code。
- **验收**：绑定 `implement→radiance` 后建 `role:"implement"` 任务，断言 `resolve_for` 返回
  radiance；绑定未知模型名 → warn 回落不报错；角色 prompt 出现在 worker 首条消息。
- **依赖**：C2/C3（role 字段面）。
- **落盘记录（2026-12-06）**：OD5A ✅ + OD5C ✅ 均 radiance 一回过卡、编排者复核后落盘。
  - OD5A：`settings_roles.rs` 新模块 220 行 = KEY/builtin 四档/validate 八规则/get 回落/
    set 校验+落库+审计 `orch.roles.set` + 4 单测；`settings.rs` 217→237 行只接线；
    `schema()` filter 掉 Json 类（设置页不渲染）；lib.rs +1。
  - OD5C：`endpoint/dispatch/orchestration_roles.rs` 新文件（纯透传，fmt 后 38 行）+
    mod.rs 两处登记 + `endpoint_ws.rs` 追加 `orch_roles_set_get_roundtrips_over_ws`
    （get 回落四档 → set imported vision → get 回读 → version=2 拒绝；文件 295 行）。
  - 五条门禁全绿：495→**500**（+4 单测 +1 WS）。
  **剩余 ❌编排者**：resolve_for 解析链 + 角色 prompt 拼接 + role 透传（等 D3 的 tasks.role 列）。
- **落盘记录（2026-12-07）**：编排者收口（剩余三件与 D3 的 tasks.role 列同批落地，无 dead code）。
  - `resolve_for` 四级解析链：任务指定模型 → 角色绑定模型（`settings_roles::find` 新读取助手，
    读取失败 warn 按未绑定）→ 父会话模型 → 默认端点首个模型；签名改收 `&TaskRow`。指定了模型名
    （任务级或绑定级）但所有端点清单都找不到时 **warn 并继续下探、不报错**（一路落空且无默认
    端点才报错）；无任务的窗口核对拆出 `resolve_default`。工具创建面「会话模型预拷进 task.model」
    的既有行为保持不变，会话模型档主要接 RPC / 能力效果等只挂父会话、不带模型的任务面。
  - 角色 prompt：`LlmWorker::role_prompt_for` 读绑定条目 prompt 字段；`build_exec_messages` 加第三参，
    命中时首条系统消息追加「角色要求：…」。单次补全与工具循环（loop_chat）两条路径同口径。
  - role 透传：`TaskSpec.role`（tasks[].role，opt_str 口径）→ `create_task` 升 **`TaskInput` 具名入参
    结构体**（第 7 参数触发 AGENTS §3 的 ≥7 参数 *Input 约定；约 40 处调用点同批转换，以编译器
    报错兜底漏网）→ 落库 v24 `tasks.role` 列；三处创建面接通：`orch_create` 工具、RPC
    `orchestration/scope/create`（tasks[].role）、RPC `orchestration/task/create`（参数级 role，
    与 model 同位）；orch_create schema 补 role 属性与说明。
  - 行数门禁分片（纯搬移，测试名与断言零改动）：`state/test_orchestration.rs` 留生命周期主链 +
    outbox，创建校验两片拆出新 `state/test_orchestration_tasks.rs`；`orchestrator/tests/human_answer.rs`
    拆 `human_answer/` 目录模块（校验面 mod.rs + `derive.rs` 派生面）。
  - 五条门禁全绿：D5 净增 **+5**（`worker/tests/role_routing.rs` 4 条——绑定命中 + 任务模型优先 /
    未知模型名 warn 回落 / 会话模型档 / 角色 prompt 进首条消息，另 `task_spec` role 解析 1 条），
    台账三条验收全覆盖；`worker/tests.rs` 搬 `worker/tests/mod.rs` 让行数余量。
    全仓实测 **565**（基线口径 556+5=561；另并行「industry-brief」在途波次 +4 未落盘，不计本卡）。

### D7 — human 节点内核侧（awaiting_input / ask_json 读写 / answer RPC / 分支派生；**DDL 归 D3，本卡零迁移**）✅编排者

- **目标**：`kind="human"` 可执行：ready → **`awaiting_input`** 冒泡（收件箱 + 父会话问题卡）；
  RPC `orchestration/task/answer` {taskId, choices:[…], note} 作答；作答后按所选分支
  在决策节点下游**派生**新节点，图只增不改（审计走 `dag.derived`，**无 dag_epoch**）。
- **操作**：
  1. **迁移归属**：`kind` CHECK 扩值、`status` CHECK 扩 `awaiting_input`、`ask_json` 列，
     全部由 **D3 的 v24 迁移单**一次做完，**本卡不得再自带任何迁移**。
     ⚠️ 早先写的「`awaiting_input` 只是 status 取值、不涉 schema」是错的：`tasks.status` 在
     v7 建表时就有 8 值 CHECK（`schema_migrations_v7_v10.rs:28-29`），不扩 CHECK 则写入即被拒。
  2. 新状态 `awaiting_input` 全量登记（A1）：`policy.rs::is_terminal`（**非终态**）与
     `ui/app/orch_labels.rs::task_is_terminal` 两份互指注释同步；`tick.rs:154` 的审批过滤
     **不排除**它（它不走授权路径）；`recover_on_start` **原样保留** `awaiting_input`
     （只有 `awaiting` 才判 failed），不要给它写 dedupe_key。
  3. 派发点位遇 human 不起 worker，置 `awaiting_input` + 落问题卡事件即返回；
     单 scope human 节点数 > 2 创建期中文拒绝。
  4. 作答校验（B5）：仅 `awaiting_input` 可答、`choices ⊆ options`、单选必填长度 1、
     多选按 `multi`；`note` 只落库不参与路由；选项无对应 branch 且无 `default_choice`
     → 中文报错（见 §2.5 B5 文案）。答非 human 任务中文报错。
  5. 派生单事务：只 INSERT 所选分支的 task + `task_deps`（上游 = 决策节点）与 UPDATE 决策节点
     自身，发 `dag.derived`（payload 含 `decision_task_id/choice/note/task_ids/reason`）；
     **事务内不得出现任何 DELETE，也不得 UPDATE 其他 task 行**；派生后 Kahn 检环，成环回滚；
     派生后总任务数 > `scope.max_tasks` 回滚 + 中文报错（B7）。
  6. 超时放行（A3）：`human_timeout_ms` 到点且有 `default_choice` → 同一套派生事务，
     `reason:"timeout"`；无 `default_choice` 不超时、不判 failed，scope 不收敛（有意）。
     cancel/暂停 scope → `awaiting_input` 转 `cancelled` + 问题卡退场事件。
  7. 上游失败传播（B6）：human 与 llm/command 同走 D4 的 skipped 传递，**不加 kind 特例**。
- **验收**：测试链「ready→awaiting_input→答A→A 物化 / B 从未入库 / 其余节点的行数与状态逐条不变 /
  事件含 dag.derived 且 payload 带 task_ids」；**重启恢复测试**：`awaiting_input` 任务重启后
  状态不变且无 `restart-awaiting-*` 事件，而 `awaiting` 仍按既有语义转 failed；
  超时放行测试（配 default_choice 到点自动派生、未配则仍 awaiting_input）；
  超限与成环回滚各一条；human 挂起不影响并行分支派发与收敛。
- **禁改**：审批授权门语义——human 节点是「问数据」，审批卡是「问授权」，两张卡不合并；
  不改 `awaiting` 既有行为（只是新增一个并立状态）。
- **依赖**：D3、D4。
- **落盘记录（2026-12-07）**：编排者直写（内核调度语义 + RPC，未组卡）。
  - **零迁移**：v24 已含 kind/status CHECK 扩值与 `ask_json` 列，直接消费。
  - **读写面**：`TASK_SELECT` / `TaskRow` / `map_task_row` 加 `ask_json` 透传（第 20 列）；
    `task_spec.rs` kind 扩 `human` + ask 对象透传（语义校验在 Store）；创建面两处收口
    同一 `Store::create_human_task`（`tools/orch/create.rs` 与 RPC `orchestration/scope/create`；
    单 scope human ≤ 2 与 ask 定稿校验都在 Store，B4/B5「校验在内核」）。
  - **新模块**：`state/orchestration_human.rs`（create / set_task_awaiting_input /
    cancel_awaiting_input_tasks）＋ `state/orchestration_human_answer.rs`（answer_human_task
    单事务派生 + ensure_graph_acyclic 检环）＋ `orchestrator/human_ask.rs`（ask 契约纯函数）
    ＋ `orchestrator/human.rs`（tick 集成）。
  - **tick 接线**：3) 段 ready 循环遇 human 拦截（不占并发额度、不起 worker）→
    `awaiting_input` + 问题卡三路冒泡（`task.awaiting_input` 事件 / 收件箱 blocked 项 /
    父会话 system 消息）；`scan_human_timeouts` 挂候选挑选前；3.5) 段加 `kind != "human"`
    兜底过滤。awaiting_input **不发心跳**：`updated_at` = 进入时刻即超时锚点，跨重启存活；
    `recover_on_start` 原样保留（未写 dedupe 判否），改 `pub(super)` 供重启测试直调。
  - **RPC**：`orchestration/task/answer` {taskId, choices, note}——校验与派生收口
    `Store::answer_human_task`，提交后补 `dag.derived`（control）事件，payload 契约统一在
    `HumanAnswerOutcome::payload()`（超时放行与 RPC 共用，字段名照台账 A2）。
  - **暂停/接管收口**：scope pause / takeover → `cancel_awaiting_input_tasks` 转 cancelled +
    「问题卡退场」terminal 事件（stop 路径 `finish_task` 的 WHERE 本就覆盖 awaiting_input，未动）。
  - **工具契约**：`orch_create` JSON schema kind 扩 human + ask 属性；内置 skill 文案同步，
    `ORCH_SKILL_VERSION` 1.1.0 → 1.2.0。
  - **B6 复核**：skipped 传播（`unsatisfied_task_ids` / `propagate_skipped`）按 kind 无关查询，
    human 节点天然同走，零特例代码；`policy.rs::is_terminal` 与 `orch_labels.rs` 白名单
    D3 已就位（awaiting_input 非终态），本卡未改。
  - **卡面模糊处的落码口径**：① 无分支选项作答——仅当未收集到任何分支任务且配了
    default_choice（有分支）才按默认分支放行，否则按 B5 文案拒绝（混合选择含无分支选项
    一律拒绝，避免静默混入默认分支）；② 检环经公共 API 不可达（派生新节点只有入边，
    旧图创建期已检环），回滚测试以手工投毒既有图验证兜底生效；③ 分支模板不支持嵌套
    human（创建期拒绝）。
  - **验收**：台账六条全过——链路（`human_flow::ready_human_awaits_and_answer_materializes_only_chosen_branch`，
    含未选分支不入库 / 其余行原样 / 派生边上游=决策节点 / claim 记答案）；重启恢复
    （`restart_keeps_awaiting_input_and_still_fails_awaiting`）；超时放行与不放行
    （`timeout_passes_with_default_choice` / `timeout_waits_without_default_choice`，
    前者断言 dag.derived payload reason=timeout + task_ids）；超限与成环回滚各一条
    （`human_answer::answer_exceeding_max_tasks_rolls_back` / `derivation_rolls_back_on_poisoned_cycle`）；
    并行不受阻与收敛（`human_wait_does_not_block_parallel_and_convergence`，并发 1 不占额度）。
    另有 Store 校验 7 条 + ask 契约 7 条 + task_spec 1 条。
  - 五条门禁全绿：519→**548**（D7 净增 20 = human_ask 7 + task_spec 1 + human_answer 7 +
    human_flow 5；另 +9 为并行「超窗降级」波次未提交测试，非本卡范围）。

### D8 — 编排页答题面板（GUI）✅（2026-12-07 落盘）

- **目标**：按设计稿定稿实现：DAG human 节点胶囊+`?`+琥珀呼吸；抽屉答题面板
  （选项单选/多选 + 补充说明 + 确认）→ `orchestration/task/answer`；确认后重拉
  tasks/events 重画 DAG（toast 提示 +N 节点）；收件箱入口等效作答（两入口共用 RPC）。
- **操作**：
  - 视图状态白名单同步 `awaiting_input`：`ui/app/orch_labels.rs` 加文案「待用户」
    （与内核 `policy.rs::is_terminal` 互指注释，**非终态**，沿用 C6 成对约定）。
  - **派生节点溯源标记（B9）**：虚线边框 + `＋派生` 文本徽标，只用既有 token
    （`--dim`/`--faint` 与既有 dashed 样式），**禁止新 `rgb(常量)`**（AGENTS.md §3）；
    抽屉补一行「由「〈决策节点〉」按分支「〈选项〉」派生」。
  - 答题面板校验与内核一致（B5）：单选未选、或选「其他」且该选项无预设分支时
    **确认按钮禁用** + 中文提示，不发 RPC（内核同样拒绝，双端各一道）。
  - 问题卡退场：节点被 `cancelled` / `skipped` 时卡片以对应终态收起，不再可答（A3/B6）。
- **验收**：无头场景「点 awaiting_input human 节点 → 选择 → 确认 → 新节点 selector 出现，
  且确认前后既有节点 selector 集合与状态逐条不变（append-only）」；一条「上游 failed →
  human 节点 skipped 且无问题卡」；一条「取消 scope → 问题卡退场」；selector 登记契约表。
- **依赖**：D7。
- **落盘记录（2026-12-07）**：编排者直写（GUI，未组卡）。
  - **范围口径（两条裁定，勿翻案）**：① **不建 DAG 画布**——apiarist-view 无 Canvas/SVG/动画
    先例，全量 SVG DAG 属独立卡；本卡按 **task 行列表集成**落地（琥珀状态字 + human 胶囊 +
    作答钮 + 派生徽标/溯源行），验收里「节点 selector 出现」以任务行 selector 兑现。
    ② 琥珀「呼吸」→ **静态琥珀**（`WARN=0xb45309`，constants.rs 既有），**零新 rgb 常量**
    （AGENTS.md §3）；B9 虚线边框同理——gpui 本版本无 dashed API，以 PANEL 底 + MUTED 字的
    「＋派生」徽标替代，溯源行文案照卡面原文。
  - **抽屉 → 行内展开**：apiarist-view 无抽屉组件，答题面板仿 `orch_evidence_open` 证据展开
    做成 task 行内联面板（琥珀描边，同一时刻至多展开一个）。
  - **实现面**：`orch_labels.rs` 补 `awaiting_input`→「待用户」、`skipped`→「已跳过」、
    kind `human`→「人工」（终态白名单 D3/D7 已就位，本卡只补文案）；新 `app/orch_ask.rs`
    纯函数 `confirm_gate`（B5 前端预演，镜像内核 `answer_human_task` 三段规则：未选拦 /
    全有分支放行 / 无分支选项仅在 default_choice 有分支时回落、混选必拒）+
    `dag_derived_traces`（`dag.derived` payload → 派生 task 溯源文案）+ `fmt_default_hint`
    （A3 超时放行提示），8 条单测；新 `app/orch_ask_panel.rs` 开合/切换/提交/收件箱跳转 +
    面板渲染；`OrchRowState`（证据展开集合 + 答题态）收拢进行部件文件，apiarist_view.rs 保持
    299 行不超限。任务行：awaiting_input 状态字琥珀、human 行「去作答」钮
    （`task-answer-{id}`）、终态行（cancelled/skipped）天然无作答入口、派生行「＋派生」徽标
    （`task-derived-{id}`）+ 溯源行。收件箱 blocked 且 `action=orchestration.ask` 项加
    「去作答」（`inbox-answer-{id}`）→ 跳编排页打开同一面板，**两入口共用
    `orchestration/task/answer`**。
  - **测试基座**：`FakeKernel`/`Scene` 加 `reply_seq`（按调用次序应答、耗尽回落静态表）+
    场景词汇表 `reply_seqs`——「作答前后 orchestration/status 返回不同快照」的时序由此确定；
    observe 快照加 `orch_ask_open` / `orch_ask_selected`。selector 契约：`test_selectors.rs`
    登记 `ORCH_ASK_*` 六个固定名；动态键 `task-answer-{id}` / `task-answer-opt-{序号}` /
    `task-derived-{id}` 由既有 `task-` 前缀覆盖。
  - **卡面模糊处的落码口径**：① 「确认按钮禁用」实现为**恒可点但校验不过只亮中文提示、
    不发 RPC**（按钮降灰）——无头层断言 `assert_no_rpc` 比 gpui disabled 态更硬；② 选项
    chip selector 用**序号**（`task-answer-opt-{i}`）不用选项文案——文案可中文、违反契约表
    「只用稳定键」，序号在单个 ask 内不变（options 列表定稿不可变）；③ 「toast」用既有
    status 栏文案（「已作答 · 派生 N 个节点」），不引入新 toast 组件；④ cancelled 行按既有
    口径显示「重试」钮（retryable 优先于终态徽标），场景 21 照实断言。
  - **验收**：场景 20（主验收）——awaiting human 行 →「去作答」→ 面板；未选点确认 →
    **无 RPC** + 中文提示；选「方案A」+ 备注 → 确认 → `assert_rpc` answer 参数含
    taskId/choices/note；重拉后派生节点行与「＋派生」徽标出现、既有 `task-cancel-t1` 逐条
    不变（append-only）、决策行转终态徽标。场景 21——上游 failed → human `skipped` 无作答
    入口（B6）；cancelled 无作答入口（A3 退场）；收件箱问题卡「去作答」跳编排页打开同一
    面板、可收起。
  - 五条门禁全绿：548→**556**（D8 净增 8 = orch_ask 纯函数单测）；
    `ui_test_inventory`：场景 21 文件 / 契约常量 22 / gpui 用例 35，均不低于基线。

### D9 — 编排收敛唤醒父会话（outbox + single-flight + notify_session 路由）✅编排者（2026-12-07 落盘）

- **目标**：scope 收敛到终态时，**自动**让收件人会话发起下一轮读取结果（推送唤醒），
  并把 schedule 来源编排的通知对象在**建规则时**固化下来。裁定依据见 §5 第 1、2 条。
- **现状证据**：拉模式通知 = `orchestrator/notify.rs:24-29,60,71-100`（只在下次读时可见、
  无 parent_session_id **静默跳过**、重启建基线不回补）；`source` 在
  `endpoint/dispatch/orchestration_scope_edit.rs:105` 硬编码 `"manual"`。
- **操作**：
  1. **迁移归属**：`notify_session` 列与 `wake_outbox` 表由 **D3 的 v24 迁移单**一次建好，
     **本卡不得再自带迁移**；下列 DDL 是**参考规格**（真身在 D3/`schema_base_migrations.rs`）：

     ```sql
     CREATE TABLE wake_outbox (
       id           INTEGER PRIMARY KEY AUTOINCREMENT,
       scope_id     TEXT NOT NULL,
       session_id   TEXT NOT NULL,          -- 收件人（解析后的 notify_session）
       reason       TEXT NOT NULL,          -- 'scope_terminal'（一期唯一取值）
       dedupe_key   TEXT NOT NULL UNIQUE,   -- 'wake-{scope_id}'，幂等靠它
       created_at   INTEGER NOT NULL,
       delivered_at INTEGER
     );
     CREATE INDEX idx_wake_outbox_pending ON wake_outbox(delivered_at) WHERE delivered_at IS NULL;
     ```

     （D3 已含三处登记，本卡不重复。）创建面两条：手动创建 `notify_session = parent_session_id`；
     schedule 创建 `notify_session = 建该定时规则的会话`（**建规则时写死**，触发时不回查）。
  2. **同事务落 outbox**：收敛判定置 done/failed 的**同一事务**内 INSERT `wake_outbox`
     + 既有 system 通知消息 + 终态事件；relay（tick 内或独立线程）只负责投递与标记
     `delivered_at`。禁止"先提交再插 outbox"。
  3. **收件人解析**：`notify_session` 有值 → 用它；为空 → **不静默**：写收件箱
     （本地通知中心）+ `log::warn!("编排 {scope_id} 无通知收件人，仅进收件箱")`。
     路由**只看这个字段，不判 `source`**。
  4. **四道闸**（缺一不得合并）：② 会话级 single-flight——收件人会话已有轮次在跑
     （`endpoint/prompt.rs:208-289` 工具循环需暴露一个"会话忙"注册表）则**只合并标记不起新轮**，
     待其结束后由 relay 重投；③ 仅空闲才唤醒；④ settings 开关 `orch.autoWake`
     （**默认 false**，设置页可开）+ 每 scope 唤醒次数上限 **1**（靠 `dedupe_key` UNIQUE 天然达成，
     重复唤醒直接忽略并 debug 日志）。
  5. **UI**：被自动唤醒的轮次必须有**可见标识**（控制日志 + 会话消息前缀「编排自动唤醒」），
     不得让用户看到"对话自己动起来了"却无解释。
- **验收**：测试链「scope 收敛 → 同事务内 wake_outbox 出现 1 行 → relay 投递 → 会话真的起一轮
  且读到终态明细」；三条防护测试各一条：会话忙时不起第二轮（合并后补投）、
  开关关闭时只落 outbox 不投递、重复收敛事件不产生第二行（UNIQUE 生效）；
  `notify_session` 为空时收件箱有记录且有 warn 日志；重启后未投递的 outbox 行能被续投。
- **禁改**：主会话审批门、`MAX_TOOL_ROUNDS`、worker 会话生命周期（worker **永不**被唤醒）；
  既有拉模式 system 通知消息的格式（C6 的终态明细格式在它那边定）。
- **派发判定**：❌编排者。涉及新表、并发（single-flight）、会话起轮语义——
  README 口径的「并发语义 / 内核逻辑」禁派项。
- **落盘记录（2026-12-07）**：编排者直写（内核调度 + 并发语义，未组卡）。
  - **同事务凭据**：新增 `Store::converge_scope`（`state/orchestration_wake.rs`）——
    守卫式 `UPDATE scopes` 终态 + `INSERT wake_outbox`（`ON CONFLICT(dedupe_key) DO NOTHING`）
    在**单事务**内完成，`tick.rs` 第 4 步收敛点由此换装（原 `set_scope_status` 入口保留给
    stopped/deleted 等非收敛迁移，那些不写唤醒凭据）。幂等双保险：终态迁移守卫 + UNIQUE，
    重复收敛 debug 日志后忽略。`pending_wake` / `mark_wake_delivered` 为 relay 消费面。
  - **收件人路由**：`ScopeInput`/`ScopeRow` 加 `notify_session`（列归 D3 v24，**本卡零迁移**；
    `SCOPE_SELECT` 列尾追加 + 下标 16，沿用「加列追加列尾」先例）。创建面：`orch_create` 工具
    = `env.session_id`；能力命令面（`capability/effect.rs` workflow-action，顺带发现的会话面
    创建点）= 当前会话；RPC `scope/create`（UI/CLI，无父会话语义）= None。
    **与卡面的偏差（如实记录）**：schedule 面「建规则的会话固化」未落——`schedules` 表没有
    会话列，本卡禁止自带迁移（§7.2 DDL 归 D3 独占），定时编排暂时无收件人、收敛时走
    「收件箱 + warn」兜底（`schedule/ops.rs` 代码注释标明缺口，需后续卡补列）。
    （**2026-12-07 已由 D9b 收口**：经用户批准重开迁移窗口，v25 补列 + 创建面固化 +
    `launch_scope` 透传，见下方 D9b 卡。）
  - **四道闸**：② single-flight = relay 预检 `App::runs` 注册表（`run_active`）+ `run_prompt`
    锁内复查双保险；忙时只合并不起新轮，行保持未投递待下轮重投；③ 仅空闲才唤醒（同上）；
    ④ `orch.autoWake` 进类型化 settings spec（默认 false，设置页按 schema 自动渲染 bool 控件）；
    每 scope 唤醒上限 1 由 `dedupe_key` UNIQUE 达成。relay = `endpoint/wake.rs::spawn_relay`
    （独立 tokio task、500ms 轮询、与调度器共用停机信号，`server/mod.rs` 启动）；
    **at-least-once**：`run_prompt` 返回 Ok 才标 `delivered_at`；收件人会话 / 编排已消失 →
    warn + 标记退场，不无限重试。
  - **可见标识**：唤醒消息前缀「[编排自动唤醒]」+ 正文带终态明细（前 3 条，与拉模式同上限）；
    投递成功落 `scope.wake` control 事件（dedupe 幂等），控制日志视图按 category 过滤显示，
    **视图零改动**。拉模式 system 通知消息格式一字未动；主会话审批门 / `MAX_TOOL_ROUNDS` /
    worker 生命周期未动（worker 结构上永不为 notify_session）。
  - **测试**：净增 11 —— state 层 5（同事务落库 / 无收件人不落行 / UNIQUE 幂等 / 投递生命周期 /
    收敛守卫拒绝非终态）+ 编排层 2（tick 收敛落凭据且重复 tick 不多行；无收件人进收件箱）+
    集成 4（`tests/orch_wake_relay.rs` 假 provider 真起轮：主链且终态明细进模型请求体 /
    忙时合并后补投 / 开关默认关只落 outbox / 重启（新 Store 连接 + 新 App）后续投）。
    五条门禁全绿，全仓实测 **584 passed**（= 569 基线 + D9 11 + 并行 industry-brief 波 lib 4，
    后者已于 2026-12-07 随该波收口复核确认，基线定稿 584）。

### D9b — schedule 面收件人固化（v25 补列，收口 D9 唯一兜底缺口）✅已落盘（2026-12-07）❌编排者

- **背景**：D9 落盘时留一处偏差——`schedules` 表没有会话列，定时编排无收件人，收敛只能走
  「收件箱 + warn」兜底（详见 D9 卡记录）。本卡经用户批准（2026-12-07）**重开迁移窗口**
  以 v25 落地：§7.2「迁移只开一次口」立的是 W3–W5 期间防 tasks 重建并发之险，v24 落盘后
  该风险不存在；v25 是纯 `ALTER TABLE ADD COLUMN` 不重建表，v17–v23 均有单列追加先例。
- **范围**：`schedules` 加 `notify_session` + 创建面固化建规则的会话 + `launch_scope` 透传 +
  升级/传播测试。不改 RPC 方法名；`sessionId` 为可选入参、响应行 `notify_session` 为新增
  字段（附加式扩展，沿用 D9 给 scope 加 `notify_session` 的先例）。
- **落盘记录（2026-12-07，编排者直写）**：
  - **迁移**：`SCHEMA_VERSION` 24→25；`MIGRATION_V25` 常量入 `schema_base_migrations.rs`，
    `migrations.rs` 哨兵守卫（`current < 25 && !has_column(schedules, notify_session)`）；
    升级前备份复用通用 `backup_before_upgrade`。**`record_migrations` 台账同步登记**——
    checksum 表少登一行，三条升级测试（`SCHEMA_VERSION - 1` 行数断言）即红，本卡门禁已拦截。
  - **state 层**：`ScheduleInput` / `ScheduleRow` 各加 `notify_session`；`SCHEDULE_SELECT`
    列追加（下标 11，派生列 `pack_id` 顺延 12，沿用「加列追加列尾」先例）；INSERT 与
    `schedule_from_row` 同步。
  - **创建面**：`schedule::lifecycle::create` 加可选入参（trim、空串按 None）；RPC
    `orchestration/schedule/create` 收可选 `sessionId`；视图「新建定时」传**当前选中会话**
    （无会话不传 → 内核兜底）。编辑（`update`）不改该值——固化语义与 `pack_rev` 一致。
  - **触发面**：`launch_scope` 的 `notify_session` 由固定 `None` 改
    `row.notify_session.as_deref()`；tick 与立即运行两路自动生效。收件人会话已消失 →
    D9 relay 既有 warn + 退场，零新逻辑。
  - **测试**：净增 2 —— state 1（`schedule_notify_session_round_trip`：创建固化 / 读回 /
    list）+ schedule 1（`tick_propagates_notify_session_to_scope`：触发起的 scope 继承
    收件人；无收件人旧行保持 None）。既含数据升级测试扩展断言：`store_v24_upgrades_v23_db_with_data_intact`
    版本断言由硬编码 24 改 `SCHEMA_VERSION`，新增旧定时行 `schedules.notify_session` 回填
    NULL 断言（v24→v25 升级同卡覆盖）。
  - **门禁**：五条全绿，全仓实测 **586 passed**（= 584 + 本卡净增 2）；fmt /
    clippy `-D warnings` 零警告；行数全 < 300（期间一次瞬红系并发会话在途改
    `tools/mod.rs` 至 302 行，非本卡文件，复跑即绿）；生产 panic 点 0。

### C16 — vlm 多模态（独立线，范围已裁定：仅 tool_result 带图）

- **已裁定范围（2026-12-06，只做「工具结果带图」最小面）**：
  1. **只有 `tool_result` 能携带 image part**——截图/图片文件 → `{type:"image", data:<base64>,
     mimeType}`；**用户消息体与 messages 表不动**（不做用户贴图）。对标 Claude Code 自定义工具
     返回 image content block（官方形态**无 URL 字段**，非 PNG/JPEG/GIF/WebP 才落盘只回路径文本）、
     OpenAI Computer Use 的 `computer_call_output` 截图 item。
  2. 三层改造收敛为两层：provider `ChatMessage.content: String` → parts（仅 tool 结果侧）、
     工具结果持久化；**UI 不做图片渲染**（一期只显示「已附带 1 张图片」占位）。
  3. 成本控制三条（apiarist 自定策略，**无官方文档背书**，见 §5 边界条）：历史回传时把**旧图替换为
     文本占位**、按长边 1568px downsize、按 Anthropic `⌈w/28⌉×⌈h/28⌉` 口径在控制日志报图 token。
  4. **不支持视觉的模型必须显式降级**：发一句占位说明（"该模型不支持图片，已省略 1 张"），
     禁止静默丢弃——照 OpenCode attachments 的做法。
- **已被决策 3 缓解**：角色绑定可把 `vision` 角色指到 vision 模型（§2.3），worker 有 read_file 后
  可先以「文件路径引用」方式处理图片相关任务。
- **待用户定稿**：已无（范围已裁定）。排卡时机待定——不阻塞 C/D 主线。

- **落盘记录（2026-12-07，编排者直写）**：按上列裁定全部落地，`messages` 表零改动。
  - 新模块 `apiarist-core/src/multimodal/`（`mod.rs` + `tests.rs`）：扩展名 → MIME 识别
    （PNG/JPEG/GIF/WebP）、`prepare_bytes` 解码取尺寸 + 长边 >1568 降采样重编码 PNG、
    `⌈w/28⌉×⌈h/28⌉` 图 token 估算与 info 日志、会话级缓存 `<data_dir>/image_cache/<session>/`
    （内容哈希命名、幂等）、`replay_policy` 纯策略（能力优先、再判新旧）。
  - provider：`ChatMessage` 加 `images: Vec<ImagePart>`（`skip_serializing_if` 空，无图消息
    **请求体逐字节不变**）；`expand_image_parts` 在 `shape_messages` 之后把带图工具结果的
    `content` 换成 `[{type:text},{type:image,data,mimeType}]` 并移除内部键。
  - 图像来源两处：`read_file` 命中图片扩展名 → `ToolOutcome.images`（正文为
    “图片已作为图像附加：…×…，约 N tokens”）；MCP `ContentBlock::Image` 受支持 MIME →
    同样通道，解码失败只留占位文本。
  - 持久化：`tool_json.images = [{path,mimeType,width,height,bytes}]`（主对话与 worker
    同口径），base64 不写库；历史重建用 `from_cached` 重读缓存。
  - 回灌成本控制：只给**最近一条**带图工具结果挂图像块，更早的写“历史图片已省略 N 张”；
    单条上限 3 张（`MAX_IMAGES_PER_RESULT`）；缓存丢失降级为占位。
  - 视觉能力：`tool_profile::detect` 改为返回 `EndpointCaps{profile,vision}`，视觉读
    `/props` 的 `modalities.vision`（或 `chat_template_caps.supports_vision`），与档位
    共用一次探测；`App` 新增 `visions` / `vision_overrides`，`apiarist.toml` 支持
    `[[provider]] vision = true|false` 显式覆盖；无视觉端点一律文本占位（显式降级）。
  - worker 工具循环同步：视觉端点回传 `images`，非视觉端点正文追加占位说明；
    `tool_json.images` 与主对话一致。
  - 依赖新增：`base64 = "0.22"`、`image = "0.25"`（`default-features=false`，仅
    png/jpeg/gif/webp；`image` 本就在 gpui 依赖图内，不新增平台相关构建面）。
  - 测试净增 10：multimodal 7（MIME/透传/降采样/token/幂等落盘/回灌策略/坏字节）、
    provider 2（无图请求体不变 / 带图变 parts）、fs 1（read_file PNG → 图像块）。
  - **补充波（2026-12-07 晚，并发会话 + 本会话复核）**：
    - `context/tests.rs` 5 条：`attach_images` 四路分支（附带 / 无视觉降级 / 旧图占位 /
      缓存丢失占位）+ 单条 3 张上限，图片元数据指向临时目录真实 PNG，不依赖进程级数据目录；
    - `parse_tool.rs::tool_row_payload` 透传 `tool_json.images`（历史重载契约）+
      `tests_parse.rs` 1 条（透传 / 缺失 / 空数组三态）；
    - 本会话补齐**实时事件同契约**：`notify_tool` 增加 `images` 参数（与落库的
      `tool_json.images` 同一份缓存元数据），`tool_event_payload` 同步透传，
      `tests_parse.rs` +1（实时 result 透传 / start 不带 / 空数组不写键）。
      此前只有历史重载带 images，实时工具卡重载前后契约不一致，现已对齐。
  - 门禁：本卡文件 fmt / clippy / test / unwrap 全绿（`cargo test --workspace` **636**：
    当时 worktree 模块曾被并行会话临时移除 −12、本补充波 +7；其后 worktree 隔离波按
    ADR 0019 重新实现 +16，现基线 **652**），`ui_test_inventory --gate` 过
    （场景仍 24、契约常量 23）。行数门禁全绿（worktree 移除后无超限文件）。

---

## 4. 依赖序与派发总表

```
C1 ──► C2 ──► C3 ──► C4            （RPC 对齐，串行）
C5a ──► C5b ◄─┘                    （UI 编辑器）
C6 / C7a ──► C7b                   （通知明细 / 事件过滤）
D1 ──► D2                          （worker 审计 → 工具循环）
D3 ──► D4                          （DAG 数据层 → 调度层；D3 还依赖 C1–C3 收口）
C2/C3 ──► D5                       （role 字段面）
D3/D4 ──► D7 ──► D8                   （human 决策节点：内核 → GUI）
D4 ──► D9 ──► 路线(b)                 （收敛唤醒：outbox+single-flight → 模型派生）
全部定稿 ──► C8+D6（skill 1.3.0 最后合入）
C14（generation 递归防护）：作废（决策 2）
C13（worker 权限策略选型）：已裁定 = 审计化 → D1
```

> 两列口径不同，勿混读（本表曾因此被误读过一次）：**派发** = 谁来干——✅ 可派本地模型 /
> ❌ 编排者本人 / ⚠️ 半可派（同 §7 分工口径）；**状态** = 落盘没有——日期与明细见各卡
> 落盘记录与 §7.4。已落盘的卡派位列仍保留原判定（如 D7/D8 是 ❌编排者直写）。

| 卡 | 一句话 | 派发 | 状态 |
|---|---|---|---|
| C1 | task_spec 搬移 | ✅ | ✅ |
| C2 | RPC scope/create 收 tasks | ✅ | ✅ |
| C3 | RPC task/create 收 kind/command | ✅ | ✅ |
| C4 | 配对校验+端到端通知 | ⚠️ 测试部分可派 | ✅（2026-12-06） |
| C5a/C5b | UI 草稿结构 / 任务编辑器 | ❌ / ❌ | ✅（2026-12-07 C5a）/ ✅（2026-12-07 C5b） |
| C5c | deps/role/human 编辑 UI（W6 缺口补卡） | ❌ | ✅（2026-12-07 编排者直写，见卡） |
| C6 | 通知带终态明细 | ✅ | ✅ |
| C7a/C7b | 服务端过滤方法 / UI 接入 | ✅ / ❌ | ✅ / ✅（2026-12-07 C7b：切档走 `event/list` 带 category，「全部」档仍读快照） |
| C8+D6 | skill 1.3.0 | ✅（纯文案）+ OD6A ❌编排者 | ✅（2026-12-07 落盘：OD6B 三新节+版本标记一次通过；OD6A 落盘版本比较+.bak；全量门禁待并行波收口复核，见卡） |
| D1 | worker 审批旁路+审计 | ❌ | ✅（2026-12-06） |
| D2 | worker 工具循环 | ❌ | ✅（2026-12-06） |
| D3 | **v24 迁移单（唯一开口的 DDL）**+ 检环 + mode 生边 | ❌ | ✅（2026-12-06） |
| D4 | 调度依赖门控+skipped | ❌ | ✅（2026-12-06） |
| D5 | 角色路由 | ⚠️ settings 层+RPC 可派 | ✅（2026-12-07 编排者部分落盘：resolve_for 四级解析链 / 角色 prompt / TaskInput role 透传；详见卡） |
| D7 | human 节点内核（awaiting_input / answer RPC / 分支派生；**DDL 归 D3，本卡零迁移**）| ❌ | ✅（2026-12-07） |
| D8 | 编排页答题面板 | ❌ | ✅（2026-12-07） |
| D9 | 收敛唤醒父会话（outbox/single-flight/notify_session）| ❌ | ✅（2026-12-07 编排者直写：converge_scope 同事务凭据 + endpoint relay 四道闸 + 收件箱兜底；schedule 面收件人固化留缺口见卡） |
| C16 | vlm（范围已裁定 = 仅 tool_result 带图）| 编排者直写 | ✅（2026-12-07 落盘，见卡）|

---

## 5. 裁定记录（原待决策项，2026-12-06 全部裁定）

> 裁定依据 = 本轮同类开源项目检索（出处见 §2.5「调研口径」表）。
> 业界一致原则：**通知/唤醒的收件人按「被编排对象的 owner/订阅者」解析，调用来源
> （schedule / 手动 / API）不参与路由。**

1. **父会话推送唤醒 → 做，但收窄成唯一触发点（新卡 D9）**。不做通用的「写 system 消息即起轮」，
   只在 **scope 收敛到终态**这一个点唤醒 owner 会话。四道闸缺一不可：
   ① **outbox 行与终态事件同事务落库**，独立 relay 投递（消除"写了没触发 / 触发了没提交"）；
   ② **会话级 single-flight**：同会话已有轮次在跑就合并，绝不并发起两轮；
   ③ **仅会话空闲才唤醒**；④ **全局开关（默认关）+ 每 scope 唤醒上限 = 1**。
   依据：LangGraph Platform `multitask_strategy`（默认 enqueue）就是官方 single-flight 开关；
   Transactional Outbox + Idempotent Consumer 是公认组合；AutoGen 官方原文「agent 收不到自己
   发布的消息，This is to prevent infinite loops」；OpenHands 用 `max_iterations`（默认 10）
   与 StuckDetector 兜底。**没有任何项目让"写一条 system 消息"无条件拉起后台 LLM 轮次**——
   自动推进一律配运行指示 + 可查看/可停止列表 + 全局开关（Claude Code permission modes /
   OpenHands confirmation policy / Cline Auto Approve）。
2. **schedule 编排的通知对象 → 建规则时固化收件人**。`orchestration_scopes` 加
   `notify_session` 列（并入 v24）：手动创建 = 父会话；`source="schedule"` = **创建该定时规则的
   会话**（建规则时就写死，不是触发时再找）；两者都为空 → **落收件箱 + 内核 warn 日志，
   绝不静默丢弃**；路由只看 scope 上的这个字段，与 `source` 无关。
   依据：Airflow 的 `owner` **不会**自动收到通知（收件人只取 task 的 `email` 字段）、SMTP 未配
   即静默不发、DagRun 级失败无内置通道只剩 Listener 扩展点；n8n 把收件对象写在**被监听对象**的
   Settings→Error workflow 上、与触发方式无关；Prefect Automation 完全独立于"谁创建了 run"；
   Temporal 官方原文「Nobody catches those for you」。
3. **路线 (b) → 排在第 1 项（D9）之后**，一期只交付 (a) 分支预声明。(b) 的价值是把答案交回
   模型由模型追加节点，这条链路必须靠推送唤醒才转得起来；先上 (b) 等于让用户手动点"继续"驱动，
   收益不抵复杂度。LangGraph 官方语义也是**外部驱动**（存 checkpoint、waits indefinitely 等外部 invoke）。
4. **B4 运行时动态出题 → 一期不做**，但把正确形态写进规范：将来若做，必须在 ready 时
   **生成一次并回写 `ask_json`，UI 只读库**，禁止每次呈现时重新生成。
   依据：Airflow 模板在 worker 执行**前**渲染且结果落 `RenderedTaskInstanceFields` 表供 UI 读；
   LangGraph resume **从节点开头重跑 ⇒ payload 必被重算**，官方要求"interrupt 前副作用必须幂等"
   ——不入库就会每次重放换一道题。
5. **B5 答错重问（回环）→ 不做**，改用 append-only 兼容口径：需要再问时**派生一个新的 human
   节点**（新问题、新分支、新历史），不重开已 `verified` 的决策节点。业界回环全靠"条件边 +
   状态计数"（LangGraph 建议每节点只 interrupt 一次），与 apiarist 的 append-only 冲突；派生新决策
   节点既满足"再问一次"，又天然保留两问的完整历史。
6. **C16 vlm 范围 → 只做「工具结果带图」最小面**（详见 C16 卡）。

**两条必须诚实标注的边界（不得当作业界共识引用）**

- 「历史回传时把旧 image 替换成文本占位」**没有官方文档背书**，只见于第三方插件实践 → 标为
  apiarist 自定策略。
- 「按 owner/订阅者解析收件人」这条**归纳是检索 agent 的推断**；文档原话只支撑到
  「Airflow 按 `email` 字段、n8n 写在被监听对象的 Settings、Prefect 通知独立于创建者」。
- **前提更正**：Argo Workflows 核心**没有** `workflows.argoproj.io/notifications` 注解
  （那是 Argo CD 的 `notifications.argoproj.io/subscribe.*`）；Argo 侧机制是 `onExit` exit
  handler / LifecycleHook。

---

## 6. 通用纪律（每卡适用）

- 五条门禁见文件头；测试只增不减（基线 548 = core 单测 292 + 集成 7 + 2 + 5 + 2 + 2 + view 236 + doctest 2，
  以 `cargo test --workspace` 计数为准，另有 2 条 ignored；2026-12-07 D7 落盘实测，含并行超窗波次 +9）。
- 搬移类必须纯搬移（`git show HEAD:<旧文件>` 逐行比对）；改文件前先抄快照到 `target/`，
  **回滚目标是快照不是 HEAD**（AGENTS.md §4）。
- 生产零 unwrap/expect/panic；锁只走 `Store::conn()` 与 `sync_ext`；次要失败用
  `.ignore_with_log("中文说明")`。
- 不改 RPC 方法名 / 既有 JSON 字段 / UI 既有行为；新增字段一律可选+向后兼容。
- 视图新 selector 必须登记 `ui/test_selectors.rs` 契约表（kebab-case、禁中文文案）。

---

## 7. 开发计划（波次 · 关口 · 分工）

> 排序按依赖与风险，**不做工期评估**（决策 4）。每波以「门禁五条全绿 + 波内验收关口」为唯一完成判据；
> 关口不过不得进入下一波。基线测试数随每波递增，记在跟踪表里（起点 461）。
> 分工口径：✅ = 可派本地模型（radiance，一次会话一卡）；❌ = 编排者本人。

### 7.1 波次

| 波 | 目标（一句话） | 卡 | 关口（不过不得进下一波） |
|---|---|---|---|
| **W0** 开工前 | 环境与台账自洽 | — | ✅ `git config core.hooksPath .githooks` 已生效；✅ 门禁五条实测基线 **477** 并已回填文件头 / §6 / 本表；✅ 台账内「并入 v24」表述已归口 D3 |
| **W1** 创建面对齐 | 「建的能力」三端一致，为 DAG 铺路 | C1 ✅ → C2 ✅ → C3 ✅ → C4 ✅ ｜并行：C6 ✅、C7a ✅ | 旧调用行为零变化（旧测试全绿）；RPC 建 scope+command 任务端到端可见；`git show HEAD:` 逐行比对「丢失 0 / 变化 0」；无新 `#[allow(clippy::too_many_arguments)]` |
| **W2** worker 能力 | worker 从「一次性补全」变「带工具的会话」 | D1 ✅ → D2 ✅ ｜并行：D5 ✅（依赖 C2/C3） | 主会话审批门一行未改（用现有审批测试反证）；worker 每次工具调用落 `orch.worker.tool` 审计；角色解析链四级回落各有测试、找不到模型时 warn 不硬失败。**D5 收口（2026-12-07）**：OD5A/OD5C + 编排者部分（resolve_for 四级解析链、角色 prompt、TaskInput role 透传）全部落盘 |
| **W3** 图（关键路径） | 有依赖边的 DAG 真能跑 | **D3 ✅（2026-12-06 落盘）** → **D4 ✅（2026-12-06 落盘）** | v23 旧库升级测试：tasks/schedules/settings 逐项完好；成环拒绝含环上标题；上游失败 → 传递不可达下游同事务 `skipped`；收敛仍只看「全终态」；**迁移不可回退，动 schema 前先跑 `backup_maintenance` 副本登记** |
| **W4** 人机决策 | 决策节点作答 → 下游派生，跑过的不动 | **D7 ✅（2026-12-07 落盘）** → **D8 ✅（2026-12-07 落盘）** | append-only 硬证据：作答前后既有节点**行数与状态逐条不变**（除决策节点）；`awaiting_input` 重启不变且无 `restart-awaiting-*`；未选分支从未入库；无头场景 selector 已登记契约表 |
| **W5** 收敛唤醒 | 结果自己找到收件人，桌面端可控 | D9 ✅（2026-12-07 落盘） | outbox 与终态**同事务**（断点测试）；会话忙时合并不起第二轮；`orch.autoWake` 默认关；`notify_session` 为空 → 收件箱 + warn，无静默丢弃 |
| **W6** 收口 | 编辑面与 skill 跟上，不留半截 | C5a ✅（2026-12-07）→ C5b ✅（2026-12-07）→ C5c ✅（2026-12-07） ｜C7b ✅（2026-12-07） ｜C8+D6 ✅（最后） | skill（**1.3.1**，含 deps 下标语义修订）只描述已落地的能力（不得写未实现语义）；事件日志过滤走服务端（C7b ✅ 已满足）；deps/role/kind=human 编辑 UI 缺口已由 **C5c 收口**（2026-12-07 用户裁定补卡，内核零改动，见卡） |

### 7.2 关键路径与交错

- **关键路径**：`C1 → C2 → C3 → D3 → D4 → D7 → D8 → D9`（C4/C6/C7a/D5 是旁支，可插队）。
- **可派卡随时交错**：W2–W5 期间只要没有文件冲突，✅ 卡可以见缝插针派出去（C1/C2/C3/C6/C7a/C8 类）。
- **迁移只开一次口**：v24 由 **D3 独占**。D7/D9 若发现 DDL 不够用，**必须回到 D3 补**，
  不得各自再开一个迁移版本——`tasks` 表重建每多一次，数据风险就多一轮。
- **GUI 卡（C5b/C7b/D8）统一放后面**：先有稳定 RPC 与事件语义，避免 UI 返工。
- **skill 永远最后**：C8+D6 合入前，`ORCH_SKILL_MD` 不描述未实现能力（否则模型会照着幻觉调用）。

### 7.3 风险与回滚（每波适用）

| 风险 | 处置 |
|---|---|
| v24 表重建丢数据 / 丢索引 | 改前 `target/` 快照 + 升级测试用**含数据**的 v23 库；副本登记漏一项即视为不过关 |
| 可派卡把文件改坏 | 回滚目标 = 跑前快照，**不是 HEAD**（AGENTS.md §4 事故条款） |
| 本地模型越界（改 RPC 名 / 加 unwrap / 加 `allow`） | 门禁五条即筛子；pre-commit 不得 `--no-verify` 绕过 |
| D9 自动起轮烧 token / 自我循环 | 默认关 + single-flight + 每 scope 上限 1 + 可见标识；出问题只需关开关即降级为现状（拉模式） |
| 状态取值扩散漏点位（`awaiting_input`/`skipped`） | 内核 `policy.rs` 与视图 `orch_labels.rs` 互指注释成对；新增 status 一律 grep 全量复核白名单与 tick 过滤 |
| 门禁基线数漂移 | 每波收口时把新的 `cargo test --workspace` 计数写回本文件头部与跟踪表 |

### 7.4 状态跟踪表

| 波 | 卡 | 派发 | 依赖 | 完成 | 基线数 |
|---|---|---|---|---|---|
| W1 | C1 / C2 / C3 / C4 / C6 / C7a | ✅×5 + ⚠️×1 | C1→C2→C3→C4 | ✅（六卡全部落盘，2026-12-06 五条门禁全绿） | 482→**484** |
| W2 | D1 / D2 / D5 | ❌×2 + ⚠️×1 | D1→D2；C2/C3→D5 | ✅（D1 ✅、D2 ✅；D5 全部落盘：D5a/D5c 2026-12-06，D5 编排者部分 2026-12-07——resolve_for 四级解析链 + 角色 prompt + TaskInput role 透传） | 484→**500**（D1+D2+D5a/c）；D5 编排者部分净增 +5 计入 2026-12-07 收口口径 565 |
| W3 | D3 / D4 | ❌×2 | C1–C3→D3→D4 | ✅（两卡均已落盘 2026-12-06：D3 = v24 四件套 + dag/task_spec 两卡 + 收口 + skipped 配对；D4 = gating.rs 门控/传播 + Store 两查询 + tick 接线 + notify 口径） | 500→**519**（D3+D4） |
| W4 | D7 / D8 | ❌×1 | D3/D4→D7→D8 | ✅（D7 落盘 2026-12-07：awaiting_input 内核态 + answer RPC + append-only 分支派生 + 检环/超限回滚 + 超时放行 + 暂停退场 + skill 1.2.0；D8 落盘 2026-12-07：task 行集成答题面板 + B5 前端预演 + 派生徽标/溯源 + 收件箱去作答 + reply_seq 基座；范围口径=无 DAG 画布、静态琥珀） | 519→**556**（D7 净增 20 + 并行超窗 +9 + D8 净增 8） |
| W5 | D9 | ❌ | D4→D9 | ✅（2026-12-07 编排者直写：converge_scope 同事务凭据 + endpoint relay 四道闸 + 收件箱兜底；schedule 面收件人固化缺口已由 D9b 收口，见卡） | 569→**580**（D9 净增 11；全仓实测 584 含并行波 lib +4，2026-12-07 复核定稿；D9b 再 +2 → 586） |
| W6 | C5a / C5b / C5c / C7b / C8+D6 | ❌×3 + ✅×1 + 补卡×1 | C4→C5a→C5b→C5c；D3→C5b | ✅（五卡全部落盘 2026-12-07：C5a 净增 0；C5b 净增 0 #[test]、+1 场景 +1 selector 常量；C5c 净增 3（view）、+1 场景（deps/role/human 编辑 UI，用户裁定补卡）；C7b 净增 0 #[test]、+1 场景、场景 19 适配服务端过滤；C8+D6 见卡） | 580→**615**（C5c +3；并行 web_search +17、web_fetch +9） |

### 7.5 明确不在本计划内（已裁定，勿夹带）

- **路线 (b) 模型派生 `orch_append`**：待 D9 稳定后再议（§5 第 3 条）。
- **B4 运行时动态出题**、**B5 答错重问回环**：一期不做（§5 第 4、5 条；B5 用「派生新 human 节点」替代）。
- **C16 vlm**：✅ 已落盘（2026-12-07，仅 `tool_result` 带图；独立线，不占主线波次）。
- 已作废：C14 generation 递归防护（决策 2）；C13 已裁定为审计化 → D1。

---

## 8. 编排使用缺陷（2026-12-10 三域完整度分析 DAG 实测发现，E 系列）

> 2026-12-10 用产品面编排跑「资产/审批/设置三域完整度分析」DAG（3 并行分析 → 1 汇聚，custom 模式），
> 共三轮：`e8d80f49`（默认模型，全 failed）→ `f700489c`（钉 qwen4-35b，全 tool_limit）→
> `ba2b3166`（write-first 修正卡，**4/4 verified、scope done**）。
> **DAG 调度层实测全部符合预期**：并发派发、依赖门控（汇聚全程 pending 至三上游 verified）、
> 失败传播 skipped、收敛判定、事件账本（seq 703–718 / 738 / 763–790）、轮次边界合并、
> D9 无收件人收敛进收件箱。以下 4 个缺陷全部在 **worker 执行层与模型集成层**，据此立卡。
> 实证材料：交付目录 `~/.apiarist/workspaces/3a2f4d25-1f90-420d-85e3-bd8f90c33530/20261210-21*/`，
> 失败 worker 会话 `aa5e885b`（44 条消息全量可读）。
>
> **2026-12-10 收口：E1–E4 全部修复**（用户裁定：E3/E4 合并、从放宽限制的角度处理——
> 任务被低估难度时多想多调工具是合法行为，硬上限与硬作废不该把已完成的活清零）。
> 全量回归 1015 passed / 0 failed / 2 ignored（基线 1005 净增 10）。

### E1 — 交付目录编号竞态（workspace_dir）✅已修（2026-12-10）

- **目标**：同秒并发派发下，交付目录 `t<NNN>` 编号保持项目内唯一且单调（模块文档承诺的口径）。
- **证据**：首轮 scope `e8d80f49` 同秒派发出 `20261210-211721-t001-资产域实现完整度分析` 与
  `…-t001-审批域实现完整度分析` 并存（设置域 t002）；第三轮 `ba2b3166` 又是 t007/t008/t009 唯一
  ——**时序竞态，非确定性**。根因：`orchestrator/workspace_dir.rs::allocate_under`（L95-107）
  的撞号重扫只靠 `create_dir` 的 `AlreadyExists` 触发，**仅完整目录名相同才生效**；slug 不同时
  两个并发分配算出同一编号、各自建目录都成功，重扫永远轮不到。
- **改法**：「扫编号 → create_dir 占坑」临界区加进程级锁（`std::sync::Mutex` 即可——内核单进程、
  `kernel.pid` 保证单实例，跨进程竞态不在本场景内）。不改目录名格式、不改审计。
- **验收**：新增并发分配测试（N 个 tokio 任务对同一根并发 `allocate`，编号唯一且连续推进）；
  既有 workspace_dir 单测全绿。
- **依赖**：无。
- **修复记录**：`ALLOC_LOCK` 进程级锁（`std::sync::Mutex` + `lock_recover`）串行化
  「扫编号 → create_dir 占坑」临界区；8 线程同 stamp 不同 slug 并发占坑断言编号唯一连续。

### E2 — 模型端模板拒绝被误分类为「模型不存在」✅已修（2026-12-10）

- **目标**：模型端 chat template 拒绝的 400 要有指向真因的分类与文案，不与「模型不存在」混同，
  且保留足够原文供排障。
- **证据**：首轮事件 seq 709/714/716：`模型不存在或不可用（400）：{"error":{"message":"messages:
  the model's chat template refused this conversation: … CallExpression at line 100 …"}}`。
  根因：`provider/sse.rs::classify_status`（L139-146）400 分支——响应体含 `model` 子串即判
  「模型不存在或不可用」，而模板拒绝文案恰含 "the **model**'s chat template"；`summarize_body`
  摘要截断过短，事件里只剩 `sou…`，排障会被引向「模型挂了」而非「模板拒绝会话」。
- **改法**：400 分支在 `model` 子串判定**之前**加模板拒绝识别（body 含 `chat template` /
  `refused this conversation` → 专属文案「模型端会话模板拒绝（400）」），并仿 `ContextOverflow`
  提供**控制流标记类型**（E3 的降级重试要用）；该类错误保留更长的原文摘录。
- **验收**：单测覆盖两分支分类（模板拒绝 vs 真·模型不存在）+ 摘要长度断言；既有 400 分类测试不破。
- **依赖**：无；为 E3 提供可识别错误标记。
- **修复记录**：`TemplateRefusal` 标记类型（仿 `ContextOverflow`，本仓无错误枚举惯例）+
  400 分支在 `model` 子串判定**之前**插入专属文案「模型端会话模板拒绝渲染本次会话（400）」；
  单测 2（分类命中 + unknown model 回归守卫）。摘要长度未动（`summarize_body` 160 字上限保留），
  排障信息靠专属文案指向真因。

### E3 — 长工具会话触发模板拒绝时整任务作废 ✅已修（2026-12-10，裁定：放宽限制）

- **目标**：worker 长工具会话触发模型端模板拒绝时，不清零作废——已完成的分析与已落盘产物尽量保留。
- **证据**：首轮资产域 worker（会话 `aa5e885b`）跑了 ~11 轮工具调用、44 条消息，读遍 assets 域
  全部正确文件后，后续模型调用被 400 模板拒绝 → `fail_execution` 零交付，**分析工作全部作废**。
  第二轮钉 qwen4-35b 后同量工作 64 条消息零拒绝——证明是**特定模型端点的 Jinja 模板缺陷**，
  会话长度 / 大体积工具结果是触发条件之一。
- **改法方向（两级，需用户裁定）**：
  ① 降级重试——收到模板拒绝标记（E2）时压缩历史（裁旧工具结果）后重试当轮一次；
  ② 产物保留——失败路径把交付目录已写文件列进 artifacts（当前只有成功路径 `settle_execution`
  落产物），交语义核对器看部分结果再裁定。
  根治在模型网关侧修模板；apiarist 侧只能降级与留证，**不得**把此类 400 计入模型重试预算当网络抖动处理。
- **验收**：待裁定；若落 ②，需补「失败路径产物保留」测试。
- **依赖**：E2（可识别错误标记）。
- **修复记录（裁定 2026-12-10：与 E4 合并、放宽限制）**：① 模板拒绝标记错误接入
  `endpoint/overflow` 两段降级链——`degradable` 判定（超窗 ∥ 模板拒绝），裁工具输出 →
  压缩历史各一次（MAX_RESENDS=2 与超窗同构）；耗尽后模板拒绝按原错误上抛
  （超窗专属的尺寸诊断仅保留给超窗）。② 产物保留并入 E4 的部分交付路径。
  根治仍在模型网关侧修模板；此类 400 不计入网络重试预算（A1 只重试 429/5xx，天然满足）。

### E4 — 读取型任务轮次预算黑洞；write-first 卡式已实证 ✅已修（2026-12-10，内核侧与 E3 合并）

- **目标**：分析 / 读取型任务不得把轮次预算全部烧在读文件上、以零交付收场。
- **证据**：第二轮（`f700489c`，钉 qwen4-35b）三域全撞 `tool_limit`：「轮次预算耗尽，模型仍在
  调用工具、未写出交付文件」（事件 seq 738；设置域 worker 64 条消息、零写盘）。第三轮
  （`ba2b3166`）卡片加 write-first 协议 → 4/4 verified。
- **已实证的卡式（固化，分析类卡标准结构）**：
  1. 第 1 轮先 `write_file` 落报告骨架（全部小节标题 + 占位）到交付目录；
  2. 每读 1–2 个文件立即回写更新对应小节；
  3. 严格读取上限（每域 ≤8 个文件，读不完的在报告注明「未深读」）；
  4. 向 worker 明示后果：「只读不写 = 预算耗尽 = 零交付 = 整任务判失败」。
  落点建议：写进 orch skill 或 `worker-execution-spec.md` 的分析类卡段落（二选一，勿双写）。
- **内核侧选项（待裁定）**：`tool_limit` 触发但交付目录已有文件时，不直接判 failed，改以
  「部分交付」提交给语义核对裁定（与 E3 ② 同源，建议合并做）。
- **依赖**：卡式部分无依赖；内核侧选项与 E3 联动。
- **修复记录（裁定 2026-12-10）**：① `MAX_ROUNDS_CAP` 24→40——任务被低估难度时思考与
  工具调用变多是合法行为，硬上限不该把已完成的活清零（两处 cap 断言同步修订）；
  ② provider 端错误不再清零已落盘工作：`loop_chat` 的 `run_turn` Err 路径先收交付证据，
  有文件 → 部分交付（succeeded，正文注明「部分交付」，交语义核对裁定真伪），零产出 → 上抛
  （`partial_delivery` 集成验收 2：401 注入下有文件返部分交付 / 无文件仍上抛）；
  ③ 「tool_limit + 已有文件」在「正文或文件有一即放行」口径下本就放行，无需改；
  ④ 空交付三类文案抽纯函数 `empty_delivery_reason`（单测 4）。
