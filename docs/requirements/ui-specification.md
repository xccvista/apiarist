# apiarist 原生界面基线

> **现状快照，不是 V2 设计要求**。依据 2026-12-12 原生视图盘点，2026-12-14 增补迁移对照，2026-12-19 增补 V2.20 新增需求与 OPEN 的现状落点（§7.1；这些条目均为未实现或部分实现）。既有标注按当时证据理解，未逐控件复测。
>
> 配套文档：[development-guide.md](development-guide.md)（行为契约与真值裁决）。本文管逐视图的布局、控件、稳定键、交互与边界。
>
> 状态标记：【已实现】【未实现】【已裁定未实现】。除特别注明，全部 11 个一级视图均为真实实现（非占位页）。

## 1. 概述

### 1.1 窗口骨架

apiarist-view 是 GPUI 单窗口工作台。应用壳为原生 GPUI，不以浏览器 / WebView 承载（[ADR 0003 D2 口径澄清](../decisions/0003-native-gui-and-reference-only.md)）；原生壳内的内置浏览器内容页属 V2.20 新增目标，现状未实现（见 §7.1、FR-SHELL-12、O22）。根容器自上而下（`ui/render.rs::render`）：

```
标题栏（44px）
彩色状态条（26px）
授权确认面板层（窗口级，浮动）
主体 = 左 rail（68px）+ 视图体，≤630px 时改为视图体下方的底栏
└─ 会话视图内：会话列 292px ｜ 消息/文档区 ｜ 检查器 328px
命令面板层（Ctrl+K）
模态层（ModalKind，12 种）
内核停机遮罩（断连时全屏）
内核信息浮层
```

### 1.2 布局常量（`shell/types.rs`）

| 常量 | 值 | 说明 |
|---|---|---|
| `TITLEBAR_H` | 44px | 标题栏高 |
| `RAIL_W` | 68px | 左 rail 固定宽 |
| `SESSION_COL_W` | 292px | 会话列宽 |
| `INSPECTOR_W` | 328px | 检查器宽 |
| `INSPECTOR_MIN_W` | 1180px | 窄屏断点：视口 <1180 收起检查器 |

### 1.3 视图模型（View 枚举 11 值）

rail 三组（`GROUPS`）+ 底部固定 Settings：

| 组 | 视图 | key | 图标 |
|---|---|---|---|
| 工作 | 会话 | `chat` | messages-square |
| 工作 | 行业 | `industry` | building-2 |
| 工作 | 知识 | `knowledge` | book-open |
| 工作 | 编排 | `orchestration` | workflow |
| 工作 | 资产 | `assets` | folder-open |
| 治理 | 收件箱 | `inbox` | inbox |
| 治理 | 归档 | `archive` | archive |
| 治理 | 审计 | `audit` | scroll-text |
| 能力 | 能力中心 | `capabilities` | puzzle |
| 能力 | 模型 | `models` | cpu |
| （底部） | 设置 | `settings` | settings |

注意：会话视图的 key 是 `chat` 不是 `sessions`；视图根容器 selector 为 `view-{key}`。

### 1.4 稳定键（selector）契约总则

契约表：`ui/test_selectors.rs`。命名规范 `{区域}-{组件}[-{键}]`，kebab-case；**只用稳定键**（枚举 key / 实体 id / 请求 id），禁用中文文案；同语义在一视图内唯一。

- 固定名：`titlebar`、`rail-chat`、`composer-input`、`composer-send`、`composer-stop`、`new-session`、`session-search`、`streaming-text`、`slash-menu`、`orch-task-add`、`task-answer-panel` 等（跨文件共享的少数常量）。
- 动态前缀（渲染处 `format!` 生成，`DYNAMIC_PREFIXES` 登记）：`view-`、`rail-`、`msg-`、`session-`、`inspector-tab-`、`session-tab-`、`dir-pick-`、`setting-`、`approval-once-/session-/deny-/card-`、`asset-`、`audit-`、`inbox-`、`cap-`、`kn-`、`ind-`、`insp-`、`chain-`、`schedule-`、`scope-`、`task-`、`orch-event-`、`orch-task-row-`、`orch-create-mode-`、`model-`、`archive-`、`slash-item-`、`changeset-`、`grant-`、`copy-msg-`、`reasoning-toggle-`、`tool-toggle-`。
  - 已知遗留：`grant-` 前缀登记但全仓无使用点（真实授权 UI 用 `insp-grant-`/`insp-revoke-`），属预留/遗留（development-guide §10 O13）。
  - `chain-` 与 `grant-` 同为登记未用前缀（全仓无使用点）；`ind-chain-*` 实际键由已登记的 `ind-` 前缀覆盖，契约判定为前缀匹配（`name.starts_with`），无子串包含逻辑。
- `debug_selector` 只在 debug 构建 + gpui test-support 下记录，release 零成本；生产代码挂点多处是内联字面量，一致性靠运行期守门用例（`tests_selector_contract.rs`：默认会话视图必须渲染 `titlebar`/`rail-chat`/`composer-input`/`composer-send`/`new-session`）。

## 2. 工作台外壳

### 2.1 标题栏

- 整条可拖动窗口；拖动态由跨帧持有的 `DragArmed`（`Rc<Cell<bool>>`）管理，渲染期新建会失效。
- 项目胶囊 `project-pill`：显示「行业 · 项目 · rev」，点击开 `ModalKind::ProjectSwitch`——切项目唯一常驻入口。
- 窗口控件 `win-min` / `win-max` / `win-close`；断连时标题栏有对应视觉。
- 短时提示 `notice`：多处动作写入（「正在重新连接…」「已切换模型」）。

