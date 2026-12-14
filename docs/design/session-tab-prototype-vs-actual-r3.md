# 「会话」Tab 深度核对：原型 vs 当前实现（r3 · 细粒度）

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 日期：2026-12-04
> 原型依据：`docs/design/apiarist-ui-prototype.html`（骨架 2054–2096、浮层总表 2377–2402、
> 渲染 2795–2809 / 2839–3037、斜杠 4984–5028、弹窗 5107–5246 / 5409–5416、
> 命令面板与事件分发 5209–5670、输入与快捷键 5697–5766）
> 实现依据：`crates/apiarist-view/src/ui/app/`、`ui/types/`、`ui/render.rs`、`shell/`、
> `palette.rs`、`permission_panel.rs`，以及 `apiarist-core` 侧对应端点（仅作口径核对）。
> 快照口径：**已包含本日 P0 修复**（结束会话改冷归档弹窗、未确认改动改 changeset 口径、
> 改绑目录视图侧校验）。r2 的 `main.rs:行号` 已失效，本报告全部换成当前路径。
> 判定：`一致` = 入口与行为均对；`部分` = 有入口但字段/位置/行为不同；
> `不一致` = 语义相反或状态口径错误；`缺失` = 找不到对应入口；`增强` = 实现多出的能力。

---

## 0. 总览与方法

逐项核对 **135** 个可观测点：§1–§9 的 **130** 个可比点 + §10 的 **5** 项结构偏移，
覆盖会话列、头部、composer、消息流、检查器、弹窗/浮层、命令面板、快捷键、状态机。
每一项都带原型行号与实现文件:行号。130 个可比点的判定分布：
**一致 27 / 部分 47 / 不一致 7 / 缺失 44 / 增强 5**。

**本轮新发现（r2 未抓到）**：非当前会话的阶段恒为「空闲」。
`phase_for()`（`event_requirement.rs:236-245`）只根据 `selected` 与 `busy` 判定当前会话，
其余会话一律 `SessionPhase::Idle`；原型每个会话独立持有 `state=input/working/idle`
（`apiarist-ui-prototype.html:2586-2633`），可同时显示 s2 待确认、s6 进行中、s1/s5 空闲。
这导致分组、徽标、筛选三处同时失真，属于状态口径错误而非字段缺失，优先级 P0。
**该问题已于 2026-12-04 修复，见 §13。**

其余结论：会话骨架（左列 + 消息区 + 右检查器）已搭起，P0 修复后硬删入口已消失、
结束会话确认已对齐；但**检查器五页签、11 类结构化消息卡、模型/Spec/重命名弹窗、
命令面板会话跳转**仍是最大落差。

验证方式：静态源码逐行核对 + 单测证据；**未做运行态点击**，原因见 §10。
本轮未改 Rust 代码，只产出本报告。

> **二次核实（2026-12-04）**：§13–§15 的修复结论已按当前工作区代码逐项复核。
> 其中 §13「头部状态点不再各算各的」与 §15「结构化消息卡均有专用字段投影」两处表述与代码不符，
> 另有 4 项断言已过期、3 项新问题，详见 **§16**；差距清单 `session-tab-gap-checklist.md` 已同步
> （98 项 → 101 项；已修复 27 → 19；剩余 82）。

---

## 1. 左侧会话列（16 项）

| # | 功能点 | 原型依据 | 实现证据 | 判定 |
|---|---|---|---|---|
| 1 | 搜索框占位符 | 2056 `搜索会话 / 目录… (Ctrl+K)` | `init_inputs.rs:36` `搜索会话…`；Ctrl+K 实际开命令面板（`init_events.rs:27-43`） | 部分 |
| 2 | 搜索匹配字段 | 2845 仅 title / dir | `helpers_view.rs:30-37` name / model / working_dir / id | 部分 |
| 3 | 新建会话按钮 | 2057 `＋ 新建会话` | `session_render.rs:40` `Button::new("apiarist-new-session").label("＋ 新建会话")` | 一致 |
| 4 | 状态筛选 chips | 2840–2841 全部/待确认/进行中/空闲 | `types/session.rs:84-97`、`session_render.rs:38` 四个单选 chip | 一致 |
| 5 | 分组「需要确认 / 进行中 / 空闲」 | 2850–2852 按每会话 state 分桶、带数量 | `helpers_view.rs:58-64` + `event_requirement.rs:236-245`：非 active 恒 Idle | 不一致 |
| 6 | 会话项徽标「待确认 / 运行中」 | 2855 按每会话 state | 同 #5，`session_render.rs:36` 用 `phase.label()` | 不一致 |
| 7 | 会话项元信息 | 2856 状态点 + 名称 + 目录末段 + 资产数 + `ago()` | `session_render.rs:34-36`：`模型 · N 条 · N 资产 · 阶段`，无目录末段/相对时间 | 部分 |
| 8 | 排序下拉 | 2062 / 2848–2849 最近活跃/名称/资产量 | 全仓无 `sess_sort`；`helpers_view.rs:39` 注释「组内保持内核顺序」 | 缺失 |
| 9 | `×` 语义：结束并冷归档 + 确认 | 2856 / 5538 / 5245 | `session_render.rs:36` `session-end-*` → `end_session.rs:24-69` 弹窗 → `session/close`；无 `session/delete` 调用 | 一致 |
| 10 | `×` 的 title 提示 | 2856 `title="结束并冷归档"` | `session_render.rs:36` 只有 `.child("×")`，无 title / tooltip | 部分 |
| 11 | 底部计数 | 2061 / 2859 `N 个会话 · M 已归档` | `session_render.rs:39-40` `N 个会话` / `visible / total 个会话`，无归档数 | 部分 |
| 12 | 头部 hamburger 收起会话列 | 2870 / 5541 | 会话列恒渲染（`session_render.rs:128,139`）；无收起入口 | 缺失 |
| 13 | 会话列空态 | 2858 「没有匹配的会话」+ 新建提示 | `session_render.rs:32` 两句空态 + `helpers_view.rs:67-88` | 一致 |
| 14 | 项目过滤 | 2843 按 `S.project` 前端过滤 | `session_lifecycle.rs:13-18` 按 `active_project` 传 `projectId` 给内核 | 部分 |
| 15 | 会话项相对时间 | 2856 `ago(s.last)` | `SessionItem`（`types/session.rs:10-20`）无 last 字段 | 缺失 |
| 16 | 会话项目录末段 | 2856 `s.dir.split('\\').pop()` | `session_render.rs:36` 不渲染目录（`working_dir` 只在检查器概览） | 缺失 |

## 2. 会话头部（16 项）

