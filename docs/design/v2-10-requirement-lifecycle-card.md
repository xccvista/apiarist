# V2-10 · O23 需求生命周期与验收决定实现卡（第一批：需求对象、修订轮次与决定）

日期：2026-12-20 · 状态：**已执行**（内核第一批已实现，2026-12-20；交付检查与视图待后续卡） · 依据：[ADR 0037](../decisions/0037-requirement-lifecycle-and-delivery.md)、[开发指南](../requirements/development-guide.md) FR-REQ-01–03 / O23、[V2 契约](../requirements/ui-v2-contract.md) V2-10、[V2.20 §6](../requirements/ui-v2.20.md#requirements)

> 本卡已执行（内核第一批，2026-12-20）：实现与验证记录见 §11；交付检查、豁免、脚本授权与视图仍属后续卡（§10）。

## 1. 目标 / 非目标

- **目标**：按 ADR 0037 D1–D3、D6 落内核侧需求聚合第一批：新表 `requirements`、`requirement_revisions`、`requirement_rounds`、`requirement_decisions`、`requirement_spec_links`（迁移 v43，若 V2-14 卡已先占 v43 则顺延为当前 `SCHEMA_VERSION + 1`）；项目内 `REQ-NNN` 编号分配；创建、修订（补证 / 改范围）、生命周期决定（确认 / 提交 / 通过 / 退回 / 提前终止 / 归档）与乐观并发回读；`chain/requirement/{create,list,get,revise,decide}` RPC；旧 `chain/requirement/add` 保留为同一存储的旧入口。
- **非目标**（后续卡）：交付检查 / 证据 / 豁免（V2-12、V2-13，ADR 0037 生效顺序 ②）；脚本授权与 Hook（③，依赖 O10）；需求来源 `chain/source/*` 改为写入新需求聚合（来源只保留定位，ADR 0029）；需求与任务派发 / 会话确认卡的联动（V2-07、V2-10 视图）；Skill/Spec 编辑稿契约；任何视图改动。

## 2. 基线与输入（2026-12-20 回读）

| 项 | 事实 | 证据 |
|---|---|---|
| schema | `SCHEMA_VERSION = 42`；迁移为 `if current < N` 链；`record_migrations` 在 `state/backup_maintenance.rs:121` 维护显式版本清单；旧库升级前自动备份 | `state/schema_base_migrations.rs:1`、`state/migrations.rs:10-237` |
| 既有 Spec 表 | `specs`、`spec_revisions`、`spec_requirements(id, spec_rev_id, key, title, acceptance)`、`requirement_links`（`segment` 有 CHECK 约束）；`spec_requirements` 是 Spec 条款，不是项目需求对象 | `state/schema_base_migrations.rs:235-274` |
| 既有需求来源 | `requirement_sources` / `requirement_source_ops`（v40）；来源只保留定位、不自动建单（ADR 0029） | `state/requirement_sources.rs:1-24` |
| 既有链 RPC | `chain/requirement/add {specId,key,title,acceptance?}` → `ensure_spec_revision` + `add_spec_requirement`，返回 `{requirement: SpecRequirementRow}`；`chain/link`、`chain/projection`、`chain/session_progress`、`chain/source/*` | `endpoint/dispatch/chain.rs:95`、`chain/requirements.rs:13` |
| 缺失 | 无需求状态、修订、轮次、决定、交付检查、豁免、脚本授权、Hook 的表与 RPC（检索 `state/` 无对应表） | `state/` 检索 |
| 代码风格参考 | `chain/source/` 用 serde 结构体 + `deny_unknown_fields` + `rename_all = "camelCase"` 解析入参，写操作 `TransactionBehavior::Immediate` | `chain/source/mod.rs:1-60` |
| id / 时间 | 新实体 id 用 `uuid::Uuid::new_v4().to_string()`；时间戳 `now_ms()`（INTEGER ms） | `state/assets_lifecycle.rs:26`、`state/row_mappers_core.rs:5` |
| 审计 | `audit_events` 只追加；现有 `settings` / `settings_roles` 的 `author_source` 约定：缺省 `user` / `default`，客户端自报标 `client` | `audit/types.rs:22-47`、`settings_roles/mod.rs:128` |
| 接口目录 | `docs/integration/manifest.json` 由 `scripts/gen_integration_manifest.py` 自动提取，改 RPC 后须重生成并 `--check` | 协作指南 §4 |

## 3. 范围 / 禁区

- **只改**：`crates/apiarist-core/src/state/`（新 `requirements.rs` 与 `requirements_*.rs` 职责文件或 `requirements/` 目录、`schema_base_migrations.rs`、`migrations.rs`、`backup_maintenance.rs`、`mod.rs`）、`crates/apiarist-core/src/chain/`（新 `requirement/` 目录或 `requirement.rs`，`mod.rs` 挂载）、`endpoint/dispatch/chain.rs`、相关测试、`docs/integration/manifest.json`（生成）与受影响文档（见 §8）。
- **禁区**：不改 `spec_requirements` / `requirement_links` 表结构与语义；不改 `chain/link`、`chain/projection`、`chain/source/*` 行为；不改 `chain/requirement/add` 的入参与返回结构；不改视图；不实现交付检查 / 豁免 / 脚本授权 / Hook；不新增依赖（沿用 `uuid`、`rusqlite`、`serde`、`serde_json`、`anyhow`）；生产代码零 `unwrap()` / `expect()` / `panic!` / `unsafe`。
- **迁移版本**：实现时以当前 `SCHEMA_VERSION + 1` 为准；若 V2-14 卡（ADR 0038，v43 `project_roles`）先合入，本卡用 v44。迁移只增表，不改旧表。

## 4. 数据模型（迁移只增表）

```sql
CREATE TABLE IF NOT EXISTS requirements (
  id               TEXT PRIMARY KEY,
  project_id       TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  code             TEXT NOT NULL,
  title            TEXT NOT NULL,
  status           TEXT NOT NULL CHECK(status IN ('initiated','in_progress','pending_acceptance','closed','archived')),
  current_revision INTEGER NOT NULL DEFAULT 1,
  current_round    INTEGER NOT NULL DEFAULT 1,
  upstream_id      TEXT REFERENCES requirements(id),
  created_at       INTEGER NOT NULL,
  updated_at       INTEGER NOT NULL,
  UNIQUE(project_id, code)
);
CREATE INDEX IF NOT EXISTS idx_requirements_project ON requirements(project_id);
CREATE INDEX IF NOT EXISTS idx_requirements_upstream ON requirements(upstream_id);

CREATE TABLE IF NOT EXISTS requirement_revisions (
  requirement_id TEXT NOT NULL REFERENCES requirements(id) ON DELETE CASCADE,
  revision       INTEGER NOT NULL,
  goal           TEXT NOT NULL DEFAULT '',
  acceptance     TEXT NOT NULL DEFAULT '',
  created_at     INTEGER NOT NULL,
  PRIMARY KEY(requirement_id, revision)
);

CREATE TABLE IF NOT EXISTS requirement_rounds (
  requirement_id TEXT NOT NULL REFERENCES requirements(id) ON DELETE CASCADE,
  round          INTEGER NOT NULL,
  revision       INTEGER NOT NULL,
  status         TEXT NOT NULL CHECK(status IN ('open','pending_acceptance','accepted','returned','aborted')),
  submitted_at   INTEGER,
  decided_at     INTEGER,
  PRIMARY KEY(requirement_id, round)
);

CREATE TABLE IF NOT EXISTS requirement_decisions (
  id                TEXT PRIMARY KEY,
  requirement_id    TEXT NOT NULL REFERENCES requirements(id) ON DELETE CASCADE,
  revision          INTEGER NOT NULL,
  round             INTEGER NOT NULL,
  decision          TEXT NOT NULL CHECK(decision IN ('confirm','submit','accept','return','terminate','archive','revise')),
  actor             TEXT NOT NULL,
  actor_source      TEXT NOT NULL CHECK(actor_source IN ('default','server')),
  channel           TEXT NOT NULL CHECK(channel IN ('chat_card','inbox','industry')),
  expected_revision INTEGER NOT NULL,
  expected_round    INTEGER NOT NULL,
  payload           TEXT,
  created_at        INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_requirement_decisions_req ON requirement_decisions(requirement_id, created_at);

CREATE TABLE IF NOT EXISTS requirement_spec_links (
  spec_requirement_id TEXT PRIMARY KEY REFERENCES spec_requirements(id) ON DELETE CASCADE,
  requirement_id      TEXT NOT NULL REFERENCES requirements(id) ON DELETE CASCADE,
  created_at          INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_requirement_spec_links_req ON requirement_spec_links(requirement_id);
```

- `requirement_rounds` 主键取 `(requirement_id, round)`：轮次按需求全局递增，每行记录该轮绑定的修订（补证轮修订不变、改范围轮修订 +1）。
- `requirement_decisions` 只追加：`Store` 不提供更新 / 删除方法；数据库层不设改删触发器（与 `audit_events` 一致，靠接口面约束）。
- 迁移常量建议放新文件 `state/requirements.rs`（`MIGRATION_V43` 或顺延版本），在 `migrations.rs` 追加分支、在 `backup_maintenance.rs::record_migrations` 版本清单追加条目、`SCHEMA_VERSION` 同步加一。

## 5. 行为规则

1. **编号分配**：项目内 `REQ-NNN`（至少 3 位零填充，如 `REQ-001`、`REQ-006`；超过 999 自然进位为 `REQ-1000`）。在写事务内取该项目现有 `code` 的最大数字后缀 + 1；不复用已归档 / 已终结编号；`UNIQUE(project_id, code)` 兜底。
2. **创建**（`chain/requirement/create`）：入参 `projectId`、`title`、可选 `goal`、`acceptance`、`upstreamId`。项目必须存在（`Store::get_project`）；`title` trim 非空且 ≤ 200 字符；`goal` / `acceptance` 可空（默认空串）；`upstreamId` 若给必须存在且同项目（跨项目或不存在报错「上游需求不存在」）。落库：`requirements(status='initiated', current_revision=1, current_round=1)` + `requirement_revisions(1, goal, acceptance)` + `requirement_rounds(round=1, revision=1, status='open')`；审计 `chain.requirement.create`。
3. **决定**（`chain/requirement/decide`）：入参 `requirementId`、`decision`、`expectedRevision`、`expectedRound`、`channel`（`chat_card` / `inbox` / `industry`）、可选 `note`。`actor` 由内核写为 `user`、`actor_source='default'`，**不接受客户端传入 actor**（本地单用户默认身份；身份基础设施出现后按 ADR 0021 D-3 换为已验证人通道）。全部校验与写入在同一个 `Immediate` 事务内：
   - 先核对 `expectedRevision == current_revision` 且 `expectedRound == current_round`；不一致报错并在文案中给出当前修订、轮次与状态（如「需求已变化：当前修订 2、轮次 2、状态 进行中，请回读后重试」），不写入、不追加决定。
   - 状态迁移表（其余组合一律拒绝并提示当前状态）：

     | 决定 | 允许的当前状态 | 结果状态 | 轮次副作用 | 附加校验 |
     |---|---|---|---|---|
     | `confirm`（确认并开始） | `initiated` | `in_progress` | 无（第 1 轮保持 `open`） | 无 |
     | `submit`（提交验收） | `in_progress` | `pending_acceptance` | 当前轮 `open → pending_acceptance`，写 `submitted_at` | 当前轮必须为 `open`（退回后须先修订开新轮） |
     | `accept`（通过） | `pending_acceptance` | `closed` | 当前轮 `pending_acceptance → accepted`，写 `decided_at` | 当前轮必须为 `pending_acceptance` |
     | `return`（退回） | `pending_acceptance` | `in_progress` | 当前轮 `pending_acceptance → returned`，写 `decided_at` | `note` trim 非空 |
     | `terminate`（提前终止） | `initiated` / `in_progress` / `pending_acceptance` | `closed` | 当前轮若为 `open` 或 `pending_acceptance` 则转 `aborted`，写 `decided_at` | `note` trim 非空；不记为通过 |
     | `archive`（归档） | `closed` | `archived` | 无 | 不得存在 `open` / `pending_acceptance` 轮次 |

   - 每次成功决定追加一条 `requirement_decisions`（含当时 `revision` / `round`、`expected_revision` / `expected_round`、`actor`、`actor_source`、`channel`、`payload`）并更新 `requirements.status` / `updated_at`；审计 `chain.requirement.decide`（detail 含 `requirementId`、`decision`、`revision`、`round`）。
4. **修订**（`chain/requirement/revise`）：入参 `requirementId`、`mode`（`supplement` / `scope_change`）、`expectedRevision`、`expectedRound`、`channel`、可选 `note`；`scope_change` 必须带 `goal` 与 / 或 `acceptance`。同样先核对乐观并发，失败文案同 §5.3。
   - `supplement`（补证）：仅在当前状态 `in_progress` 且最新轮 `returned` 时允许；`revision` 不变、`round + 1`，插入新轮 `(round+1, revision, open)`；`requirements.current_round` 更新；追加 `revise` 决定（`payload={"mode":"supplement"}`）。若当前轮为 `open` 或 `pending_acceptance`，报错「当前轮次尚未退回，无需补证」。
   - `scope_change`（改范围）：仅在 `initiated` / `in_progress` 时允许（`pending_acceptance` 须先退回或通过）；要求 `goal` 或 `acceptance` 至少一项与当前修订不同，否则报错「修订内容未变化」；插入 `requirement_revisions(revision+1, 新 goal/acceptance，未提供的一项沿用当前修订)`，`round + 1`，插入新轮 `(round+1, revision+1, open)`；更新 `current_revision` / `current_round`；追加 `revise` 决定（`payload={"mode":"scope_change"}`）。状态保持原状态（`initiated` 仍需 `confirm`，`in_progress` 继续）。
   - 修订不继承核对标志、豁免、通过状态或临时授权（本批尚无这些对象；表结构以 `(requirement_id, revision, round)` 为键为后续卡预留）。
5. **查询**：
   - `chain/requirement/list`：入参 `projectId`（必填，项目须存在）、可选 `status`；按 `updated_at DESC` 返回摘要对象数组。
   - `chain/requirement/get`：入参 `requirementId`；返回需求、全部修订、全部轮次、按时间升序的全部决定、关联的 Spec 需求 id 列表。不存在报错「需求不存在」。
6. **旧入口兼容**（`chain/requirement/add`）：入参与返回结构不变；成功时在同一事务内额外创建一条 `requirements`（`code` 按 §5.1 分配、`status='initiated'`、`title`、`goal=title`、`acceptance=acceptance.unwrap_or("")`、修订 1、轮次 1）并写 `requirement_spec_links(spec_requirement_id=新 spec_requirements.id, requirement_id=新需求 id)`。既有 `chain.requirement.add` 审计保留，detail 追加 `requirementId` 与 `code`。旧测试断言返回结构不变。
7. **项目隔离**：`list` 按 `project_id` 过滤；`upstreamId` 必须同项目；跨项目 id 的 `upstreamId` 被拒。

## 6. 接口（RPC，扩展 `chain/requirement/*`）

> 命名按 ADR 0037 D6；具体名字与入参在此落地。错误沿用统一 `-32000` 中文 message，乐观并发失败文案必须包含当前修订 / 轮次 / 状态，由调用方回读 `chain/requirement/get`。

| 方法 | 入参 | 出参 | 失败 |
|---|---|---|---|
| `chain/requirement/create` | `{projectId, title, goal?, acceptance?, upstreamId?}` | `{requirement}`（含 `id, projectId, code, title, status, currentRevision, currentRound, upstreamId, createdAt, updatedAt`） | 项目不存在 / 空标题 / 标题超长 / 上游不存在或跨项目 |
| `chain/requirement/list` | `{projectId, status?}` | `{requirements:[摘要]}` | 项目不存在 / 未知 status |
| `chain/requirement/get` | `{requirementId}` | `{requirement, revisions, rounds, decisions, specLinks}` | 需求不存在 |
| `chain/requirement/decide` | `{requirementId, decision, expectedRevision, expectedRound, channel, note?}` | `{requirement, decision}` | 不存在 / 非法状态迁移 / 版本或轮次冲突 / 缺少必填 `note` / 未知 decision 或 channel |
| `chain/requirement/revise` | `{requirementId, mode, expectedRevision, expectedRound, channel, goal?, acceptance?, note?}` | `{requirement, revision, round}` | 不存在 / 状态不允许 / 无变化 / 版本或轮次冲突 / 未知 mode |

- 入参解析用 serde 结构体 + `deny_unknown_fields` + `rename_all = "camelCase"`（参考 `chain/source/mod.rs`），未知字段直接报错，避免拼错字段被静默忽略。
- 旧 `chain/requirement/add` 原样保留；`manifest.json` 由脚本重生成，不手改。

## 7. 测试用例清单（先清单、后自动化）

| # | 用例 | 断言 |
|---|---|---|
| T1 | 新库迁移 | `schema_version() == 目标版本`；五张表存在；旧表（`specs` / `spec_requirements` / `requirement_sources`）结构不变 |
| T2 | 旧库升级 | 从 v42（或 v43）夹具升级：既有项目 / Spec / 来源数据保留，新表为空；升级前备份存在 |
| T3 | 创建与编号 | 同项目连续创建得 `REQ-001`、`REQ-002`；不同项目各自从 `REQ-001` 起；标题 / 项目 / 上游校验拒绝且不落库 |
| T4 | 上游关系 | `upstreamId` 同项目成功并在 `get` 可见；跨项目或不存在被拒；上游归档 / 终结不影响新需求状态 |
| T5 | 完整生命周期 | `initiated → confirm → in_progress → submit → pending_acceptance → accept → closed → archive → archived`；各步 `status`、`currentRevision`、`currentRound`、轮次状态与时间戳正确 |
| T6 | 退回与补证 | `submit` 后 `return`（缺 `note` 被拒）→ `in_progress`，轮 1 为 `returned`；`revise(supplement)` → 修订仍 1、轮 2、`open`；未退回时 `supplement` 被拒 |
| T7 | 改范围修订 | `revise(scope_change)` 改 `acceptance` → 修订 +1、轮次 +1、新修订行内容正确（未提供的 `goal` 沿用）；无变化被拒；`pending_acceptance` 时被拒 |
| T8 | 提前终止与归档 | `initiated` / `in_progress` / `pending_acceptance` 均可 `terminate`（缺 `note` 被拒）→ `closed`，当前轮 `aborted`，不计通过；`initiated` 直接 `archive` 被拒；存在开放轮时 `archive` 被拒 |
| T9 | 非法迁移 | 每个状态 × 每个决定的非法组合被拒，文案含当前状态，库与决定表不变 |
| T10 | 乐观并发 | `expectedRevision` 或 `expectedRound` 不匹配时决定 / 修订被拒，文案含当前修订 / 轮次 / 状态，不追加决定、不改状态；匹配后成功 |
| T11 | 决定只追加 | `decide` / `revise` 成功后决定表新增一行且 `payload` / `channel` / `actor` / `actor_source` 正确；同一决定重复提交（旧 expected）被并发校验拦住 |
| T12 | 旧入口兼容 | `chain/requirement/add` 返回结构不变；同事务生成对应 `requirements` 行与 `requirement_spec_links`；`get` 可见 `specLinks`；`chain/link` 不回归 |
| T13 | 项目隔离与审计 | `list` 不串项目；成功创建 / 决定 / 修订各写一条审计，`actor` 固定 `user` / `default`，客户端传 `actor` 字段被 `deny_unknown_fields` 拒绝 |
| T14 | RPC 分发与清单 | 五方法经 `dispatch_chain_1` 可达；未知方法仍回 UNHANDLED；重生成 `manifest.json` 后 `--check` 通过 |

反例与边界：空 `goal` / `acceptance` 合法；`title` 恰好 200 字符合法、201 字符拒绝；`REQ-999` 之后为 `REQ-1000`；同一 `channel` 重复调用但 `expected` 未变且迁移非法时仍被状态校验拒绝。

## 8. 交付与文档同步

- 代码：迁移（建表 + 台账 + 版本号）、state 查询与事务写入、`chain/requirement` 模块、`chain.rs` 分发、测试。
- 文档：`docs/integration/manifest.json` 重生成；[开发指南](../requirements/development-guide.md) FR-REQ-01 状态改为「【部分实现】内核需求对象、编号与来源入口已落；视图建单去重待后续卡」，FR-REQ-02 / FR-REQ-03 在**仅内核状态机与轮次落地时**改为「【部分实现】内核生命周期决定与修订轮次已落；交付验收视图与交付检查待后续卡」并写证据；[原生界面基线](../requirements/ui-specification.md) §7.1 对应行同步；ADR 0037 保持已接受，不重写。
- 命令与结果如实记录；未测项单列。

## 9. 门禁（按 AGENTS.md §1 与协作指南 §4）

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p apiarist-core --lib requirements
cargo test -p apiarist-core --lib chain
bash scripts/check_rs_lines.sh
python3 scripts/unwrap_scan.py --gate
python scripts/check_docs.py
python scripts/test_check_docs.py
python scripts/gen_integration_manifest.py --check
```

单卡只跑定向测试；批次末统一 `cargo test --workspace` 与 `python3 scripts/perf_gate.py --gate`（根 Cargo.toml / 内核 src 改动时由 pre-commit 触发）。提交前 `git diff --cached --check`，只暂存本卡文件。

## 10. 后续卡（本卡完成后）

1. **交付检查、证据与豁免（V2-12、V2-13）**：`delivery_checks` / `delivery_check_items` / `check_evidence` / 豁免表；规则四层解析（全局 / 行业 / 项目 / 需求）与强制项不可静默降级；`submit` 时内核独立复核；豁免批准人取人通道；对应 `chain/delivery/*` RPC。
2. **脚本授权与 Hook（依赖 O10）**：生成 / 试跑 / 提交修订 / 允许执行分离；授权绑定项目、规则修订、脚本修订、输入摘要与触发范围；首期仅本地事件 Hook 与去重。
3. **V2-10 视图**：需求链路页、确认卡、待办入口共用同一需求对象与决定接口；`chain/requirement/*` 的视图投影。
4. **来源联动**：`chain/source/decide` 关联 / 新建时写新需求聚合（ADR 0029 定位不变）。

## 11. 执行记录（2026-12-20）

- 分支 / 基线：在主工作区直接执行（分支 `refactor/V2-01-readonly-intake`，HEAD `ea8e592`，改动未提交；未另开 worktree）。
- 交付：
  - 迁移 v44：`crates/apiarist-core/src/state/requirements.rs`（五张表）；`SCHEMA_VERSION` 升至 44，`state/migrations.rs` 与 `state/backup_maintenance.rs` 台账清单同步。
  - 内核模块：`crates/apiarist-core/src/chain/requirement/{mod.rs,rows.rs,catalog.rs,lifecycle.rs,bridge.rs,rpc.rs}` 与 `tests/{mod.rs,lifecycle.rs,transitions.rs,rpc_bridge.rs}`；`chain/requirements.rs` 旧入口改为委托 `bridge::add_from_spec`。
  - 分发：`endpoint/dispatch/chain.rs` 新增 `chain/requirement/{create,list,get,decide,revise}`；`chain/requirement/add` 返回结构不变并补充审计 detail（`requirementId`、`code`）。
  - 生成物：`docs/integration/manifest.json` 重生成（184 个 RPC 方法、20 域）。
- 测试：`cargo test -p apiarist-core --lib requirement` → 20 passed；`cargo test -p apiarist-core --lib chain` → 36 passed；`cargo test -p apiarist-core --lib state::` → 112 passed。
- 门禁：`cargo fmt --all -- --check` 通过；`cargo clippy -p apiarist-core --all-targets -- -D warnings` 通过；`bash scripts/check_rs_lines.sh` PASS（全部 < 300 行）；`python3 scripts/unwrap_scan.py --gate` 门禁通过；`python scripts/gen_integration_manifest.py --check`、`python scripts/check_docs.py`、`python scripts/test_check_docs.py`、`git diff --check` 通过。
- 未测项 / 后续：交付检查 / 证据 / 豁免、脚本授权与 Hook、V2-10 视图、来源联动（§10）；批次末统一 `cargo test --workspace` 尚未运行。
