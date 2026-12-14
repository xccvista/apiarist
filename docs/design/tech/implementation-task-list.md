# 界面差距实现任务清单

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../../README.md)。

> 依据：[interface-gap-analysis.md](interface-gap-analysis.md)。
> 与 `scripts/impl-orchestrator.py` 的 `TASKS` 同源；改清单请改脚本后 `--emit-plan`。
> 生成时间：2026-12-01 10:32

## 0. 总览

| 项 | 数量 |
|---|---|
| 已完成（done） | 64 |
| 待执行（ready） | 0 |
| 阻塞（blocked） | 1 |
| 合计 | 65 |

派发口径：每次派发包含「目标 / 现状证据 / 接口契约 / 改动边界 / 验收标记 / 相关代码」，接口名先经 `endpoint.rs` 预检，应用后跑 `cargo check --workspace` 并校验验收标记，失败回滚。

## 0.1 接线核验与返工记录（2026-12-01 复核）

> 上表 64 项 `DONE` 中有 **13 项是伪完成**：函数/字段写了但漏掉最后的调用接线。经逐项 grep 交叉验证（标识符仅 1 处即定义处 = 悬空）发现后，已用 `scripts/fix-unwired-orchestrator.py` 委托本地模型 `radiance`（http://localhost:8000）并发返工补齐。

| 任务 | 悬空根因 | 返工结果 |
|---|---|---|
| P2-1 | `render_palette` 无调用，浮层不渲染 | 已接线 |
| P2-2 | 五页签无 `.on_click`，`set_inspector_tab` 无调用 | 已接线 |
| P2-3 | `kind` 被 `let _ =` 丢弃，渲染恒传 `None`（6 个构造点需补字段） | 已接线 |
| A2 | `end_session` 无调用，会话头仍是硬删 | 已接线 |
| A4 | `set_asset_session` 无调用，下拉未渲染 | 已接线 |
| A9 | `task_action` 无调用，task 行无按钮 | 已接线 |
| A20 | `asset_page` 从未在 render 读取，全量遍历 | 已接线 |
| B2 | `render_kernel_overlay` 无调用，`kernel_info_open` 永不为 true | 已接线 |
| B3 | 新建会话按钮直调 `create_session`，无行业选择 | 已接线（模型 3 次失败后人工补齐） |
| B4 | `doc_tabs_bar` 被 `let _ =` 丢弃 | 已接线 |
| B5 | `context_usage_text` 无调用 | 已接线 |
| B6 | `chain/session_progress` 纯函数写了但无 RPC 分支 | 已接线（新增 endpoint 分支 + 视图调用） |
| B7 | `doc_body` 被 `let _ =` 丢弃 | 已接线 |

**当前真实状态**：13/13 全部补齐调用点；`cargo check --workspace` 通过，`cargo test --workspace` 通过（146 + 37，0 失败）。编译警告中原有的 `confirm_end` / `kernel_info_open` / `started_at` / `set_inspector_tab` / `render_palette` / `PaletteItem` 悬空项已全部消失。

> ~~本次返工新暴露 6 个仍悬空的关联项（不属本批 13 项，留待后续）：`open_scopes`、`open_doc_tab`、`load_session_progress`、`asset_session_options`、`asset_preview_text`/`render_asset_preview`、`pending_changes_text`。~~ **已于第二轮全部清除，见 §0.2。**

## 0.2 第二轮悬空清理（2026-12-01）

用同一编排器 `scripts/fix-unwired-orchestrator.py --round 2` 再跑一轮，把首轮新暴露的 7 个悬空标识符 + 1 个连带 bug 全部处理，**8/8 一次通过**：

| 任务 | 修复内容 |
|---|---|
| R1 | 编排页项目 chip 显示 `p.open_scopes`（消除 field never read） |
| R2 | 资产详情加「在新 tab 打开」按钮调 `open_doc_tab` |
| R3 | `select_session` 末尾调 `load_session_progress`（切会话即刷新 Spec 进度） |
| R4 | 资产页补真实「按会话」筛选 chip 组，数据源 `asset_session_options`（首轮 A4 只落了死壳） |
| R5 | 资产详情挂 `render_asset_preview`，连带 `asset_preview_text` 可达 |
| R6 | 会话头显示 `pending_changes_text`（未确认改动数） |
| R7 | 把构造后未挂载的 `spec_progress_bar` 挂进右栏 |
| R8 | **修 bug**：`chain/session_progress` 调用参数顺序颠倒（传了 session_id 当 project_id），改为 `(store, ProjectId(project_id).into(), session_id)` |

> 额外发现并修复：首轮 B4/B7 的「接线成功」是假接线——把 `doc_tabs_bar`+`doc_body` 包进一个新 div 但该容器未挂载（shadowing 掩盖了警告）。已把该容器挂进会话右栏，文档 tab 与只读预览现在真正可见。

**当前验证**：`cargo check --workspace` 通过，视图侧悬空警告全部清零（仅剩 `workspace.package.repository` 元数据与宏 doc comment 两条无害警告）；`cargo test --workspace` 通过（146 + 37，0 失败）；首轮 13 项 + 次轮 8 项标记全部命中。

## P2 · 验收与体验

| 编号 | 任务 | 需求 | 状态 | 冲突组 | 文件 | 验收 |
|---|---|---|---|---|---|---|
| P2-1 | 命令面板（Ctrl+K） | FR-SHELL-12 / P2-1 | `DONE` | palette | main.rs<br>palette.rs | cargo check 通过；Ctrl+K 开合且能看到浮层；点击条目切页。 |
| P2-2 | 检查器五页签 | FR-SESS-23 / FR-SESS-29 / P2-2 | `DONE` | inspector | main.rs | 五页签可切换；空态有说明；cargo check 通过。 |
| P2-3 | 11 类消息映射 | P2-3 | `DONE` | sessions | main.rs | 11 类映射齐全且有回退；无 Box::leak；cargo check 通过。 |
| P2-4 | 8 类关键状态展示 | P2-4 / FR-STATE-02 | `DONE` | status | main.rs | 8 类可分类；状态条着色；cargo check 通过。 |
| P2-7 | 会话项目过滤与 rail 徽标刷新 | FR-SHELL-07 / P2-7 | `DONE` | kernel | state.rs<br>endpoint.rs<br>main.rs<br>shell.rs | 切项目后会话列与两个徽标同步；不传 projectId 时行为不变；cargo check 通过。 |
| P2-8 | Spec 界面 | FR-CAP-11 / FR-CAP-12 / P2-8 | `DONE` | knowledge | main.rs | Spec 列表可见可选中；空态明确；cargo check 通过。 |
| P2-9 | Ubuntu 26 中文 IME 与多窗口 | P2-9 / NFR-22 | `BLOCKED` | manual | — | 实机验证。 |

## (a) 类 · 内核已有、视图未接

| 编号 | 任务 | 需求 | 状态 | 冲突组 | 文件 | 验收 |
|---|---|---|---|---|---|---|
| A1 | 授权列表与撤销 | FR-SESS-21 / FR-SESS-22 | `DONE` | settings | main.rs | 授权可列出、可撤销；cargo check 通过。 |
| A2 | 会话结束走冷归档、二次确认与归档页 | FR-SESS-26 / FR-SESS-27 / FR-SESS-03 / V-06 | `DONE` | sessions | main.rs | 结束二次确认且走 close；归档页可列出并恢复；cargo check 通过。 |
| A3 | 资产多选与批量操作 | FR-ASSET-15 | `DONE` | assets | main.rs | 可多选并批量执行，失败逐项计数；cargo check 通过。 |
| A4 | 回收区按会话筛选 | FR-ASSET-19 | `DONE` | assets | main.rs | 可按会话过滤回收区；cargo check 通过。 |
| A5 | 行业修订跟随策略开关 | FR-IND-14 / FR-IND-20 | `DONE` | industry | main.rs | 开关可读可写，失败不改本地状态；cargo check 通过。 |
| A6 | 行业包注册 / 导入 / 导出 | FR-IND-16 ~ FR-IND-24 | `DONE` | industry | main.rs | 三个入口可调用并反馈结果；非法 JSON 被拒；cargo check 通过。 |
| A7 | 新建编排面板 | FR-ORCH-03 / FR-ORCH-05 | `DONE` | orchestration | main.rs | 可新建并出现在列表；cargo check 通过。 |
| A8 | 参数坞（只读上限展示） | FR-ORCH-07 / FR-ORCH-15 | `DONE` | orchestration | main.rs | 参数正确展示且有接近上限提示；cargo check 通过。 |
| A9 | task 行终止 / 重试 | FR-ORCH-11 | `DONE` | orchestration | main.rs | 按钮按状态出现且调用正确；cargo check 通过。 |
| A10 | 编排事件日志导出 | FR-ORCH-17 / FR-ORCH-29 | `DONE` | orchestration | main.rs | 导出可用且提示路径；cargo check 通过。 |
| A11 | 混沌注入面板 | FR-ORCH-23 / FR-ORCH-24 | `DONE` | orchestration | main.rs | 可注入并回放，反馈影响数；cargo check 通过。 |
| A12 | 编排重置二次确认 | FR-ORCH-28 | `DONE` | orchestration | main.rs | 必须二次确认才调用；cargo check 通过。 |
| A13 | task 行展示 claim / 证据 / verdict / 产物 | FR-ORCH-26 / FR-ORCH-27 | `DONE` | orchestration | main.rs | 四项可见且空值有占位；cargo check 通过。 |
| A14 | 审计导出按钮 | FR-GOV-13 | `DONE` | audit | main.rs | 导出可用且保留原始字段；cargo check 通过。 |
| A15 | 容量触顶聚合清单入口 | FR-GOV-10 | `DONE` | inbox | main.rs | 聚合卡片出现且可跳转过滤；cargo check 通过。 |
| A16 | 模型页（探活与延迟） | FR-MODEL-02 | `DONE` | model | main.rs | 模型页不再是占位且可探活；cargo check 通过。 |
| A17 | 能力 manifest 编辑器 | FR-CAP-04 | `DONE` | capabilities | main.rs | manifest 可编辑保存，非法 JSON 被拒；cargo check 通过。 |
| A18 | EVIDENCE 段徽章与固定说明 | FR-IND-33 / UF-2.2 | `DONE` | industry | main.rs | 徽章与固定说明可见；cargo check 通过。 |
| A19 | 主副驾接管条 | FR-IND-36 | `DONE` | orchestration | main.rs | 暂停/恢复可用，直接接管有明确禁用说明；cargo check 通过。 |
| A20 | 资产列表分页 | FR-ASSET-09 / NFR-07 | `DONE` | assets | main.rs | 分页可切换且不越界；cargo check 通过。 |
| A21 | 离线与超限的可执行引导 | FR-STATE-02 | `DONE` | shell | main.rs | 两种情境都有可执行按钮；cargo check 通过。 |
| A22 | 切项目刷新全部区域 | FR-SHELL-07 | `DONE` | shell | main.rs | 切项目后各区域同步刷新；cargo check 通过。 |