| # | 功能点 | 原型依据 | 实现证据 | 判定 |
|---|---|---|---|---|
| 17 | 标题文本 | 2871 状态点 + 标题 | `session_render.rs:118` `s.name` / 「（未命名）」+ 状态点 | 一致 |
| 18 | 重命名入口 | 2871 iconbtn → 5172 弹窗 → 5588 列表同步 | 头部无入口；内核 `_apiarist/session/rename` 与 CLI 有，视图未接；`ModalKind` 无 rename | 缺失 |
| 19 | 头部状态点口径 | 2871 每会话 state | `session_render.rs:118` `status_color(&status, self.busy)` 取内核 status 字符串，与 #5 的阶段不同源 | 部分 |
| 20 | 目录 pill（点击改绑） | 2872 | 头部无 pill；改绑藏在检查器「概览」（`inspector_render.rs:124-154`） | 缺失 |
| 21 | 改绑弹窗字段 | 5121–5124 当前目录 / 新目录（预填）/ 错误文案 / 不迁移说明 | `rebind_dir.rs:102-180`：当前目录 + 输入 + 条件错误行 + 不迁移说明；未预填 | 部分 |
| 22 | 改绑校验 | 5123 / 5579–5584 绝对路径、已存在、不互相包含、非内核数据目录 | `rebind_validate.rs:29-66` 四条同口径校验，内核仍复核；单测 4 项 | 一致 |
| 23 | 模型 pill + 切换弹窗 | 2873 / 5168 在线点、provider、当前标记、后续回合生效说明 | 头部仅纯文本模型；切换在底部 chip 循环（`session_render.rs:99-101`、`composer_prompt.rs:155-209`） | 缺失 |
| 24 | Spec pill + 绑定/解绑 | 2874 / 5413–5416 | 头部无 pill；只有 `ind_import_status` 文本（`session_render.rs:22-26`） | 缺失 |
| 25 | 上下文计量 | 2875 进度条 + `ctx/ctxMax` 精确值 | `context_tool_status.rs:21-33` `上下文 ≈ N tok / max（估算）`，无进度条 | 部分 |
| 26 | 未确认改动 pill（可点） | 2877 `data-action=open-changes` → 检查器改动页 | 计数已改 `changeset/summary` pending 目录（`changes.rs:11-28`），但仍是纯文本、不可点 | 部分 |
| 27 | 「改动已确认」ok pill | 2877 unconf=0 时替换 | 头部无此状态态 | 缺失 |
| 28 | 临时资产 pill | 2878 → 检查器资产页 | 头部无；scratch 只在结束弹窗文案与资产页筛选 | 缺失 |
| 29 | 治理面板开关 | 2879 iconbtn 切换检查器 | 头部无按钮；检查器按视口宽度自动显隐（`shell/types.rs:137-139`） | 缺失 |
| 30 | 结束会话按钮 | 2880 / 5242–5245 确认弹窗 | `session_render.rs:118` `apiarist-end-session` → `EndSession` 弹窗 → `session/close` | 一致 |
| 31 | 升级行业修订 | 2995–2998 在装配页，条件 `behind` | `session_render.rs:118` 在头部，条件 `industry_rev.is_some()`（`industry_binding.rs:124-152`） | 部分 |
| 32 | 删除会话入口 | 原型无硬删 | 头部按钮已移除；全仓视图侧无 `session/delete`（仅注释提及） | 一致 |

## 3. composer 输入区（10 项）

| # | 功能点 | 原型依据 | 实现证据 | 判定 |
|---|---|---|---|---|
| 33 | 本会话模型选择 | 2081 `<select>` + 5717 toast | `session_render.rs:99-101` 底部 chip 循环切换 + `set_config_option` | 部分 |
| 34 | 工具 pill | 2083 / 2882 `工具 N（6 + MCP M）` → 能力中心 MCP | composer 只有模型/思考/温度三 chip（`session_render.rs:106`） | 缺失 |
| 35 | 安全边界 pill | 2084 目录内免确认 + ADR 0006 tooltip | composer 无此节点 | 缺失 |
| 36 | 授权三档位置 | 2085 `authSeg` 在 composer | 三档移到头部（`session_render.rs:118` `auth-mode-*`），切 `session/auth_mode` | 部分 |
| 37 | 授权说明入口 | 2085 旁有「授权说明」 | 全仓无入口 | 缺失 |
| 38 | 输入提示文案 | 2087 / 2089 Enter、Shift+Enter、`/spec` | `init_inputs.rs:35` `输入消息…（Enter 发送）` + 静态命令串（`session_render.rs:106`） | 部分 |
| 39 | 运行提示 | 2091 `agent 正在工作…` | busy 时按钮变「插话 / 停止」，无独立提示条 | 部分 |
| 40 | 空会话三条建议 | 2077 / 2959 点击直接发送 | `session_render.rs:81` 仅一行文本 | 缺失 |
| 41 | 发送 / 停止 | 2092 运行中切停止 | `session_render.rs:106` 发送 / 插话（先停后续发）/ 停止，`composer_draft.rs:99-153` | 增强 |
| 42 | Enter / Shift+Enter | 5747 | `init_events.rs:233-253` Enter 发送、Shift+Enter 换行；斜杠菜单打开时 Enter 只补全 | 部分 |

## 4. 消息流（20 项）

| # | 功能点 | 原型依据 | 实现证据 | 判定 |
|---|---|---|---|---|
| 43 | user 卡 | 2889–2891 右对齐 + 复制 | `session_render.rs:64-70` `is_user` 右对齐 + `copy-msg-*` | 一致 |
| 44 | assistant 卡 | 2892–2894 头像 + 富文本 + 时钟 | 纯文本气泡，无头像/时钟（`session_render.rs:66`） | 部分 |
| 45 | plan 任务清单卡 | 2895–2900 items/done/doing | 仅标签文案「计划」（`helpers_view.rs:109-127`），无清单结构 | 缺失 |
| 46 | tool 卡展开 ARGS/diff/RESULT | 2901–2909 状态、MCP/插件来源、授权记忆标签 | `context_tool_status.rs:117-137` 一行文本，无展开/无 diff；`session_render.rs:66` 淡蓝气泡 | 缺失 |
| 47 | 工具参数截断与全文复制 | 2901 卡内完整参数 | live 600 字 / 输出 800 字（`context_tool_status.rs:125,134`），历史 800 字（`helpers_parse.rs:184-189`），`raw_content` 全文可复制 | 部分 |
| 48 | approval 卡字段 | 2910–2916 参数/理由/范围标签/来源 | 窗口级固定面板 kind/summary/detail(500)/scope（`permission_panel.rs:61-149`、`render.rs:193-194,231`） | 部分 |
| 49 | approval 三按钮 | 2917–2918 允许一次/本会话允许/拒绝 | `permission_panel.rs:105-144` 同三按钮 | 一致 |
| 50 | approval 倒计时与已裁定态 | 2912–2914 / 2918 | 消息流无 resolved 卡；超时由内核处理，界面不显示倒计时 | 缺失 |
| 51 | skill 三段激活卡 | 2920–2927 | 无 `skill` 类型解析/渲染 | 缺失 |
| 52 | spec 进度卡 | 2928–2934 | 无（仅有 `ind_import_status` 一行） | 缺失 |
| 53 | dispatch 扇出卡 | 2935–2937 | 无 | 缺失 |
| 54 | verify 合并核对卡 | 2938–2940 | 无 | 缺失 |
| 55 | summary 回合摘要卡 | 2941–2943 | 无 | 缺失 |
| 56 | system 系统卡 | 2944–2947 按 kind 显示不同图标 | `role=system` 纯文本气泡，标签「系统」 | 部分 |
| 57 | reasoning 折叠块 | 原型无 | `session_render.rs:58-64` 可折叠 + 单独「复制思考过程」 | 增强 |
| 58 | 消息复制 | 2890–2893 每条复制 + Ctrl+C | `session_render.rs:69-70` + `init_events.rs:120-156` 选区复制 | 增强 |
| 59 | 时间戳 | 2893 `clock(m.t)` | `MessageItem`（`types/session.rs:24-41`）无时间字段 | 缺失 |
| 60 | 富文本 | 2950–2952 code / 加粗 / 换行 | `whitespace_normal()` 纯文本；`safe_text` 主动剥离控制符（`helpers_parse.rs:211-236`） | 缺失 |
| 61 | 空态 | 2956–2957 logo + 就绪说明 | `session_render.rs:81` 一行文本 | 部分 |
| 62 | 自动滚动 + 选区提示 | 2964 / 5758–5766 | `session_messages.rs:55` 滚到底；`session_render.rs:107-110` 选区字数提示 | 一致 |

