# ADR 0038 · 项目角色管理：角色目录、修订冻结与停用（O24 决策卡）

日期：2026-12-19 · 状态：**已接受（`USER` 裁定，2026-12-19，采纳建议 D1–D6）** · 关联：[开发指南 O24](../requirements/development-guide.md)、FR-MODEL-06、[ADR 0022](0022-model-pairing.md)、[ADR 0033](0033-local-model-delegation-routing-and-single-flight.md)、[V2.20 §8.3](../requirements/ui-v2.20.md)

> **裁定记录（2026-12-19）**：用户「按照建议继续」。§6 建议即生效裁定，逐项结果见 §7；§4 候选与 §6 论证保留为提案时的依据，供追溯。实现卡开出前不改 RPC、表或权限默认值；FR-MODEL-06 仍为【未实现】。

## 1. 问题

V2.20 §8.3 要求角色按当前项目管理：可从空白新建或复制已有角色，编辑名称、绑定模型与提示词，控制是否允许新任务使用；空名称、重名或空指令不可保存；每个项目至少保留一个可用角色；停用后新任务不可选、原计划须重选；任务详情显示实际选择、来源、提示词与角色修订；修改设置不回写已创建任务；自定义提示词不赋予新工具权限、不取消强制 Spec、不能赋予验收权。

内核现状只有一份**全局**角色绑定设置 `orch.roleBindings`（4 个内置角色 + 用户改写），无项目维度、无修订、无启用状态、无复制与新建（[开发指南 O24](../requirements/development-guide.md)）。

需要回答：

1. **存储**：项目级角色目录放哪，与 `orch.roleBindings` 的关系；
2. **内置角色**：每项目独立副本还是全局只读模板；
3. **冻结**：派发时冻结哪些字段，角色改动如何不影响已创建任务；
4. **停用与最少可用角色**：停用 / 删除语义与「至少保留一个可用角色」的校验位置；
5. **路由兼容**：如何保持 ADR 0022 的模型选择顺序不变；
6. **RPC 与旧接口**：`orchestration/roles/get|set` 的兼容或迁移路径。

## 2. 依据

- V2.20 §8.3：角色按项目；新建 / 复制 / 停用；保存后再创建任务；停用后新任务不可选，原计划须重选；修改设置不回写已创建任务；正式路由沿用 ADR 0022 顺序（任务指定 → 角色绑定 → 父会话 → 默认端点），显式指定的服务不可用时应告知用户；自定义提示词不赋予新工具权限、不取消强制 Spec、不能赋验收权。
- FR-MODEL-06：按项目维护角色目录（名称、模型绑定、提示词、启用状态、修订），支持新建、复制、停用；任务可显式覆盖模型；派发时冻结有效模型、选择依据与角色修订；停用后旧记录保留、新计划须重选。
- [ADR 0022](0022-model-pairing.md)：模型配对与路由顺序；[ADR 0033](0033-local-model-delegation-routing-and-single-flight.md)：内置角色 prompt 收紧与角色绑定优先；[ADR 0035](0035-local-model-fleet-wave-concurrency.md)：同模型并发语义。
- [ADR 0021](0021-knowledge-verdict-w1.md) D-3：审计 actor 由内核从已验证上下文取得。

## 3. 现状事实（`FACT`，可回读）

| 项 | 事实 | 出处 |
|---|---|---|
| 设置键 | `orch.roleBindings`，值 `{"version":1,"roles":[{role,name_zh,model,prompt,source}]}`；全局键值，无项目字段 | `crates/apiarist-core/src/settings_roles/mod.rs`、`settings.rs` |
| 内置角色 | 4 个：`research` / `implement` / `review` / `refactor`；`source` 仅 `builtin` / `imported`；`role` 为字符串键、不可重名 | 同上 `BUILTIN`、`validate` |
| RPC | 仅 `orchestration/roles/get`、`orchestration/roles/set`（透传，写审计 author 取客户端自报或默认 `user`） | `endpoint/dispatch/orchestration_roles.rs` |
| 任务侧 | `tasks` 已有 `model` 列与 v24 新增 `role` 列（角色键）；未见角色修订与模型来源的冻结字段 | `state/schema_migrations_v7_v10.rs`、`state/migrations.rs` v24 |
| 消费方 | worker / agent_service 按角色键查 `orch.roleBindings` 取模型与 prompt | `settings_roles::find`、`agent_service/resolve.rs` |
| 缺口 | 无项目级角色表、无角色修订、无启用/停用、无新建/复制/删除 RPC、无角色目录界面 | `development-guide.md` FR-MODEL-06、ui-specification §7.1 |

## 4. 候选方案

| 方案 | 做法 | 优点 | 代价与风险 |
|---|---|---|---|
| **A 全局绑定加字段** | 在 `orch.roleBindings` 的 roles 项上加 `id` / `enabled` / `revision`，不引入项目维度 | 改动小，沿用现有读写 | 不满足「角色按项目管理」；项目间串角色，无法冻结项目内修订 |
| **B 项目级角色表（建议）** | 新表 `project_roles`，每个项目一份角色目录（内置角色按项目 seed 为副本）；`orch.roleBindings` 保留为兼容读取或迁移后停用；任务派发冻结 `role_id` / `role_revision` / `effective_model` / `model_source` | 满足项目隔离与冻结；路由顺序不变；可审计 | 新表与迁移；旧 `roles/get|set` 需要兼容策略 |
| **C 角色并入知识/能力目录** | 把角色当知识对象管理 | 复用知识修订 | 语义不匹配：角色是执行配置，不是知识；权限与发布流程错位 |

