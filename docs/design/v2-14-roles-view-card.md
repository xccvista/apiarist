# V2-14 · O24 项目角色管理视图卡（第一批：设置 → Agent 角色配置）

日期：2026-12-20 · 状态：**待执行**（尚未实现；内核角色目录与 RPC 已落，见 [V2-14 角色管理实现卡](v2-14-project-roles-card.md)） · 依据：[ADR 0038](../decisions/0038-project-role-management.md)、[开发指南](../requirements/development-guide.md) FR-MODEL-06 / O24、[V2 契约](../requirements/ui-v2-contract.md) V2-14、[V2.20 §8.3](../requirements/ui-v2.20.md)

> 本卡是待执行任务卡，不是已实现事实。按[协作指南](../../CONTRIBUTING.md) §2 模板与 §1 隔离要求执行：开发隔离在独立 worktree（分支 `agent/V2-14-roles-view`），不直接改主线工作区；动 Rust 前先加载 `.agents/skills/rust-best-practices/SKILL.md`，补测试前按 `apiarist-test-case-design` 出用例清单并遵守 [Rust 测试规范](rust-test-authoring-spec.md)。

## 1. 目标 / 非目标

- **目标**：在设置一级视图（`shell::View::Settings`）内新增「Agent 角色配置」区块，按当前项目展示角色目录并完成新建 / 复制 / 编辑 / 停用 / 启用、提示词预览与未保存提示；全部通过已落内核 RPC `orchestration/roles/{list,create,copy,update,disable,enable}`，视图不直接落盘、不写审计。
- **非目标**（后续卡）：任务冻结字段与派发校验、worker / agent_service 改读项目角色表、旧 `orch.roleBindings` 迁移；任务详情显示实际选择 / 来源 / 提示词 / 角色修订（依赖冻结字段卡）；新建任务或计划中的角色 / 模型选择；模型页与端点探活；不改设置页既有授权与治理控制项语义。

## 2. 基线与输入（2026-12-20 回读）

| 项 | 事实 | 证据 |
|---|---|---|
| 设置视图 | `render_settings` 只渲染「治理设置」标题、授权行（`settings-permissions`）与 schema 控制项；无角色区块 | `crates/apiarist-view/src/ui/app/settings_render.rs:13,104,149` |
| 设置状态 | `SettingsPanel { values, schema, inputs, inputs_stale, permission_grants, permissions_loaded }`；`refresh_settings` / `update_setting` 走 `settings/get|update` | `ui/app/settings.rs:14-24,62,82` |
| 视图切换 | `set_view` 切到 `Settings` 时调 `refresh_settings`；各一级视图切换只改内存态 | `ui/app/doc_view_state.rs:173-201` |
| 项目上下文 | 当前项目 id 在 `active_project`；切项目走 `project.rs` / `project_switch.rs` | `ui/app/project.rs:118` |
| 内核 RPC（已落） | `orchestration/roles/list {projectId}` → `{projectId, roles}`；`create {projectId,name,prompt,model?}`、`copy {projectId,roleId,name}`、`update {projectId,roleId,name,model,prompt,expectedRevision}`、`disable` / `enable {projectId,roleId}` → `{role}` | `crates/apiarist-core/src/project_roles/rpc.rs:8-62` |
| 角色字段与错误文案 | `ProjectRole` camelCase：`id/projectId/name/model/prompt/enabled/revision/source/builtinKey/createdAt/updatedAt`；错误含「角色名称不能为空」「角色名称已存在：…」「角色指令不能为空」「至少保留一个可用角色，不能停用最后一个」「角色已被修改（当前修订 N，请回读后重试）」 | `project_roles/mod.rs:17-31,36-64`、`project_roles/catalog.rs:208-212,248` |
| 无头测试基座 | `UiHarness` + `Scene` + `FakeKernel`（按方法查表回值、`saw_call_with` 记账、`set_reply` 改写）；场景 JSON 现有 01–29；选择器契约表 `ui/test_selectors.rs` | `ui/tests_harness/{mod.rs,scene.rs}`、`crates/apiarist-view/tests/ui/scenarios/` |
| 行数约束 | `ui/apiarist_view.rs` 已 299 行，接近单文件 < 300 行门禁，新状态不要堆进该文件 | AGENTS §3、`bash scripts/check_rs_lines.sh` |