## 5. 右侧检查器（15 项）

| # | 功能点 | 原型依据 | 实现证据 | 判定 |
|---|---|---|---|---|
| 63 | 页签集合 | 2988–2990 装配/资产/改动/授权/能力 + 角标 | `inspector_render.rs:11-17` 概览/上下文/工具/证据/装配，无角标 | 不一致 |
| 64 | 标题 | 2980 可操作治理面板 | `inspector_render.rs:208-210` 「检查器」+ 小字「只读」 | 不一致 |
| 65 | 概览页字段 | —（原型无此页） | `inspector_render.rs:107-183` id/模型/工作目录尾段/消息数/状态 + 改绑/换项目 | 增强 |
| 66 | 上下文页 | — | `inspector_render.rs:48-87` 端点/模型/契约档位/思考强度/Token 估算 | 部分 |
| 67 | 工具页 | — | `inspector_render.rs:88-92` 工具消息数/总消息数 | 部分 |
| 68 | 证据页 | 2938–2939 证据应在消息流 claim/evidence/verdict | `inspector_render.rs:93-101` 固定「暂无证据数据」 | 不一致 |
| 69 | 装配页四层 | 2999–3005 四层 token 条 + 占比 | `context_tool_status.rs:36-93` 五行文本，标注「估算」，无条形图 | 部分 |
| 70 | 装配页升级按钮 | 2995–2998 在装配页 | 已移到头部（#31） | 部分 |
| 71 | 资产页 | 3010–3014 ARTIFACT/SCRATCH 分组 + 保留/归档 + 资产抽屉 | 检查器无此页；资产是一级视图 `View::Assets` | 缺失 |
| 72 | 改动页 | 3015–3020 改动卡 + diff 弹窗 + 确认 | 挪到主区「改动」页签（`contributed_views.rs:100-127`、`changes_logs.rs:157-159`） | 部分 |
| 73 | 授权页 | 3021–3023 记忆列表 + 撤销 + 分级说明 | 检查器无；撤销在设置页授权区（`settings_render.rs`） | 部分 |
| 74 | 能力页 | 3024–3035 Spec/插件/Skill/MCP + 撤销 | 检查器无；能力中心是一级视图 | 缺失 |
| 75 | 页签角标 | 2989 assets/unconf/grants/mountN | 无角标 | 缺失 |
| 76 | 检查器内「绑定 Spec」 | 3026 / 5568 | 无入口 | 缺失 |
| 77 | 插件插槽 | 原型无 | `inspector_render.rs:213-216` `render_contributed_views("inspector")` | 增强 |

## 6. 弹窗与浮层（14 项）

| # | 功能点 | 原型依据 | 实现证据 | 判定 |
|---|---|---|---|---|
| 78 | 新建会话弹窗 | 5110–5117 名称/项目下拉/行业包/装配预览/目录 radio/模型/预检 | `overlay_render.rs:166-242` 名称 + 项目只读 + 行业包只读 + 单目录输入 | 部分 |
| 79 | 改绑目录弹窗 | 5121–5124 | `rebind_dir.rs:102-180` + #21/#22 | 部分 |
| 80 | 结束会话确认弹窗 | 5242–5245 标题 + scratch 数 + artifact + 清单 + 取消/确认 | `end_session.rs:120-213` 同四项、`session/close` 提交；scratch 异步 `asset/list` | 一致 |
| 81 | 切换模型弹窗 | 2384 / 5168 | 无 `ModalKind`；底部 chip 循环 | 缺失 |
| 82 | 重命名弹窗 | 2385 / 5172 | 无 | 缺失 |
| 83 | Spec 选择器弹窗 | 2397 / 5413–5416 | 无 | 缺失 |
| 84 | 改动预览弹窗 | 2387 / 5146 行级 diff + 确认改动 | diff 是主区改动页内子视图（`changes_diff.rs:10-62`），非弹窗 | 缺失 |
| 85 | 治理设置弹窗 | 2386 / 5128–5134 三滑块 + 两开关 + 恢复默认 | 独立设置页 + 内核 schema 表单（`settings_render.rs:11-66`） | 部分 |
| 86 | 关于此原型 | 2401 / 5137–5142 | 无 | 缺失 |
| 87 | 资产清单弹窗 | 2389 / 5156 列表 + 恢复会话 | 无（结束弹窗只有 scratch 数，不生成清单视图） | 缺失 |
| 88 | 命令面板浮层 | 2398 / 5232 遮罩 + 居中 | `overlay_render.rs:63-101` 同结构 | 一致 |
| 89 | 内核状态浮层 | 2399 / 5177–5206 含「重新检查」 | `render.rs:93-116` 状态条入口 + `kernel_lifecycle.rs:58-175`；无「重新检查」 | 部分 |
| 90 | 内核停机全屏页 | 2400 | `render.rs:142-180` 仅停机后断连全屏；停机本身是浮层内二次确认 | 部分 |
| 91 | 顶部文档 tab | 2368 / 2484 正文 + 行号 + 侧栏 | `doc_view_state.rs:12-121` 有 tab 与纯文本正文，无行号/侧栏 | 部分 |

## 7. 命令面板（12 项）

| # | 功能点 | 原型依据 | 实现证据 | 判定 |
|---|---|---|---|---|
| 92 | 内置条目集合 | 5209–5231 | `palette.rs:70-126` 17 条（含编排/知识/行业/审计/导出审计/改绑项目目录等） | 部分 |
| 93 | 新建会话 | 5211 | `PaletteAction::NewSession` → 弹窗 | 一致 |
| 94 | 结束当前会话 | 5220 | `ui/app/palette.rs:22-30` → `EndSession` 弹窗 | 一致 |
| 95 | 视图跳转（收件箱/资产/归档/能力） | 5212–5216 | `PaletteAction::Open(View::*)` | 一致 |
| 96 | 治理设置 | 5219 弹窗 | 「设置」开一级页（`shell/rail.rs:74-79`） | 部分 |
| 97 | 关于 | 5221 | 无条目 | 缺失 |
| 98 | 检查全部模型 | 5215 | 「模型」跳模型页；是否触发探活未在面板层体现 | 部分 |
| 99 | Skills / Spec 直达 | 5217–5218 带 `capTab` | 只 `Open(View::Capabilities)`，无页签参数 | 部分 |
| 100 | 会话跳转 | 5229 每会话一条 | 无 sessionId 参数化条目，靠左列点击 | 缺失 |
| 101 | Skill / 插件命令执行 | 5223–5227 | 贡献命令动作是 `Hint("/slug")`，只写状态栏（`palette.rs:29-35`） | 缺失 |
| 102 | 键盘 ↑↓/Enter/Backspace | 5742–5744 | `init_events.rs:62-116` 全覆盖 | 一致 |
| 103 | 贡献命令来源 | 5223–5224 | `ui/app/palette.rs:115-139` 来自 `cap_contributions["commands"]`，来源标 Skill/插件 | 部分 |

