# 11 目标领域架构

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：现行 FR 与领域 ADR。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `REQ` / `USER`（[需求文档](../../requirements/apiarist-requirements.md) §4、§7–§13 与 ADR 0011/0013/0014/0015/0016/0017 的裁定）+ `FACT`（schema v15：会话 / 模型 / 审计 / MCP、项目与编排账本、资产、知识投影（含未决裁定、深链、源文档写意图）、行业包、收件箱、能力账本、定时（含自动 tick 循环）、设置、授权记忆与客户端事件游标、待审批项 / 会话参数 / 草稿 / MCP pin 均已落库并有生产读写；能力运行时装配、命令 `effect`（写意图 / 工作流动作）与 8 段需求链路投影已落地；项目归档、导出脱敏、混沌回放已补；GPUI 插槽渲染、独立进程级上下文隔离与 OS 沙箱仍为 `TARGET`） |
| 代码锚点 | [state/mod.rs](../../../crates/apiarist-core/src/state/mod.rs) · [endpoint/mod.rs](../../../crates/apiarist-core/src/endpoint/mod.rs) · [assets/mod.rs](../../../crates/apiarist-core/src/assets/mod.rs) · [knowledge/mod.rs](../../../crates/apiarist-core/src/knowledge/mod.rs) · [orchestrator/mod.rs](../../../crates/apiarist-core/src/orchestrator/mod.rs) · [permission/mod.rs](../../../crates/apiarist-core/src/permission/mod.rs) · [mcp/](/crates/apiarist-core/src/mcp/) · [audit/mod.rs](../../../crates/apiarist-core/src/audit/mod.rs) |
| 本文范围 | 目标域的对象、归属、现状差距、跨域不变量、落地顺序 |
| 不在本文 | 具体交互（需求 §5–§13）、模式与代码落点（12）、NFR 与追溯（13） |

---

## 1. 定位：先分清「已实现域」与「目标域」

当前代码已覆盖会话、模型、审计、MCP，以及项目 / 行业包 / 资产 / 知识 / 编排 / 收件箱 / 能力账本 / 定时 / 设置；下表逐域列出代码事实与剩余目标：

| 域 | 当前实现（`FACT`） | 目标（`REQ` / `TARGET`） |
|---|---|---|
| 会话 | `sessions` / `messages` / 工作目录绑定 / 工具循环 | 保留，并增加项目归属 |
| 模型 | `model_endpoints` + 系统凭据库 + 档位探测 | 模型服务页、在线/离线状态 |
| 审计 | `audit_events` 只追加 + 触发器 + `audit/list` 过滤 + `audit/export` hash 链 + `audit/verify` 回读校验 + 失败告警 + 审计页 | 批量归档与跨版本取证 |
| MCP | 独立进程、单工具授权、定义变更撤销 | 能力中心卡片、探测、单工具撤销 |
| 项目 | `projects` + `sessions.project_id` + 行业绑定 / `industry_rev`；默认项目与项目切换；归档走「申请 → 批准 → 执行」并保持前置校验 | 项目删除语义（`OPEN-01`） |
| 行业包 | `industry_packs` / `pack_revisions` / `pack_drafts` + 校验 / 目录扫描 / 字段级编辑 / 导入导出 / 绑定 + 行业页四页签 + 项目级自动跟随修订 opt-in | 显式升级入口的视图呈现 |
| 资产 / 回收区 | `assets` 账本 + `asset_refs` / `asset_events` + `trash_items` 写入；文件移动 / 恢复 / 墓碑；删除申请 → 收件箱批准 → 执行 | 容量 notice、配额数值 |
| 知识投影 | `specs` + `kn_*`；源文档 / 锁定派生 / 撤销；知识页三栏 | 需求修订导入、未决治理、Provenance 深链 |
| 编排 | `scopes` / `tasks` / `task_events` / `schedules` / `outbox` + 调度器 + cron 校验 / 定时读写 / 编辑与修订展示 / 自动 tick 循环 + 进程内 worker + 任务级与合并窗口级 LLM 核对 + 项目级导出（统一脱敏）/ 混沌注入与故障回放 + worker 子会话 | 独立进程/工具上下文隔离 |
| 治理收件箱 | `inbox_items` + `inbox/*`（单个 / 批量裁定）+ 收件箱页（裁定 / 批量批准）；资产删除、项目归档、定时删除 / 停用均走批准流 | 项目删除语义（`OPEN-01`） |
| 插件 / Skill | `capabilities` 账本 + 注册 / 启停 / 渐进加载 + 能力页 + `capability/contributions` 运行时装配 + 四类稳定插槽只读渲染 + 命令贡献点接入会话执行 + 命令 `effect`（写意图 / 工作流动作）+ 激活时读取 `SKILL.md` | 插件 UI 宿主（`OPEN-11`） |
| 设置 | `settings` 生产读写 + `settings/get|update` + 设置页（范围校验、审计） | 更多可调项实测 |