## (b) 类 · 需内核配合

| 编号 | 任务 | 需求 | 状态 | 冲突组 | 文件 | 验收 |
|---|---|---|---|---|---|---|
| B1 | 内核停机遮罩与重新启动 | FR-SHELL-02 | `DONE` | shell | main.rs | 断连有遮罩且可重拉内核；cargo check 通过。 |
| B2 | 内核状态浮层 | FR-SHELL-04 | `DONE` | shell | main.rs | 浮层可开合且字段有来源；cargo check 通过。 |
| B3 | 新建会话按行业分组下拉 | FR-SHELL-06 / FR-SESS-05 | `DONE` | sessions | main.rs | 新建会话可选择行业分组；不传新参数；cargo check 通过。 |
| B4 | 文档 tab 区与「文件已不存在」 | FR-SHELL-10 / FR-SHELL-11 | `DONE` | assets | main.rs | 文档 tab 可开/关，缺失文件有提示；cargo check 通过。 |
| B5 | 会话头上下文用量与未确认改动 | FR-SESS-08 | `DONE` | sessions | main.rs | 显示估算用量与未确认数，估算有标注；cargo check 通过。 |
| B6 | Spec 进度（会话收据关联） | FR-SESS-09 | `DONE` | kernel | chain.rs<br>endpoint.rs<br>main.rs | 会话头显示 x/8 或未关联；cargo check 通过。 |
| B7 | 文档只读查看器 | FR-ASSET-17 | `DONE` | assets | main.rs | 文本资产可只读预览，非文本有说明；cargo check 通过。 |
| B8 | MCP 高风险标注 | FR-CAP-02 | `DONE` | capabilities | main.rs | 有 mcp 项时标注高风险，无则说明；cargo check 通过。 |
| B9 | dispatch 回执「已受理·非完成」 | FR-ORCH-06 | `DONE` | orchestration | main.rs | 回执状态区分明显；cargo check 通过。 |
| B10 | 链路卡片可点击跳转 | UF-2.1 | `DONE` | industry | main.rs | 八段均可跳转；cargo check 通过。 |

## C · 阻塞项拆片

| 编号 | 任务 | 需求 | 状态 | 冲突组 | 文件 | 验收 |
|---|---|---|---|---|---|---|
| B11-0 | diff 纯函数（counts/unified） | FR-SESS-14 | `DONE` | diff | lib.rs<br>diff.rs | cargo check 通过；diff 单测通过；Cargo.toml 未改动。 |
| B11-1 | schema v16：change_sets / change_reviews | FR-SESS-14 / FR-SESS-25 | `DONE` | state | state.rs | cargo check 通过；旧库升级后 schema_version=16 且两张表存在；无既有表结构改动。 |
| B11-2 | 变更账本 store 方法 | FR-SESS-14 | `DONE` | state | state.rs | cargo check 通过；新增单测通过；append-only 触发器生效。 |
| B11-3 | fs 写入捕获变更集 | FR-SESS-14 | `DONE` | capture | fs.rs | cargo check 通过；写入成功才记账；新建记 create、覆盖记 modify；旧的 write 审计字段不变。 |
| B11-4 | changeset RPC（list/get/summary） | FR-SESS-14 | `DONE` | rpc | endpoint.rs | cargo check 通过；三个方法可被 `events/since` 之外正常调用；get 返回 diff 文本。 |
| B11-5 | 会话「改动」页签与目录分组 | FR-SESS-14 / V-02 | `DONE` | view_changes | main.rs | cargo check 通过；两个页签可切换；改动列表按目录分组且可点击；空态有说明。 |
| B11-6 | diff 面板渲染 | FR-SESS-14 / V-05 | `DONE` | view_changes | main.rs | cargo check 通过；点击文件出现 diff；过大文件显示 truncated 说明。 |
| B11-7 | 日志页签与游标分页 | FR-SESS-14 | `DONE` | view_changes | main.rs | cargo check 通过；三页签可切换；加载更多不重复不越界；切会话重置。 |
| B15-1 | change_reviews 读写与待确认目录 | FR-SESS-25 | `DONE` | state | state.rs | cargo check 通过；单测通过；状态机只允许 approved/rejected。 |
| B15-2 | review RPC 与会话结束守卫 | FR-SESS-25 / FR-SESS-26 | `DONE` | rpc | endpoint.rs | cargo check 通过；有待确认目录时 close 被拒；force 可强制结束；review 状态落库。 |
| B15-3 | 目录组确认/驳回按钮 | FR-SESS-25 | `DONE` | view_changes | main.rs | cargo check 通过；确认/驳回可调用并刷新徽标；无 pending 时不显示按钮。 |
| B12-1 | schema v17：sessions.auth_mode | UF-2.3 | `DONE` | state | state.rs | cargo check 通过；单测通过；旧库升级到 v17 且默认 memory。 |
| B12-2 | 授权门控按 auth_mode 分流 | UF-2.3 / FR-SESS-17 | `DONE` | auth | fs.rs<br>auth.rs | cargo check 通过；memory 行为不变；confirm 对目录内也发请求；auto 目录内放行且写 permission.auto_allowed 审计、不读记忆。 |
| B12-3 | session/auth_mode RPC 与 profile 字段 | UF-2.3 | `DONE` | rpc | endpoint.rs | cargo check 通过；读写 authMode 生效；profile 回显 authMode。 |
| B12-4 | 会话头三挡控件 | UF-2.3 / FR-SESS-17 | `DONE` | view_auth | main.rs | cargo check 通过；三挡可切换并回显；切换失败本地不变。 |
| B13-1 | schema v18：scopes.control_mode | UF-2.4 | `DONE` | state | state.rs<br>worker.rs | cargo check 通过；单测通过；scope/list 序列化含 controlMode。 |
| B13-2 | 调度器对 human 停止派发 | UF-2.4 | `DONE` | orchestrator | orchestrator.rs | cargo check 通过；human 时不再启动 pending / 不派发执行；join 仍可收敛。 |
| B13-3 | takeover / release RPC | UF-2.4 | `DONE` | rpc | endpoint.rs | cargo check 通过；接管后控制列 human 且运行中任务暂停；交还后恢复。 |
| B13-4 | 接管条 UI | UF-2.4 | `DONE` | view_orch | main.rs | cargo check 通过；接管/交还可点且刷新；人工接管中有明显黄色标识。 |
| B14-1 | toolgen 校验与工具清单 | FR-IND-27 | `DONE` | industry | industry.rs | cargo check 通过；单测通过；非法 toolgen 会被 validate 拒绝。 |
| B14-2 | set_toolgen 写入草稿 | FR-IND-29 | `DONE` | industry | industry.rs | cargo check 通过；单测通过；草稿含 toolgen 且校验失败不落库。 |
| B14-3 | sandbox::run（bwrap + 宿主回退） | FR-IND-28 / ADR 0012 | `DONE` | sandbox | sandbox.rs | cargo check 通过；无 bwrap 且未确认时返回 Err；未出现宿主静默执行路径。 |
| B14-4 | toolgen preview / trial / submit RPC | FR-IND-27~29 | `DONE` | rpc | endpoint.rs | cargo check 通过；preview 返回校验结果；trial 在无 bwrap 未确认时失败；submit 写草稿并生成收件箱条目。 |
| B14-5 | 行业页「检查工具」页签 | FR-IND-27~29 | `DONE` | view_industry | main.rs | cargo check 通过；页签可见；试跑结果显示在页面；提交有反馈。 |
| P2-9-1 | 键事件守卫：IME/空键放行 | P2-9 / NFR-22 | `DONE` | ime | main.rs | cargo check 通过；组合态/空键不再被拦截；Ctrl+K / Ctrl+C 行为不变。 |
| P2-9-2 | 空文本 Enter 不发送 | P2-9 | `DONE` | ime | main.rs | cargo check 通过；空文本 Enter 不发请求；正常发送不变。 |

## 1. 逐项派发说明

### P2-1 命令面板（Ctrl+K）

