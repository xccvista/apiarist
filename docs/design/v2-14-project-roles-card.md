# V2-14 · O24 项目角色管理实现卡（第一批：内核角色目录与 RPC）

日期：2026-12-19 · 状态：**已执行**（内核第一批已实现，2026-12-20；视图与冻结字段待后续卡） · 依据：[ADR 0038](../decisions/0038-project-role-management.md)、[开发指南](../requirements/development-guide.md) FR-MODEL-06 / O24、[V2 契约](../requirements/ui-v2-contract.md) V2-14

> 本卡已执行（内核第一批，2026-12-20）：实现与验证记录见 §11；视图、任务冻结字段与旧绑定迁移仍属后续卡（§10）。

## 1. 目标 / 非目标

- **目标**：按 ADR 0038 落内核侧「项目级角色目录」：新表 `project_roles`（v43 迁移）、内置四角色按项目 seed、新建 / 复制 / 更新 / 启用 / 停用、项目内校验与乐观并发、审计、RPC `orchestration/roles/*` 扩展；旧 `orchestration/roles/get|set` 行为不变。
- **非目标**（后续卡）：任务冻结字段（`role_id` / `role_revision` / `effective_model` / `model_source`）与派发校验；`worker/backend.rs`、`agent_service` 改为读项目角色表；旧 `orch.roleBindings` 迁移；V2-14 视图（设置 → Agent 角色配置）；O23/O25 任何改动。

## 2. 基线与输入（2026-12-19 回读）

| 项 | 事实 | 证据 |
|---|---|---|
| schema | `SCHEMA_VERSION = 42`；迁移为 `if current < N` 链 + `MIGRATION_LEDGER`；v40–v42 已用（requirement_sources / knowledge_intake） | `state/schema_base_migrations.rs:1,50`、`state/migrations.rs` |
| 旧角色设置 | `orch.roleBindings`：`{"version":1,"roles":[{role,name_zh,model,prompt,source}]}`，全局键值；4 内置角色（research / implement / review / refactor）；`source` 仅 `builtin` / `imported`；写入写审计 `orch.roles.set` | `settings_roles/mod.rs`、`settings.rs:92-94,183` |
| 旧 RPC | 仅 `orchestration/roles/get`、`orchestration/roles/set`（`endpoint/dispatch/orchestration_roles.rs`；`dispatch/mod.rs:163` 路由） | `docs/integration/manifest.json` |
| 消费方 | `settings_roles::find`（worker 角色 prompt / 模型）、`agent_service/resolve.rs` 通过 `orchestration/roles/get` 解析角色模型 | `agent_service/resolve.rs:22-27`、`agent_service/inspect.rs` |
| 任务表 | `tasks` 已有 `model` 列与 v24 新增 `role` 列；无角色修订 / 模型来源冻结列 | `state/schema_migrations_v7_v10.rs:21-37`、`state/migrations.rs:150` |
| 项目表 | `projects(id, name, root_dir, status, ...)`（v6）；项目存在性可用 `Store::get_project` | `state/projects_crud.rs:111` |
| id / 时间 | 新实体 id 用 `uuid::Uuid::new_v4().to_string()`；时间戳 `now_ms()`（INTEGER ms），与 `projects` 一致 | `state/assets_lifecycle.rs:26`、`state/row_mappers_core.rs:5` |
| 接口目录 | `docs/integration/manifest.json` 由 `scripts/gen_integration_manifest.py` 生成，改 RPC 后须重生成并 `--check` | 协作指南 §4 |

## 3. 范围 / 禁区

- **只改**：`crates/apiarist-core/src/state/`（新 `project_roles.rs` 或同类职责文件、`schema_base_migrations.rs`、`migrations.rs`、`mod.rs`）、新增内核角色目录模块（如 `crates/apiarist-core/src/project_roles/`，`lib.rs` 挂载）、`endpoint/dispatch/orchestration_roles.rs`、相关测试、`docs/integration/manifest.json`（生成）与受影响文档（见 §8）。
- **禁区**：不改 `settings_roles` 旧语义与 `orch.roleBindings` 的读写；不改 ADR 0022 路由顺序；不改 worker / agent_service 行为；不改视图；不新增依赖（沿用 `uuid` / `rusqlite` / `serde_json` / `anyhow`）；生产代码零 `unwrap()` / `expect()` / `panic!` / `unsafe`。

## 4. 数据模型（v43 迁移，只增表）

```sql
CREATE TABLE IF NOT EXISTS project_roles (
  id          TEXT PRIMARY KEY,
  project_id  TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name        TEXT NOT NULL,
  model       TEXT NOT NULL DEFAULT '',
  prompt      TEXT NOT NULL,
  enabled     INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
  revision    INTEGER NOT NULL DEFAULT 1,
  source      TEXT NOT NULL CHECK(source IN ('builtin','custom','copied')),
  builtin_key TEXT,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  UNIQUE(project_id, name)
);
CREATE INDEX IF NOT EXISTS idx_project_roles_project ON project_roles(project_id);
```