> **必须坚持的口径**：目标域的对象关系图是**设计目标**，不是现状。任何「项目隔离」「资产状态机」「编排状态机」的说法，在代码出现对应表与写入路径前都不得写成已实现。

---

## 2. 目标对象关系

```mermaid
erDiagram
    INDUSTRY_PACK ||--o{ PROJECT : "绑定（项目必须绑定一个行业包）"
    PROJECT ||--o{ SESSION : "会话属于项目"
    PROJECT ||--o{ SPEC : "需求所属"
    PROJECT ||--o{ SCOPE : "编排作用域"
    PROJECT ||--o{ ASSET : "资产归属"
    SESSION ||--o{ ASSET : "产生 / 引用"
    SESSION ||--o{ INBOX_ITEM : "来源（可空）"
    SPEC ||--o{ SNAPSHOT : "定稿派生"
    SPEC ||--o{ REQUIREMENT : "需求条目"
    SCOPE ||--o{ TASK : "子任务"
    SCOPE ||--o{ SCHEDULE : "定时"
    TASK ||--o{ EVENT : "事件日志"
```

读图要点（均来自需求 §4.2）：

1. 行业包只被项目引用；**行业本身没有会话、资产、知识**。
2. 会话继承项目的目录与行业包修订；已加载会话**固定其 `rev`**。
3. 资产、知识投影、编排、定时都按项目隔离，跨项目不可见。
4. 收件箱项可挂会话，也可只有项目（如容量 notice）。
5. 目标域里**没有第二个任务状态库**：Spec 是上下文，Task 完成态来自内核执行收据。

---

## 3. 数据归属总表

「权威」一列回答：这份数据最终由谁写、谁读、能不能被视图或插件改写。

| 领域对象 | 权威 | 现有落点 | 目标落点（`TARGET`） | 视图权限 |
|---|---|---|---|---|
| 会话 / 消息 | 内核状态库 | `sessions` / `messages` | 增加 `project_id`（或关联表） | 只提交 prompt / 选择 |
| 项目 | 内核状态库 | `projects` + `sessions.project_id` + 归档前置校验（ADR 0014 D2） | 归档恢复、更多生命周期动作 | 只读 + 提交新建 / 归档 |
| 行业包 | 内核状态库 + 包目录 | `industry_packs` / `pack_revisions` / `pack_drafts` / 项目级自动跟随开关 | 显式升级入口的视图呈现 | 编辑生成草稿，发布由内核裁决 |
| 资产 | 内核状态库 + 文件系统 | `assets` / `asset_refs` / `asset_events` + `trash_items` | 容量 notice | 只提交保留 / 删除申请 / 恢复 |
| 知识投影 | 内核状态库 | `kn_sources` / `kn_snapshots` / `kn_snapshot_docs` / `kn_cards` | 需求修订导入、未决治理 | 编辑源文档走写意图 + 审计 |
| 编排 Scope/Task | 内核状态库（单写者） | `scopes` / `tasks` / `task_events` / `schedules` / `outbox` | worker 上下文隔离 | 只提交创建 / 暂停 / 终止 / 重试 |
| 收件箱 | 内核状态库 | `inbox_items`（kind/risk/reason/state + `payload.action` / 目标 id） | 项目删除语义（`OPEN-01`） | 只提交裁定；批准后由内核执行副作用 |
| 能力注册 | 配置文件 + 内核状态库 | `apiarist.toml` + `McpRegistry` 内存 + `capabilities` 账本 + `capability/contributions` 装配 + 视图 / 命令正文声明（纯文本）+ 命令 `effect` 映射到写意图 / 编排创建 | 插件 UI 宿主（`OPEN-11`） | 文本编辑 → 写意图 + 审计 |
| 审计 | 内核状态库 | `audit_events` + 查询 / 导出 + hash 链回读校验 / 告警 | 跨版本取证 | 只读 |
| 设置 | 内核状态库 | `settings` + 默认值 + 范围校验 | 更多可调项 | 只提交修改 |
| 视图态 | 视图自己的文件 | `view-state.json` | 不变 | 视图唯一写入 |