- 需求：FR-SHELL-12 / P2-1
- 允许编辑：crates/apiarist-view/src/main.rs, crates/apiarist-view/src/palette.rs
- 允许调用的 RPC：无（纯视图）
- 现状：main.rs 顶部有 `gpui_kit::actions!`（L42）与 `cx.intercept_keystrokes` 的复制拦截样例（L515）；`shell::View` 定义在 shell.rs（L43 起）。当前已有 palette 字段与 ctrl+k 拦截，但**没有渲染调用**。
- 做法：（续做）当前 `palette.rs` 已有 PaletteState/filter_items/default_items，main.rs 已有字段与 ctrl+k 拦截。请补齐：① 在 `fn render` 中当 `self.palette.open` 为真时渲染浮层（用 `render_palette` 独立方法，结果列表点击调用已有 `set_view`）；② 让查询可输入：在现有 intercept_keystrokes 里对可打印字符/Backspace 更新 `self.palette.query`；③ Esc 关闭。不要重复添加已有字段。
- 验收标记：palette, render_palette

### P2-2 检查器五页签

- 需求：FR-SESS-23 / FR-SESS-29 / P2-2
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`render_inspector`（main.rs L7194）当前只渲染 5 个只读字段；`ApiaristView` 无页签状态。
- 做法：① `ApiaristView` 增加 `inspector_tab: String`，并在 `fn new` 初始化 `inspector_tab: "overview".into()`；增加 `set_inspector_tab`。② `render_inspector` 改为页签条（概览 / 上下文 / 工具 / 证据 / 装配）+ 内容区，全部只读。③ 上下文页展示已缓存的 profile 字段；工具页统计 `self.messages` 中 role=="tool" 的条数；证据/装配无数据时给明确空态文案。
- 验收标记：inspector_tab

### P2-3 11 类消息映射

- 需求：P2-3
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`MessageItem` 无 kind 字段；`message_kind_label` 已存在（main.rs L8867），调用点 L3710 恒传 None；未知分支用 `Box::leak`。
- 做法：（续做）① 去掉 `message_kind_label` 未知分支里的 `Box::leak`，改为返回静态字符串「消息」；② 解析消息时若 JSON 含 `kind` 字段则传入 `message_kind_label(&m.role, Some(kind))`，否则保持 role 回退；③ 不要重复定义该函数。
- 验收标记：message_kind_label

### P2-4 8 类关键状态展示

- 需求：P2-4 / FR-STATE-02
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：状态目前是一条 `self.status` 文本行；无分类。
- 做法：新增 `enum UiState{Empty,Loading,Error,Offline,Quota,Conflict,Closed,Pending,Info}` 与纯函数 `classify_status(raw:&str)->UiState`（按关键字，未知 Info）。在 `fn render` 顶部把 `self.status` 渲染为彩色状态条：Offline 提示重连、Quota 提示切换模型、Conflict 提示去收件箱，其余中性。
- 验收标记：UiState, classify_status

### P2-7 会话项目过滤与 rail 徽标刷新

- 需求：FR-SHELL-07 / P2-7
- 允许编辑：crates/apiarist-core/src/state.rs, crates/apiarist-core/src/endpoint.rs, crates/apiarist-view/src/main.rs, crates/apiarist-view/src/shell.rs
- 允许调用的 RPC：session/list, inbox/count
- 现状：内核 `list_sessions_in_project` 与 `session/list` projectId 已完成，`refresh_sessions` 已传参；但 `select_project` 只刷当前视图，`shell::rail`（shell.rs L365）只有会话徽标。
- 做法：（续做）① `select_project` 成功后调用 `refresh_all_areas`（若不存在则新增：会话 + 收件箱计数 + 项目 + 当前视图）；② 给 `shell::rail` 增加 `inbox_pending: usize` 参数，为 `View::Inbox` 显示待决徽标；③ 更新所有 `shell::rail` 调用点传 `self.inbox_pending as usize`。不要重复改内核。
- 验收标记：list_sessions_in_project, inbox_pending

### P2-8 Spec 界面

- 需求：FR-CAP-11 / FR-CAP-12 / P2-8
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：knowledge/spec/list
- 现状：知识页已有 spec 选择与源文档区，但没有「Spec 列表」页签；`knowledge/spec/list` 已在内核存在。
- 做法：在知识页增加「Spec」页签：切到该页签时调用 `knowledge/spec/list`（projectId 用当前项目），渲染 spec 列表（标题/修订/状态），点击项复用已有 `select_kn_spec`；空态显示「本项目尚无 Spec」。
- 验收标记：knowledge/spec/list

### A1 授权列表与撤销

- 需求：FR-SESS-21 / FR-SESS-22
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：permission/list, permission/revoke
- 现状：设置页 `render_settings`（L6903）无授权区；内核 `permission/list`（L2539）返回 grants[] 与 crossRestart，`permission/revoke`（L2553）接受 grantId 等。
- 做法：设置页新增「授权」区块：进入设置页时调用 `permission/list`，逐行展示 kind/scope/server/tool/createdAt（字段缺失显示「—」）；每行「撤销」按钮调用 `permission/revoke`（grantId），成功后重新拉取并在 status 提示撤销数量。
- 验收标记：permission/list, permission/revoke

### A2 会话结束走冷归档、二次确认与归档页

- 需求：FR-SESS-26 / FR-SESS-27 / FR-SESS-03 / V-06
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：session/close, session/reopen, session/list
- 现状：会话头删除直接调 `session/delete`（main.rs L1079）；`View::Archive` 仍走 `shell::placeholder`（main.rs L2916）；内核 `session/close`（L2207）会连带冷归档 scratch，`session/reopen`（L2231）可恢复。
- 做法：① 新增 `end_session(id)`：第一次点击设置 `confirm_end: Option<String>` 并提示「再次点击确认结束（冷归档，可恢复）」，第二次点击调用 `session/close` 并刷新。② 会话头主按钮改为「结束」，删除降为次要操作。③ 新增 `render_archive`：用 `session/list` 中 status 为 archived/ended 的会话列出，提供「恢复」按钮调 `session/reopen`；在 `fn render` 分发中替换 Archive 的 placeholder。
- 验收标记：session/close, session/reopen

### A3 资产多选与批量操作

- 需求：FR-ASSET-15
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：asset/archive, asset/delete
- 现状：当前 `asset_selected: Option<String>`（main.rs L430）只支持单选；已有 `asset_action` 单条操作。
- 做法：（续做）① 把 `asset_selected` 改为 `std::collections::HashSet<String>` 并在 `fn new` 初始化；② 列表每行复选框切换选中；③ 页头显示已选数量与「批量归档」「批量删除」，逐条调用 `asset/archive` / `asset/delete` 并汇总成功/失败数。不要保留 Option 版本。
- 验收标记：asset_selected, HashSet<String>

### A4 回收区按会话筛选

- 需求：FR-ASSET-19
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：asset/list
- 现状：`asset/list`（endpoint.rs L899）已支持 `sessionId` 参数；视图 `load_assets`（L1811）没有传。
- 做法：资产页增加「按会话」下拉：选项来自当前 assets 去重后的 session_id（显示 short_id）；选中后 `load_assets` 的 params 带 `sessionId`，并保留现有 state 过滤；提供「全部会话」复位。
- 验收标记：sessionId

### A5 行业修订跟随策略开关

- 需求：FR-IND-14 / FR-IND-20
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：industry/auto_follow
- 现状：`industry/auto_follow`（L1453）已支持「不传 enabled 读取 / 传 enabled 写入」；视图没有开关。
- 做法：行业页包详情处增加「自动跟随修订」开关：进入时调用 `industry/auto_follow`（只传 projectId）读取；点击时传 projectId+enabled 写入；成功后更新并提示，失败保留原状态并提示原因。
- 验收标记：industry/auto_follow

### A6 行业包注册 / 导入 / 导出

- 需求：FR-IND-16 ~ FR-IND-24
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：industry/register, industry/import, industry/export
- 现状：内核三个方法都存在（register L1346、import L1477、export L1536）；视图 `render_industry` 无入口。
- 做法：行业页页头增加三个入口：① 导出：调 `industry/export`，把 packs 写到 `std::env::temp_dir()/apiarist-industry-<ts>.json`，status 显示路径与数量。② 导入：提供多行 JSON 文本区，点「预览」调 `industry/import`（confirm=false）展示 report，再点「确认导入」调 confirm=true。③ 注册：同一文本区解析为 `data` 后调 `industry/register`；JSON 解析失败就地报错不提交。
- 验收标记：industry/import, industry/export

### A7 新建编排面板

- 需求：FR-ORCH-03 / FR-ORCH-05
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：orchestration/scope/create
- 现状：`orchestration/scope/create`（L369）参数为 name/mode/joinSemantics/maxTasks/concurrency/budget；视图无新建入口。
- 做法：编排页增加「新建编排」按钮与内联面板：标题、mode 下拉（fanout/pipeline/copilot/custom）、joinSemantics 下拉（all/any/quorum）、maxTasks/concurrency 数字输入（可留空用内核默认）。提交带 projectId 调 `orchestration/scope/create`，成功后关闭面板并刷新，失败显示内核错误。
- 验收标记：orchestration/scope/create

### A8 参数坞（只读上限展示）

- 需求：FR-ORCH-07 / FR-ORCH-15
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：orchestration/scope/list
- 现状：`ScopeRow`（state.rs L773）含 max_tasks/concurrency/budget；内核**没有** scope/update 方法，参数只能在创建时设定（L369-421）。
- 做法：在编排页选中 scope 后展示只读参数坞：max_tasks / concurrency / budget（键名按 JSON 实际返回，snake_case），并在任务数接近 max_tasks 时显示「接近上限」提示。**不要调用 scope/update（不存在）**；需要编辑参数时给出文案「需重建编排」。
- 验收标记：max_tasks

### A9 task 行终止 / 重试