## 3. 范围 / 禁区

- **只改**：`crates/apiarist-view/src/ui/app/`（新 `roles.rs` / `roles_render.rs`，超限按职责拆 `roles/` 目录）、`ui/types/` 新状态类型、`ui/test_selectors.rs`、`ui/tests_harness/scene.rs`（新增假内核应答）、`tests/ui/scenarios/30-settings-roles.json`、视图测试、`docs/requirements/ui-specification.md` §7.1 与 `docs/requirements/development-guide.md` FR-MODEL-06 证据同步。
- **禁区**：不改内核 RPC 名 / 字段 / 错误语义与 `orch.roleBindings`；不改 `settings/get|update` 语义；不改模型页与授权区块；不新增依赖；新代码不写 `rgb(常量)`（复用现有语义色常量）；生产代码零 `unwrap()` / `expect()` / `panic!` / `unsafe`；单文件 < 300 行。

## 4. 视图结构与状态

```rust
// ui/types/roles.rs（示意，命名以实现为准）
pub(crate) struct RolesPanel {
    pub(crate) project_id: String,
    pub(crate) roles: Vec<Value>,          // 内核回包的 role 原样缓存
    pub(crate) loaded: bool,
    pub(crate) editor: Option<RoleEditor>,
    pub(crate) preview_open: Option<String>,
    pub(crate) confirm_discard: bool,
}

pub(crate) struct RoleEditor {
    pub(crate) role_id: Option<String>,    // None = 新建；Some = 编辑
    pub(crate) copy_from: Option<String>,  // Some = 复制模式
    pub(crate) name: String,
    pub(crate) model: String,
    pub(crate) prompt: String,
    pub(crate) expected_revision: Option<i64>,
    pub(crate) baseline: (String, String, String),
    pub(crate) dirty: bool,
    pub(crate) error: Option<String>,
    pub(crate) conflict_revision: Option<i64>,
}
```

- **区块位置**：设置页 `settings-scroll` 内新增 `settings-roles` 区块（标题「Agent 角色配置」+ 当前项目名 + 新建按钮 `role-create`），与授权区块、治理控制项并列；不新增一级导航。
- **角色行** `role-row-{id}`：名称、来源徽标（`builtin` 内置 / `custom` 自定义 / `copied` 复制）、模型（空显示「默认模型」）、启用状态、修订 `v{revision}`；操作按钮 `role-preview-{id}`、`role-edit-{id}`、`role-copy-{id}`、`role-disable-{id}` 或 `role-enable-{id}`。
- **提示词预览** `role-prompt-preview-{id}`：只读展示已保存 prompt 的前 240 字符（超出加省略号），展开 / 收起只改本地状态。
- **编辑器** `role-editor`：`role-editor-name`（Input）、`role-editor-model`（Input，可空）、`role-editor-prompt`（多行）；`role-editor-save`、`role-editor-cancel`；错误条 `role-editor-error`；并发冲突条 `role-editor-conflict` + `role-editor-reload`；未保存确认条 `role-editor-confirm` + `role-editor-confirm-discard` / `role-editor-confirm-keep`。
- **输入框实体**：按设置页数值输入框的懒建模式持有 `Entity<InputState>` / `Entity<TextareaState>`，由 `RolesPanel` 持有，不放进 `ApiaristView` 顶层字段。

## 5. 行为规则