**归属原则（`REQ`）**：

- 内核是**唯一写入入口**；视图、插件、Skill、MCP 都不得建立平行状态库（架构 §3）。
- 插件 / Skill 不获得写句柄；写操作提交写意图，由内核裁决并审计（ADR 0011）。
- 声明 ≠ 授权：行业包声明的 `permissions` 只是意图，逐次由内核按会话、路径、破坏性、来源裁决。

---

## 4. 分域说明

### 4.1 项目与项目工作区

| 项 | 内容 |
|---|---|
| 字段（`REQ` §4.3） | `id`、`name`、`dir`（绝对路径、全局唯一）、`industry`（必须存在且未删除）、`desc` |
| 隔离 | 资产、知识投影、编排、定时、会话列表全部按项目过滤 |
| 生命周期 | 本期**只做归档**（ADR 0014 D2）：前置条件为「无运行中会话、无未终态编排」；归档只改 `projects.status`，停止新建会话与定时 |
| 硬约束 | 任何项目级动作**不得移动或删除用户源码目录**；只处理 `data_dir` 内的数据 |
| 与现状的差距 | `sessions.working_dir` 直接指向目录，没有项目概念；无法表达「多个会话共享一个项目目录」或「项目归档但历史可查」 |

> 现在 `session/new --dir` 等价于「把会话绑到某个目录」，不是项目绑定；不要把两者混为一谈。

### 4.2 行业包

```mermaid
flowchart LR
    PACK["行业包 revision<br/>不可变"] --> DRAFT["草稿<br/>可编辑"]
    DRAFT -->|发布| NEW["新 revision<br/>rev+1 + history"]
    PACK -->|绑定| PROJ["项目"]
    PROJ --> SESS["会话<br/>固定 rev"]
```

- 四页签：基座契约 / 行业包 / 项目实例 / 需求链路（需求 §8.1）。
- 基座契约 = 9 项内核能力 + 14 组行业声明 + 接入 10 步；「换行业不换内核」。
- 14 组声明：身份、实体模型、生命周期、业务流程、产物契约、证据类型、裁定语义、阶段门、检查工具、工具生成、动作命令、数据源、界面扩展、权限声明。
- 修订**不可变**：编辑产生草稿，发布 `rev+1` 并写 history；已加载会话固定旧 `rev`；放弃草稿不影响正式修订。
- 校验：`id` / `version` 唯一；导入先校验（新增 / 草稿 / 无效三类报告）；导出剥离草稿、可往返导入。

**现状（`FACT`）**：v11 的 `industry_packs` / `pack_revisions` / `pack_drafts` 已落地；`industry::validate` 校验 id / version / 14 组声明，`edit` 生成草稿，`publish` 原子写 `rev+1` 且触发器拒绝修改旧修订，导入先预览后写入，导出只取正式修订；`scan_dir` / `scan_import` 支持扫描 `*.json` 目录并逐包预览 / 确认导入；`patch_draft` 支持 JSON Pointer 字段级编辑草稿（只改已有字段、结果必须通过校验），视图行业包详情提供「字段编辑」输入并展示草稿值。`projects.industry` / `industry_rev` 与 `sessions.industry_rev` 记录绑定与固定修订。包软删除 / 项目解绑 / 切换行业包时，相关定时自动暂停并写收件箱 `notice`（ADR 0014 D1）。行业页四页签已可读。**剩余 `TARGET`**：自动跟随修订 opt-in（D14，待裁定）。

### 4.3 资产与回收区

```mermaid
stateDiagram-v2
    [*] --> scratch : 会话内产出
    scratch --> artifact : 被引用 / 显式保留
    scratch --> archived : 会话结束（全部迁移）
    artifact --> archived : 手动冷归档
    archived --> scratch : 恢复会话 / 资产
    archived --> tombstone : 零引用 + 超保留期 + 容量触顶
    tombstone --> archived : restorable
    tombstone --> [*] : L3 物理清除
    scratch --> deleted : 删除（回收区）
    artifact --> deleted : 删除（回收区）
    deleted --> scratch : 窗口内回滚
```