- 需求：FR-ORCH-11
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：orchestration/task/cancel, orchestration/task/retry
- 现状：内核两方法存在（cancel L676、retry L698）；视图 task 行无按钮。
- 做法：编排页 task 行按状态显示按钮：非终态（queued/running/paused）显示「终止」调 `orchestration/task/cancel`；失败/取消终态显示「重试」调 `orchestration/task/retry`。成功后刷新编排并在 status 提示。
- 验收标记：orchestration/task/cancel, orchestration/task/retry

### A10 编排事件日志导出

- 需求：FR-ORCH-17 / FR-ORCH-29
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：orchestration/export
- 现状：`orchestration/export`（L734）返回 projectId/exportedAt/scopes/tasks/events；视图无导出按钮。
- 做法：编排页事件区页头增加「导出」按钮：调 `orchestration/export`（带 projectId），把返回 JSON 写到 `std::env::temp_dir()/apiarist-orch-<ts>.json`，status 显示路径与事件数；失败提示错误。
- 验收标记：orchestration/export

### A11 混沌注入面板

- 需求：FR-ORCH-23 / FR-ORCH-24
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：orchestration/chaos, orchestration/chaos/replay
- 现状：`orchestration/chaos`（L778）接受 kind 并返回 affected；`chaos/replay`（L806）返回 replayed[]；视图无入口。
- 做法：编排页底部「危险操作」区增加混沌面板：kind 文本输入或下拉（按 chaos 模块支持的取值，不确定时用文本输入）、「注入」调 `orchestration/chaos`、「回放」调 `orchestration/chaos/replay`；展示返回的影响数量/回放结果。
- 验收标记：orchestration/chaos

### A12 编排重置二次确认

- 需求：FR-ORCH-28
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：orchestration/reset
- 现状：`orchestration/reset`（L885）要求 confirm=true；视图无入口。
- 做法：编排页底部危险区增加「重置编排」：第一次点击进入确认态并显示警示，「取消」可复位；第二次点击调 `orchestration/reset`（confirm=true），成功后刷新并提示。
- 验收标记：orchestration/reset

### A13 task 行展示 claim / 证据 / verdict / 产物

- 需求：FR-ORCH-26 / FR-ORCH-27
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`TaskRow`（state.rs L791 起）有 claim/evidence/verdict/artifacts 字段；视图 task 行未展示。
- 做法：编排页 task 行增加只读「证据」区（可默认折叠）：展示 claim / evidence / verdict / artifacts 四个 JSON 字段，缺失显示「—」；verdict 为 pass 用成功色、fail 用危险色。
- 验收标记：claim, verdict

### A14 审计导出按钮

- 需求：FR-GOV-13
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：audit/export
- 现状：`audit/export`（L1745）返回 hash 链完整事件；`render_audit`（L6413）只有筛选 chips 与事件行。
- 做法：审计页页头增加「导出」按钮：调 `audit/export`（带当前 action 过滤，all 时不传），把返回 JSON 写到 `std::env::temp_dir()/apiarist-audit-<ts>.json`，status 显示路径与事件条数；失败提示错误。
- 验收标记：audit/export

### A15 容量触顶聚合清单入口

- 需求：FR-GOV-10
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：inbox/list
- 现状：`inbox/list`（L1541）支持 state 过滤；`InboxItemRow`（state.rs L691）有 payload/state，无 size 字段；视图筛选只有 kind。
- 做法：收件箱页把 `deferred` 加入筛选 chip；存在 deferred 条目时在页头显示聚合卡片：条数 + 尝试从 `payload.size` 求和（取不到只显示条数，不得编造）；点击卡片切到 deferred 过滤。
- 验收标记：deferred

### A16 模型页（探活与延迟）

- 需求：FR-MODEL-02
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：_apiarist/model/list, _apiarist/model/check
- 现状：`View::Models` 走 placeholder（main.rs L2916）；`_apiarist/model/list`（L2325）与 `_apiarist/model/check`（L2459）已存在；`parse_endpoints`（L7484）可复用。
- 做法：① 新增 `render_models`：调用 `_apiarist/model/list`，列出 endpoint id/base_url 与 models。② 每个 endpoint 一个「探活」按钮：点击期间显示「探测中」，返回后显示在线/离线与延迟（字段按 report 实际返回，取不到显示「—」）。③ 在 `fn render` 分发中把 Models 从 placeholder 改为 `render_models`。
- 验收标记：_apiarist/model/check

### A17 能力 manifest 编辑器

- 需求：FR-CAP-04
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：capability/register
- 现状：`capability/register`（L1884）接受 manifest 等字段；视图详情区只读。
- 做法：能力详情区把 manifest 从只读文本改为多行编辑框（用 `TextareaState` 或现有 patterns）；「保存」把文本 `serde_json::from_str` 为 manifest，失败就地报错不提交；成功带 kind/id/name/version 调 `capability/register` 并刷新。
- 验收标记：capability/register

### A18 EVIDENCE 段徽章与固定说明

- 需求：FR-IND-33 / UF-2.2
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`chain.rs` 的 evidence 段只返回 done/warn/empty 与 summary（L235），**没有** exit code / 测试统计字段；视图链路卡无徽章。
- 做法：① 在链路 EVIDENCE 段标题旁按状态显示徽章：done→绿色「证据通过」，warn→黄色「待补证据」，empty 不显示。② 在链路底部固定展示一句「完成状态需由退出码背书，不采信 Agent 自述」。③ 不要编造 EXIT/测试统计（内核未提供），如要展示只能显示「未记录」。
- 验收标记：证据通过, 待补证据

### A19 主副驾接管条

- 需求：FR-IND-36
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：orchestration/scope/pause, orchestration/scope/resume
- 现状：`scope_action`（L1769）已封装 scope 动作；pause/resume 内核存在（L436）。
- 做法：编排页 scope 卡增加接管条：展示状态（running/paused）与「暂停」「恢复」按钮（复用 `scope_action`）；「直接接管」按钮禁用并附文案「需内核支持 takeover」。
- 验收标记：暂停, 恢复

### A20 资产列表分页

- 需求：FR-ASSET-09 / NFR-07
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：asset/list
- 现状：`asset/list`（L899）无 limit/offset；视图一次渲染全部资产。
- 做法：① `ApiaristView` 增加 `asset_page: usize`（默认 0）并在 `fn new` 初始化。② `render_assets` 对 `self.assets` 做视图侧切片（每页 50），底部显示「上一页 / 第 N 页 / 下一页」与总数；切换筛选时重置到第 0 页。
- 验收标记：asset_page

### A21 离线与超限的可执行引导

- 需求：FR-STATE-02
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`connected` 标志与 `catch_up_events`(L934) 已存在；`cycle_model`(L2802) 可切换模型。
- 做法：离线（connected=false）时在状态条显示「重新连接」按钮，点击触发已有重连/增量恢复逻辑；状态文本含「超限/配额」时显示「切换模型」按钮调用 `cycle_model`。按钮需有明确文案与点击反馈。
- 验收标记：cycle_model

### A22 切项目刷新全部区域

- 需求：FR-SHELL-07
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`select_project`（L1703）当前只按当前视图刷新；`refresh_all_snapshots`（L862）存在但未覆盖收件箱计数。
- 做法：新增 `refresh_all_areas`：依次刷新会话、收件箱（含 pending 计数）、项目、当前视图数据；`select_project` 成功后调用它，避免只刷当前视图。
- 验收标记：refresh_all_areas

### B1 内核停机遮罩与重新启动

- 需求：FR-SHELL-02
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`main()` 用 `apiarist_core::client::ensure_kernel()`（main.rs L7811）拉起内核；视图无停机遮罩。
- 做法：connected=false 时在 `fn render` 渲染全屏遮罩（半透明面板），显示「内核已停止」与「重新启动内核」按钮；点击后在 `cx.spawn` 中调用 `apiarist_core::client::ensure_kernel()` 并提示结果，重连成功后遮罩消失。不要改变正常启动路径。
- 验收标记：重新启动内核

### B2 内核状态浮层

- 需求：FR-SHELL-04
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：titlebar 有 `kernel_pill`（shell.rs L300），无浮层；视图无状态浮层状态位。
- 做法：点击 titlebar 内核状态点弹出纯视图浮层（`ApiaristView` 新增 `kernel_info_open: bool` 并在 `fn new` 初始化），展示：端点地址（`self.current_endpoint`）、视图启动至今运行时长（新增 `started_at: Instant` 并在 `fn new` 初始化）、数据目录（读环境变量 `APIARIST_DATA_DIR`，缺失显示「未知」）、状态库路径（数据目录下的 state.db，缺失显示「未知」）。
- 验收标记：运行时长

### B3 新建会话按行业分组下拉

- 需求：FR-SHELL-06 / FR-SESS-05
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：industry/list
- 现状：`session/new` 不接受 projectId/industryPackId；`SessionRow` 只有 industry_rev（state.rs L1051），项目级绑定才是权威。
- 做法：把「新建会话」按钮改为下拉：按 `industry/list` 中与当前项目绑定的行业包分组（无绑定则单组「未绑定行业包」），选择后仍调用 `session/new`，并在 status 写明「将使用行业包 X 的当前修订」。**不要给 session/new 传不存在的参数**。
- 验收标记：industry

### B4 文档 tab 区与「文件已不存在」

- 需求：FR-SHELL-10 / FR-SHELL-11
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`touch_tab`（L1015）只维护会话 tab；`view_state` 已持久化 tabs。
- 做法：在会话区顶部增加文档 tab：从资产详情点「在新 tab 打开」时把资产 id 加入一个 `doc_tabs: Vec<String>`（或复用现有 tabs 机制），渲染文本预览；若资产 path 不存在则显示「文件已不存在」并提供关闭按钮。保持 view_state 持久化不被破坏。
- 验收标记：文件已不存在