1. **加载**：切到设置视图或 `active_project` 变化时调 `orchestration/roles/list {projectId}`；仅当回包 `projectId` 等于当前项目才写入 `roles`；失败保留旧列表并在 `status` 显示内核错误，不伪造成功。
2. **新建**：`role-create` 打开空编辑器（`expected_revision = None`）；保存调 `orchestration/roles/create {projectId, name, model?, prompt}`；成功以返回 `role` 插入列表并关闭编辑器，`status` 提示已保存（审计由内核写）；失败保留输入并显示 `role-editor-error`，编辑器不关闭。
3. **复制**：`role-copy-{id}` 读取该行已保存内容，打开编辑器预填名称「{原名} 副本」、原模型与原 prompt，记 `copy_from = Some(roleId)`；保存调 `orchestration/roles/copy {projectId, roleId, name}`；成功插入新行（`source = copied`、`revision = 1`），原角色不变。
4. **编辑**：`role-edit-{id}` 加载已保存内容与 `expectedRevision = role.revision`；保存调 `orchestration/roles/update {projectId, roleId, name, model, prompt, expectedRevision}`；成功以返回 `role` 替换行并关闭编辑器。错误文案含「已被修改」或「回读」时不丢输入：显示 `role-editor-conflict`（含当前修订）并提供 `role-editor-reload`，用户点击后重新 `list`、以最新值覆盖表单并更新 `expectedRevision`；不自动覆盖草稿。
5. **停用 / 启用**：调 `orchestration/roles/disable|enable {projectId, roleId}`；成功以返回 `role` 更新行；失败（如「至少保留一个可用角色」）显示错误且不改本地行。
6. **未保存提示**：`dirty = (name, model, prompt) != baseline`。`dirty` 时点取消、切项目、切换一级视图或打开另一角色编辑，先显示确认条 / 弹窗；选「继续编辑」保留草稿与编辑器，选「放弃修改」丢弃草稿并执行原动作；未 `dirty` 直接执行。
7. **项目隔离**：切项目先按规则 6 处理草稿，再清空 `roles`、关闭编辑器并重新 `list`；旧项目迟到回包按 `projectId` 丢弃；切项目不触发任何角色写入 RPC。
8. **不自动提交**：切换一级视图、切页或离开设置页不自动保存编辑器内容；只有显式点 `role-editor-save` 才发写入 RPC。
9. **审计与权限**：视图不写审计、不自行判定权限；错误直接呈现内核中文文案，成功提示不替代内核审计记录。

## 6. 接口（RPC 消费，不改内核）

| 方法 | 入参 | 出参 | 视图用途 |
|---|---|---|---|
| `orchestration/roles/list` | `{projectId}` | `{projectId, roles}` | 进入设置 / 切项目加载角色目录 |
| `orchestration/roles/create` | `{projectId, name, prompt, model?}` | `{role}` | 新建保存 |
| `orchestration/roles/copy` | `{projectId, roleId, name}` | `{role}` | 复制为新角色 |
| `orchestration/roles/update` | `{projectId, roleId, name, model, prompt, expectedRevision}` | `{role}` | 编辑保存（乐观并发） |
| `orchestration/roles/disable` | `{projectId, roleId}` | `{role}` | 停用（不物理删） |
| `orchestration/roles/enable` | `{projectId, roleId}` | `{role}` | 重新启用 |

## 7. 选择器契约（登记进 `ui/test_selectors.rs`）

固定名：`settings-roles`、`role-create`、`role-editor`、`role-editor-name`、`role-editor-model`、`role-editor-prompt`、`role-editor-save`、`role-editor-cancel`、`role-editor-error`、`role-editor-conflict`、`role-editor-reload`、`role-editor-confirm`、`role-editor-confirm-discard`、`role-editor-confirm-keep`。
动态键（`format!` 生成，不进口径常量表）：`role-row-{id}`、`role-preview-{id}`、`role-prompt-preview-{id}`、`role-edit-{id}`、`role-copy-{id}`、`role-disable-{id}`、`role-enable-{id}`。全部 kebab-case，禁用中文文案作键。

## 8. 测试用例清单（先清单、后自动化）

