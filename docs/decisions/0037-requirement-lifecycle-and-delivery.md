# ADR 0037 · 需求生命周期、修订轮次与交付检查（O23 决策卡）

日期：2026-12-19 · 状态：**已接受（`USER` 裁定，2026-12-19，采纳建议 D1–D6）** · 关联：[开发指南 O23](../requirements/development-guide.md)、FR-REQ-01–06、FR-IND-08、[ADR 0029](0029-requirement-sources.md)、[V2.20 §6/§10](../requirements/ui-v2.20.md#requirements)

> **裁定记录（2026-12-19）**：用户「按照建议继续」。§6 建议即生效裁定，逐项结果见 §7；§4 候选与 §6 论证保留为提案时的依据，供追溯。实现卡开出前不改 RPC、表或权限默认值；FR-REQ-02–06 仍为【未实现】。

## 1. 问题

V2.20 把需求作为项目内的第一等对象：需求有稳定编号、生命周期（已发起 → 进行中 → 待验收 → 已终结 → 已归档）、修订与交付轮次；交付前由内核按 Spec 与规则独立复核，豁免与脚本执行授权各自留痕、不跨轮继承；Hook 按事件触发检查并去重。内核现状只有需求新增与需求来源（`chain/requirement/add`、`chain/source/*`），其余均无表与 RPC（[开发指南 O23](../requirements/development-guide.md)）。

需要回答：

1. **需求对象**：与现有 `spec_requirements`（Spec 条款）的关系与数据归属；
2. **生命周期**：状态机与结构化决定的落库方式；
3. **修订与轮次**：何时增修订、何时增轮次、哪些状态不跨轮继承；
4. **交付检查**：规则分层、证据绑定、提交复核与旧入口；
5. **豁免与脚本授权**：字段、批准人来源、撤权语义；
6. **Hook 与事件**：配置、去重、递归防护与对 O10 / 插件阶段 3 的依赖；
7. **RPC 与命名**：新增接口的命名空间与兼容边界。

## 2. 依据

- V2.20 §1.2：补证保留编号与修订、进第 2 轮；改目标或条件先核对差异再确认修订（修订与轮次分别增加）；另起需求保留原单状态、计划与报告；核对标志、豁免、通过状态与临时授权不跨轮继承。
- V2.20 §6.2/§6.3：状态只由用户确认、提交、退回、终结与归档改变；普通聊天回复不代替结构化决定；多个入口引用同一事项，另一入口已决定或修订改变时回读并提示差异；提交时冻结修订、交付清单、检查结果、提交人与轮次。
- V2.20 §10.1–§10.4：规则按全局基础 / 行业 / 项目 / 需求分层，上级强制项不得被下级静默降级；交付检查分列文件齐备度与强制项满足度；证据绑定需求修订、Spec、构建、规则修订与交付物摘要；豁免单列理由、批准人、时间、规则修订、构建与轮次；脚本生成 / 试跑 / 提交修订 / 允许执行各自独立；撤权只影响后续执行，提交快照保留当时依据；Hook 按事件、规则修订、输入摘要与范围去重，写回不递归触发。
- [ADR 0029](0029-requirement-sources.md)：需求来源只保留定位、不自动建单；[ADR 0021](0021-knowledge-verdict-w1.md) D-3：审计与决定 actor 由服务端从已验证上下文取得，不取客户端自报。

## 3. 现状事实（`FACT`，可回读）

| 项 | 事实 | 出处 |
|---|---|---|
| 既有表 | `specs`、`spec_revisions`、`spec_requirements`、`requirement_links`；`requirement_sources`、`requirement_source_ops`（v40） | `state/schema_base_migrations.rs`、`state/requirement_sources.rs` |
| 既有 RPC | `chain/requirement/add`、`chain/link`、`chain/projection`、`chain/session_progress`、`chain/source/decide|list|mark` | `docs/integration/manifest.json` |
| 缺失 | 无需求状态机、修订、轮次、交付检查、豁免、脚本授权、Hook 的表与 RPC（schema 检索无对应表） | `state/` 检索 |
| 检查工具 | `industry/toolgen/preview|submit|trial` 已存在，FR-IND-08 部分实现；试跑结果落库与设计问题未闭环（O10） | `development-guide.md` FR-IND-08、O10 |
| 审批与审计 | 授权判定在内核、审批 300s 超时、收件箱与 `audit_events` 已具备 | NFR-S6/S7/S8、ADR 0013/0017 |
| 脚本执行 | 外部进程残余风险未消除（OS 沙箱后置）；脚本可联网、读写工作目录外 | NFR-S14、security.md |
| 视图 | `chain_view` 已有需求链视图；无生命周期与交付检查界面 | ui-specification §7.1 |

## 4. 候选方案

| 方案 | 做法 | 优点 | 代价与风险 |
|---|---|---|---|
| **A 扩展 `spec_requirements`** | 把需求当作 Spec 条款，在现有表上加状态与轮次 | 改动最小 | 需求是项目对象、独立于 Spec 修订；Spec 换版会牵动需求编号与状态，语义错位 |
| **B 独立需求聚合（建议）** | 新增 `requirements` / `requirement_revisions` / `requirement_rounds` / 决定事件 / 交付检查 / 证据 / 豁免 / 脚本授权 / Hook 表；`spec_requirements` 保持 Spec 条款语义，通过引用绑定 | 与 V2.20 语义一致；旧表语义不变；可分批迁移 | 新表多、需明确与 `chain/requirement/add` 的兼容映射 |
| **C 整库事件溯源** | 需求全量事件流重建状态 | 追溯最完整 | 与现有 SQLite 账本风格不符，成本高，收益不匹配 |

## 5. 判据

1. 内核为单一事实源，决定由内核校验，不信任视图自报（NFR-S6）。
2. 既有对象语义不变：`spec_requirements` 仍是 Spec 条款；来源（ADR 0029）不自动建单。
3. 修订与轮次分别计数；核对标志、豁免、通过状态、临时授权不跨轮继承。
4. 提交验收必须经内核独立复核，旧入口不得绕过。
5. 审计与批准人由内核从已验证的人通道取得（本地单用户），不取客户端入参。
6. 迁移只增表、可备份回滚；不引入新依赖（SQLite + Rust）。
7. 分阶段可交付：先生命周期与验收决定，再交付检查与豁免，脚本授权与 Hook 后置。

## 6. 建议（已由 §7 采纳）

- **对象模型**：`requirements(id, project, code, status, current_revision, upstream_id, created_at, updated_at)`；`code` 项目内 `REQ-NNN` 不复用；另起需求写 `upstream_id`，不继承原单验收与授权。`chain/requirement/add` 保留为同一存储的旧入口（建草稿需求），不新造第二套需求。
- **修订与轮次**：`requirement_revisions(requirement_id, revision, goal, acceptance_json, created_at)`；`requirement_rounds(requirement_id, revision, round, status, submitted_at, decided_at)`。补证：修订不变、轮次 +1；改目标或条件：先核对差异确认修订，修订 +1 且轮次 +1；另起：新编号、修订 1、第 1 轮。核对标志、豁免、通过状态、临时授权按 `(requirement_id, revision, round)` 存储，不继承。
- **生命周期与决定**：五态 `initiated → in_progress → pending_acceptance → closed → archived`；只由结构化决定（确认 / 开始 / 提交 / 通过 / 退回 / 提前终止 / 归档）改变；决定表 append-only，记录 actor、来源通道（会话卡 / 待办 / 行业项目）、`expected_revision`、`expected_round`；不一致返回最新状态与差异，不静默覆盖。
- **交付检查**：`delivery_checks` + `delivery_check_items` + `check_evidence`；规则按 全局基础 / 行业 / 项目 / 需求 四层解析，上级强制项不可被下级静默降级；证据绑定需求修订、Spec 修订、构建、规则修订与交付物摘要；`submit` 时由内核独立复核，缺文件 / 未检查 / 证据过期 / 授权缺失 / 强制项失败时拒绝；仅提醒项单列不阻断。
- **豁免**：仅规则明确准许时记录，字段含理由、批准人、时间、规则修订、构建、轮次、适用范围；批准人由内核写人通道身份（参考 ADR 0021 D-3）；不跨轮继承。
- **脚本授权**：生成 / 试跑 / 提交修订 / 允许执行各自独立；授权绑定项目、规则修订、脚本修订、输入摘要、触发范围；撤权只阻止后续执行，已提交证据保留当时授权依据；试跑与交付证据分列。沿用或扩展 `industry/toolgen/*`，不另造平行试跑机制。
- **Hook**：首期只支持本地事件（文件变更、任务完成、编排完成、提交验收前），配置存项目 Spec（与 `hooks/events.json` 双向同步）；事件去重键 = 事件标识 + 规则修订 + 输入摘要 + 执行范围；检查结果写回不递归触发同一轮；插件事件与失败处理依赖 O10 / 插件阶段 3 前置裁定，未定前不实现。
- **RPC 命名建议**：沿用 `chain/` 前缀扩展：`chain/requirement/{get,list,decide,revise}`、`chain/delivery/{check,submit,waive}`、`chain/script/{grant,revoke}`、`chain/hook/{set,toggle,event}`；具体名字与入参在实现卡定。
- **落地顺序**：① 需求 / 修订 / 轮次 / 验收决定（V2-10）；② 交付检查 / 豁免 / 证据（V2-12、V2-13）；③ 脚本授权与 Hook（依赖 O10）。

## 7. 用户裁定（2026-12-19，采纳建议）

| # | 裁定项 | 结果 |
|---|---|---|
| D1 | 需求对象归属 | **B：独立需求聚合**（`requirements`、`requirement_revisions`、`requirement_rounds`、决定 / 交付检查 / 证据 / 豁免 / 脚本授权 / Hook 新表）；`spec_requirements` 保持 Spec 条款语义 |
| D2 | 生命周期与决定 | **五态 + 结构化决定 append-only + 乐观并发回读**（`expected_revision` / `expected_round`） |
| D3 | 修订与轮次 | **补证轮次 +1；改范围先确认修订，修订 +1 且轮次 +1；核对标志、豁免、通过状态、临时授权不跨轮** |
| D4 | 交付检查范围 | **首期只做文件齐备 + 强制项 + 豁免；脚本授权与 Hook 后置** |
| D5 | Hook 事件范围 | **首期仅本地事件（文件变更、任务完成、编排完成、提交验收前）；插件事件依赖 O10 后置** |
| D6 | RPC 命名 | **沿用 `chain/` 前缀扩展**（`chain/requirement/*`、`chain/delivery/*`、`chain/script/*`、`chain/hook/*`）；具体名字与入参在实现卡定 |

生效顺序：① 需求 / 修订 / 轮次 / 验收决定（V2-10）——实现卡见 [V2-10 需求生命周期实现卡](../design/v2-10-requirement-lifecycle-card.md)；② 交付检查 / 豁免 / 证据（V2-12、V2-13）；③ 脚本授权与 Hook（依赖 O10）。每阶段以独立实现卡交付，迁移只增表、可备份回滚。

## 8. 关联

[开发指南](../requirements/development-guide.md) · [V2.20 §6](../requirements/ui-v2.20.md#requirements) · [V2.20 §10](../requirements/ui-v2.20.md#delivery) · [V2 契约](../requirements/ui-v2-contract.md) · [ADR 0029](0029-requirement-sources.md) · [ADR 0021](0021-knowledge-verdict-w1.md) · [ADR 0036](0036-embedded-browser-content-page.md)