### B5 会话头上下文用量与未确认改动

- 需求：FR-SESS-08
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：session/profile
- 现状：`session/profile`（L2332）返回工具档位/effort/maxTokens，**没有** token 用量。
- 做法：会话头显示「上下文 ≈ N tok / maxTokens」：N 用当前会话消息字符数 /4 估算并标注「估算」；另显示未确认改动数（`self.permissions.len()` 之类已有字段）。取不到 maxTokens 时显示「未知」。
- 验收标记：估算

### B6 Spec 进度（会话收据关联）

- 需求：FR-SESS-09
- 允许编辑：crates/apiarist-core/src/chain.rs, crates/apiarist-core/src/endpoint.rs, crates/apiarist-view/src/main.rs
- 允许调用的 RPC：chain/projection
- 现状：`RequirementLinkRow`（state.rs L922）有 req_id/kind/ref_id/segment；`chain/projection` 只按 specId；视图无会话→spec 关联查询。
- 做法：① chain.rs 新增 `pub fn session_progress(store:&Store, project_id:&str, session_id:&str) -> Result<serde_json::Value>`：查 requirement_links 中 kind='session' 且 ref_id=session_id 的链接，找到 req_id 对应 spec，返回 `{specId, done, total, segments}`（无关联返回 specId=null）。② endpoint.rs 新增方法 `chain/session_progress`（{sessionId, projectId?}）调用它。③ 视图会话头调用该 RPC，显示「Spec 进度 x/8」或「未关联需求」。
- 验收标记：session_progress

### B7 文档只读查看器

- 需求：FR-ASSET-17
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：asset/get
- 现状：`asset/get`（L949）返回 detail.asset（含 path/size/kind），不含正文；内核没有资产写意图 RPC。
- 做法：资产详情区：对 `kind` 或后缀可判为文本的资产，用 `std::fs::read_to_string` 读取 `asset.path`（超过 200KB 只读前 200KB），经 `safe_text` 净化后只读展示；非文本或读取失败显示元数据 + 「不支持预览」。编辑按钮不实现（标注「需内核写意图接口」）。
- 验收标记：不支持预览

### B8 MCP 高风险标注

- 需求：FR-CAP-02
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：capability/list
- 现状：`capability/list`（endpoint.rs L1821）支持 kind 过滤；MCP 账本未进入 capability/list。
- 做法：对 `kind` 或 `scope/server` 字段含 mcp 的能力，在列表与详情显示红色「高风险：独立进程」标注，并注明「调用经门控与审计」；若当前没有任何 mcp 项，页头显示一行说明「MCP 账本未接入能力列表」，不要伪造条目。
- 验收标记：高风险

### B9 dispatch 回执「已受理·非完成」

- 需求：FR-ORCH-06
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：编排页 task 行按 status 显示；无「已受理但未完成」的区分。
- 做法：task 行状态为 queued/dispatched 时显示灰色标签「已受理·非完成」；running 显示进行中；终态才显示完成/失败/取消。不得把 queued 渲染成完成。
- 验收标记：已受理

### B10 链路卡片可点击跳转

- 需求：UF-2.1
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：链路卡（main.rs L5612-5650）是纯展示 div，无点击；`ChainSegmentLine` 只含展示字段。
- 做法：给 `ind-chain-seg-*` 卡片加点击：按段 id 映射视图（intent/plan→Industry、execute/evidence→Orchestration、govern→Inbox、change→Sessions、asset→Assets、trace→Audit），点击调用 `set_view`；无引用时只切视图。点击处理必须复制现有 `.on_click` + `AppContext::update_entity` 模式。
- 验收标记：on_click

### B11-0 diff 纯函数（counts/unified）

- 需求：FR-SESS-14
- 允许编辑：crates/apiarist-core/src/lib.rs；新建：crates/apiarist-core/src/diff.rs
- 允许调用的 RPC：无（纯视图）
- 现状：仓库无 diff 模块；`crates/apiarist-core/src/lib.rs` 的模块列表在上下文文件头（第 15-42 行）。
- 做法：新建 `diff.rs`（不引入任何第三方依赖）：
① `pub fn counts(before: Option<&str>, after: Option<&str>) -> (usize, usize)`：按行做 LCS，返回 (新增行数, 删除行数)；before=None 表示新建（全部为新增），after=None 表示删除（全部为删除）；任一侧行数 > 1200 时不做 DP，直接返回 (after 行数, before 行数)。
② `pub fn unified(before: Option<&str>, after: Option<&str>, path: &str) -> String`：与 counts 共用 LCS 回溯，输出单个 hunk：首行 `--- a/{path}`，次行 `+++ b/{path}`，第三行 `@@ -1,{n} +1,{m} @@`，随后每行按回溯结果加前缀 ` ` / `-` / `+`；任一侧超 1200 行时返回「文件超过 1200 行，未生成逐行 diff」。
③ 在 `lib.rs` 模块列表按字母序加入 `pub mod diff;`（放在 context 与 endpoint 之间）。
④ 写 3 个单测：create/modify/delete 的 counts；unified 含 `-old` 与 `+new`；超限返回说明。
- 验收标记：pub fn counts, pub fn unified

### B11-1 schema v16：change_sets / change_reviews

- 需求：FR-SESS-14 / FR-SESS-25
- 允许编辑：crates/apiarist-core/src/state.rs
- 允许调用的 RPC：无（纯视图）
- 现状：迁移是单版本常量 + `init_schema` 的 `if current < N` 分支 + `record_migrations` 的 (N, SQL) 列表，三处必须同步；当前版本 15（`state.rs:16`）。
- 做法：只做 DDL 与版本推进，不写任何查询方法：
① `SCHEMA_VERSION` 改为 16。
② 新增 `const MIGRATION_V16: &str`，内容：
`CREATE TABLE IF NOT EXISTS change_sets (id TEXT PRIMARY KEY, project_id TEXT, session_id TEXT NOT NULL, task_id TEXT, path TEXT NOT NULL, dir TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('create','modify','delete')), hash_before TEXT, hash_after TEXT, before_text TEXT, after_text TEXT, additions INTEGER NOT NULL DEFAULT 0, deletions INTEGER NOT NULL DEFAULT 0, bytes INTEGER NOT NULL DEFAULT 0, truncated INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL);`
再建 `idx_change_sets_session(session_id, created_at)`、`idx_change_sets_dir(session_id, dir)`；给 change_sets 加 BEFORE UPDATE/DELETE 触发器 `RAISE(ABORT, 'change_sets is append-only')`（照抄 task_events 触发器写法）。
再建 `change_reviews(session_id TEXT NOT NULL, dir TEXT NOT NULL, state TEXT NOT NULL DEFAULT 'pending' CHECK(state IN ('pending','approved','rejected')), decided_at INTEGER, PRIMARY KEY(session_id, dir))`。
③ `init_schema` 在 v15 分支后加 `if current < 16 { tx.execute_batch(MIGRATION_V16)?; }`。
④ `record_migrations` 列表加 `(16, MIGRATION_V16),`。
- 验收标记：const MIGRATION_V16, change_sets, change_reviews, SCHEMA_VERSION: i64 = 16

### B11-2 变更账本 store 方法

- 需求：FR-SESS-14
- 允许编辑：crates/apiarist-core/src/state.rs
- 允许调用的 RPC：无（纯视图）
- 现状：表已由 B11-1 建好；`impl Store` 里的方法都返回 `anyhow::Result`，行结构体用 `#[derive(Debug, Clone, Serialize)]`，查询用 `serde_json` 组装。
- 做法：① 在 `ScopeRow` 附近新增 `#[derive(Debug, Clone, Serialize)] pub struct ChangeSetRow`，字段：id, project_id: Option<String>, session_id, task_id: Option<String>, path, dir, kind, hash_before: Option<String>, hash_after: Option<String>, additions: i64, deletions: i64, bytes: i64, truncated: bool, created_at: i64, before_text: Option<String>, after_text: Option<String>。
② `#[allow(clippy::too_many_arguments)] pub fn record_change_set(&self, session_id: &str, project_id: Option<&str>, task_id: Option<&str>, path: &str, kind: &str, hash_before: Option<&str>, hash_after: Option<&str>, before_text: Option<&str>, after_text: Option<&str>) -> Result<String>`：单文件文本上限 256*1024 字节，超限按字符边界截断并置 truncated=1（None 保持 None）；additions/deletions 用 `crate::diff::counts(before_text, after_text)` 在截断前计算；dir 取 `Path::new(path).parent()`；bytes 取 after_text 字节数（None 为 0）；插入 change_sets 后执行 `INSERT OR IGNORE INTO change_reviews(session_id, dir, state) VALUES (?1, ?2, 'pending')`；返回新 id。
③ `pub fn list_change_sets(&self, session_id: &str, dir: Option<&str>, limit: i64, before: Option<i64>) -> Result<Vec<ChangeSetRow>>`：limit 夹在 1..=500，默认 100；before 是 created_at 游标（严格小于），按 created_at DESC, id DESC；查询不取正文列，用 `NULL AS before_text, NULL AS after_text` 复用同一个行映射。
④ `pub fn get_change_set(&self, id: &str) -> Result<Option<ChangeSetRow>>`：取全部列。
⑤ `pub fn change_set_summary(&self, session_id: &str) -> Result<Vec<serde_json::Value>>`：`change_sets LEFT JOIN change_reviews` 按 dir 聚合，返回 `[{dir, files, additions, deletions, state}]`（state 缺省 pending）。
⑥ 单测：create/modify 各记一条（含正文），验证 counts、list 游标、get 正文、summary 汇总、`UPDATE change_sets` 被触发器拒绝。
- 验收标记：pub struct ChangeSetRow, pub fn record_change_set, pub fn list_change_sets, pub fn get_change_set, pub fn change_set_summary