### 2.2 状态条（26px）

显示 `classify_status` 分类结果「{status} · {hint}」：

| UiState | 颜色 | 提示语 |
|---|---|---|
| Offline | DANGER | 连接断开，请重连 |
| Quota | WARN | 配额不足，请切换模型 |
| Conflict | WARN | 存在冲突，请去收件箱处理 |
| Error | DANGER | 出错了，请查看详情 |
| Loading | ACCENT | 加载中… |
| Pending | WARN | 等待中… |
| Closed / Empty / Info | MUTED | 已关闭 / 暂无内容 / 原文直显 |

条上动作：`status-reconnect`（仅断连时，DANGER 描边，走 `catch_up_events` 补拉）、`status-switch-model`（仅 Quota 时，WARN 描边，`cycle_model` 轮换）、`kernel-info-open`（仅连接时，右侧，打开内核信息浮层）。

### 2.3 rail 导航

宽于 630px 时左栏固定 68px。630px 及以下，底栏常驻会话、编排、收件箱、知识，点“更多”（`rail-more`）展开其余七项。标题栏保留项目胶囊与窗口按钮，隐藏品牌、内核胶囊及重复状态文字。

三项琥珀徽标：待确认会话数、收件箱待决（`inbox_pending`）、编排运行中任务数。点项走 `set_view`；图标直接引用 Lucide 资源路径（组件层未收录这些语义图标）。

### 2.4 内核停机遮罩

`!connected` 时全屏覆盖（root 最后追加）：标题「内核已停机」/「正在启动内核…」；提示恢复已落库状态。正常退出只关闭自拉内核，外部内核不接管；Job Object 属 Windows 回收机制。；按钮 `restart-kernel`（restarting 时文案「连接中…」降 MUTED）。重连成功遮罩消失。

## 3. 会话视图（最重的一页）

### 3.1 会话列（左栏 292px）

宽度 ≤880px 自动收起，可点左边窄条临时展开。离开会话页或恢复宽窗时清除临时状态，保留原有宽窗折叠偏好。

- 顶部：`new-session` 新建按钮 + 栏内收起 `apiarist-sess-col-collapse`；搜索框 `session-search`（匹配名称/模型/工作目录/id 任一子串，输入即重绘）。
- 筛选 chips `session-filter-{all|input|working|idle}`（全部/待确认/进行中/空闲）；排序 chips `session-sort-{active|name|assets}`（落盘）。
- 分组：组序 待确认→进行中→空闲；阶段判定 = 有 pending 授权 > 运行中 > 空闲；组标题仅「全部」档显示。
- 行 `session-{id}`：未读徽标（选中即隐藏、封顶 99+）、阶段色点、`session-end-{id}` 结束按钮（走冷归档确认，绝不硬删）。
- 底部计数「N 个会话 · M 已归档」（筛选时给可见/总数）；栏底插件只读插槽 `session-sidebar`。

### 3.2 会话头部与页内 tab

- 头部：阶段点 + 标题 + ✎ 重命名 `chat-rename` + 模型 pill `chat-model-pill` + 上下文用量 + 四枚 header pill：`chat-dir-pill`（目录，点开改绑）、`chat-spec-pill`（需求绑定）、`chat-changes-pill`（改动，0 待审时改口「改动已确认」着 OK 色）、`chat-scratch-pill`（临时资产）；另有待授权文案、行业修订升级入口、结束会话。pill 机制 = 统一「状态 + 跳转」标签，**不发 RPC**。
- 页内 tab 三枚：`session-tab-messages` / `session-tab-changes` / `session-tab-logs`（消息/改动/工具与授权；键 `logs` 因落盘不改名）。文档 pane 另有独立 doc tab bar，无 tab 时零高度。

### 3.3 消息流与消息卡

内核消息只有 role/kind/content 三字段，结构化内容由正文 JSON payload 解析；解析失败退化为「标题 + 原文」，**绝不吞消息**。`CardKind` 7 类：

| CardKind | 触发 | 标题 | 颜色 |
|---|---|---|---|
| User | kind/role=user | 我 | MUTED |
| Assistant | kind/role=assistant | apiarist | MUTED |
| Plan | kind=plan | 任务清单 · 实时 | ACCENT |
| Tool | kind=tool 或 role=tool | 工具 | ACCENT |
| Approval | kind=approval/permission | 需要你的授权 | WARN |
| System | kind=system/intent 或 role=system | 系统 | MUTED |
| Text | 其余一切（含未知 kind） | 消息 | MUTED |

- skill/spec/dispatch/verify/summary 五类**已裁定降级**为纯文本（守卫测试逐条断言不得再有专用卡）。
- 计划卡：JSON items 优先，否则解析 `- x` / `[x] x` 等文本行。
- 工具卡 ARGS/RESULT 按 2 空格缩进重排（解析失败原样返回）；思考块/工具卡折叠态挂消息项。
- 稳定键：气泡 `msg-{message_key}`（落库用内核 id，乐观消息 `local-{seq}`）；流式气泡 `streaming-text`（带光标）；`reasoning-toggle-*`、`tool-toggle-*`、`copy-msg-*`。

### 3.4 输入区与斜杠菜单