场景 `crates/apiarist-view/tests/ui/scenarios/30-settings-roles.json` + 无头视图测试（走 `ui/tests_harness/`，不写影子视图）。

| 编号 | 用例 | 断言要点 |
|---|---|---|
| T1 | 进入设置页加载角色目录 | 点击 `rail-settings` 后 `saw_call_with("orchestration/roles/list", {projectId})`；四行 `role-row-{id}` 可见；来源徽标与修订显示正确 |
| T2 | 新建角色成功 | 填名称 / 模型 / 指令 → `role-editor-save` → `saw_call_with("orchestration/roles/create", …)`；新行出现、编辑器关闭、`status` 提示已保存 |
| T3 | 新建校验失败保留输入 | 假内核返回「角色名称不能为空」→ 编辑器不关闭、`role-editor-error` 可见、输入保留、列表不新增行 |
| T4 | 编辑保存带 expectedRevision | 修改后保存 → `update` 入参含 `expectedRevision`；返回 `revision+1` 的行替换原行 |
| T5 | 并发冲突保留草稿并可回读 | `update` 返回「角色已被修改（当前修订 2，请回读后重试）」→ `role-editor-conflict` 可见、输入未丢；点 `role-editor-reload` 后重新 `list` 且表单为最新值 |
| T6 | 复制预填并提交 | 点 `role-copy-{id}` → 名称预填「{原名} 副本」、prompt 与模型同原行；保存发 `copy` 且原行不变、新行 `source=copied` |
| T7 | 停用 / 启用与最后可用保护 | 停用发 `disable` 并更新行状态；假内核返回「至少保留一个可用角色」时显示错误且行状态不变；启用发 `enable` |
| T8 | 未保存提示 | 编辑未保存后点取消 / 切项目 → `role-editor-confirm` 出现；「继续编辑」保留草稿与输入；「放弃修改」丢弃并继续原动作；未修改时不出现确认 |
| T9 | 项目隔离与迟到回包 | 切项目后重新 `list` 新 `projectId`，旧项目角色不显示；旧项目迟到回包不写入当前列表；切换过程无写入 RPC |
| T10 | 提示词预览与不自动提交 | 点 `role-preview-{id}` 展开 / 收起不产生 RPC；编辑未保存时切换一级视图不产生 `update` |

## 9. 交付与文档同步

- 代码：角色面板状态与动作、设置页渲染、选择器契约、假内核应答与场景 30、无头测试。
- 文档：`ui-specification.md` §7.1 FR-MODEL-06 行补视图现状；`development-guide.md` FR-MODEL-06 仍为【部分实现】，证据列补视图路径与「设置 → Agent 角色配置已落，任务冻结字段待后续卡」；ADR 0038 保持已接受，不重写；本卡状态改已执行并记录命令与结果。
- 命令与结果如实记录；未测项单列。

## 10. 门禁（按 AGENTS.md §1 与协作指南 §4）

```bash
cargo fmt --all -- --check
cargo clippy -p apiarist-view --all-targets -- -D warnings
cargo test -p apiarist-view --lib roles
cargo test -p apiarist-view --lib test_selector_contract
bash scripts/check_rs_lines.sh
python3 scripts/unwrap_scan.py --gate
bash scripts/ui_test_inventory.sh --gate
python scripts/check_docs.py
python scripts/test_check_docs.py
```

单卡只跑定向测试；批次末统一 `cargo test --workspace` 与 `python3 scripts/perf_gate.py --gate`。提交前 `git diff --cached --check`，只暂存本卡文件。

## 11. 后续卡（本卡完成后）

1. **任务冻结与派发校验**：`tasks` 增 `role_id` / `role_revision` / `effective_model` / `model_source`；worker / agent_service 改读项目角色表，旧 `orch.roleBindings` 兼容只读并迁移。
2. **任务详情与计划选择**：任务详情显示实际选择、来源、提示词与角色修订；新建任务 / 计划中支持跟随角色或本次覆盖模型，停用角色要求重选。