### B11-3 fs 写入捕获变更集

- 需求：FR-SESS-14
- 允许编辑：crates/apiarist-core/src/tools/fs.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`write_file` 在 L82-83 只取 hash_before，没有保留旧字节；写入成功后 L159-166 写审计。校验失败/写入失败路径不记账。
- 做法：① 把 `let hash_before = std::fs::read(&target).ok().map(|b| sha256_hex(&b));` 改成先留字节：`let old_bytes = std::fs::read(&target).ok(); let hash_before = old_bytes.as_ref().map(|b| sha256_hex(b));`。
② 在 `let mut ev = audit_path(env, "write", approval, &target);` 之前插入记账：`before_text = old_bytes` 转 UTF-8（非 UTF-8 则为 None）；`kind = if old_bytes.is_none() { "create" } else { "modify" }`；调用 `env.store.record_change_set(env.session_id, None, None, &target.to_string_lossy(), kind, hash_before.as_deref(), Some(hash_after.as_str()), before_text.as_deref(), Some(content))`，失败仅 `eprintln!` 不阻断写入。
③ 记账成功后追加客户端事件：`env.store.append_client_event(Some(env.session_id), None, "session.changeset", true, &json!({"area":"sessions","path":target.to_string_lossy()}))`，失败忽略。
④ 不要动失败路径（L152-156）与 write_intent 逻辑。
- 验收标记：record_change_set, session.changeset

### B11-4 changeset RPC（list/get/summary）

- 需求：FR-SESS-14
- 允许编辑：crates/apiarist-core/src/endpoint.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`dispatch` 是超长 match；把新分支插在 `"session/close" => {` 之前，参数解析与 `result_frame/error_frame` 照抄相邻分支。
- 做法：在 dispatch 中新增三个分支（用同一个编辑块）：
① `changeset/list`：读 sessionId、dir（空串视为 None）、limit（默认 100）、before（i64 created_at）；调用 `app.store.list_change_sets`；返回 `{"changes": changes, "nextCursor": changes.last().map(|c| c.created_at)}`。
② `changeset/get`：读 changeId；`app.store.get_change_set`；Some 时用 `crate::diff::unified(c.before_text.as_deref(), c.after_text.as_deref(), &c.path)` 生成 diff，把 row 序列化为 JSON 对象并插入 `diff` 字段，返回 `{"change": obj}`；None 返回 error_frame「变更不存在」。
③ `changeset/summary`：读 sessionId；调用 `app.store.change_set_summary`；返回 `{"dirs": dirs, "total": dirs.len()}`。
错误一律 `error_frame(id, &e.to_string())`。
- 验收标记：changeset/list, changeset/get, changeset/summary, crate::diff::unified

### B11-5 会话「改动」页签与目录分组

- 需求：FR-SESS-14 / V-02
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：changeset/list, changeset/get
- 现状：右栏由 `session_header` + 可滚动消息区组成（L5118-5142）；`apply_recovery_areas` 的 sessions 分支只刷会话列与项目。
- 做法：① `ApiaristView` 新增字段并在 `fn new` 初始化：`session_tab: String`（"messages"）、`changes: Vec<Value>`、`changes_cursor: Option<i64>`、`changes_selected: Option<String>`、`changes_detail: Option<Value>`。
② 新增方法（插在 `fn render_inspector` 之前）：`set_session_tab(&mut self, tab:&str, cx)`（切到 changes 时调 refresh_changes）、`refresh_changes(&mut self, cx)`（对当前 selected 调 `changeset/list`，写入 changes 与 changes_cursor；失败写 status）、`select_change(&mut self, id:String, cx)`（调 `changeset/get`，写入 changes_detail）、`render_session_tabs(&self, view:&Entity<Self>) -> AnyElement`（两个可点按钮「消息」「改动」，点击走 `AppContext::update_entity` 调 set_session_tab）、`render_changes_list(&self, view:&Entity<Self>) -> Vec<AnyElement>`（按出现顺序分组 dir；组头显示 dir 与文件数；行显示文件名与 `+N/-M`，点击调 select_change；空态「本会话尚无文件改动；exec 命令的副作用不计入」）。
③ 在 `let right = div()...children(session_header)` 之后插入 `.child(self.render_session_tabs(view))`；把消息区的 `.children(bubbles),` 改成 `.children(if self.session_tab == "changes" { self.render_changes_list(view) } else { bubbles }),`。
④ `apply_recovery_areas` 的 `"sessions"` 分支追加：若 `self.session_tab == "changes"` 且有选中会话，则 `self.refresh_changes(cx)`。
- 验收标记：changeset/list, changeset/get, session_tab, render_changes_list

### B11-6 diff 面板渲染

- 需求：FR-SESS-14 / V-05
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：B11-5 已把 `changeset/get` 结果放进 `self.changes_detail`；此处只做渲染。
- 做法：① 新增 `fn render_changes_diff(&self) -> AnyElement`：读 `self.changes_detail`，无则返回空元素；有则显示路径、`kind`、`truncated` 提示，并把 `change["diff"]` 按行渲染为等宽文本：以 `+` 开头用绿色、`-` 开头用红色、其余用 MUTED；外层设 `max_h(px(420.))` 与 `overflow_y_scroll()`。
② 修改 `render_changes_list`：当 `self.changes_detail.is_some()` 时在列表末尾追加 `self.render_changes_diff()`；在 `select_change` 成功回调里 `self.changes_selected = Some(id)` 并 `cx.notify()`。
③ 未选中文件时不渲染 diff 面板。
- 验收标记：render_changes_diff, changes_detail

### B11-7 日志页签与游标分页

- 需求：FR-SESS-14
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：B11-5/6 已有两页签与改动列表；`changes_cursor` 来自 changeset/list 的 nextCursor。
- 做法：① `render_session_tabs` 增加第三个页签「日志」。
② 消息区条件改为三分支：`changes` → 改动列表；`logs` → 仅渲染 `self.messages` 中 role 为 tool/permission/error 的条目（简单等宽文本，空态「本会话尚无工具/权限日志」）；其余 → bubbles。日志条目渲染直接复用消息内容字符串，不再解析富文本。
③ 改动列表末尾：若 `self.changes_cursor.is_some()`，渲染可点按钮「加载更多」；新增 `fn load_more_changes(&mut self, cx)`，用当前 cursor 作为 before 调 `changeset/list`，把结果追加到 `self.changes` 并更新 cursor。
④ 切换会话时（`select_session`）把 `session_tab` 置回 "messages" 并清空 changes/changes_detail/cursor。
- 验收标记：日志, 加载更多, changes_cursor

### B15-1 change_reviews 读写与待确认目录

- 需求：FR-SESS-25
- 允许编辑：crates/apiarist-core/src/state.rs
- 允许调用的 RPC：无（纯视图）
- 现状：B11-2 的 record_change_set 已为每个目录插入 pending；change_reviews DDL 在 v16。
- 做法：① `pub fn set_change_review(&self, session_id: &str, dir: &str, decision: &str) -> Result<()>`：decision 只接受 approved/rejected，否则 `anyhow::ensure!`；`INSERT INTO change_reviews(session_id, dir, state, decided_at) VALUES (?1,?2,?3,?4) ON CONFLICT(session_id, dir) DO UPDATE SET state=excluded.state, decided_at=excluded.decided_at`。
② `pub fn pending_review_dirs(&self, session_id: &str) -> Result<Vec<String>>`：`SELECT dir FROM change_reviews WHERE session_id=?1 AND state='pending' ORDER BY dir`。
③ 单测：record_change_set 产生 pending；set approved 后 pending 为空；非法 decision 返回 Err。
- 验收标记：pub fn set_change_review, pub fn pending_review_dirs

### B15-2 review RPC 与会话结束守卫

- 需求：FR-SESS-25 / FR-SESS-26
- 允许编辑：crates/apiarist-core/src/endpoint.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`session/close` 在 L2217，已有 run_active 检查；改动逐目录确认要求结束前处理 pending。
- 做法：① 新增 `changeset/review` 分支（插在 `changeset/summary` 分支之后）：读 sessionId、dir、decision；调用 `app.store.set_change_review`；成功返回 `{"ok": true, "state": decision}`。
② `session/close`：在 run_active 拒绝之后、`close_session` 之前，读 `force = params.get("force").and_then(|v| v.as_bool()).unwrap_or(false)`；若 `!force`，调 `app.store.pending_review_dirs(sid)`，非空则 `error_frame`，消息含「还有 N 个目录待确认」并列出目录；`force=true` 时跳过守卫并写一条 `change.review.forced` 审计（`crate::audit::AuditEvent::new(Some(sid.to_string()), "change.review.forced")` + `crate::audit::record`）。
③ 不改 close 后续的归档逻辑。
- 验收标记：changeset/review, pending_review_dirs, force

### B15-3 目录组确认/驳回按钮

- 需求：FR-SESS-25
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：changeset/review
- 现状：B11-5 的目录组头已显示目录与计数；此处加确认状态与按钮。
- 做法：① 新增 `fn review_change_dir(&mut self, dir:String, decision:&'static str, cx)`：调 `changeset/review`，成功后刷新 `changeset/summary`（或直接 refresh_changes）并写 status。
② 改动列表的目录组头：显示 `changeset/summary` 返回的 state 徽标（pending 黄 / approved 绿 / rejected 红）；pending 时渲染「确认本目录」「驳回」两个按钮，点击走 `AppContext::update_entity` 调 review_change_dir。
③ 若 summary 未加载，先调用 `changeset/summary` 填充；空态保持 B11-5 文案。
④ `ApiaristView` 增加 `change_dirs: Vec<Value>` 字段并在 `fn new` 初始化。
- 验收标记：changeset/review, 确认本目录