- `composer-input`（多行 Textarea）+ `composer-send`（busy 时同按钮改文案「插话」，selector 不变）+ `composer-stop`（仅运行中）。
- 配置条：`cfg-model`（端点+模型+契约档位，开模型弹窗）、`cfg-effort`（显示**实际生效**强度，与所选不一致时标注）、`cfg-temp`（四档循环）、`cfg-tools`（MCP 统计跳能力页）、`cfg-security`、授权档分段 `auth-mode-{mode}`。
- 斜杠菜单 `slash-menu`：输入以 `/` 开头且整段无空白才触发；候选 = 内置 10 条（new/fork/workspace/compact/clear/rewind/model/temperature/effort/help，描述以内核 HELP_TEXT 为底本，其中 7 条经改写/截断，仅 /new、/clear、/model 3 条逐字一致）+ 能力贡献命令；渲染上限 12 条，行键 `slash-item-{slug}`；Enter/Tab 只回填 `/slug ` 不代发；↑↓ 循环。
- Enter 主链路：Shift/secondary 忽略；IME 合成期（`marked_text_range` 判据）让路给输入法；斜杠菜单开则先确认；空文本不发。
- 「插话」：会话在 `run_sessions` 时走单 RPC `session/prompt {interrupt:true}`，内核先取消活跃轮（至多等 10s 收尾）再执行，不依赖 cancel+重发两次往返。

### 3.5 授权确认面板（窗口级三档）

`permission_panel.rs` + `permission_state.rs`。窗口级渲染，滚动与切会话带不走。

- `PermissionItem`：request_id / session_id / kind / summary / detail / scope；缺字段落空串不 panic。
- 卡片 `approval-card-{rid}`：标题「需要授权 [kind] · summary」、正文截断 500 字、scope 原样净化。已知缺口：当前不含会话标识（r3 §16.6 F2）。
- 三档按钮 `approval-once-/approval-session-/approval-deny-{rid}` → `permission/reply`（allow_once/allow_session/deny）；成功移除卡片并就地落档会话流终态卡；失败（多已超时/已裁定）按 pending 重建，先清后写无僵尸卡。
- 去重：同 requestId 重复推送就地更新；`permission/resolved` 只删对应条。
- 倒计时以内核 payload `expiresAt` 为事实、视图只读不回算；到点由内核落 timeout 广播。客户端等审批超时必须严格大于内核 300s（AGENTS.md §4）。

### 3.6 检查器（右栏 328px）

- 五页签 `inspector-tab-{assembly|assets|changes|grants|caps}`（装配/资产/改动/授权/能力），徽标计数：资产数、pending 改动数、授权数、能力挂载数。
- 授权页（`insp-grant-{id}` / `insp-revoke-{id}`）：撤销走 `permission/revoke`。
- 显隐 = 会话视图 ∧ 未手动折叠 ∧ 视口 ≥1180px；宽窗手动收起后右侧常驻窄条 `apiarist-insp-expand` 恢复；面板内 `apiarist-insp-collapse`；手动折叠只记用户意图并落盘，不覆盖窄屏判定。底部插件插槽 `inspector`。

## 4. 业务与治理视图

### 4.1 资产（项目）

- 顶部：项目 chips `asset-project-{id}`（「{项目名} · {N} 会话」，点击切项目）+ 共享项目作用域条；统计行「活跃/冷归档/回收区/墓碑 + 体积」（`asset_stats`）。
- 筛选可换行 chips：状态 `asset-filter-{all|scratch|artifact|archived|deleted}`、类型 `asset-kind-{all|code|data|doc|script|binary}`、排序 `asset-sort-{recent|size|name}`、会话 `asset-session-all`/`asset-session-{sid}`；检索框（无固定 selector）+ 显式提交 `asset-search-apply`（重置页码，不逐字查库）。
- 主体三栏：树 `asset-tree`（200px：项目仓库→全部资产 / workspaces→会话节点 / archive→已结束会话节点，节点 `asset-tree-session-{sid}`）｜列表 `asset-list`（行 `asset-row-{id}`，分页 `asset-prev/next-page` 每页 50，仅多页渲染）｜详情 `asset-detail`（380px）。
- 行内动作按状态条件出现：`asset-{preserve|archive|restore|request-delete}-{id}`（request-delete 红，进收件箱流）；只读资产挂「只读」徽标。
- 详情：名称/状态/类型/来源（空则「手动登记」）/目的（空则「（未填写）」）/可删除条件（WARN）/引用信号/时间线（append-only）/正文预览；文本且未截断出「编辑正文」`asset-edit-open` → Textarea + `asset-edit-save/cancel`（写意图+审计）；非文本或 >200KB 出 `asset-edit-note` 提示。底部插件插槽 `asset-preview`。
- 登记表单：`asset-register-toggle` 展开目录选择（`dir-pick-*`）+ 目的 + `asset-register-confirm`；批量 `asset-batch-archive` / `asset-batch-delete`。
- 列表底部免责声明常驻：「完成状态需由退出码背书，不采信 Agent 自述 · 退出码：未记录 · 测试统计：未记录」。
- 空态：「没有匹配的资产；可在会话中产出后登记，或调整筛选条件」。

### 4.2 行业