## 8. 快捷键（9 项）

| # | 功能点 | 原型依据 | 实现证据 | 判定 |
|---|---|---|---|---|
| 104 | Ctrl/Cmd+K | 5724 | `init_events.rs:27-44` | 一致 |
| 105 | Ctrl/Cmd+N | 5725 | 无 `n` 键绑定；新建仅按钮 + 面板条目 | 缺失 |
| 106 | Esc 逐层关闭 | 5726–5734 斜杠 > 面板 > modal > 总览 > 抽屉 > 内核浮层 | `init_events.rs:45-55,83-84,213-219` 只覆盖 modal/palette/slash 三层 | 部分 |
| 107 | 斜杠 ↑↓ / Enter | 5736–5738 | `init_events.rs:177-220,233-244` ↑↓ 与 Enter 可用，但 Enter 只补全 `/slug ` | 部分 |
| 108 | 斜杠 Tab 确认 | 5739 | 无 Tab 分支 | 缺失 |
| 109 | 面板 ↑↓ / Enter | 5742–5744 | `init_events.rs:96-116` | 一致 |
| 110 | 重命名框 Enter | 5748 | 无重命名弹窗，自然无此绑定 | 缺失 |
| 111 | Ctrl/Cmd+C 选区复制 | 5750–5755 | `init_events.rs:120-156` + 选区字数提示 | 一致 |
| 112 | selectionchange 提示 | 5758–5766 | `session_render.rs:107-110` | 一致 |

## 9. 状态机与状态字段（18 项）

| # | 功能点 | 原型依据 | 实现证据 | 判定 |
|---|---|---|---|---|
| 113 | `S.view` | 2732 | `shell::View` | 一致 |
| 114 | `S.sessionId` | 2732 | `ApiaristView::selected` | 一致 |
| 115 | `S.sessFilter` | 2733 | `session_filter` | 一致 |
| 116 | `S.sessSearch` | 2733 | `search_state` | 一致 |
| 117 | `S.sessSort` | 2733 | 无 | 缺失 |
| 118 | `S.inspTab` | 2734 五值 | `inspector_tab` 五值但不同集合（概览/上下文/工具/证据/装配） | 不一致 |
| 119 | `S.inspOpen` | 2734 可切换 | 无开关，按 `viewport_w >= 1100` 自动显隐 | 缺失 |
| 120 | `S.authMode` | 2743 三档 | `auth_mode` + `session/auth_mode` | 一致 |
| 121 | `S.settings` | 2741 五个键 + 恢复默认 | `settings_values` 来自内核 schema，无原型五键/恢复默认 | 部分 |
| 122 | `S.slash` | 2739 | `slash_open/query/selected/candidates` | 部分 |
| 123 | `S.palIdx` / `S.palItems` | 2745 | `palette::PaletteState` | 一致 |
| 124 | `S.runs` | 2745 Map<id, token> | `busy` + `pending_send`，非按会话并发 | 部分 |
| 125 | `S.project` | 2744 | `active_project`（内核按项目返回会话） | 部分 |
| 126 | `session.state` 每会话独立 | 2586–2633 / 2850 | `phase_for` 只看 active，其他恒 Idle（见 §0） | 不一致 |
| 127 | `approval.status` / `change.confirmed` | 2912–2918 / 3018 | `permissions` 队列 + `change_dirs.state`（approved/rejected/pending），无原型 confirmed 布尔 | 部分 |
| 128 | `session.specId` | 2868 / 5394 | `ind_import_status` 一行文本，无会话级绑定状态 | 部分 |
| 129 | `session.packRev` | 2995 / 5508 | `industry_rev` + 升级端点，刷新条件不同（#31） | 部分 |
| 130 | `session.unread` | 4654 选中清 0 | 无 unread 字段 | 缺失 |

## 10. 结构偏移：实现有、原型无（5 项，不算缺口）

| # | 功能 | 证据 |
|---|---|---|
| 131 | 主区「消息 / 改动 / 日志」三页签 | `contributed_views.rs:100-127`、`session_render.rs:137` |
| 132 | 会话换项目弹窗（单例改挂） | `menu_render.rs:9-150`、`ModalKind::SessionProject` |
| 133 | 改绑项目目录弹窗 | `rebind_dir.rs:13-91`、`ModalKind::RebindProjectDir` |
| 134 | 窗口级授权面板（不随滚动消失） | `permission_panel.rs:1-6`、`render.rs:193-194,231` |
| 135 | 思考折叠块 + 单独复制 | `session_render.rs:58-64` |

---

## 11. 运行态验证限制（任务 #14 结论）

无法复现 `ui-gap-analysis-and-todo.md` §4.5 的走查：当前机器没有 `Xvfb` / `xdotool` /
`xwd` / `scrot`；`DISPLAY=:0` 是 Xwayland（1280×800，Wayland 会话），按既有实测结论
合成器里的 X 窗口收不到 XTEST 注入。`ydotool` 有二进制但 `/dev/uinput` 不存在；
Python `Xlib.ext.xtest` 可用但只能打 Xwayland，同样不可靠。

更稳的替代是 GPUI 无头测试（`shell/ui_tests.rs:39-68` 的 `#[gpui::test]` +
`debug_bounds` + `simulate_click`），但要覆盖弹窗/确认调用链还缺两处最小入口：
① `EventClient` 只能在内核运行时 `spawn()`，无测试用构造器，无法离线构造 `ApiaristView`；
② 目标元素只有 `.id()` 没有 `.debug_selector()`，`debug_bounds` 找不到。
本轮不改这些入口，因此**运行态与无头点击均未执行**，结论以静态源码 + 单测为准。

---

## 12. 修复优先级建议（基于本轮细项）

**P0（语义错误 / 数据安全）**
- #5/#6/#126：把每会话状态落到视图数据（内核 `status` + 本地权限/运行标记），
  `phase_for` 不再只看 active，避免分组、徽标、筛选三处同时错。
- #22 已修；保持内核为准、视图只做预校验，不要反向放宽。

**P1（高频感知落差）**
- #18/#23/#24/#81/#82/#83：重命名、切换模型、Spec 绑定三个弹窗 + 头部 pill，
  其中重命名内核端点 `_apiarist/session/rename` 与 CLI 已就绪，只差 GUI 接线。