## 5. 判据

1. 项目隔离：角色只在所属项目内可见、可选、可绑定；项目间不串角色。
2. 路由不变：ADR 0022 顺序（任务指定 → 角色绑定 → 父会话 → 默认端点）保持；显式指定的服务不可用要告知用户。
3. 冻结与追溯：任务派发时冻结有效模型、选择依据与角色修订；修改角色不回写已创建任务；任务详情可回读。
4. 最少可用：每个项目至少一个可用角色；空名称、重名、空指令不可保存。
5. 停用不删历史：停用后新计划不可选、旧任务保留；原计划引用停用角色时须重选。
6. 权限不放大：自定义提示词不赋予新工具权限、不取消强制 Spec、不能赋予验收权。
7. 审计 actor 由内核写人通道来源（本地单用户），不取客户端入参。
8. 迁移只增表、可备份回滚；不引入新依赖。

## 6. 建议（已由 §7 采纳）

- **存储（方案 B）**：`project_roles(id, project_id, name, model, prompt, enabled, revision, source, builtin_key, created_at, updated_at)`；唯一约束 `(project_id, name)`；`enabled` 为布尔；`revision` 每次保存 +1；`source` 记录来源（`builtin` 副本 / `custom` / `copied`）；`builtin_key` 仅内置副本使用，用于识别与升级提示。
- **内置角色**：每个项目首次读取角色目录时 seed 四个内置角色副本（`source=builtin`，`revision=1`），项目内可改但不可删除；内置角色被停用前须保证项目内还有另一个可用角色。
- **新建 / 复制**：新建从空白；复制读取已保存内容生成独立角色（新 `id`，`source=copied`，`revision=1`）；修改原角色不影响副本。校验：空名称、项目内重名、空指令拒绝保存。
- **停用 / 删除**：不物理删除，只 `enabled=false`；内核拒绝停用项目内最后一个可用角色；停用后新计划创建或确认时若引用停用角色，返回需重选；旧任务与记录保留并可回读当时角色修订。
- **任务冻结**：`tasks` 增列 `role_id`、`role_revision`、`effective_model`、`model_source`（取值 `task` / `role` / `parent` / `default`），派发时由内核写入并校验；模型覆盖仅影响本次任务。`role` 旧列保留兼容或由 `role_id` 取代（实现卡定）。
- **路由**：保持 ADR 0022 顺序；「角色绑定」一步从 `orch.roleBindings` 改为查项目角色表；显式指定的模型服务不可用返回明确错误，不静默回落。
- **RPC**：扩展 `orchestration/roles/*`：`list`、`create`、`copy`、`update`、`disable`、`enable`、`get`（均带项目上下文）；旧 `orchestration/roles/get|set` 保留兼容读取 `orch.roleBindings` 一个版本，新写入走项目角色表；是否把旧绑定迁移为项目角色由实现卡决定。
- **权限边界**：角色 prompt 仅作为执行提示注入；工具权限、强制 Spec、验收权仍由内核判定，不因 prompt 放宽。

## 7. 用户裁定（2026-12-19，采纳建议）

| # | 裁定项 | 结果 |
|---|---|---|
| D1 | 存储 | **B：项目级 `project_roles` 新表**（内置角色按项目 seed 副本） |
| D2 | 内置角色 | **每项目 seed 四内置角色副本，可改不可删** |
| D3 | 旧 `orch.roleBindings` | **保留兼容只读并迁移，新写入走项目表** |
| D4 | 任务冻结字段 | **`role_id` + `role_revision` + `effective_model` + `model_source`** |
| D5 | 停用语义 | **只停用不物理删；最后一个可用角色不可停用；停用角色在新计划须重选** |
| D6 | RPC 命名 | **扩展 `orchestration/roles/*`**（`list`、`create`、`copy`、`update`、`disable`、`enable`、`get`，均带项目上下文）；具体入参在实现卡定 |

生效顺序：先落项目角色表与迁移（内置副本 seed、旧绑定兼容读取）→ 任务冻结字段与派发校验 → `orchestration/roles/*` 扩展与视图（V2-14）→ 旧绑定迁移与停用。每阶段以独立实现卡交付；首批实现卡见 [V2-14 角色管理实现卡](../design/v2-14-project-roles-card.md)（待执行）。

## 8. 关联

[开发指南](../requirements/development-guide.md) · [V2.20 §8.3](../requirements/ui-v2.20.md) · [V2 契约](../requirements/ui-v2-contract.md) · [ADR 0022](0022-model-pairing.md) · [ADR 0033](0033-local-model-delegation-routing-and-single-flight.md) · [ADR 0035](0035-local-model-fleet-wave-concurrency.md)