- 面包屑「{行业包} · {项目} · rev N」；五页签 `ind-tab-{base|packs|instance|chain|toolgen}`（基座契约/行业包/项目实例/需求链路/检查工具）。
- 公共页头四按钮：`ind-export` / `ind-import-preview` / `ind-import-confirm`（导入预览→确认两段式）/ `ind-register`；packs 页另出「自动跟随修订」开关 `ind-auto-follow`。
- 行业包页：包列表 `ind-pack-list` + 详情 `ind-detail` 双栏；卡片 `ind-pack-{id}`（草稿 rev/当前项目徽标、rev/digest/项目数）；动作 `ind-{publish|discard|restore|bind|unbind|delete}-{id}`——删除软删除且仅 `project_count==0` 出按钮，语义靠「已删除（软删除）」分区与内核兜底；字段编辑写草稿 `ind-field-save`。页头文案：「编辑先生成草稿 · 发布 rev+1 · 删除为软删除 · 导入先校验 schema」。
- 基座页 `ind-base`：三段静态清单（内核提供 / 行业包声明 / 接入步骤，声明与校验分离）。
- [本地盘点](../research/project-preview.md) 入口为 CLI 的 `project preview`，只复核指定文本资料。原生视图尚未接入。
- 登记保护（[验收](../research/project-registration.md)）：新建遇到已有项目元数据或孤立备份会拒绝。若登记成功但目录初始化失败，保留当前项目并提示原因。修复障碍后在已登记项目上使用“初始化目录”，不要重复新建。
- 项目实例页：新建表单 `ind-new-project-form`/`ind-project-create`；项目卡 `ind-project-{id}` 含「初始化目录」`ind-proj-scaffold-{id}`、「重命名」（行内编辑）、「归档申请」`ind-proj-archive-{id}`——走 `request_archive_project` **进收件箱审批流**（危险操作进收件箱的实例）。
- 需求链路页 `ind-chain`：摘要行「账本水位 seq N · 源文档 N（未派生 N）· 生效快照 N · 待裁定 N」；spec 行 `ind-chain-{id}`；新增需求 `ind-req-add-toggle/confirm`；八段链路投影 `ind-chain-seg-{seg.id}`——EVIDENCE 段带「证据通过/待补证据」徽章，missing 项标「失效引用」；点段跳转 Industry/Orchestration/Inbox/Sessions/Assets/Audit 对应视图。
- 检查工具页 `ind-toolgen`：预览 `ind-toolgen-preview`、沙箱检查 `ind-sandbox-check`、逐工具「试跑/提交」`ind-toolgen-{trial|submit}-{tool_id}`。
- 空态：详情「选择一个行业包查看契约详情」；工具「本包尚未声明检查工具」。

### 4.3 知识投影

- 概览上方按所选 Spec 回读当前版，未选择时才使用项目默认版。点击问题路径展开依据和资料，按锚点核对原文。上一版只读，返回当前重新读取。无发布时可选 Spec 整理，逐项采纳后仍需预览并确认发布。读取失败可重试，旧内核仍可使用下方维护区。选择器前缀为 `kn-reader-`，见 [K05](../research/knowledge-k05-acceptance.md)。
- 在整理页打开「会话提案」，使用已选主会话，填写适用限制并选择问题，问题标题作为方面，允许授权后的新用户消息产生候选。停止后保留已有候选。该授权与发给模型的知识授权分开。可核对原句、原因和基线，忽略后可恢复，草稿不能直接采纳。
- 在整理页打开「拆分与合并」。先在父问题下显式添加目标子问题，再从同一 Spec 的非根叶节点中选来源和目标。仅一拆多或多合一可预览，按问题路径、环境和 ID 核对后确认。返回候选清空选择。旧问题退出当前树，旧裁决不会转入目标，需另行发布。基线变化时刷新后重新选择。见[拆并复验](../research/knowledge-reshape-acceptance.md)。
- 「只读引用与去向」可从同项目另一 Spec 选择已发布问题，查看或撤销引用。旧问题列出拆并去向，不自动打开首项。当前版「预览导出」展示正文、目标和恢复副本，确认后才写盘，冲突时禁止确认。见[原生复验](../research/knowledge-native-acceptance.md)。
- 选中主会话后在当前版查看会话授权。展开主问题，按需添加只读参考，核对接收端后确认替换。可单独解除授权，查看或展开不会自行授权。新发布后需重新确认。见 [K06](../research/knowledge-k06-acceptance.md)。

- 页签 `kn-tab-overview` / `kn-tab-spec`；项目 chips `kn-project-{id}`。
- 概览四摘要卡：源文档（dirty>0 WARN「{N} 处未派生改动」）/ 生效快照（locked 数 + 最高 seq）/ 待裁定（pending WARN）/ 已撤销（MUTED「历史全部保留」）。
- Spec chips `kn-spec-{id}`：副行「seq · 未派生 N · 待裁定 N · 撤销 N 次」。
- 快照时间线 `kn-snapshot-{id}`：seq + 状态标签（locked=「当前定稿」OK / revoked=「已撤销」DANGER / 其他=「已被替代」MUTED）；副行「hash 前 12 位 · N 份源文档 · claim confirmed/card」；行内撤销 `kn-revoke-{id}` 仅 locked 行出现（必须带目标快照 id）。
- 派生动作三态互斥：无快照→「立即锁定」`kn-lock`；有快照+dirty→「重新派生」`kn-regenerate`；有快照无 dirty→「撤销锁定」`kn-unlock`（DANGER）。一律先经确认弹窗 `ModalKind::KnSnapshotAction` 再发 RPC。
- 其余：知识卡 `kn-cards`、源文档区 `kn-sources`、未决卡 `kn-pending`、Provenance 下钻、状态栏/图例（`knowledge_render/`）。
- 空态：Spec「该项目还没有需求 Spec，用上方『新建需求』创建」；快照「当前没有生效的快照」。

### 4.4 编排