- #63/#64/#68/#71/#74：检查器换成原型五页签，至少先补资产页与能力页，证据页不再空转。
- #45–#56：恢复结构化消息卡（plan/tool/approval/skill/spec/dispatch/verify/summary），
  工具卡可展开 diff，授权卡回消息流并补理由/范围/倒计时。
- #26/#28：未确认改动与临时资产 pill 做成可点，分别跳检查器改动/资产页。

**P2（完整性与细节）**
- #1/#7/#8/#11/#12/#15/#16 会话列细节；#33–#42 composer 细节；
  #78/#84–#91 弹窗与浮层细节；#92–#112 命令面板/快捷键；#113–#130 状态字段。
- #14 运行态验证入口：补 `EventClient::mock()` 与关键元素 `debug_selector()`，
  以后每轮对照都能自动化点一遍，而不是只读代码。

> **二次核实（§16）后本节的完成度**：P0 的 #5/#6 已修，#126 降级为「部分」（头部状态点与 rail 徽标未同源）；
> P1 的 #18/#23/#81/#82 与 #63/#64/#66–#69/#71–#75 已落地，#24/#83 仍缺；
> #45–#56 只落地渲染骨架，数据链路未接通（根因 A / B），#26/#28 仍未做。
> 另新增 #136（改绑入口丢失）、#137（rail 徽标未按会话归类）、#138（SessionProject 死代码）。

---

## 13. 修复记录：P0 每会话独立阶段（#5 / #6 / #126，2026-12-04）

按 `session-tab-gap-checklist.md` 的 P0 项完成第一轮修复：

- 新增 `ui/app/session_phase.rs`：`phase_for_session()` 为纯函数，按 sessionId 查
  `run_sessions` 与待裁定授权；授权优先于运行，二者都不属于「当前选中项」特权。
  `ApiaristView::phase_for()` 与 `selected_running()` 共用这一口径，分组、徽标、筛选
  不再各算各的。**⚠️ 二次核实更正（§16.1）：头部状态点并未纳入这一口径**，仍用
  `status_color(&status, self.selected_running())`；rail「待确认」徽标也仍只看当前会话。
- `PermissionItem` 增加 `session_id`（内核 `permission/request` 与 `permission/requests`
  均已带 `sessionId`）；`ui/app/init_task.rs` 只把属于当前会话的
  `session/update` / `tool/update` 增量接进消息流，避免切走后串台。
- `ApiaristView` 增加 `run_sessions: HashSet<String>`：发送时登记、RPC 收尾/断连/结束会话时清除。
  `busy` 降级为「当前选中会话是否运行」的渲染镜像，`do_send` 只拦本会话的运行，
  其它会话仍可发送，符合原型多会话并行状态。
- 测试新增 5 项（每会话阶段判定、跨会话授权隔离、并行阶段），view 单测 46→51，
  总基线 215→220；fmt / clippy -D warnings / test / 行数 / 生产 panic 扫描五条全绿。
- 限制：切走后旧会话的流式文本预览不再累积（避免串台），回到该会话后从内核重新加载
  完整消息；阶段标记仍正确显示「进行中/待确认」。运行态点击验证仍受 §11 环境限制。

## 14. 修复记录：重命名与切换模型（#18 / #82 / #23 / #81，2026-12-04）

- 新增 `ui/app/session_rename.rs`：`rename_input_error()` 纯函数拒空白名；
  `open_rename_modal()` 预填当前标题；`submit_rename_session()` 走内核已有的
  `_apiarist/session/rename`，成功后同步本地会话名并刷新快照。头部标题旁加铅笔入口
  （`chat-rename`）。
- 新增 `ui/app/model_switch.rs`：`model_choices()` 把端点清单投影成模型行，带在线点、
  provider、当前标记；`open_switch_model_modal()` 先补拉端点并对未探活端点发起检查；
  `submit_model_switch()` 走 `set_config_option(sessionId, providerRef/model)`，只影响
  后续回合。头部模型文本改为可点 pill（`chat-model-pill`），底栏 chip 循环保留兼容。
- `ModalKind` 增加 `RenameSession` / `SwitchModel`，接入统一遮罩层；Esc / 点遮罩关闭有效。
- 测试新增 5 项（空白名拒绝/合法名接受、模型行铺平/在线态/空清单），view 单测 51→56，
  总基线 220→225；五条门禁全绿。
- 未做：命令面板重命名/切模型条目（r3 未列为原型可比点）、Spec 弹窗与检查器页签。

## 15. 修复记录：检查器五页签与结构化消息卡（2026-12-04）

### 检查器（#63 / #64 / #66–#69 / #71–#75）

- 页签集合改为原型的「装配 / 资产 / 改动 / 授权 / 能力」，标题去掉「只读」，
  改为「会话治理」（`inspector_render.rs`）。页签角标显示资产数、待审阅目录数、
  授权记忆数与挂载能力数。
- 原「概览 / 上下文 / 工具」三页信息并入装配页，四层上下文改成 token 条形图
  （`inspector_assembly_page.rs`）；固定空转的「证据」页移除，证据改由消息流
  verify 卡承载。
- 新增四个可操作页：资产（成果/临时分组、保留、归档、打开）、改动（目录聚合、
  diff 预览、确认、驳回）、授权（列记忆、逐条撤销）、能力（Spec/插件/Skill/MCP，
  可撤销 MCP 授权）。分别落在 `inspector_assets_page.rs`、`inspector_changes_page.rs`、
  `inspector_grants_page.rs`、`inspector_caps_page.rs`；取数与纯投影集中在
  `inspector_data.rs`，按页签懒加载、换会话即清空。
- 未做：装配页升级按钮仍在头部（#70）；检查器内的 Spec 选择器只提供跳转知识页
  入口（#76），弹窗式绑定属后续 #83。

### 结构化消息卡（#44–#56 / #59）

- 新增 `message_cards.rs`（CardKind 判定与 JSON/文本投影）、`message_card_render.rs`
  （外壳与时钟）、`message_card_simple.rs`（user/assistant/plan/tool/approval）、
  `message_card_special.rs`（skill/spec/dispatch/verify/summary/system）、
  `message_card_widgets.rs`（共用小部件）。原「角色标签 + 纯文本气泡」替换完成。
- plan 支持 JSON `items` 与 `- [x]` / `1.` 文本行；tool 可展开 ARGS / DIFF / RESULT
  且给完整 pretty JSON；approval 显示理由、范围、等待/已裁定态与三个裁定按钮；
  skill/spec/dispatch/verify/summary/system 均有专用字段投影。
- `MessageItem` 增加 `created_at` / `payload` / `tool_open`，消息卡页脚统一显示
  `HH:MM:SS`（#59）。工具卡展开态挂在消息项上，避免额外全局状态。
- 未做：assistant 头像（#44）、approval 倒计时（#50）、富文本 code/加粗（#60）、
  空态建议按钮（#61）；这些仍留在清单中。