### B12-1 schema v17：sessions.auth_mode

- 需求：UF-2.3
- 允许编辑：crates/apiarist-core/src/state.rs
- 允许调用的 RPC：无（纯视图）
- 现状：迁移三处同步（常量 / init_schema / record_migrations）；`sessions` 表在 BASE_SCHEMA 定义，v3/v6 已有 ALTER 先例。
- 做法：① `SCHEMA_VERSION` 改为 17。
② 新增 `const MIGRATION_V17: &str = "ALTER TABLE sessions ADD COLUMN auth_mode TEXT NOT NULL DEFAULT 'memory' CHECK(auth_mode IN ('confirm','memory','auto'));"`。
③ `init_schema` 在 v16 分支后加：`if current < 17 { if !has_column(&tx, "sessions", "auth_mode")? { tx.execute_batch(MIGRATION_V17)?; } }`。
④ `record_migrations` 列表加 `(17, MIGRATION_V17),`。
⑤ 新增方法：`pub fn session_auth_mode(&self, id: &str) -> Result<String>`（SELECT auth_mode，查不到或 NULL 回落 "memory"）；`pub fn set_session_auth_mode(&self, id: &str, mode: &str) -> Result<()>`（`anyhow::ensure!` mode ∈ confirm|memory|auto；UPDATE sessions SET auth_mode=?2, updated_at=?3 WHERE id=?1；影响 0 行则 Err「会话不存在」）。
⑥ 单测：新库默认 memory；set auto 后读回 auto；非法 mode 返回 Err。
- 验收标记：MIGRATION_V17, set_session_auth_mode, SCHEMA_VERSION: i64 = 17, auth_mode

### B12-2 授权门控按 auth_mode 分流

- 需求：UF-2.3 / FR-SESS-17
- 允许编辑：crates/apiarist-core/src/tools/fs.rs, crates/apiarist-core/src/tools/auth.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`gate_fs` 对工作目录内直接返回 Auto；`authorize` 先用 `broker.remembered` 放行。三挡差异只在这两处。
- 做法：已裁定：auto 仅自动放行**工作目录内 fs 写**；confirm 连工作目录内也询问；memory 保持现状。
① `fs.rs::gate_fs`：函数开头读一次 `let mode = env.store.session_auth_mode(env.session_id).unwrap_or_else(|_| "memory".into());`。把「工作目录内直接 Auto」改成：
- mode == "confirm"：不返回，继续走后面的 `authorize`（scope 用 `file_scope(target)`；action 文案改成「写入/读取工作目录内的文件（确认模式）」）。
- mode == "auto"：先写审计 `let mut ev = audit_path(env, "permission.auto_allowed", Approval::Auto, target); ev.detail = Some(json!({"write": write})); audit::record(env.store, ev);` 再返回 `Authz::Allowed(Approval::Auto)`。
- 其余（memory）：直接返回 `Authz::Allowed(Approval::Auto)`。
② `auth.rs::authorize`：函数开头读同一个 mode；仅当 `mode == "memory"` 时才执行 `if let Some(a) = env.broker.remembered(...) { return Authz::Allowed(a); }`；confirm/auto 跳过记忆，直接进入 ask。
③ 不要改 `Broker` 内部与授权落库逻辑。
- 验收标记：auth_mode, permission.auto_allowed, remembered

### B12-3 session/auth_mode RPC 与 profile 字段

- 需求：UF-2.3
- 允许编辑：crates/apiarist-core/src/endpoint.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`session/profile` 在 L2342；返回 JSON 可直接加 authMode。新方法插在 profile 分支之前或之后。
- 做法：① `session/profile` 的 result JSON 增加 `"authMode": app.store.session_auth_mode(sid).unwrap_or_else(|_| "memory".into())`。
② 新增 `session/auth_mode` 分支：读 sessionId；有 `mode` 字段则调 `app.store.set_session_auth_mode(sid, mode)`，成功后写审计 `AuditEvent::new(Some(sid.to_string()), "session.auth_mode")`（detail 含 mode）并返回 `{"ok": true, "authMode": mode}`；无 mode 则只读返回 `{"authMode": ...}`；错误用 error_frame。
③ 不改其他 session 分支。
- 验收标记：session/auth_mode, authMode

### B12-4 会话头三挡控件

- 需求：UF-2.3 / FR-SESS-17
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：session/auth_mode
- 现状：会话头在 L5032-5116；`refresh_profile` 已解析 session/profile 的多个字段，可顺手解析 authMode。
- 做法：① `ApiaristView` 增加 `auth_mode: String` 并在 `fn new` 初始化 "memory".into()。
② `refresh_profile` 成功回调里读 `v.get("authMode")` 写入 `self.auth_mode`。
③ 会话头 `session_header` 的删除按钮之前插入三个可点文本「确认」「记忆」「自动」；当前 auth_mode 对应的一个用 ACCENT 高亮，其余 MUTED。
④ 新增 `fn set_auth_mode(&mut self, mode: String, cx)`：调 `session/auth_mode`；成功才更新 `self.auth_mode` 并写 status；失败写 status 且不改本地值。
⑤ 点击闭包用 `AppContext::update_entity` + clone view/mode。
- 验收标记：session/auth_mode, auth_mode, 确认, 记忆, 自动

### B13-1 schema v18：scopes.control_mode

- 需求：UF-2.4
- 允许编辑：crates/apiarist-core/src/state.rs, crates/apiarist-core/src/worker.rs
- 允许调用的 RPC：无（纯视图）
- 现状：ScopeRow + SCOPE_SELECT + map_scope_row 三处必须同步；`worker.rs` 测试辅助 `fn scope()` 用字面量构造 ScopeRow，加字段后必须补 `control_mode`，否则 workspace 编译失败。
- 做法：① `SCHEMA_VERSION` 改为 18。
② 新增 `const MIGRATION_V18: &str = "ALTER TABLE scopes ADD COLUMN control_mode TEXT NOT NULL DEFAULT 'auto' CHECK(control_mode IN ('auto','human'));"`。
③ `init_schema` 在 v17 分支后加 has_column 守卫并执行 MIGRATION_V18。
④ `record_migrations` 加 `(18, MIGRATION_V18),`。
⑤ `ScopeRow` 增加 `pub control_mode: String`；`SCOPE_SELECT` 末尾追加 `sc.control_mode`；`map_scope_row` 增加 `control_mode: r.get(15)?`（确认 SELECT 列序，15 是最后一个下标）。
⑥ `worker.rs` 测试辅助 `fn scope()` 的字面量补 `control_mode: "auto".into(),`。
⑦ 新增 `pub fn set_scope_control_mode(&self, id: &str, mode: &str) -> Result<()>`：mode ∈ auto|human；`UPDATE scopes SET control_mode=?2, updated_at=?3 WHERE id=?1`；影响 0 行 Err「编排不存在」。
⑧ 单测：新库默认 auto；set human 后 get_scope 读回；非法 mode Err。
- 验收标记：MIGRATION_V18, control_mode, set_scope_control_mode, SCHEMA_VERSION: i64 = 18

### B13-2 调度器对 human 停止派发

- 需求：UF-2.4
- 允许编辑：crates/apiarist-core/src/orchestrator.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`tick_scope` 在 paused 时已跳过启动与预算；接管会同时置 paused，但显式 human 守卫可防止状态被外部改回 running 后继续派发。
- 做法：① 在 `let paused = scope.status == "paused";` 后加 `let human = scope.control_mode == "human";`。
② 第 3 段启动 pending 的条件改为 `if !paused && !human`。
③ 第 3.5 段进程内 worker 派发条件改为 `if self.worker_available() && !human`。
④ 第 4 段 join 收敛保持不变（接管不应阻止已终态任务的收敛）。
- 验收标记：control_mode, human

### B13-3 takeover / release RPC

- 需求：UF-2.4
- 允许编辑：crates/apiarist-core/src/endpoint.rs
- 允许调用的 RPC：无（纯视图）
- 现状：scope/pause 已调用 `pause_scope_tasks`，scope/resume 已调用 `resume_scope_tasks`；接管复用这两个方法。
- 做法：新增两个分支：
① `orchestration/scope/takeover`：读 scopeId；get_scope，不存在或 status ∈ done|failed|deleted 直接 error_frame；`set_scope_status(id,"paused")`；`pause_scope_tasks(id)`；`set_scope_control_mode(id,"human")`；写审计 `AuditEvent::new(None,"scope.takeover")`（detail 含 scopeId 与暂停任务数）；返回 `{"scope": get_scope(id)?}`。
② `orchestration/scope/release`：同样的终态检查；`set_scope_status(id,"running")`；`resume_scope_tasks(id)`；`set_scope_control_mode(id,"auto")`；写审计 `scope.released`；返回 scope。
③ 任一 store 调用失败用 error_frame。
- 验收标记：orchestration/scope/takeover, orchestration/scope/release, pause_scope_tasks, resume_scope_tasks, set_scope_control_mode

### B13-4 接管条 UI