| 规则 | 内容 |
|---|---|
| 升级 | 被读 / 复制 / 搜索命中 / 被需求引用，或用户「保留为成果」 |
| 会话结束 | 全部 `scratch` 迁入冷归档，**不做删留判断**、不弹窗 |
| 淘汰 | 只有 `archived` 且**零引用 + 超保留期 + 容量触顶**三重同时满足，逐级下沉 |
| artifact | 不得自动淘汰，只能手动删除 |
| 删除 | 先进会话级回收区，默认 7 天窗口，可回滚；写审计 |
| 配额 | 活跃配额与冷归档容量分开统计；具体数值 `OPEN` |

**现状（`FACT`）**：v9 已落地 `assets` 账本、`asset_refs` 引用信号、`asset_events` 只追加时间线；`asset/register|preserve|archive|restore|delete|purge|clear` 与 `apiarist asset` 覆盖状态机、回收区与墓碑；`trash_items` 写 `asset_id` / `expires_at`，删除文件移入 `trash/assets/<project>/`，恢复时回到原路径。

**剩余差距（`TARGET` / `OPEN`）**：容量触顶 notice 未实现；配额 / 保留期具体数值（`OPEN`）；资产删除未作为模型可调用的工具暴露（需显式申请）；批量确认阈值 `OPEN`。会话结束的 `scratch → archived` 已自动执行（`session/close` 调 `archive_session_scratch`）。

### 4.4 知识投影

```mermaid
flowchart LR
    SRC["源文档<br/>可编辑 · dirty"] -->|锁定派生| SNAP["只读快照<br/>seq N · hash · locked"]
    SNAP --> CARD["知识卡<br/>定稿状态"]
    CARD --> PROV["Provenance<br/>源文档 / 快照 / 来源会话"]
    SNAP -->|撤销| REV["revoked<br/>历史保留"]
    SNAP -->|重新派生| SUP["superseded<br/>seq+1 locked"]
```

| 口径 | 内容 |
|---|---|
| 源文档 | 永远可编辑；保存只写工作副本并标 `dirty=true`，不动已锁定快照 |
| 快照 | 只读；记录 `seq`、时间、状态（locked/revoked/superseded）、hash、文档数、claims、作者、备注 |
| 唯一生效 | 同一需求同一时刻最多一个 `locked`；已有生效快照时拒绝再次锁定 |
| 撤销 | 只把快照标 `revoked`，不删快照、不删源文档、不撤审计 |
| 重新派生 | 旧快照标 `superseded`，`seq+1` 生成新 locked |
| 审计 | 派生、撤销、源文档保存都写审计（含 seq、hash、文档数、操作者） |
| 隔离 | 严格按项目；跨项目不展示、不引用 |

**现状（`FACT`）**：v10 的 `kn_sources` / `kn_snapshots` / `kn_snapshot_docs` / `kn_cards` 已落地；`knowledge/snapshot/lock|revoke`、`knowledge/source/*` 与 `apiarist knowledge` 覆盖源文档编辑、锁定派生、重新派生、撤销与知识卡追加。部分唯一索引 `(spec_id) WHERE status='locked'` 强制「同一需求最多一个生效快照」；`kn_snapshot_docs` 冻结快照内容，没有更新 API。

**与 `specs` 家族的关系**：`specs` 现在承载知识投影的需求归属（`knowledge/spec/create`）；`spec_revisions` / `spec_requirements` / `requirement_links` 已有生产读写（`chain/requirement/add`、`chain/link`）与 8 段投影（`chain/projection`、`apiarist chain show`），**不包含**快照状态机、知识卡与 Provenance。不能把 `spec_revisions` 直接当知识快照使用。

**剩余差距（`TARGET` / `PARTIAL`）**：v13 之后知识页已支持源文档视图内编辑（先申请写意图、冲突拒绝、成功后写审计，不触发派生）；未决知识卡可查询与裁定（`finalized` 吸收态），知识页未决列表和需求链路的 `knowledge_pending` 共用同一内核计数（FR-KN-15）；快照与知识卡提供确定性深链 `apiarist://knowledge/<project>/<spec>/snapshot/<id>#card-<id>`；行业页「需求链路」已渲染 8 段投影，缺失段标 `absent`、失效引用标「失效引用」，空态不预置完成。仍为 `TARGET` 的：未决四类中的 claim / RTM 尚未建模（当前仅知识卡 `draft` / `conflict` / `unknown`）；链路判断只基于引用对象状态，不做语义推断。