- 顶部：项目 chips `project-chip-{id}` + `orch-refresh`；摘要行（空时「正在读取编排状态…」）；主体单滚动容器 `orch-scroll` 四分区：Scopes → Tasks → 定时 → 事件日志。
- Scope 卡 `scope-card-{sid}`：「{name} [{状态}] {终态}/{总数} · 并发 N」+ 来源徽标 + 操作 `scope-{pause|resume|stop|delete}-{sid}`（stop/delete 红，delete 走确认流）；分段进度条 `scope-progress-{id}`、kind 分布 `scope-kinddist-{id}`（只读）；元信息「id · join · mode」。
- 人工接管：徽标「人工接管中」（human 模式 WARN 底）；`scope-takeover-{takeover|release}-{sid}` 直接接管/交还自动。
- 新建编排面板 `orch-task-add`：行内字段 `orch-task-row-{i}` 及后缀 `-title/-kind/-model/-command/-del/-deps/-role/-ask-question/-ask-options/-ask-branches`，含 mode/joinSemantics/maxTasks/concurrency。
- Task 行：状态标签（awaiting_input WARN）+ kind 徽标 + epoch e{n} + watchdog + 剩余预算（无则 ∞）+ 派生徽标 `task-derived-{task_id}`。动作三态互斥：等人工作答→`task-answer-{task_id}`；failed/cancelled→`task-retry-{task_id}`；终态→纯文本「已终态」；否则 `task-cancel-{task_id}`（红）。
- 答题面板 `task-answer-panel`：question/note/hint + 选项 chip `task-answer-opt-{序号}` + confirm/cancel；同一时刻至多一个展开；选择结果落在派生徽标。
- 证据展开 `task-evidence-toggle-{task_id}` → `task-evidence-{task_id}`：claim/evidence/verdict/artifacts 四行，verdict 着色（verified/pass=OK、failed=DANGER、pending=WARN、cancelled=MUTED），缺失显示「—」。
- 事件日志：分类筛选 chip `orch-event-filter-{all|terminal|control|suspect|fence|scheduler}`（all/terminal/control/suspect/fence/scheduler）+ `orch-export-btn` 导出；行 `orch-event-{seq}`（#seq、type·category、message clip 120）；倒序、单次上限 40 条；分类着色 terminal=OK、suspect=WARN、fence=DANGER、scheduler=MUTED。
- 定时：`orch-new-sched` 展开表单（name/flow/cron/output + `orch-new-sched-confirm`）；cron 5 段校验提示行；定时卡 `schedule-{id}`（「{name} [{启用|暂停}] {cron}」+ 流程/包/修订/下次触发）；动作 `schedule-{run|disable|enable|edit|delete}-{id}`；编辑表单 `schedule-edit-save/cancel-{id}`（留空字段沿用当前值，cron 非法内核拒绝）。
- 混沌注入面板、重置面板（二次确认）、参数坞（maxTasks/concurrency/budgetMs，卡片点击即选中 scope）。
- 空态：「（当前项目暂无编排，用上方『新建编排』创建）」等同型文案齐备。

### 4.5 收件箱

- 标题「收件箱」+ 副题「待决 N · 跨会话写入直接 blocked，破坏性操作需确认」；待决 >0 出「批量批准」`inbox-batch-approve`。
- 筛选 chip `inbox-filter-{all|risk|blocked|notice|deferred}`（全部/需确认/已拦截/提醒/已延期）；滚动区 `inbox-scroll`；有 deferred 条目时聚合卡 `inbox-deferred-card`「已延期 N 条 · 约 X B」点击切筛选。
- 条目行 `inbox-item-{id}`：kind 徽标（risk 黄/blocked 红/其他 蓝）+ 标题 + meta「risk · state · project · action · target」+ reason。
- 动作按 kind 动态：risk→`inbox-approved/rejected-{id}`；notice→`inbox-deferred-{id}`（延期30天）/`inbox-resolved-{id}`（已处理）；blocked→`inbox-resolved-{id}`（已阅）+ `inbox-answer-{id}`（去作答，跳编排答题；仅当 action 为 `orchestration.ask` 且 taskId 非空时渲染）+ `inbox-audit-{id}`（查看审计，切审计视图）。裁定走 `inbox_decide` / `inbox_decide_batch`。
- 空态：「平台侧治理运行中；当前没有需要你决定的条目」；插件插槽 `governance-drawer`。

### 4.6 审计

- 标题「改动审计」+ 副题「共 N 条 · 只追加 · 导出保留原始字段（apiarist audit export）」。
- 动作筛选 chip `audit-filter-{all|write|asset|knowledge|industry|inbox|permission|mcp}`；`audit-export` 导出、`audit-verify` 验证链（结果「链完整 · N 条」/「链断裂 · 首个坏事件 #N」）。
- 事件行 `audit-{id}`：action、at、会话、批准、路径、hash 前后值。导出/验证只读无确认。
- 空态：「没有匹配的审计事件」。

### 4.7 归档

- 页头「归档」+「已结束 / 已归档会话 N 条 · 恢复后回到会话列表」；数据来自本地 sessions 过滤 status=archived/ended。
- 列表 `archive-list`；行「{name}（{status}）」+「资产清单」`archive-manifest-{id}`（开 `ModalKind::AssetManifest`）+「恢复」`archive-reopen-{id}`（回会话列表，无二次确认）。
- 空态双行：「（暂无归档会话）」+ 引导「结束会话后可在会话页左上角『结束当前会话』…」。

### 4.8 能力中心