- 迁移只增表，不触碰 `settings`、`tasks`；`MIGRATION_LEDGER` 补 v43 条目；`SCHEMA_VERSION` 改 43。
- 旧库升级走既有升级前备份；测试覆盖 v42 → v43 数据保留。

## 5. 行为规则

1. **项目校验**：`projectId` 必填且项目存在（`Store::get_project`）；不存在返回错误，不自动建项目。
2. **seed**：首次读取 / 写入某项目角色目录时，在同一事务内为该项目 seed 四个内置角色（`source=builtin`、`builtin_key` 为旧角色键、`revision=1`、`enabled=1`）；幂等（已存在任一 `builtin_key` 则跳过）。
3. **校验**：`name` trim 非空且项目内唯一；`prompt` trim 非空；`model` 可为空串（表示跟随默认）；`name` 建议上限 80 字符、`prompt` 上限 8 KiB（错误文案为中文，写明原因）。
4. **新建**：`source=custom`、`revision=1`、`enabled=1`。
5. **复制**：读取已保存角色内容生成新 `id`（`source=copied`、`builtin_key=NULL`、`revision=1`）；新名称必填且项目内唯一；修改原角色不影响副本。
6. **更新**：入参带 `expectedRevision`；与当前 `revision` 不一致返回冲突（含当前 revision 与最新内容摘要/字段），不写入；成功后 `revision+1`、`updated_at` 更新。
7. **停用 / 启用**：只改 `enabled`，不物理删除；停用前检查项目内 `enabled=1` 且 `id != 目标` 的角色数 ≥ 1，否则拒绝「至少保留一个可用角色」；旧任务与记录不受影响。
8. **审计**：`create` / `copy` / `update` / `disable` / `enable` 各写 `audit_events`（动作名建议 `orch.role.create` 等）；`actor` 由内核写人通道来源（本地单用户默认 `user`，来源 `default` / `server`），不取客户端入参。
9. **隔离**：所有查询按 `project_id` 过滤；跨项目 `roleId` 返回不存在，不泄露其他项目角色。

## 6. 接口（RPC，扩展 `orchestration/roles/*`）

> 命名说明：旧 `orchestration/roles/get` 与 `set` 已被全局绑定占用，本卡保留原样；新方法不再使用 `get`，单角色读取由 `list` 覆盖（或另立 `detail`，实现时二选一并写清）。ADR 0038 D6「具体名字与入参在实现卡定」由本节落地。

| 方法 | 入参 | 出参 | 失败 |
|---|---|---|---|
| `orchestration/roles/list` | `{projectId}` | `{roles:[{id,projectId,name,model,prompt,enabled,revision,source,builtinKey,createdAt,updatedAt}]}`（首次触发 seed） | 项目不存在 |
| `orchestration/roles/create` | `{projectId, name, model?, prompt}` | 新角色对象 | 空名 / 重名 / 空指令 |
| `orchestration/roles/copy` | `{projectId, roleId, name}` | 新角色对象（`source=copied`） | 源不存在 / 空名 / 重名 |
| `orchestration/roles/update` | `{projectId, roleId, name, model, prompt, expectedRevision}` | 更新后角色对象 | 不存在 / 校验失败 / 版本冲突 |
| `orchestration/roles/disable` | `{projectId, roleId}` | 更新后角色对象 | 不存在 / 最后一个可用角色 |
| `orchestration/roles/enable` | `{projectId, roleId}` | 更新后角色对象 | 不存在 |

- 旧 `orchestration/roles/get` / `set` 原样保留，读写的仍是 `orch.roleBindings`；`manifest.json` 由脚本重生成，不手改。

## 7. 测试用例清单（先清单、后自动化）

| # | 用例 | 断言 |
|---|---|---|
| T1 | 新库迁移 | `schema_version() == 43`；`project_roles` 表存在；ledger 含 v43 |
| T2 | v42 → v43 升级 | 既有项目 / 设置 / 任务保留；新表为空 |
| T3 | 首次 list seed | 新项目 list 得 4 个内置角色（4 个 `builtin_key`），再调一次不重复 |
| T4 | 项目隔离 | A 项目 seed 与新建不影响 B；B list 看不到 A 的角色 |
| T5 | create 校验 | 空名、重名、空指令、项目不存在均报错且不落库 |
| T6 | copy | 新 id、`source=copied`、内容与源一致；改源不影响副本；重名拒绝 |
| T7 | update 乐观并发 | `expectedRevision` 不匹配返回冲突且不写入；匹配后 `revision+1` 并落库 |
| T8 | disable / enable | 停用后 `enabled=0` 且记录保留；项目内仅剩一个可用角色时停用被拒；重新启用恢复 |
| T9 | 审计 | create / copy / update / disable / enable 各写一条审计，actor 为内核人通道来源 |
| T10 | 旧接口兼容 | `orchestration/roles/get|set` 行为与返回结构不变；旧测试不回归 |
| T11 | RPC 分发 | 新方法经 `orchestration/roles/*` 路由可达；未知方法仍回 UNHANDLED |