- **⚠️ 二次核实更正（§16.2）**：上面「均有专用字段投影」「完整 pretty JSON」只对**渲染骨架**成立，
  数据链路未接通——`helpers_parse.rs` 的 payload 门控按 `role` 判断，而内核写的是
  `role="assistant"` + `kind=…`，因此 plan / approval / skill / spec / dispatch / verify / summary
  的 `payload` 恒为 `None`（approval 的三个裁定按钮因此永不渲染）；工具元数据 `tool_json` 视图未读，
  实时 `tool/update` 消息也无 payload。清单已把 #45 / #46 / #47 / #51 / #52 / #53 / #55 / #59
  从「已修复」降级为「部分」。

### 验证与基线

- 五条门禁全绿；测试 225→232（view 单测 56→63，新增 7 项：资产分组、能力计数、
  授权标签、Spec 绑定判定、条宽、CardKind 判定、计划解析与时间格式）。
- 本轮仍未做运行态点击验证，原因同 §11（无 Xvfb/xdotool、Xwayland 不接受 XTEST）。

---

## 16. 二次核实记录（2026-12-04，对当前工作区代码逐项复核）

复核范围：`crates/apiarist-view/src/**` 与 `crates/apiarist-core/src/**` 当前工作区（含未提交改动）。
结论已同步回 `session-tab-gap-checklist.md`（98 项 → 101 项；已修复 27 → 19；剩余 82）。

### 16.1 §13 表述更正：头部状态点并未同源

§13 原写「分组、徽标、筛选、头部状态点不再各算各的」，与代码不符：

- 会话列分组 / 徽标 / 筛选确实同源：`visible_session_groups(..., |s| self.phase_for(s))`
  与 `phase_for_session()`（`helpers_view.rs:42-65`、`session_phase.rs:23-35`）。
- 头部状态点仍走另一套口径：`status_color(&status, self.selected_running())`
  （`session_render.rs:116`、`helpers_view.rs:129-135`），取内核 status 字符串，与阶段不同源
  （清单 #19 仍成立）。
- rail「待确认」徽标 `needs_input_count()` 仍是 `selected.is_some() && !permissions.is_empty()`，
  只返回 0 / 1（`context_tool_status.rs:11-17`），非当前会话的待裁定授权不计数（清单 #137）。

每会话独立阶段的主体结论仍成立：`run_sessions`、`PermissionItem.session_id` 已落地，
内核 `permission/request`（`permission/ask.rs:61-72`）与 `permission/requests`
（`state/permissions_grants_requests.rs:165-177`）均带 `sessionId`。

### 16.2 §15 表述更正：结构化消息卡只落地了渲染骨架

§15 原写「skill/spec/dispatch/verify/summary/system 均有专用字段投影」，对渲染骨架成立，
但数据链路未接通，两个根因：

- **根因 A（payload 门控错位）**：`helpers_parse.rs:198-215` 的 payload 门控按 `role` 白名单判断，
  而内核落库形态是 `role="assistant"` + `kind="plan|spec|dispatch|verify|approval|summary|system"`
  （`endpoint/prompt_round.rs:176-188`、`state/types_inputs.rs:175`）。因此这些卡的 `payload`
  恒为 `None`：plan 的 JSON `items` 永不生效、approval 的 `requestId` 为空导致三个裁定按钮永不渲染、
  skill 的 `stage` 恒 0、spec 进度恒 0%、dispatch 的 scope / join 恒空、summary 的 stats 恒空。
  另：内核 `kind` 枚举里没有 `skill`，`kind="plan|spec|dispatch|verify|approval"` 目前也无生产者，
  唯一真正可用的是 `kind="system"`（走 `plain_text`，不依赖 payload）。
- **根因 B（工具元数据未读）**：内核把工具元数据写在 `tool_json`
  （`endpoint/tools.rs:19-31`、`state/types_records.rs:212-214`），视图 `parse_messages` 完全不读该字段；
  实时 `tool/update` 路径更是直接构造纯文本 tool 消息（`payload: None`、`created_at` 空串，
  `context_tool_status.rs:151-162`）。结果：工具名退回标签「工具」、状态硬编码 `done`、
  展开 ARGS 显示的是截断正文而非 pretty JSON、DIFF 永不出现、无 MCP / 插件来源标签。
- **#59 时钟**只对落库消息生效，实时工具消息与乐观消息 `created_at` 为空串 → 无时钟。

### 16.3 断言已过期（需更正）

| # | 原报告表述 | 代码事实 |
|---|---|---|
| #118 | `inspector_tab` 五值但不同集合 | `INSPECTOR_TABS` 已是 `assembly/assets/changes/grants/caps`（`inspector_data.rs:13-19`），与原型一致 |
| #20 | 改绑藏在检查器「概览」 | 概览页已随五页签重写删除，改绑入口现仅剩命令面板 |
| #110 | 无重命名弹窗，自然无此绑定 | 弹窗与头部入口已存在，缺的是弹窗内 Enter 提交（`init_events.rs:229-267` 只订阅输入框与搜索框） |
| #124 | `busy` + `pending_send`，非按会话并发 | 已有 `run_sessions` 按 sessionId 登记运行态，`busy` 已降级为渲染镜像；流式仍只接当前会话 |

### 16.4 核实新增（清单未收录）

- **#136 改绑会话目录的界面入口丢失**：检查器重写后原概览页的改绑 / 换项目入口一并删除，
  会话工作目录改绑现仅剩命令面板「改绑工作目录」（`palette.rs:116-125` → `rebind_dir.rs:16-20`）。
- **#137 rail「待确认」徽标未按会话归类**：见 §16.1。
- **#138 `ModalKind::SessionProject` 无打开入口（死代码）**：渲染分支仍在
  （`menu_render.rs:10`、`overlay_render.rs:155`），但全仓 `modal = Some(...)` 无一处设置该值；
  §10 #132 曾把它列为「实现有、原型无」，现已不可达。

### 16.5 表述收紧（已实现但口径需说明）

- #71 资产页「打开」是跳一级资产视图并选中（`inspector_assets_page.rs:42-48`），非会话内抽屉。
- #72 改动页「diff 预览」是跳主区「改动」页签并选中该目录**首条**改动
  （`inspector_changes_page.rs:11-27`），非页内 diff、非目录级完整 diff。

### 16.6 待裁定：跨会话 pending 授权是否按会话过滤（含验证方案）

**问题**：窗口级授权面板全量渲染 `self.permissions`（`render.rs:194` → `permission_panel.rs:65-152`），
而 `self.permissions` 的三个来源都不按会话过滤——与 §10 #134「窗口级面板」设计一致，
但卡片上没有任何会话标识，用户无法判断授权属于哪个会话。是否要按会话过滤尚未裁定。

#### 16.6.1 已核实的链路事实（静态，2026-12-04）