- 标题「能力中心」+ 原则文案常驻：「声明 ≠ 授权 · 授权 ≠ 隔离；插件 / Skill 不获得写句柄；新能力默认停用」。双栏 `cap-body`（列表 + 详情）。
- 筛选 `cap-filter-{all|plugin|skill}`；无 MCP 能力时附注「MCP 账本未接入能力列表」；MCP 卡片前置红字「高风险：独立进程 · 调用经门控与审计」。
- 卡片 `cap-{kind}-{id}`：kind 徽标、id/version/source、启用状态、描述·触发词·激活次数；动作 `cap-toggle-{kind}-{id}`（启用/停用）、`cap-detail-{kind}-{id}`。
- 详情面板 `cap-detail-panel`（420px）：「激活并读取完整文本」`cap-activate`、manifest 预览、「编辑 manifest」`cap-edit-manifest` → Textarea + `cap-save-manifest`「保存（写意图）」——保存重发 capability/register 并写审计，仅本地能力可改。
- 装配统计行 `cap-contributions`「运行时装配：命令 · 视图 · 装配告警」。
- 空态：「还没有登记插件 / Skill；社区能力默认停用，需显式校验后启用」。

### 4.9 模型

- 顶部「模型」+ 刷新 `apiarist-models-refresh`。
- 端点行 `model-row-{id}`：端点 id、「默认」标记、base_url、模型清单、在线状态（在线/离线/探测中/—）与延迟；探活按钮 `model-check-{id}`（checking 期间禁用，走 `_apiarist/model/check`）。
- 空态：「（暂无模型端点）」。会话级切模型是独立弹窗（`model_switch.rs`，非本视图），只影响后续回合。

### 4.10 治理设置

- 标题「治理设置」+「恢复默认」`settings-restore-defaults`；免责声明常驻：「变更即时生效并写审计；容量与保留期为演示口径，不构成产品承诺」。
- 授权区块 `settings-permissions`：行 `perm-row-{grantId}`（kind·scope、server、tool、created）+「撤销」`perm-revoke-{grantId}`（红，写审计）；空态「（暂无授权）」；字段缺失「—」占位。
- schema 驱动设置行 `setting-{key}`：bool 开关 `setting-toggle-{key}`（文案是点击后的目标态）；数值纪律「−/＋ 两端（`setting-step-{key}-dec/inc`，到界变 MUTED）+ 居中键入框 `setting-input-{key}`（72px）+ 档位预设 `setting-tier-{key}-{tier}`，不引滑杆」；单项重置 `setting-reset-{key}`。行信息：key + note + OPEN 徽标（WARN）+「当前 · 默认 · 范围」。
- 所有修改走 `settings/update`（多键 `settings_set_many` 单事务）；非法输入回退当前值。
- 加载态「正在读取设置…」。

## 5. 全局组件

### 5.1 命令面板（Ctrl+K）

过滤按 title+keywords 小写子串（`filter_items`）。内置 22 条：

1. 会话 2. 编排 3. 资产 4. 知识 5. 行业 6. 收件箱 7. 审计 8. 能力中心 9. 打开 Skills（能力中心+skill 筛选）10. 打开 Spec 实施上下文（知识页 Spec 页签）11. 治理设置 12. 归档 13. 模型 14. 新建会话 15. 结束当前会话 16. 导出审计 17. 切换项目（模态）18. 改绑工作目录（模态）19. 改绑项目目录（模态）20. 关于 apiarist（模态）21. 绑定 Spec 实施上下文（模态）22. 检查全部模型（全端点探活）。

追加条目：能力贡献命令（来源标「Skill · cap / 插件 · cap」，选中 FillInput 把 `/slug ` 填进输入框**不代发**）；每个会话追加「跳转：{名称}」（关键字带目录与 id）。副作用命令遵循授权（development-guide FR-SHELL-07）。

### 5.2 模态清单（ModalKind 12 种）

| 模态 | 触发入口 |
|---|---|
| ProjectSwitch 切换项目 | 标题栏胶囊 / 命令面板 / 作用域条 |
| NewSession 新建会话 | 会话列按钮 |
| RebindDir 改绑会话工作目录 | 头部目录 pill |
| RebindProjectDir 改绑项目目录 | 命令面板 |
| EndSession 结束并冷归档 | 头部 / 会话列 ×（先列 scratch 与资产说明再确认） |
| RenameSession 重命名 | 头部 ✎（`_apiarist/session/rename`） |
| SwitchModel 切模型 | cfg-model / 模型 pill |
| About 关于 | 命令面板（不连内核） |
| SpecPicker 绑定 Spec | 头部 spec pill / 命令面板（`chain/link`） |
| AssetManifest 归档资产清单 | 归档卡「资产清单」 |
| ChangesPreview 改动预览 | 底部就地确认/驳回 |
| KnSnapshotAction 知识派生确认 | 锁定/重新派生/撤销前置确认 |

渲染入口 `render_modal`，挂窗口根。

### 5.3 视图态恢复

`view-state.json`（`view_state/store.rs`）字段：version=1、tabs（会话 id，最近激活在前）、active、window{x,y,w,h}、eventCursor、inspectorCollapsed、sessionListCollapsed、sessionSort。

- 几何校验：宽 390–16384、高 400–16384、夹回 12000×8000 虚拟桌面、至少留 120px 可视。
- 写盘：tmp+rename 原子替换，失败只打 stderr；两道守卫——无头测试关写盘、未与内核 session/list 对齐前不用空 tabs 覆盖旧值。
- 启动对齐：`prune_tabs` 丢弃已不存在的 id 去重保序；`resolve_active` active 失效取第一个。

