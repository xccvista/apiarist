# 剩余任务执行计划

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../../README.md)。

| 项 | 内容 |
|---|---|
| 日期 | 2026-11-29 |
| 依据 | [11 目标域](11-target-domain-architecture.md) §8、[13 非功能与追溯](13-nfr-testing-traceability.md) §3/§5/§7、[需求 §18](../../requirements/apiarist-requirements.md) |
| 基线 | schema v15；开工时 `cargo test --workspace` 132 项通过（core 105 + view 27）；当前 172 项（core 136 + view 36） |
| 状态口径 | `FACT` 已落地；`TARGET` 未实现；`OPEN` 待裁定。任何 `PARTIAL` 不等于验收通过 |

> 本计划只排列**剩余工作**，不重复已落地的阶段 1–7 主干。数值型完成度不计算、不承诺。

---

## 1. 批次与依赖

| 批次 | 主题 | 可开工条件 | 主要产出 |
|---|---|---|---|
| P0 | 安全与治理硬缺口 | 大部分无阻塞 | 破坏性操作批准流、内核残留治理、凭据权限、授权/游标裁定 |
| P1 | 目标域补齐 | 部分依赖 OPEN | 冷归档流水线、知识治理、批量校验、定时 opt-in、能力写意图、链路视图 |
| P2 | 验收与体验 | 部分依赖 OPEN | 命令面板、检查器页签、消息类型、关键状态、IME、Spec/授权界面 |
| P3 | 证据与债务 | 无阻塞（可与 P0–P2 并行） | T2–T8、基准、RPC 契约测试、CI、Ubuntu 实机证据、追溯表 |

依赖关系：

```mermaid
flowchart LR
    P0A["P0-1 破坏性操作批准流"] --> P1C["P1-3 批量逐项校验"]
    P0B["P0-2 授权/事件游标裁定"] --> P2F["P2-6 重连与事件恢复"]
    P1A["P1-1 冷归档流水线"] --> P2D["P2-4 容量与关键状态"]
    P1B["P1-2 知识未决/深链"] --> P2E["P2-5 源文档编辑"]
    P1E["P1-5 能力写意图/工作流动作"] --> P2A["P2-1 命令面板"]
```

---

## 2. P0 · 安全与治理硬缺口

### P0-1 项目 / 定时破坏性操作接入收件箱批准流

- **状态**：`FACT`（2026-11-29 完成）。新增 `approval` 模块；`project/archive`、`orchestration/schedule/delete`、`schedule/toggle(enabled=false)` 改为登记 pending；批准前 `precheck` 只读校验，失败保留 pending；批量逐项回显。
- **目标**：项目归档、定时删除/停用等破坏性操作不再直接执行，统一走「申请 → 批准 → 执行」。
- **前置**：无（资产删除的批准流已可复用）。
- **改动面**：
  - `crates/apiarist-core/src/state.rs`：收件箱条目携带目标类型 / 目标 id / 申请参数；批准事务内执行并写审计。
  - `crates/apiarist-core/src/endpoint.rs`：`project/archive`、`schedule/delete|disable` 改为「登记 pending 并返回条目 id」；新增批准执行分支时保持前置校验（运行中会话、未终态任务）。
  - `crates/apiarist-view/src/main.rs`：收件箱渲染新条目类型与目标摘要；批量批准逐项返回结果。
  - `crates/apiarist-cli/src/main.rs`：收件箱裁定与项目归档命令联动。
- **测试**：
  - 申请后不产生副作用；批准后执行且只执行一次；拒绝后无副作用。
  - 前置校验失败时批准被拒绝并保留 pending。
  - 跨项目目标拒绝；批量批准部分失败逐项回显。
- **验收**：NFR-13；需求 17.3 / 17.7；审计包含申请人与批准动作。

### P0-2 授权持久化与事件游标