| # | 事实 | 证据 |
|---|---|---|
| F1 | `permission/request` 通知**不按会话过滤**，任何会话的请求都 upsert 进 `self.permissions` | `init_task.rs:92-97` |
| F2 | 面板全量渲染；卡片只渲染 `kind / summary / detail / scope`，**无 sessionId / 会话名** | `permission_panel.rs:65-152`（卡片字段 88-107） |
| F3 | `permission/requests` RPC **只接受 `state`**，无 sessionId 参数；SQL 也无会话条件 | `endpoint/dispatch/permission.rs:75-78`、`state/permissions_grants_requests.rs:155-180` |
| F4 | `load_persisted_state` **只 upsert 不清空**；调用点为首次连接与 Reconnected | `doc_view_state.rs:173-204`（循环 189-198）、`knowledge_spec.rs:17-24`、`init_task.rs:28-39` |
| F5 | 内核启动把遗留 pending 全部标 `timeout`；注释称「返回 id 供内核推 `permission/resolved`」，但 `with_store` **只写审计事件，没有推通知**（无 `out_tx`） | `permission/grants.rs:37-64`、`state/permissions_grants_requests.rs:228-246` |
| F6 | 内核 300s 超时 / 取消**会**推 `permission/resolved`，视图据此清卡片 | `permission/ask.rs:76-107`、`init_task.rs:98-106` |
| F7 | `permission/reply` 只按 requestId 从**内存** pending map 移除，未知 id 直接报错 | `permission/ask.rs:150-165`、`endpoint/dispatch/permission.rs:18-34` |
| F8 | 视图**只在 Ok 时** drop 卡片，Err 只写 status → 失败卡片残留 | `settings.rs:89-109` |
| F9 | 事件重放不清理卡片：`apply_recovery_areas` 的 `"permissions"` 只 `refresh_audit` | `doc_view_state.rs:229` |
| F10 | rail「待确认」徽标只看当前会话，与面板全量口径不一致 | `context_tool_status.rs:11-17`（清单 #137） |
| F11 | `phase_for_session` 按 `session_id` 归类，跨会话 pending 会让对应会话显示「待确认」 | `session_phase.rs:23-35` |

#### 16.6.2 三个可达场景

- **S1 内核重启**：DB 里 pending 全部被标 timeout（F5），`permission/requests{pending}` 返回空 →
  不会新增跨会话卡片；但**视图内存里若仍持有旧卡片**（视图未重启、内核被外部重启），
  会落到 R1。
- **S2 视图重连 / 视图重启而内核存活**（手动 `apiarist serve` 的外部内核被复用）：
  `permission/requests{pending}` 返回**所有会话**的 pending（F3）→ 面板出现非当前会话卡片（R2）；
  这些请求在内核内存 pending map 里仍在，`permission/reply` 可以成功。
- **S3 单视图内多会话并行**（#126 修复后允许并发发送）：其它会话的 `permission/request`
  通知直接进面板（F1），**无需重启即触发** R2。

#### 16.6.3 已识别的风险点

- **R1 僵尸卡片**（与过滤问题独立，建议单独登记为清单 #139）：reply 失败不清卡（F8）
  + `load_persisted_state` 只 upsert（F4）+ `expire_pending_requests` 不推 `permission/resolved`（F5）
  + 事件重放不清理（F9）→ 卡片永久残留，用户点不动。
- **R2 跨会话卡片无会话标识**：用户无法判断授权对象；「本会话允许」的落库目标是
  请求自身的 `session_id`（`ask.rs:119-146`），与用户当前选中的会话可能不同，语义易误读。
- **R3 服务端无会话过滤**：若裁定过滤，需内核加 `sessionId` 参数或视图侧过滤
  （`PermissionItem.session_id` 已具备，视图侧过滤即可闭环）。
- **R4 口径不一致**：面板全量 vs rail 徽标只看当前会话（F10）vs `phase_for` 按会话（F11）。

#### 16.6.4 验证方案

**L1 静态断言（把 F1–F11 固化成单测，成本最低，优先做）**

- core：新增测试断言 `list_permission_requests` 无会话过滤（插入两个会话的 pending → 返回 2 条）；
  若裁定加 `sessionId` 参数，则改为断言过滤生效。
- core：确认 `expire_pending_requests` 的「返回 ids + state 变 timeout」已有覆盖
  （`state/test_permissions.rs:206` 附近），补一条「`with_store` 不推 `permission/resolved`」
  的现状说明（无法直接单测，改为代码审查断言 + 修正 F5 的注释与实现不一致）。
- view：把 `load_persisted_state` 的合并策略抽成纯函数（如 `merge_permissions(list, incoming)`），
  单测「只 upsert 不清空」的现状；裁定后改为断言期望语义。

**L2 view 纯函数单测（建议先做这层）**

- 抽面板投影纯函数（如 `permission_rows(items, selected)`），单测覆盖：
  跨会话条目保留 / 过滤、`session_id` 为空串的兼容处理（`from_params` 缺字段落空串，
  `permission_panel.rs:212-214`）、会话标识文案的生成。
- 若采用「卡片补会话标识」方案：单测断言每张卡都带会话名或短 id。

**L3 无头 GPUI 测试（已核实：可行，限制比 §11 描述窄）**

- 本仓已有可用的无头 harness 模式：`shell/ui_tests.rs` 用 `#[gpui::test]` + `TestAppContext` +
  `add_window_view` 渲染组件，再用 `debug_bounds(selector)` / `simulate_click` 断言
  （`rail_click_switches_view_and_placeholder_matches` 等 4 个用例已验证可跑）。
- 真正的限制只有两点：① `permission_panel::render(view: &ApiaristView, items)` 依赖完整 `ApiaristView`
  （需要内核连接），无法直接塞进 harness；② 三个按钮只有 `.id()`，缺 `.debug_selector()`
  （`rail.rs:129` / `titlebar.rs:47` 已有 `.debug_selector()` 先例）。
- 本轮已把可纯函数化的部分抽出并覆盖：`card_text()`（卡片文案投影）与 `merge_permissions()`
  （重连合并策略）落在 `permission_state.rs`，5 个单测覆盖 F2 / F4 / R1 / R2 的现状断言。
- 若要覆盖点击链，最小入口：给 `perm-once-{rid}` / `perm-session-{rid}` / `perm-deny-{rid}`
  补 `.debug_selector()`，并把 `render` 的入参从 `&ApiaristView` 换成「items + 回复回调」。

**L4 运行态验证（脚本化；参考 `scripts/verify-view-kernel-lifecycle.mjs` 的最小 JSON-RPC 模式）**

1. 隔离环境：`export APIARIST_DATA_DIR=$(mktemp -d)`；`cargo build -p apiarist-cli`；
   `./target/debug/apiarist serve &`，轮询 `$APIARIST_DATA_DIR/endpoint.json` 就绪。
2. 造两个会话：`apiarist session new --dir <A>`、`apiarist session new --dir <B>`，记下 id。
3. 造 pending（两种方式，建议先 b 再 a）：
   - **b 确定性造数（推荐）**：直接向 `permission_requests` 写两行 `state='pending'`、
     不同 `session_id` 的记录，模拟 S2；随后重启内核模拟 S1。
   - **a 真实链路**：把两个会话 `auth_mode` 设为 `confirm`，用 WS 脚本发 `session/prompt`
     触发工具且**不回复**，让请求挂住（内核 300s 超时）；注意 `apiarist chat` 会在终端自行回复，
     不适合用来留挂起请求。
4. 验证 S2：保持内核存活，重启视图或用 WS 脚本调 `permission/requests {"state":"pending"}`
   → 断言返回 2 条且 `sessionId` 不同；断言面板出现 2 张卡且**卡上无会话标识**（R2）。