反例与边界：跨项目 `roleId` 更新 / 停用被拒；`prompt` 超长拒绝；`model` 为空合法。

## 8. 交付与文档同步

- 代码：迁移、state 查询、内核模块、RPC 分发、测试。
- 文档：`docs/integration/manifest.json` 重生成；[开发指南](../requirements/development-guide.md) FR-MODEL-06 状态在**仅内核落地时**改为「【部分实现】内核角色目录与 RPC 已落；冻结字段、视图与旧绑定迁移待后续卡」并写明证据；[原生界面基线](../requirements/ui-specification.md) §7.1 对应行同步现状；ADR 0038 保持已接受，不重写。
- 命令与结果如实记录；未测项单列。

## 9. 门禁（按 AGENTS.md §1 与协作指南 §4）

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p apiarist-core --lib project_roles
cargo test -p apiarist-core --lib orchestration_roles
bash scripts/check_rs_lines.sh
python3 scripts/unwrap_scan.py --gate
python scripts/check_docs.py
python scripts/test_check_docs.py
python scripts/gen_integration_manifest.py --check
```

单卡只跑定向测试；批次末统一 `cargo test --workspace` 与 `python3 scripts/perf_gate.py --gate`（根 Cargo.toml / 内核 src 改动时由 pre-commit 触发）。提交前 `git diff --cached --check`，只暂存本卡文件。

## 10. 后续卡（本卡完成后）

1. **任务冻结与派发校验**：`tasks` 增 `role_id` / `role_revision` / `effective_model` / `model_source`；派发时写冻结并校验停用角色；worker / agent_service 解析改读项目角色表，旧 `orch.roleBindings` 保留兼容只读并迁移。
2. **V2-14 视图**：设置 → Agent 角色配置（按项目、新建 / 复制 / 停用、提示词预览、未保存提示、任务详情显示实际选择与修订）。视图卡见 [V2-14 角色管理视图卡](v2-14-roles-view-card.md)（待执行）。
3. **O25 实现卡**（页面标签与分栏编辑契约）见 [V2-03/V2-08 文件读写契约实现卡](v2-03-file-editing-contract-card.md)；**O23 实现卡**（需求生命周期与交付检查）见 [V2-10 需求生命周期实现卡](v2-10-requirement-lifecycle-card.md)，按 ADR 0039 / 0037 依次拆卡。

## 11. 执行记录（2026-12-20）

- 分支 / 基线：在主工作区直接执行（分支 `refactor/V2-01-readonly-intake`，HEAD `ea8e592`，改动未提交；未另开 worktree）。
- 交付：
  - 迁移 v43：`crates/apiarist-core/src/state/project_roles.rs`（`project_roles` 表、唯一约束与索引）；`SCHEMA_VERSION` 升至 43，`state/migrations.rs` 与 `state/backup_maintenance.rs` 台账清单同步（随后 V2-10 卡将 `SCHEMA_VERSION` 升至 44，v43 迁移与台账记录不变）。
  - 内核模块：`crates/apiarist-core/src/project_roles/{mod.rs,catalog.rs,rpc.rs}` 与 `tests/{mod.rs,lifecycle.rs}`；`lib.rs` 挂载；`settings_roles::BUILTIN` 开放为 `pub const`。
  - 分发：`endpoint/dispatch/orchestration_roles.rs` 新增 `orchestration/roles/{list,create,copy,update,disable,enable}`；旧 `get`/`set` 行为不变。
  - 生成物：`docs/integration/manifest.json` 重生成（184 个 RPC 方法、20 域）。
- 测试：`cargo test -p apiarist-core --lib project_roles` → 11 passed；`cargo test -p apiarist-core --lib settings_roles` → 7 passed；`cargo test -p apiarist-core --lib state::` → 112 passed。
- 门禁：`cargo fmt --all -- --check` 通过；`cargo clippy -p apiarist-core --all-targets -- -D warnings` 通过；`bash scripts/check_rs_lines.sh` PASS（全部 < 300 行）；`python3 scripts/unwrap_scan.py --gate` 门禁通过；`python scripts/gen_integration_manifest.py --check`、`python scripts/check_docs.py`、`python scripts/test_check_docs.py`、`git diff --check` 通过。
- 未测项 / 后续：任务冻结字段与派发校验、worker / agent_service 改读项目角色表、旧 `orch.roleBindings` 迁移、V2-14 视图（§10）；批次末统一 `cargo test --workspace` 尚未运行。