- **状态**：`FACT`（2026-11-30 完成；机制依据 U17 / [ADR 0013 D2](../../decisions/0013-asset-governance-baseline.md)，非代理新设定）。
- **已落地**：schema v14 新增 `client_events`（append-only，`replayable=0` 的批准事件不参与重放）与 `client_cursors`；v4 已建的 `permission_grants` 接入真实读写。Broker 启动时默认**不**续用旧授权，仅 `auth.persistGrants=true` 显式 opt-in 才恢复；`allow_session` 落库并写 `permission.grant` 审计，`fs` 前缀先 canonicalize；`permission/list`、`permission/revoke` 支持按授权 id / 会话 / 类别 / MCP server / 工具撤销并写 `permission.revoke` 审计；会话删除级联清理授权；`events/since` 按 `(after, after+limit]` 拉取可重放事件并回写游标；CLI `apiarist permission list|revoke`、`apiarist events since`。core 新增 4 项测试。
- **目标**：解决 NFR-17 / NFR-28、C3 / C4 的机制部分。
- **边界**：视图按游标增量刷新、断线自动重连已在 P2-6 落地（见下）；分类 TTL 数值与独立授权列表视图仍 `OPEN`。批准事件只入库不重放，不代表已实现「批准重入不重复执行」的端到端验证。

### P0-3 Linux 强杀残留内核与单实例

- **状态**：`FACT`（2026-11-29 完成）。新增 `apiarist-core::runtime`：`kernel.pid`（pid / owner / view_pid）记录、`classify` / `plan_startup` 纯函数判定、Linux 进程组回收；`ensure_kernel` 启动时复用 / 回收 / 拒绝 / 重拉，`KernelGuard` 与内核停机同步清理记录。4 项无头测试覆盖分类、启动矩阵、记录往返与坏 JSON。
- **目标**：NFR-04、09 C10。
- **改动面**：`crates/apiarist-view/src/shell.rs` / `client.rs`：PID 文件、启动时残留检测与回收、进程组终止、单实例锁。
- **测试**：无头测试覆盖 PID 解析、过期 PID、二次启动拒绝。
- **风险**：误杀外部手动 `apiarist serve`；必须区分「视图自拉内核」与「外部复用」。

### P0-4 凭据文件权限

- **状态**：`FACT`（2026-11-29 完成）。新增 `paths::restrict_file`，`write_endpoint_info` 写后显式 `0600`；测试覆盖不依赖 umask 的收紧。
- **目标**：NFR-15，`endpoint.json` 显式 `0600`。
- **改动面**：端点配置文件写入路径；迁移已有文件权限。
- **测试**：Unix 下权限断言；Windows 下跳过并记录。

### P0-5 文档偏差校准