5. 验证 R1 僵尸卡片：视图持有卡片时重启内核（`kernel/shutdown` 后重新 `apiarist serve`）
   → 断言 `permission/requests{pending}` 返回空、但视图卡片仍在 → 点「允许一次」
   → 断言 `permission/reply` 返回 Err「权限请求不存在或已结束」、卡片不消失、status 显示失败。
6. 验证 S3：单视图内两个会话并行触发授权 → 断言面板出现非当前会话卡片，
   并核对该会话在会话列显示「待确认」（F11）、rail 徽标是否漏计（F10 / #137）。
7. 验证正常清理路径没被改坏：等待 300s 超时或用 `session/cancel` 取消
   → 断言内核推 `permission/resolved`、视图卡片消失（F6）。

**L5 判定标准（决策树）**

- 若 L4 步骤 5 复现僵尸卡片 → **必修且与过滤裁定无关**：`load_persisted_state` 改为
  「以内核为准重建」（先 clear 再 upsert），并让 `Broker::with_store` 对 expire 的 ids
  推 `permission/resolved`（或视图重连时按 requestId 差集清理）。
- 过滤 vs 标签：
  - 若跨会话 pending **必须让用户看到**（否则该会话卡在待确认、无人可裁定）→ **不按会话过滤**，
    改为卡片补会话标识（会话名 / 短 id）+ 点击可跳到该会话。
  - 若判定「面板只服务当前会话」→ 视图侧按 `session_id == selected` 过滤，
    **同时**必须把非当前会话的 pending 计数暴露到会话列徽标（#5 / #6 已按会话归类）
    与 rail 徽标（#137 需修），否则会出现「会话显示待确认但面板无卡片」的死锁。
  - 服务端 `permission/requests` 是否加 `sessionId` 属可选优化（视图侧过滤已能闭环），
    要加则需同步 CLI 与文档。

#### 16.6.5 回归面

- `phase_for_session` 依赖**全量** permissions（`session_phase.rs:28`）：若视图侧按会话过滤
  `self.permissions`，分组 / 徽标会失真 —— 必须「全量用于判定、过滤后用于渲染」，两者分离。
- `drop_permission` / `permission/resolved` 按 requestId（`permission_panel.rs:60-62`），与过滤无关。
- CLI 侧 `apiarist chat` 的终端授权路径不受视图过滤影响；内核若加 `sessionId` 参数需同步 CLI。
- 测试基线：core 161 + 集成 6 + view 63 + doctest 2 = 232（见 `AGENTS.md`），新增测试需同步更新。

#### 16.6.6 验证结果（2026-12-04 已执行）

**L1 / L2（已落地为代码与单测，五条门禁全绿）**

- core 新增 2 个单测：`pending_requests_are_listed_across_sessions`
  （`state/test_permissions.rs`，断言 F3 跨会话并列 + 一并过期）、
  `restart_expires_pending_of_all_sessions`（`permission/tests.rs`，断言 F5 跨会话遗留 pending 全部 timeout，
  并注明「不推 resolved」无法单测、属代码审查断言）。
- view 新增 `permission_state.rs`（`card_text` / `merge_permissions` 两个纯函数 + 5 个单测）：
  断言卡片文案**不含会话标识**（F2 / R2）、合并**只 upsert 不清空**（F4 / R1）、跨会话条目一律保留。
- `permission_panel.rs` 渲染改为调用 `card_text()`（纯搬移，行为不变）；`doc_view_state.rs`
  的重连合并改为调用 `merge_permissions()`（行为不变）。
- 基线变化：core 161 → 163、view 63 → 68，合计 232 → **239**；`cargo fmt --check`、
  `clippy --all-targets -D warnings`、`check_rs_lines.sh`、`unwrap_scan.py --gate` 全部通过。

**L3（已核实）**：无头 harness 模式在本仓可行（`shell/ui_tests.rs` 已有 4 个用例），
限制仅在 `render` 依赖 `&ApiaristView` 与按钮缺 `.debug_selector()`；可纯函数化部分已由 L2 覆盖。

**L4（已执行，两轮脚本全部通过）**

第一轮（造数 + RPC，13/13 PASS）：

| 断言 | 结果 |
|---|---|
| S1 内核重启后 `permission/requests{pending}` 为空 | 通过（0 条） |
| S1 两条遗留 pending 均转 `timeout`、`decision` 为空、`resolved_at` 有值 | 通过 |
| S1 对已过期 id 回复被拒 | 通过（`权限请求不存在或已结束: r-s1`） |
| S1 审计留痕 `permission.request.timeout` | 通过 |
| S2 跨会话 pending 一并返回、sessionId 分属两个会话 | 通过 |
| F3 传入 `sessionId` 参数被忽略（仍返回全部） | 通过 |
| R1 对不在内存 pending map 的 id 回复失败 | 通过（`权限请求不存在或已结束: r-live-1`） |
| R1 回复失败后 DB 仍为 `pending` | 通过（僵尸卡片前提成立） |

第二轮（真实模型链路，9/9 PASS）：两个会话均设 `auth_mode=confirm` 后并发 `session/prompt`，
`permission/request` 通知带 `sessionId`（F1）；两个会话的 pending 同时可见（S3）；
对内存命中的 id 回复 `allow_once` 成功并落 `resolved + allow_once`（与 R1 形成对照）；
`session/cancel` 后内核推 `permission/resolved`（`reason=cancelled`）、DB 转 `cancelled`（F6）。

**L5 结论**

- **R1 僵尸卡片：已复现，必须修**（与过滤裁定无关）。触发条件是视图持有卡片期间内核重启或请求被 expire：
  reply 报「权限请求不存在或已结束」→ 视图只在 Ok 时清卡（F8）→ 卡片永久残留；
  重连时 `merge_permissions` 又不清空（F4），事件重放也不清理（F9）。
  建议：`load_persisted_state` 改为「以内核为准重建」（先 clear 再 upsert），或重连时按 requestId 差集清理；
  同时让 `Broker::with_store` 对 expire 的 ids 推 `permission/resolved`（当前只写审计，与注释不符）。
  已登记为清单 **#139**。
- **过滤 vs 标签：建议不按会话过滤，改为卡片补会话标识 + 点击跳转**。实测跨会话 pending 真实存在（S3），
  且 `permission/reply` 只需 `requestId`、授权落库按请求自身 `session_id`；若按会话过滤，
  必须同时把非当前会话的 pending 计数暴露到会话列徽标与 rail 徽标（#137 需修），
  否则会出现「会话显示待确认但面板无卡片」的死锁。
- **服务端 `sessionId` 参数**：可选优化（实测当前传入被忽略），视图侧过滤或标签已能闭环；
  若加需同步 CLI 与文档。
- 回归面结论：`phase_for_session` 依赖全量 `self.permissions`，若将来改为按会话过滤，
  必须保持「全量判定、过滤渲染」分离，否则分组 / 徽标失真。

### 16.7 验证限制

本轮仍为静态源码核对 + 单测证据，未做运行态点击，原因同 §11。