### 5.4 断线恢复

- 游标机制 `catch_up_events`：分页拉 `events/since {after, clientId}`；`apply_batch` 跳过 seq≤本地游标，事件映射为刷新区域（domain.changed 取 payload.area 并净化），区域去重上限 16。
- **批准类事件**（permission.requested/approved/denied/replied/cancelled）一律不重放——只计 skipped、游标仍推进。
- 本地游标高于内核水位 → 判数据目录重置 → `reset_required` 回退全量快照。
- 首连全量+追平；重连只走增量并对齐草稿与 pending 授权。

## 6. 原生入口与 V2 目标映射

保留旧功能语义和对象 ID；不能把入口减少理解为功能删除。下表右列仅为[目标与验收](ui-v2-contract.md)。

| 原生基线 | V2 目标 | 对照 ID |
|---|---|---|
| 11 个视图、三个徽标、检查器 <1180 收起、列表 ≤880 收起、≤630 改底栏 | 分组导航与补集菜单、切换项目刷新，检查器 <1180 收起 | V2-01、V2-02 |
| 会话、五页签检查器、独立归档 | 会话内聚合检查器和归档，恢复仍须显式 | V2-03、V2-04 |
| 编排、定时、收件箱 | 任务内看 DAG 与定时，待办按来源分类处理 | V2-05 至 V2-07 |
| 资产、知识、行业 | 文件与证据互查，独立知识投影，行业预览和项目进入分离 | V2-08 至 V2-10 |
| 能力、审计、模型、设置 | 能力双范围、Spec 单一项目对象、审计独立、模型归设置 | V2-11 至 V2-15 |

### 6.1 旧版原型对照（历史，不是 V2）

原型（`apiarist-ui-prototype.html`，6707 行，VIEWS 10 视图 + 设置 modal）是交互灵感源，与实现的差异及裁定：

| 原型元素 | 实现处置 | 裁定依据 |
|---|---|---|
| 10 视图 + 设置 modal | 11 视图，设置升一级（仍 rail 底部不入分组） | 实现选择 |
| rail 标签「行业」view id= lineage | key 改 `industry`；无 assets↔lineage 联动高亮 | 实现选择 |
| 消息卡 11 类 | CardKind 7 类；skill/spec/dispatch/verify/summary 降级纯文本 | §26.1 裁定（内核无生产者，留分支是死代码） |
| 「设计总览」overlay | 不做；About 弹窗替代 | 裁定：本视图无总览/抽屉/内核浮层（session_keys.rs 注记） |
| 资产「详情抽屉」asset-drawer | 文档区侧栏六卡 + 详情面板替代 | 等价替代 |
| Zed 风格多类型文件 tab | 文档区只承载资产文档 | 等价未照搬 |
| 新建项目 modal / 行业菜单 / 包编辑 modal / 基座契约 modal | 分别由项目实例页表单、项目胶囊、行业页内联草稿、基座页签承载 | 等价未照搬 |
| 三挡授权段控（confirm/memory/auto） | `auth-mode-{mode}` 分段 + 授权面板三档 | LoopForge 融合裁定（单用户本机，判定归内核） |
| 交付链路八段 | `ind-chain` 页签落地，映射由内核外键提供 | LoopForge 融合（视图不自建映射） |


## 7. 原生基线缺口（不作为自动派发清单）

| 项 | 状态 | 依据 |
|---|---|---|
| 主题/配色切换 | 【已裁定未实现】无入口；语义 token 表落地前不进命令面板 | AGENTS.md §3；constants.rs 硬编码单套浅色 |
| 多窗口 | 【未实现】main.rs 只 open_window 一次；授权面板主窗口独占为预留注释 | 盘点 |
| 草稿跨重启持久化 | 【未实现】drafts 字段注释指向 OPEN | apiarist_view.rs |
| 消息虚拟列表 / 万级资产虚拟化 | 【部分实现】无虚拟化，未实测 | 技术分册 13 的 NFR-07/09 |
| 授权卡片会话标识 | 已知缺口待修 | r3 §16.6 F2 |
| `grant-` selector 前缀 | 登记未用（预留/遗留） | test_selectors.rs L123 |
| `/mcp` 斜杠命令 | 【缺席】内核 BUILTIN_COMMANDS 含 11 条（含 /mcp），视图斜杠菜单仅 10 条，/mcp 未进菜单 | command_consts.rs:3-15；palette.rs:123-148 |

### 7.1 V2.20 新增需求与 OPEN 的现状落点

V2.20 定稿（2026-12-17）在[开发指南](development-guide.md)新增 11 条功能需求与 4 项 OPEN（O22–O25）。下表记录它们在原生基线的现状；状态以[开发指南](development-guide.md)与[V2 契约](ui-v2-contract.md)为准，此处只是盘点。