### 4.5 任务编排

| 概念 | 语义 |
|---|---|
| `Scope` | 一次编排：模式（`fanout` / `pipeline` / `copilot` / 自定义）、子任务数、并发、预算、运行状态 |
| `Task` | 子任务：模型、状态、verdict、租约（liveness TTL）、进度预算、阶梯（正常 → suspect → probe → cancel） |
| 双时钟 | 租约与进度预算独立可见；**等待授权时进度预算挂起为 `∞`，租约继续** |
| 调度器 | `sleep`（零推理）→ `coalescing`（合并窗口）→ `verifying`（一次核对）→ `sleep` |
| 终态 | `verified` / `failed` / `cancelled` 是吸收态；迟到事件只记录不改写 |
| 事件日志 | append-only；含 `seq`、类型、任务、消息、分类、项目 |
| 回执 | dispatch 回执只表示「已受理 · 非完成」；完成事件经事务 outbox 投递 |
| 可靠性 | 检测、判定、投递、恢复由确定性代码完成；LLM 只做合并后一次语义核对 |

任务状态机：

```mermaid
stateDiagram-v2
    [*] --> pending
    pending --> running
    running --> awaiting : 等待授权（预算挂起）
    awaiting --> running : 批准
    running --> paused : 人工暂停
    paused --> running : 恢复
    running --> verifying
    verifying --> verified
    verifying --> failed
    pending --> cancelled
    running --> cancelled
    paused --> cancelled
    verified --> [*]
    failed --> [*]
    cancelled --> [*]
```

**现状差距**：B8 已落地 `projects` 与编排账本（Scope/Task/Event/Outbox）、确定性调度器与视图编排页；此后补齐 cron 自动 tick 循环、进程内 worker 执行（含独立 worker 子会话）、任务级与合并窗口级 LLM 语义核对、项目级导出与混沌注入、定时跨行业拦截与行业包变更自动暂停定时。仍缺独立进程级上下文隔离与统一脱敏。`sessions` 的轮次仍是单会话串行，不等同于 worker。完整设计见 [15-orchestration-domain.md](15-orchestration-domain.md)。

### 4.6 治理：收件箱、冷归档、审计

| 组件 | 内容 |
|---|---|
| 收件箱 | `risk`（需确认）/ `blocked`（已拦截，无需操作）/ `notice`（容量与保留提醒）；待决数与 rail 徽标一致 |
| 硬规则 | 跨会话写入**直接 blocked**，不进批准流程；破坏性操作必须进收件箱，不得会话内一键执行 |
| 批准 | 批准批量删除先入回收区并显示回滚窗口；notice 可一键延期 30 天 |
| 冷归档 | L0 活跃 → L1 冷归档（不可变、压缩索引）→ L2 墓碑（元数据+摘要+hash）→ L3 物理清除（三重条件） |
| 审计 | 所有写入、授权、拒绝、归档、删除、发布、导入都落一条；只追加；导出保留原字段；不得记录密钥/令牌/完整环境变量 |

**现状（`FACT`）**：审计表与只追加触发器已落地，`audit/list|export` 支持动作前缀 / 路径 / 会话过滤并保留原始字段；导出自带 sha256 hash 链（`chain_seq` / `prev_hash` / `chain_hash`），`audit/verify` 回读重算可检出字段篡改、删除与顺序错乱，失败可写收件箱 notice 并记 `audit.chain.broken`，CLI `apiarist audit verify --alert` 已接通；`inbox_items` 账本 + 待决计数 + 单个 / 批量裁定 API + 收件箱页（含批量批准）已实现；资产删除、项目归档、定时删除 / 停用走「申请 → 批准 → 执行」；审计页含动作筛选与事件表。**剩余 `TARGET`**：通知一键延期、冷归档 L0–L3 全链路、rail 徽标实时刷新。

### 4.7 能力中心

| 能力 | 权威 | 风险 | 状态（需求原文） | 写句柄 |
|---|---|---|---|---|
| 插件 | 声明式 manifest | 中 | 已纳入 · 设计期 | 无；写操作提交写意图 |
| Skill | 指令包（`SKILL.md`） | 中 | 已纳入 · 设计期 | 无；脚本执行需授权 |
| MCP | 独立进程 | 高 | **FACT · 已落地** | 工具调用经门控；server 进程本身不受限 |
| Spec | 上下文 | 低-中 | 已纳入 · 设计期 | 无；完成态以执行收据为准 |