- 需求：UF-2.4
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：orchestration/scope/takeover, orchestration/scope/release
- 现状：A19 已在每个 scope 卡里放了禁用的「直接接管」占位（L5834-5847）；scope JSON 现含 controlMode。
- 做法：① 新增 `fn scope_control(&mut self, scope_id: String, mode: &'static str, cx)`：mode=="human" 调 takeover，否则调 release；成功后 `refresh_orchestration(cx)`，失败写 status。
② 把禁用的占位 div 替换为条件渲染：`s.get("control_mode").and_then(|v| v.as_str()) == Some("human")` 时显示黄色徽标「人工接管中」+ 可点「交还自动」；否则显示可点「直接接管」。
③ 颜色用现有常量 WARN / ACCENT / MUTED，点击走 `AppContext::update_entity` 并 clone view/scope_id。
- 验收标记：orchestration/scope/takeover, orchestration/scope/release, 人工接管中

### B14-1 toolgen 校验与工具清单

- 需求：FR-IND-27
- 允许编辑：crates/apiarist-core/src/industry.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`validate` 目前只校验 id/name/version 与 10 组数组；`toolgen` 已在 DECLARATION_GROUPS 但不在 ARRAY_GROUPS。
- 做法：① `ARRAY_GROUPS` 增加 "toolgen"（必须为数组）。
② 新增 `fn validate_toolgen(entry: &Value, idx: usize, errors: &mut Vec<String>)`：entry 必须是对象；id 必填且 `valid_slug`；name 非空；command 非空字符串；args 若存在必须是字符串数组；timeoutMs 若存在必须是 1000..=120000 的整数；network 若存在必须是 bool；produces 若存在必须是 exit_code|json|text。所有错误带 `toolgen[{idx}]` 前缀。
③ `validate` 里遍历 `toolgen` 数组，对每项调用 validate_toolgen。
④ 新增 `pub fn toolgen_tools(data: &Value) -> Vec<Value>`：返回 toolgen 数组的规范化副本（args 缺省 []、timeoutMs 缺省 30000、network 缺省 false、produces 缺省 "exit_code"），非数组返回空 vec。
⑤ 单测：合法工具通过；缺 command / 非法 timeout / 非法 produces 各报错；toolgen_tools 填默认值。
- 验收标记：fn validate_toolgen, pub fn toolgen_tools

### B14-2 set_toolgen 写入草稿

- 需求：FR-IND-29
- 允许编辑：crates/apiarist-core/src/industry.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`patch_draft` 只能改已存在指针；toolgen 可能尚不存在，需要一个允许新增该字段的写入口。
- 做法：新增 `pub fn set_toolgen(store: &Store, pack_id: &str, tools: Vec<Value>, author: &str) -> Result<PackDraftRow>`：
① get_industry_pack，不存在或已删除 Err。
② 基线修订 `get_pack_revision(pack_id, pack.rev)`；data = 草稿 data 或基线 data。
③ `data["toolgen"] = Value::Array(tools)`；`validate(&data)` 非空则 Err（拼错误）。
④ `diff(&base.data,&data)`、`digest(&data)`、`upsert_pack_draft(pack_id,&data,&digest,&changes,author,Some("toolgen 提交"))`。
⑤ 写审计 `industry.pack.draft.toolgen`（detail 含 pack_id/工具数/rev）。
⑥ 单测：无草稿时写入生成草稿；非法工具被拒绝且不落草稿。
- 验收标记：pub fn set_toolgen

### B14-3 sandbox::run（bwrap + 宿主回退）

- 需求：FR-IND-28 / ADR 0012
- 允许编辑：crates/apiarist-core/src/sandbox.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`sandbox.rs` 只有预检、`active=false`；已裁定：bwrap 可用时隔离执行，不可用时不得静默降级，需 allow_host=true。
- 做法：新增：
① `#[derive(Debug, Clone, serde::Serialize)] pub struct RunOutcome { pub exit: i32, pub stdout_tail: String, pub stderr_tail: String, pub duration_ms: u64, pub isolated: bool, pub mechanism: String, pub truncated: bool }`。
② `pub async fn run(program: &str, args: &[String], timeout: std::time::Duration, allow_host: bool) -> anyhow::Result<RunOutcome>`：
- `command_exists("bwrap")` 为真：`tokio::process::Command::new("bwrap")`，参数顺序 `--unshare-net --die-with-parent --proc /proc --dev /dev --tmpfs /tmp --chdir /tmp`，对存在的 `/usr` `/bin` `/lib` `/lib64` 逐个加 `--ro-bind <path> <path>`，最后 `-- program args...`；isolated=true、mechanism="bubblewrap"。
- bwrap 不可用且 `allow_host == false`：`anyhow::bail!("沙箱不可用（未找到 bwrap）；如确需在宿主执行，请显式确认")`。
- bwrap 不可用且 allow_host：`Command::new(program)`，当前目录为 `std::env::temp_dir()`；isolated=false、mechanism="host"。
③ 捕获 stdout/stderr，`tokio::time::timeout` 或 select 控制超时，超时 kill 并置 exit=-1；输出各保留最后 64*1024 字节（按字符边界），超限置 truncated=true；返回耗时毫秒。
④ 不改 `preflight` 与既有单测。
- 验收标记：pub async fn run, bwrap, allow_host

### B14-4 toolgen preview / trial / submit RPC

- 需求：FR-IND-27~29
- 允许编辑：crates/apiarist-core/src/endpoint.rs
- 允许调用的 RPC：无（纯视图）
- 现状：`industry/publish` 在 L1395；`industry::detail` 返回 {pack,revision,draft}，draft/revision 的 data 含 toolgen。
- 做法：新增三个分支（共用取数逻辑：detail 的 draft.data 优先，否则 revision.data）：
① `industry/toolgen/preview`：读 packId；`crate::industry::detail`；tools = `toolgen_tools(&data)`；errors = `industry::validate(&data)`；返回 `{"tools": tools, "errors": errors}`。
② `industry/toolgen/trial`：读 packId、toolId、input（可选字符串）、confirmHost（bool）；在 tools 中按 id 找到工具，找不到 error_frame；从工具取 command/args/timeoutMs/network；`crate::sandbox::run(command, &args, Duration::from_millis(timeout), confirm_host).await`；写审计 `checker.trial`（detail 含 packId/toolId/exit/isolated/mechanism）；返回 `{"outcome": outcome}`。
③ `industry/toolgen/submit`：读 packId、toolId、author、projectId；找到工具后，把 tools 写回草稿（若原数据没有该工具则 push）；调 `crate::industry::set_toolgen`；用 `resolve_project` 拿项目 id，`create_inbox_item(project_id, None, "notice", "检查工具待随包发布", Some("toolgen 已写入草稿，发布行业包即生效"), "low", Some(&json!({"action":"checker.submit","packId":pack_id,"toolId":tool_id})), Some("toolgen"))`；写审计 `checker.submit`；返回 `{"ok": true}`。
④ 超时参数用 `std::time::Duration`；错误统一 error_frame。
- 验收标记：industry/toolgen/preview, industry/toolgen/trial, industry/toolgen/submit, crate::sandbox::run, set_toolgen

### B14-5 行业页「检查工具」页签

- 需求：FR-IND-27~29
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：industry/toolgen/preview, industry/toolgen/trial, industry/toolgen/submit
- 现状：行业页 tabs 是 4 项数组（L7828），content 是按 ind_tab 的 if 链（L7967 起）。
- 做法：① tabs 改为 5 项，新增 `("toolgen", "检查工具")`。
② `ApiaristView` 增加 `ind_toolgen_result: Option<String>` 并在 `fn new` 初始化为 None。
③ content 增加 `else if self.ind_tab == "toolgen"` 分支：从 `self.ind_detail` 的 draft.data 或 revision.data 取 toolgen 数组；空态「本包尚未声明检查工具」；每项显示 name / command，并带「试跑」「提交」按钮。
④ 新增方法 `preview_toolgen(&mut self, pack_id: String, cx)`、`trial_toolgen(&mut self, pack_id: String, tool_id: String, cx)`、`submit_toolgen(...)`：分别调对应 RPC；试跑结果格式化为多行文本写入 `ind_toolgen_result`；失败写 status。
⑤ 点击闭包 clone view 与 id，禁止借用循环变量。
- 验收标记：industry/toolgen/trial, ind_toolgen_result, 检查工具

### P2-9-1 键事件守卫：IME/空键放行

- 需求：P2-9 / NFR-22
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：两个 `intercept_keystrokes` 在 L629/L682；GPUI 的 KeyDownEvent 没有 composition 标志，组合输入时 key 可能为空或 Unidentified/Process。
- 做法：① 在文件内新增纯函数：`fn should_ignore_key(event: &gpui_kit::KeyDownEvent) -> bool`，当 `event.keystroke.key` 为空、或等于 unidentified/process（忽略大小写）时返回 true。
② 两个 interceptor 的开头（取 `ks` 之前）各加 `if should_ignore_key(event) { return; }`。
③ 不改 ctrl+k 与 ctrl+c 的既有判定。
④ 新增一个单测：构造空 key 的 KeyDownEvent 断言 true（若构造麻烦，可只测一个辅助字符串判定函数；但必须编译通过）。
- 验收标记：fn should_ignore_key, should_ignore_key(event)

### P2-9-2 空文本 Enter 不发送

- 需求：P2-9
- 允许编辑：crates/apiarist-view/src/main.rs
- 允许调用的 RPC：无（纯视图）
- 现状：Enter 直接在 PressEnter 里调 `do_send`；输入法提交组合时可能产生空提交，必须先挡空文本。
- 做法：① PressEnter 分支：取到 text 后先 `if text.trim().is_empty() { return; }`，再调 do_send。
② `send_now` 开头同样加空文本守卫（避免其他入口绕过）。
③ 不改 secondary/shift 的换行语义。
- 验收标记：trim().is_empty()

## 2. 阻塞项

- **P2-9 Ubuntu 26 中文 IME 与多窗口**：需要 Ubuntu 26 实机与 IME 手工取证，无法由代码生成完成