- **状态**：`FACT`（2026-11-30 完成）。11 §8 D1 / D7、13 的 NFR-17 / NFR-28 与 C3 / C4、05 D1 / §5.7、06 P4 / R7、README 与本文的授权/事件游标口径已按代码事实重写。
- **目标**：修正 [11 §8 D1](11-target-domain-architecture.md#L327) 的过期描述（归档前置校验已落地）。
- **验收**：11 / 13 / README 对同一能力的 FACT/TARGET 表述一致；README 历史段保留 `DESIGN`/`FACT` 时间线，顶部状态行给出当前口径。

---

## 3. P1 · 目标域补齐

### P1-1 冷归档流水线与容量条

- **目标**：D8、17.7；补齐 L0–L3 调度、容量评估与展示。
- **改动面**：
  - `assets.rs`：候选筛选、容量评估、流水线状态；`schedule.rs`：周期任务。
  - `endpoint.rs`：`asset/quota|pipeline`；视图容量条与流水线状态。
- **依赖**：`OPEN-03` 数值只能作为可配置项，不得硬编码为产品默认。
- **测试**：候选选择边界、触顶延期、墓碑与 L3 标记、项目隔离。

### P1-2 知识未决、Provenance 深链、源文档编辑

- **状态**：`FACT`（2026-11-30 完成）。内核新增 `knowledge/pending/list`、`knowledge/card/decide`；知识卡 `finalized` 为吸收态，未决可在 `draft` / `conflict` / `unknown` 间重分类。快照与知识卡深链为确定性字符串 `apiarist://knowledge/<project>/<spec>/snapshot/<id>#card-<id>`。源文档保存改为先申请写意图、冲突拒绝、成功后提交并写审计，不触发派生。视图知识页新增未决列表、定位快照、确认定稿、复制深链与源文档编辑器；需求链路 `knowledge_pending` 与知识页共用同一计数（FR-KN-15）。
- **目标**：D5、17.5。
- **改动面**：
  - `knowledge.rs`：未决查询/裁定；快照与知识卡的深链标识。
  - 源文档视图内编辑走写意图 + 审计，不绕过 `gate_fs`。
  - 视图三栏补充未决列表与深链跳转。
- **测试**：未决状态机、深链唯一性、编辑失败不落半成品（`knowledge.rs` 3 项新增；`chain.rs` 1 项新增）。
- **未覆盖**：未决四类中的 claim / RTM 尚未建模；视图内多会话草稿保护归 P2-5。

### P1-3 批量逐项校验

- **状态**：`FACT`（已有实现）。`approval::decide_batch` 逐项调用 `decide`，单项前置校验失败保留 `pending` 并以错误回显，成功项不回滚；`inbox/decide_batch` 回显 `items`，视图与 CLI 均逐项展示失败计数。
- **目标**：D4；批量批准前逐项校验前置条件。
- **改动面**：`state.rs` 批量裁定返回逐项结果；`endpoint.rs` / 视图 / CLI 回显。
- **测试**：部分失败不吞并、成功项不回滚、失败项保留 pending。

### P1-4 定时「自动跟随修订」opt-in

- **状态**：`FACT`（2026-11-29 完成）。项目级开关持久化在 `settings`（`project.<id>.industry.autoFollowRev`），RPC `industry/auto_follow` 读取 / 设置；默认关闭并固定创建时修订，开启且项目仍绑定同一包时按包当前修订运行；解绑 / 切包仍自动暂停。触发审计与 `scheduler.fire` 事件同时记录 `fixedRev` 与 `usedRev`。
- **目标**：D14；固定修订已落地，补项目级显式 opt-in。
- **改动面**：`industry.rs` / `schedule.rs` / 项目设置；变更时行为分支与提示。
- **测试**：默认固定、opt-in 后跟随、切包/解绑仍安全暂停。

### P1-5 贡献点影响写意图与工作流动作（先契约后实现）

- **状态**：`FACT`（2026-11-30 完成）。契约 v2：插件命令可选声明 `effect = none | write-intent | workflow-action`，只描述意图、不携带可执行代码；`write-intent` 映射到 `claim_write_intent`（路径限定会话工作目录内，冲突排队并拒绝，成功写 `capability.effect.write_intent` 审计）；`workflow-action` 在会话所属项目创建编排 Scope / Task（未绑定项目或项目归档时拒绝，写 `capability.effect.workflow_action` 审计）；越权声明在登记与装配阶段均被拒绝；停用后命令与 effect 一并失效。`capability.rs` 新增 4 项测试。
- **目标**：D9 收尾；四类扩展点全部可声明。
- **实现步骤（已执行）**：
  1. 契约 v2 设计：命令可选声明 `effect = none | write-intent | workflow-action`，仅描述意图，不携带可执行代码。
  2. 写意图：映射到现有 `claim_write_intent`，仍受路径门控、租约与审计约束。
  3. 工作流动作：映射到编排 Scope/Task 创建，不新增权限层。
  4. 校验：越权声明在登记与装配阶段拒绝。
- **测试**：越权声明拒绝、写意图进入排队、工作流动作归属项目、停用即失效。
- **风险**：把「声明」误当授权；必须在实现中保持逐次裁决。

### P1-6 8 段需求链路视图

- **状态**：`FACT`（2026-11-30 完成）。行业页「需求链路」在需求列表下渲染 8 段面板：按内核 `SEGMENTS` 固定顺序补全，投影缺段标 `absent`、引用对象不存在标「失效引用」，空态不预置完成；切换需求与进入页签时读取 `chain/projection`，旧投影按 Spec id 隔离不串显。`apiarist-view` 新增 3 项纯格式化测试（空态 8 段、缺段补 absent、失效引用与空段）。
- **目标**：17.4；RPC `chain/projection` 已有，补视图渲染。
- **改动面**：`apiarist-view/src/main.rs` 行业页链路面板；缺失段与失效引用明确标注。
- **测试**：纯格式化函数覆盖空态、缺段、失效引用。

### P1-7 审计 hash 链与告警

- **状态**：`FACT`（2026-11-30 完成）。`audit/export` 逐条附加 `chain_seq` / `prev_hash` / `chain_hash`（sha256，首个 `prev_hash` 为固定 genesis），链覆盖全部原始字段；`audit/verify` 不信任导出声明、全部重算，可定位字段篡改、`chain_hash` 篡改、删除中间事件与顺序错乱；失败可按 `--alert` 写收件箱 notice 并记 `audit.chain.broken`；CLI 新增 `apiarist audit export`（输出含链头）与 `apiarist audit verify --input --alert`。独立 `APIARIST_DATA_DIR` 端到端验证：导出 → 回读通过 → 篡改 → 检出并告警。`audit.rs` 新增 2 项测试。
- **目标**：D10、NFR-20。
- **改动面**：审计导出 hash 链、回读校验、异常告警；与收件箱联动。
- **测试**：T8；篡改检测；导出可回读。

---

## 4. P2 · 验收与体验

| 编号 | 任务 | 关键改动 | 验收 |
|---|---|---|---|
| P2-1 | 命令面板 + `/` 菜单 + Ctrl+K | 新面板模块；内置 / Skill / 插件命令与来源标签；键盘导航 | 17.1、17.8、NFR-23 |
| P2-2 | 检查器五页签 | 会话页检查器拆页签（装配 / 资产 / 改动 / 授权 / 能力） | 17.2 |
| P2-3 | 11 类消息映射 | 先补需求侧映射（C5），再扩展渲染 | 17.2、C5 |
| P2-4 | 8 类关键状态与容量展示 | 空 / 载入 / 失败 / 离线 / 权限 / 配额 / 归档 / 冲突 | 17.9 |
| P2-5 | 源文档编辑入口与草稿保护 | 写意图 + 审计 + 切会话草稿 | 17.5、FR-SESS-19 |
| P2-6 | 重连与事件恢复 | `FACT`：EventClient 自动重连 + `view-state.json` 游标增量刷新 | NFR-17/28 |
| P2-7 | 会话项目过滤、rail 徽标实时刷新 | 查询参数与计数推送 | 17.2、NFR-27 |
| P2-8 | Spec 界面与授权列表 | 能力中心补两页签 | 17.8 |
| P2-9 | Ubuntu 26 中文 IME 与多窗口 | 实机验证；多窗口受 `OPEN-12` 阻塞 | NFR-22、17.1 |

### P2-6 重连与事件恢复（`FACT`，2026-11-30）

- `EventClient::spawn` 的后台线程在断线后不退出：每次重连重新读 `endpoint.json`（端口 / token 可能变化），300ms 起指数退避到 5s；离线调用立即失败而不是挂起。
- 事件流新增 `KernelEvent::Reconnected` 与首次 `Ready` 区分：首次走全量快照，重连只按 `view-state.json` 的 `eventCursor` 调 `events/since` 增量刷新；本地游标超过内核水位时回退全量快照。
- 成功的状态变更 RPC 写 `domain.changed` 可重放事件（`area` 映射到会话 / 项目 / 资产 / 知识 / 行业 / 收件箱 / 审计 / 能力 / 编排 / 设置）；批准事件仍 `replayable=0`，视图侧再过滤一次，不保存批准状态。
- 视图按区域刷新对应快照，不清空用户当前页面；断线时丢弃旧连接的流式缓冲，避免重连后拼接半条回复。
- 验收：`events/since` 返回 `maxSeq`，视图游标与内核 `client_cursors` 双向推进；新增 6 项视图纯逻辑测试 + 3 项内核测试，`cargo test --workspace` 168 项通过。重连期间已发出的工具请求不自动重放，仍属边界；待审批项内存态已于下方 v15 项收敛。

### 内存事实状态落库（`FACT`，2026-11-30，schema v15）

- 用户裁定「状态信息应有统一 SQLite 库，不应散落内存」。v15 新增四表，把此前仅存内存的四类事实迁入状态库：
  - `permission_requests`：待审批项的请求事实 + grant 草稿 + 状态流转。oneshot sender 随进程生灭不可恢复；内核启动时把遗留 `pending` 统一标 `timeout`（等待它的轮次已结束），视图经 `permission/requests` 只恢复仍可操作的项，避免僵尸卡片。
  - `session_overrides`：`temperature` / `reasoningEffort` 随会话入库，`App.overrides` 内存 HashMap 已移除，SQLite 为唯一权威（原 V1 计划落地）。
  - `session_drafts`：未发送文本随会话入库，视图经 `draft/list` / `draft/set` 读写，内核重启 / 视图重连后自动恢复；会话删除级联清理。
  - `mcp_pins`：工具定义指纹跨重启保留，才能发现停机期间的定义漂移并撤销该 server 授权；推翻 ADR 0010 M5「pin 只放内存、不新增表」的早期表述。
- 会话删除级联清理 `permission_requests` / `session_overrides` / `session_drafts`；MCP pin 按 server 独立管理。
- 验收：新增 4 项内核测试覆盖生命周期 / 跨重启 / 级联 / pin 回读，`cargo test --workspace` 172 项通过。分类 TTL 数值、MCP 数据契约 ADR 仍 `OPEN`。

---

## 5. P3 · 证据与债务（可与 P0–P2 并行）

| 编号 | 任务 | 产出 |
|---|---|---|
| P3-1 | 补 T2–T8 | 授权撤销、工具配对、授权超时、迁移回读、视图交互、基准、hash 回读 |
| P3-2 | 性能基准 | 固定负载内存 / 启动 / 帧；NFR-06/07/09 读数 |
| P3-3 | 22 个 RPC 契约测试 | 请求 / 响应示例帧与失败分支 |
| P3-4 | CI | 构建 + 测试 + 格式检查 |
| P3-5 | Ubuntu 26 实机证据包 | 视图 / 内核生命周期、发送流式、强杀回收 |
| P3-6 | 追溯表 | 需求号 → 文档章节 → 测试的机器可读表 |
| P3-7 | 独立进程级 worker 隔离 | 设计先行；受资源与沙箱 `OPEN` 影响 |
| P3-8 | 插件 UI 宿主边界 | 仅设计/裁定，受 `OPEN-11` 阻塞 |

---

## 6. OPEN 阻塞清单

| 编号 | 阻塞内容 | 影响任务 |
|---|---|---|
| ~~OPEN-02~~ | 授权记忆持久化 → 已由 U17 / ADR 0013 D2 裁定并于 P0-2 实现；剩余 TTL 数值与独立授权视图仍未决 | P2-6（视图增量刷新） |
| OPEN-03 | 配额 / 保留期 / 容量数值 | P1-1、P2-4 |
| OPEN-07 | 检查器沙箱与批准界面 | P1-1、P3-7 |
| OPEN-08 | 跨模型比对粒度 | 未排期 |
| OPEN-09 | 需求链路内核 schema | P1-6 的深链部分 |
| OPEN-11 | 插件 UI 宿主边界 | P3-8 |
| OPEN-12 | 多窗口 / 多显示器生命周期 | P2-9 |
| C5 | 11 类消息映射 | P2-3 |

> 上表未裁定前，相关任务只能做「机制预留 + 明确拒绝」，不得默认选一个实现。

---

## 7. 每批完成定义（DoD）

1. `cargo test --workspace` 全绿；新增测试覆盖主路径与至少一个失败分支。
2. 新行为写审计；涉及写操作必须走写意图或批准流。
3. 同步更新 11 / 13 / README 的 `FACT` / `TARGET` / 测试计数，禁止把未实现写成已实现。
4. 不引入 schema 破坏性变更；迁移走 `schema_migrations` + 迁移前备份。
5. 视图改动不把业务裁决放进视图；内核仍是唯一权威。
6. 文档与代码同批提交（若用户要求提交）。

---

## 8. 建议里程碑

| 里程碑 | 包含 | 结果 |
|---|---|---|
| M1 | P0-1、P0-3、P0-4、P0-5 | 破坏性操作全部受批准流约束；Linux 残留与凭据权限收敛 |
| M2 | P1-1、P1-2、P1-3、P1-4 | 资产 / 知识 / 收件箱 / 定时的目标域闭环 |
| M3 | P1-5、P1-6、P1-7 | 能力四类扩展点齐备；链路可视图化；审计可验证 |
| M4 | P2-1 ~ P2-8 | 验收 17.x 的主要视图缺口收敛 |
| M5 | P3-1 ~ P3-6 | 测试、基准、CI、实机证据与追溯表补齐 |

---

## 9. 明确不在本计划内

- OS 级沙箱实现（`OPEN`，当前只保留 `sandbox/status` 预检且 `active=false`）。
- 多用户、账号体系、公网服务。
- 浏览器 / WebView / Electron 桌面壳。
- L1 WASM 插件宿主（`OPEN-11` 未裁定）。