- Skill 三阶段：发现（只加载 name/description）→ 激活（读完整 `SKILL.md`）→ 执行（references/scripts 按需加载，脚本需授权）。
- 插件只注册声明的扩展点（会话命令、侧栏视图、资产预览、工作流动作），不获得写句柄，网络走受控检索代理；社区插件默认停用。
- 新增能力一律「先校验、默认停用、用户显式启用」。

**现状（`FACT`）**：MCP 有真实实现（见 07）；v13 `capabilities` 账本已落地，`capability/register|list|get|enable` 支持校验、默认停用、启停与渐进加载（列表只返回发现字段，激活才读 `SKILL.md` 正文），能力页可启停与查看详情。`capability/contributions` 按项目装配已启用能力的命令与视图贡献点（Skill 自动贡献 `/slug`；插件只允许稳定插槽，非法声明在登记与装配阶段都被拒绝），停用后下一次装配立即消失；`apiarist capability contributions` 可查。视图贡献点带声明式纯文本正文（契约 v1，见 [插件与能力边界 §3.2.1](../../plugin-and-capability-boundary.md#321-视图描述契约-v1fact)：`content` ≤4000 字符、`items` ≤20 条、单条 ≤200 字符），不接受 HTML / 脚本 / 可执行 UI；原生视图已按四类稳定插槽（`session-sidebar` / `inspector` / `asset-preview` / `governance-drawer`）只读渲染，启动与启停后刷新即增删。命令贡献点已接入会话执行（契约 v2，见 [§3.2.2](../../plugin-and-capability-boundary.md#322-命令描述契约-v2fact)）：内置命令优先；Skill 命令激活并注入 `SKILL.md`，插件命令注入声明的 `prompt`，无执行体时明确拒绝，执行写 `capability.command` 审计。命令可选声明 `effect = none | write-intent | workflow-action`：写意图复用 `claim_write_intent`（路径限定在会话工作目录内，冲突排队并拒绝，成功写 `capability.effect.write_intent` 审计）；工作流动作在会话所属项目创建编排 Scope / Task（未绑定项目或项目归档时拒绝，写 `capability.effect.workflow_action` 审计）；越权声明在登记与装配阶段均被拒绝，停用后命令与 effect 一并失效。**剩余 `TARGET`**：插件 UI 宿主（`OPEN-11`）。

### 4.8 模型服务与设置

- 模型服务：Provider 卡（名称、档位、检查、URL）、Model 行（在线/离线/探测中、延迟）；添加后自动探测档位。
- 设置：五项可调；`auth.persistGrants` 已按 U17 / ADR 0013 D2 裁定为默认关闭的显式 opt-in，不再标注 `OPEN`。
- 现状（`FACT`）：端点与密钥、档位探测、连通性检查已落地；`settings/get|update` 合并默认值、校验范围、变更写审计，设置页可即时调整回收窗口 / 冷归档保留期 / 容量 / 授权持久化 / 会话清单开关。`auth.persistGrants` 标注 `OPEN` 并默认关闭（FR-SET-02）。

---

## 5. 跨域不变量

| 编号 | 不变量 | 依据 | 违反后果 |
|---|---|---|---|
| G1 | 内核是唯一写入者；视图 / 插件 / Skill / MCP 无直接写句柄 | 架构 §3、ADR 0011 | 平行状态、审计缺口 |
| G2 | 项目隔离：资产、知识、编排、定时、会话列表不得跨项目可见 | 需求 §7.1 / §9.1 / §10.1 | 数据串项目 |
| G3 | 声明 ≠ 授权；授权 ≠ 隔离 | 需求 §8.2、§12.1 | 把行业包当权限凭证 |
| G4 | 上下文 / 知识 / 编排 / 资产共用同一账本水位，不各算一套 | NFR-27、需求 §9.5 | 计数与事实不一致 |
| G5 | 终态吸收：迟到 / 重复事件不改写终态 | NFR-18、需求 §10.5 | 编排结果漂移 |
| G6 | 任何项目级动作不得移动 / 删除用户源码目录 | ADR 0014 D2 | 用户数据损失 |
| G7 | 删除默认软删除 + 回收区；L3 清除必须三重条件 | 需求 §7.8 / §11.2 | 不可逆误删 |
| G8 | 审计只追加、可导出、不含敏感内容 | NFR-20、ADR 0016/0017 | 证据失效、泄密 |

---

## 6. 目标写入路径

```mermaid
flowchart TB
    subgraph clients["客户端"]
        V["视图"]
        CLI["CLI"]
        PL["插件 / Skill"]
    end
    K["内核（唯一写者）<br/>门控 · 裁决 · 事务 · 审计"]
    DB["状态库<br/>项目/会话/资产/知识/编排/审计/收件箱"]
    FS["文件系统<br/>workspaces / trash / 归档"]
    OUT["事务 outbox<br/>事件投递"]

    V -->|"提交意图（prompt / 保留 / 裁定 / 归档）"| K
    CLI -->|"同协议"| K
    PL -->|"写意图 / 检索请求，无写句柄"| K
    K -->|"单事务提交后才执行"| DB
    K --> FS
    DB --> OUT
    OUT -->|"快照 + 游标"| V
```

读图要点：

- 视图只提交意图，不提交最终状态；内核在**同一事务**里提交领域变化、请求收据与 outbox，然后才启动执行器（架构 §3）。
- 「快照 + 事件游标」是重连语义；批准事件不重放导致重复执行。
- 资产与文件系统操作跨介质，无法与状态库原子提交；沿用 05 §7 的「先登记、再执行、后审计」顺序，并用写意图 / lease 收敛。

---

## 7. 落地顺序（`DESIGN`）

目标域不能同时铺开；按依赖排序：

```mermaid
flowchart LR
    A["v6：projects + 行业包绑定 + sessions.project_id"] --> B["资产账本 + trash 索引 + 回收区恢复"]
    B --> C["收件箱 + 审计查询/导出"]
    C --> D["知识投影：源文档 + 快照 + 知识卡"]
    D --> E["编排：Scope/Task + 事件日志 + 调度器"]
    E --> F["插件 / Skill 注册与渐进加载"]
```

| 阶段 | 前置 | 产出 | 不能提前做的原因 |
|---|---|---|---|
| 1 项目化 | 现有会话表 | `projects`、`pack_revisions`、会话归属 | 没有项目，资产 / 知识 / 编排都无处挂 |
| 2 资产治理 | 项目化 | `assets`、`trash_items`、归档与恢复 | 回收区索引依赖项目 / 会话归属 |
| 3 治理闭环 | 资产 | `inbox_items`、审计查询与导出 | 收件箱项引用资产与会话 |
| 4 知识投影 | 项目 + Spec | 快照 / 知识卡 / Provenance | 快照需要 Spec 与项目隔离 |
| 5 编排 | 项目 + 会话 + 事件 | Scope/Task/事件日志/调度器 | 编排产物要归属项目，事件要可追溯 |
| 6 能力中心 | 上述全部 | 插件 / Skill 注册与启停 | 能力影响命令、视图与写意图 |

**当前落点（`FACT`）**：阶段 1–7 的治理闭环已基本接通（schema v15；测试 172 项通过；视图重连按事件游标增量恢复已于 P2-6 落地；四类内存事实状态于 v15 落库）；定时作业已有自动 tick 循环，触发时创建 Scope 与承载流程的任务，支持编辑并按新 cron 重算，按项目绑定拦截跨行业流程，包软删除 / 解绑 / 切包时自动暂停定时；行业包支持目录扫描与字段级草稿编辑；编排已有进程内 worker（含独立 worker 子会话）、任务级与合并窗口级 LLM 语义核对、项目级导出与混沌注入；收件箱支持批量裁定，资产删除、项目归档、定时删除 / 停用均改为「申请 → 批准 → 执行」（申请阶段不产生副作用，批准前先做只读前置校验，失败保留 pending）；共享路径写入由 `write_intents` 做文件级仲裁（冲突进 FIFO 队列、长任务可显式升级 lease）。能力 `capability/contributions` 已做运行时装配，并按四类稳定插槽只读渲染受限纯文本正文；命令贡献点已接入会话执行（Skill 注入 `SKILL.md`、插件注入声明的 `prompt`），并支持 `effect` 声明映射到写意图与工作流动作；8 段需求链路已有 `chain/projection` 投影，并在行业页「需求链路」渲染为 8 段面板（缺失段与失效引用显式标注）。剩余 `TARGET` 为插件 UI 宿主（`OPEN-11`）、独立进程级上下文隔离与 OS 沙箱等。

**迁移纪律**：每一阶段都必须走 `schema_migrations` 台账 + 迁移前 `VACUUM INTO` 备份（05 §6）；新表只增不改，禁止在同一迁移里重建既有表。

---

## 8. 待补齐与未决

| 编号 | 类型 | 内容 | 依据 |
|---|---|---|---|
| D1 | `FACT` | `projects` 表与 `sessions.project_id`；项目归档 | 需求 §4.3、ADR 0014 D2；表与会话归属、归档前置校验已落地；归档走收件箱批准流（项目删除语义仍 `OPEN-01`） |
| D2 | `FACT` | 行业包注册表、14 组声明解析、修订不可变与草稿发布 | 需求 §8.2–§8.3；注册 / 校验 / 草稿 / 发布 / 目录扫描 / 字段级编辑已落地 |
| D3 | `PARTIAL` | 资产账本、scratch/artifact 状态机、归档 / 墓碑 / 配额 | v9 已落地账本与状态机；配额数值 `OPEN` |
| D4 | `PARTIAL` | 回收区索引、回滚、批量逐项校验 | 索引 / 回滚已实现；删除已接入收件箱批准（单项 / 批量），批准按条目逐项前置校验并回显；回收区批量确认阈值仍 `OPEN` |
| D5 | `PARTIAL` | 知识投影快照 / 知识卡 / Provenance 表与派生事务 | v10 已落地表与派生事务；未决治理与深链未实现 |
| D6 | `PARTIAL` | 编排 Scope/Task/事件日志/定时/调度器/worker | v7 已落地账本与调度器；worker 执行（含子会话）、任务级与窗口级 LLM 核对、导出（统一脱敏）、项目级混沌与故障回放均已落地；独立进程级上下文隔离未实现 |
| D7 | `FACT` | 收件箱三类条目与批准 / 延期 / blocked 流程 | 需求 §11.1；三类条目 + `pending/approved/rejected/deferred/resolved` 裁定 + 批量裁定已落地；资产删除、项目归档、定时删除 / 停用均走批准流，批准前只读校验、失败保留 pending |
| D8 | `PARTIAL` | 冷归档 L0–L3 流水线与容量条 | 需求 §11.2；tombstone（L2）与 L3 账本标记已落地；流水线调度与容量条未完成 |
| D9 | `FACT` | 插件 / Skill 注册、启停、渐进加载、运行时装配、视图渲染与命令执行 | 需求 §12；账本、启停、渐进加载、`capability/contributions` 装配、视图正文声明与四类稳定插槽只读渲染、命令贡献点接入会话执行、命令 `effect`（写意图 / 工作流动作）均已落地；插件 UI 宿主归 `OPEN-11` |
| D10 | `FACT` | 审计查询、过滤、hash 链导出与告警 | ADR 0017；查询 / 过滤 / 导出、导出 hash 链、`audit/verify` 回读校验与失败告警（收件箱 notice + `audit.chain.broken`）均已落地 |
| D11 | `OPEN` | 项目删除 / 归档语义（本期只归档） | OPEN-01 |
| D12 | `FACT` | 授权记忆落库随会话、跨重启 opt-in、撤销与审计 | U17 / ADR 0013 D2；schema v14 接入读写；分类 TTL 与独立授权视图仍 `OPEN` |
| D13 | `FACT` | 待审批项 / 会话参数 / 草稿 / MCP pin 落库（v15） | 用户 2026-11-30「状态应有统一 SQLite 库」裁定；内存 HashMap 移除或降为快路径 |
| D13 | `OPEN` | 配额 / 保留期 / 容量数值 | OPEN-03 |
| D14 | `FACT` | 定时固定修订 + 显式升级；「自动跟随」为项目级 opt-in | OPEN-05 / ADR 0014 D1；固定修订、变更自动暂停与项目级自动跟随（`industry/auto_follow`，触发记录 `fixedRev` / `usedRev`）均已落地 |
| D15 | `OPEN` | 检查工具沙箱实现与批准界面 | OPEN-07 |
| D16 | `OPEN` | 跨模型比对差异的展示与裁定粒度 | OPEN-08 |
| D17 | `OPEN` | 需求链路的内核 schema | OPEN-09 |
| D18 | `OPEN` | 插件 UI 隔离宿主能力边界 | OPEN-11 |
| D19 | `OPEN` | 多窗口 / 多显示器下的视图生命周期 | OPEN-12 |