| 条目 | 现状 | 原生基线落点 / 缺口 | 关联 OPEN / 决策 |
|---|---|---|---|
| FR-SHELL-11 页面标签与内容页管理 | 【部分实现】 | `view-state.json` 升 v2（按项目 `pages` + `activePage`，旧 v1 兼容恢复）；项目级页面栏（固定工作台、`file:<assetId>` 文件页、再次打开定位已有页、关闭当前页回退上一存活页、dirty 关闭确认条）；切页 / 切项目隔离且不发写 RPC；浏览器页暂缓（ADR 0036 探针未做） | O25；[ADR 0036](../decisions/0036-embedded-browser-content-page.md)；证据 `view_state/{types,pages,store}.rs`、`ui/types/pages.rs`、`ui/app/page_{actions,bar_render,file_render}.rs`、场景 `31-page-tabs-file.json` |
| FR-SHELL-12 内置浏览器内容页 | 【未实现】 | 视图无任何 WebView / 引擎依赖，无原生窗口句柄暴露；`crates/apiarist-view/Cargo.toml`、`crates/` 检索为 0 | O22 已裁定（[ADR 0036](../decisions/0036-embedded-browser-content-page.md)，2026-12-19：CEF 离屏渲染、默认公网 HTTPS 只读、下载默认拒绝、Agent 打开页面无需授权仅记审计、读取逐次授权、不支持操作；D4 同日修订）；探针 P1–P6 暂缓（待 Linux 环境） |
| FR-SHELL-13 Markdown 分栏编辑与引用 | 【部分实现】 | 内核 `asset/read` / `asset/save` 带摘要与外部写入冲突检测已落；视图侧第一批：页面栏与文件页只读正文改走 `asset/read`（不直接读盘）、只读页 `Ctrl+S` 只消费不发 `asset/save`；无原文 / 分栏 / 预览三视图、无草稿保存与冲突界面 | O25 |
| FR-CAP-05 智能接入 | 【未实现】 | 能力中心只列能力与贡献，无从描述 / 材料 / 会话提炼并分组的接入流程 | O15、O16 |
| FR-MODEL-06 项目角色管理 | 【部分实现】 | 内核项目角色目录（v43，`orchestration/roles/*`）已落；模型页仍只管端点与绑定，无角色目录界面与任务冻结 | O24；ADR 0022 |
| FR-REQ-01 需求对象、来源与建单去重 | 【部分实现】 | 内核已有需求对象与项目内编号（v44，`chain/requirement/{create,list,get}`）及旧 `chain/requirement/add`、`chain/source/*`（ADR 0029），缺来源去重与统一建单链路 | O23 |
| FR-REQ-02 需求生命周期与验收决定 | 【部分实现】 | 内核已有五态生命周期与结构化决定（`chain/requirement/decide`）；需求链视图仍只有阶段展示，无验收决定界面 | O23 |
| FR-REQ-03 需求修订与交付轮次 | 【部分实现】 | 内核已有修订、轮次与补证 / 改范围（`chain/requirement/revise`）；缺交付检查与界面 | O23 |
| FR-REQ-04 规范分层与交付检查 | 【未实现】 | Spec 绑定已有，缺分层规则、强制项复核与豁免留痕 | O10、O23 |
| FR-REQ-05 检查脚本与执行授权 | 【未实现】 | 无脚本生成、试跑、发布与执行授权的分离流程 | O23 |
| FR-REQ-06 Hook 与事件触发 | 【未实现】 | 无项目 Spec Hook 配置与事件去重 | O10、O23 |

四项 OPEN 均已裁定（2026-12-19 采纳建议）：O22 由 [ADR 0036](../decisions/0036-embedded-browser-content-page.md) 裁定（D4 同日修订；探针 P1–P6 暂缓，待 Linux 环境）；O23 由 [ADR 0037](../decisions/0037-requirement-lifecycle-and-delivery.md) 裁定；O24 由 [ADR 0038](../decisions/0038-project-role-management.md) 裁定；O25 由 [ADR 0039](../decisions/0039-page-tabs-and-markdown-editing.md) 裁定。实现卡开出前不改 RPC、表或权限默认值；上表各 FR 状态不变（未实现 / 部分实现）。

## 8. 验证口径

场景编号是回归入口，不证明新布局已经实现或在真实窗口通过。迁移还需验证键盘、窗口宽度、系统缩放、中文输入、断连与失败恢复，按 [V2 §3](ui-v2-contract.md) 记录实际观察。

- **无头测试基座**：`ui/tests_harness/` 渲染真实 `ApiaristView` + 内存假 `KernelClient`；Scene 提供 rail_only/session_two；survey.rs 登记 11 视图默认态 selector；reveals.rs「点 X 出现 Y」；tests_view_surfaces.rs 结构守门。不新写影子 Harness。
- **既有 JSON 场景索引**（`crates/apiarist-view/tests/ui/scenarios/`）：01–05 rail 导航/会话发送流/授权裁定/检查器页签/设置读写；06–09 资产/收件箱/审计/能力详情；10–14 编排 scope·task·定时/归档重开/行业包/知识页签/模型探活；15–18 斜杠菜单/能力贡献/结束取消再确认/会话筛选与 pills；19–25 编排来源筛选/答题/新建任务流/事件日志/DAG/视觉走查；26–28 知识缺口/快照动作态/确认弹窗。
- **专项**：tests_settings_input（数值夹取）、tests_approval_countdown / tests_approval_settle（倒计时/落定）、tests_permission_cards（授权浮层 RPC 参数）、tests_selector_contract（契约守门）。
- **资产盘点门禁**：`bash scripts/ui_test_inventory.sh --gate`。
- **可交互元素登记纪律**：`.debug_selector()` 必须同时登记 `test_selectors.rs`（固定名或 DYNAMIC_PREFIXES）。
- **保真度缺口**（harness 头注如实声明）：不包 Root、图标渲染为空白、debug_selector 仅 debug 构建有效。

---

*本文与 [development-guide.md](development-guide.md) 配套。冲突时以代码为准，并回写文档。*
