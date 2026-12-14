# 界面差距分析 与 本地模型执行卡（r2）

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 基线提交：`6f28d81`（rail 图标 + 标题栏拖动修复）
> 输入：`docs/design/apiarist-ui-prototype.html`、`docs/requirements/apiarist-requirements.md`、`crates/apiarist-view`、`crates/apiarist-core`
> 行号以 `6f28d81` 为准；**每张卡都要求执行者自己 `grep` 复核锚点**，不要相信本文行号。

## 修订说明（r1 → r2）

r2 是按「交给本地模型单卡执行」重写的版本，改了四处：

1. **新增 §5「执行规范」**：输出预算（≤20k，含思考）、6 步固定流程、严格输出格式、`[BLOCKED]` 停手条件、通用禁令、一份可直接粘贴的完整提示词示例。
2. **卡片全部重写为 8 字段**（目标 / 前置阅读 / 锚点 / 编辑块 / 必须出现 / 验收 / 禁做 / 预算），并明确「先读后写」——因为执行者能读代码，**不预塞函数全文**，只给行区间 + 逐字锚点，逼它自己看。
3. **按 1–4 编辑块重新切分**：r1 里 EA6（8 处文案跨 2 文件）、EB5（一次改三页）必然失败，已拆成 A6/A7/A8 与 B5/B6/B7。
4. **删掉 2 张已被证伪的卡**（见 §3.2）：资产详情的「删除条件 + 引用信号」其实**早就实现了**，r1 让模型去写只会得到重复代码。

---

## 0. 结论

**差距不是「少画了按钮」，而是三件事。**

1. **缺「项目上下文」这一层。** 项目现在是「查询参数」不是「上下文」：标题栏胶囊不可点，会话页与标题栏都没有切换入口，新建会话 `session/new` 传空对象（`main.rs:4334`），工作目录只能靠手打 `/workspace`。内核**早就支持**（`session/new{projectId,workingDir}`、`_apiarist/session/project`、`_apiarist/session/workspace`），全是接线活。
2. **领域数据没有项目私有边界。** 40 张表全在一个全局 `apiarist.db`（schema v18；界面浮层里写的 `state.db` 是错的，见 B11），`projects.root_dir` 目前只用来校验资产路径（`assets.rs:122-133`）。行业包、知识、编排、资产索引、审计、收件箱、归档都还是「全局表 + project_id 列」；`trash/`、`workspaces/` 还在全局数据目录下。更危险的是 `delete_project` **不级联**（`state.rs:2910-2919` 只删 `projects` 一行），删项目会留下孤儿会话/需求/资产行。
3. **11 个视图都有真实现，但有 10 处「假接线 / 死代码 / 口径不一致」**（§3 的 B1–B12，其中 10 项纯视图层、2 项要动内核），比缺功能更伤信任：参数坞永远「未选中 scope」、命令面板挤在窗口底部而不是浮层、收件箱列表不带 projectId、批量删除绕过审批、行业名被编造成「基础包 core-base」……

优先级：**先修假接线（批次 A，10 张轻卡），再补项目上下文（批次 B/C），最后动 `.apiarist` 目录（批次 D）。** 假接线是「点了没反应」的直接来源，改起来只改几行；`.apiarist` 是架构变更，需要设计而不是堆卡片。

---

## 1. 原型事实（核对后的口径）

### 1.1 导航

原型 `RAIL_SECTIONS`（`apiarist-ui-prototype.html:2816`）只有 **9 个 rail 入口 + 底部设置**，**资产库不在 rail 里**：

| 分组 | 入口 | 徽标 |
|---|---|---|
| 工作 | 会话 `chat`、行业 `lineage`、知识 `knowledge`、编排 `orch` | 会话：待确认数（琥珀）；编排：非终态数（琥珀） |
| 治理 | 收件箱 `inbox`、归档 `archive`、审计 `audit` | 收件箱：待决策数 |
| 能力 | 能力 `capabilities`、模型 `models` | — |
| 底部 | 设置 `settings` + 内核脉冲点 | — |

资产库（原型叫「项目」，`view-assets`）只能从**项目胶囊 / 项目作用域条 / 行业页项目卡**进入。现状我们的 rail 是 11 项（多「资产」，且把「设置」做成整页）。这不算错，但要知道原型的选择。

### 1.2 关键弹窗

| 弹窗 | 字段 | 原型出处 |
|---|---|---|
| 切换项目 | 按行业分组；每卡「项目名 + 当前 + 行业·版本 + 说明 + N 会话·N 资产·N 需求 + 目录」；底部「当前项目 / 关闭 / 打开项目工作区」 | `4265-4278` |
| 新建项目实例 | 名称 / 工作目录（绝对路径、全局唯一）/ 说明 / 继承行业包（只读） | `4300-4309` |
| 新建会话 | 名称 / 项目（只列当前行业）/ 行业包（继承，只读）/ **装配预览** / 工作目录（自动分配 or 绑定已有）/ 模型 | `5108-5116` |
| 改绑工作目录 | 当前目录 / 新目录（绝对路径，不得互相包含、不得绑内核数据目录）/ 说明「授权记忆不迁移」 | `5120-5127` |

**原型没有「项目目录改绑」**——项目目录创建后固定；能改绑的只有会话的工作目录。

### 1.3 三个「原型里有、很容易漏」的交互

- `Ctrl+K` 命令面板是**居中浮层 + 遮罩**，不是底部条。
- 资产库是**三栏**：`assetTree` + 列表 + 详情，列表有**类型 chips / 状态 / 排序**四个筛选维度。
- 资产详情必须回答四问：内容目的 / 来源与归属 / **什么时候可以删除** / 修改了什么 + **被谁用过**。

---

## 2. 现状盘点（每视图一句话）

| 视图 | 现状 | 结论 |
|---|---|---|
| 会话 | 三栏 + 检查器五页签 + 改动/日志页签 + 文档 tab，`render_sessions` 947 行 | 骨架齐，缺「新建会话弹窗」「改绑目录」「重命名」；`tabs` 字段从未渲染 |
| 行业 | 5 页签，`render_industry` 1373 行 | 基本对齐；缺新建包（只能贴 JSON） |
| 知识 | 概览 + Spec 三栏 + 未决，`render_knowledge` 1032 行 | 齐；Spec 页签内没有项目切换 |
| 编排 | 状态条 + Scope/Task + 事件 + 定时 + 参数坞 + 混沌，`render_orchestration` 886 行 | **参数坞不可达（bug）**；无 Worker 抽屉 |
| 资产 | 目录树 + 筛选 + 客户端分页 + 列表 + 详情 + 批量，`render_assets` 820 行 | **无搜索、无排序、无类型 chips**；批量删除绕过审批 |
| 收件箱 | 类型筛选 + 单条裁定 + 批量批准，307 行 | 列表不带 projectId，与徽标口径不一致 |
| 归档 | 从内存会话过滤 `archived/ended`，78 行 | 不查内核、无项目维度、无容量卡 |
| 审计 | 8 类动作筛选 + 导出 + 链校验，203 行 | 固定 300 条、无 projectId、无搜索 |
| 能力 | 筛选 + 启停 + 详情 + 装配贡献，432 行 | 无安装/卸载；MCP 未接入账本 |
| 模型 | 端点列表 + 单条探活 + 刷新，167 行 | 无新增/删除端点、无设默认；进页面不自动刷新 |
| 设置 | 授权清单 + schema 表单（bool/int ±），275 行 | 只支持 bool/int；无项目级设置 |

规模参考：`main.rs` 14615 行，11 个 `render_*` 合计约 7500 行，不是占位实现。

---

## 3. 「假接线 / 死代码 / 口径不一致」专项

| # | 问题 | 证据 | 处理 |
|---|---|---|---|
| B1 | 编排参数坞永远「未选中 scope」：`orch_selected_scope` 只在声明/初始化/读取，**从未赋值**；Scope 卡也没有 `on_click` | `main.rs:482`、`1091`、`6680`；卡容器 `7480-7540` | 卡 A1 |
| B2 | 命令面板不是浮层：作为 root 普通子节点追加，挤在窗口底部，无遮罩无居中 | `main.rs:5405`、`1592-1611` | 卡 A2 |
| B3 | 命令面板缺「归档」「模型」 | `palette.rs:68-83` | 卡 A3 |
| B4 | 收件箱列表不带 `projectId`，rail 徽标却显式传了 —— 两条口径 | 列表 `main.rs:2669`；内核 `endpoint.rs:1828` 已支持 | 卡 A4 |
| B5 | `audit_events` 表**没有 project_id 列**（只有 session_id），审计无法按项目过滤 | `state.rs:126-136` | §3.1，本轮不做 |
| B6 | 批量删除直连 `asset/delete`，绕过单条的 `asset/request-delete` 审批 | `main.rs:3803` | 卡 A5 |
| B7 | 会话页「行业 chip」看着能选，实际只把行业名写进 status | `main.rs:5832-5857`、`5864`、`4347` | 卡 A9（先删掉假交互） |
| B8 | `set_view` 切到 模型/归档 不刷新 | `main.rs:1725-1735`（`_ => {}`） | 卡 A10 |
| B9 | 空态文案教用户敲 CLI，或与已实现功能矛盾 | `7357`、`7981`、`9289`、`9840`、`3741` | 卡 A6、A8 |
| B10 | 标题栏与行业页**编造**「基础包 core-base」 | `shell.rs:372`、`main.rs:10283`、`10749` | 卡 A7 |
| B11 | 内核浮层「状态库」显示 `<数据目录>/state.db`，实际文件名是 `apiarist.db` | `main.rs:1368` | 卡 A8 |
| B12 | `project/delete` 不级联，留孤儿行 | `state.rs:2910-2919` | §3.1，本轮不做 |

### 3.1 需要内核变更、不在本轮轻卡范围

> **2026-12-02 更新：这四项已全部处理完**（F/G/H/I 批，schema v19）。保留原表作为历史记录。

| 项 | 原因 | 处理结果 |
|---|---|---|
| 审计按项目过滤（B5） | `audit_events` 无 `project_id` 列 | ✅ v19 迁移：加列 + 按 `sessions.project_id` 回填 + 索引；`audit/list|export` 认 `projectId`；新事件由子查询写入 |
| `project/delete` 级联（B12） | 无外键约束 | ✅ 事务内 `purge_project_rows` 清理 29 处（会话派生 / 资产 / 知识 / 需求 / 编排 / 收件箱 / 能力 / 定时）；**审计一条不删** |
| 项目目录改绑 | `project/update` 端点不存在，`root_dir` 不可变 | ✅ `Store::set_project_root_dir` + `project/rebind-dir` 端点 + 模态入口；只改指向，不挪文件 |
| Worker 抽屉 / Slash 菜单 | 数据面已有，缺交互层 | ✅ Slash 菜单已实现（I 批）；Worker「抽屉」**判定为已覆盖**——任务行的「▸ 证据」展开已渲染 claim / evidence / verdict / artifacts，且 `TaskRow` 没有 private_context 字段，再做一个抽屉是重复 |

### 3.2 已复核「其实已实现」——**不要再做**

r1 计划里有两条是错的，r2 已删除，执行者不要"顺手补"：

| 曾计划做 | 实际状态 | 证据 |
|---|---|---|
| 资产详情补「什么时候可以删除」 | **已实现**：内核 `assets::AssetDetail` 直接算好 `delete_condition` 返回 | `assets.rs:29-34`、`endpoint.rs:1114-1119`、界面 `main.rs:8717-8725` |
| 资产详情补「被谁用过」 | **已实现**：`refs` + 时间线 `events` 都在渲染 | `main.rs:8726-8739` |

（`render_asset_preview` 里"编辑需写意图接口"的过期提示是**另一件事**，归卡 A8。）

---

## 4. 目标设计：项目 = 目录 + 行业包 + `.apiarist`

### 4.1 目录布局

```
<项目目录>/                        ← projects.root_dir（绝对路径、全局唯一）
  .apiarist/
    project.json                   # {version,id,name,industry,industryRev,createdAt}
    apiarist.db                        # 项目域 SQLite（P2 启用；P1 只建目录不建库）
    industry/
      bindings.json                # 绑定的包 id / rev
      packs/<packId>-r<rev>.json   # 包定义导出快照（可 diff、可迁移、可入 git）
    knowledge/sources/             # 源文档副本（正文仍在库里）
    orch/scopes/<scopeId>.json     # 编排快照（只读导出，权威仍在库）
    assets/scratch/<sessionId>/…   # 工作树外的兜底产出
    trash/assets/…                 # 软删除区
    audit/audit.jsonl              # 只追加事件流
    logs/
```

全局（`$APIARIST_DATA_DIR`，默认 `~/.apiarist`）保留：`apiarist.db`、`endpoint.json`、`workspaces/<sessionId>`、`logs/`。

### 4.2 归属分层

| 数据 | 归属 | 理由 |
|---|---|---|
| 会话、消息 | 全局库 + `project_id`（P2 再迁） | 跨项目「最近会话」要全局索引 |
| 模型端点、设置、UI 视图态 | 全局 | 用户级 |
| 能力 / 插件 / MCP / Skill | 全局（`capabilities.project_id` 可空） | 用户级，允许未来项目级覆盖 |
| 行业包注册表 | **全局** | 包是跨项目复用的契约；绑定关系才是项目级 |
| 行业绑定 / 导出快照 | **项目 `.apiarist/industry/`** | 导出是副本，权威仍是注册表 |
| 知识 / 编排 | **项目**（P1 先导出可读副本） | 表已带 `project_id`，P2 分库 |
| 资产物理文件 | 工作树原路径 + `.apiarist/assets/` 兜底 | `asset/register` 强制校验在 `root_dir` 内 |
| 软删除 | **项目 `.apiarist/trash/`** | 现在在全局 `trash/assets/<project>` |
| 审计 / 收件箱 | 库内（加 `project_id`），审计另导出 `audit.jsonl` | 审计要跨项目可查 |

### 4.3 三期

| 期 | 内容 | 改动面 | 风险 |
|---|---|---|---|
| **P0** | 假接线修复 + 项目上下文 UI | 只改 `apiarist-view` | 低 |
| **P1** | `.apiarist/` 骨架：`project/scaffold` + 行业包导出 + 回收区迁移 | `apiarist-core` 新增 1 端点 + 3 处写入 | 中 |
| **P2** | 分库：项目域表迁到 `.apiarist/apiarist.db` | `Store` 路由层重写 | 高，需 ADR |

**最小可行替代**：只做 `project/scaffold` + `project.json` + 行业包导出三件，其余数据留全局库但**所有查询显式带 `projectId`**。

---

## 4.4 执行进度（2026-12-01 夜）

A–D 全部落地，E 批做到 E3。**卡片的执行者不是人，是本地模型**（`radiance` @ `localhost:8000`），
由 `scripts/run_card.py` 按卡喂「锚点定位的源码行区间」→ 收 SEARCH/REPLACE → 贴补丁 →
`cargo check` / `cargo test` → 失败自动回滚。人只做核对与打回。

| 卡 | 结果 | 提交 |
|---|---|---|
| A1–A10 | 全部接受（这 10 张由 Agent 直接执行，作为基线） | `3227191` |
| B1–B7 | 全部接受（同上） | `e0bdda6` |
| C1 | 接受（Agent 直接执行） | `22ca1ac` |
| C2a / C2a2 | 首版漏「空目录拦截」，打回重做后接受 | `35bc41b` |
| C2b | 首版 `on_click` 写成 2 参，打回；补系统提示后接受 | — |
| C3a | 首版漏测试 fixture，打回；补事实后接受 | — |
| C3b | 接受 | — |
| C3c | 接受（评审修一处注释错位） | — |
| D1a | 首版把 `ProjectMeta` 全写成 `String`，打回；按类型重做后接受 | — |
| D1b | 接受（评审补 `domain_area_for_method` 映射） | — |
| D2 | 接受 | — |
| D3 | 首版生成一行流错误代码，放弃该卡 → 拆成 D3a（导出函数）+ D3b（调用点），均接受 | — |
| D4 | 首版 `[BLOCKED]`（缺字段锚点），补锚点后接受 | — |
| E1a / E1b | 接受（评审补「搜索」提交按钮） | — |
| E2 | 接受 | — |
| E3 | 接受（评审删同名重复条目） | — |
| E4 / E5 | 只出方案，未改码 → `docs/design/proposals/` | — |

**第二批（2026-12-02，F–I 批，全部由本地模型执行、人工核对）**

| 卡 | 内容 | 结果 |
|---|---|---|
| F1 | schema v19：`audit_events.project_id` + 回填 + 索引 | 接受（回填前临时摘 append-only 触发器，事后装回） |
| F2a / F2b / F2c | `list/count_audit_events_scoped` + 端点传 `projectId` + 写入带项目 | 接受；F2a 首版锚点缩进差一格，改单行锚点后通过 |
| F4 | 审计页按当前项目查询 | 接受 |
| G1 | `purge_project_rows` + `delete_project` 事务级联 | 接受（评审补 6 表清零 + 审计保留的回归测试） |
| H1 | `set_project_root_dir`（校验 + 排除自己 + 只改指向） | 接受（评审补测试） |
| H2 | `project/rebind-dir` 端点 + domain 映射 | 接受（评审修 `created` 字段恒 null） |
| H3 | 模态变体 + `pj_dir` + 提交方法 | 接受（评审修 `workingDir` → `rootDir`） |
| H4 | 改绑项目目录弹窗 + 命令面板入口 | 接受 |
| I1–I3 | 斜杠菜单（状态/候选 → 渲染/回车 → 上下键/Esc） | 接受（I1 评审补 8 条内置命令；I3 首版发明 `slash_items` 字段，打回） |

**到 2026-12-02 为止的验收基线**：`cargo test --workspace` = core **150** + view **39**，全绿。

**给本地模型跑卡的经验（写在这里，省得下次再踩）**：

1. 它不会自己读仓库，所以「前置阅读」必须由调用方切好行区间喂进去；只给行号不给原文一定失败。
2. 高频编译错误就三类，写进系统提示后通过率明显上升：`on_click` 是**三参**、`overflow_y_scroll()` 必须**先有 `.id()`**、if/else 两支要 **`.into_any()`**。
3. 一张卡 **≤4 个编辑块、≤60 行目标代码**；D3 一次要改两个 40 行分支，它直接生成一行流屎山，拆开就正常。
4. 它有「自作主张简化类型」的倾向（D1a 把 `u32`/`Option<i64>` 全写 `String`），涉及**持久化格式**的卡必须在 `forbid` 里逐字点名类型。
5. 失败一定要回滚再重跑，否则锚点已被改掉，第二次必然「0 命中」。

---

## 4.5 GUI 实机走查（2026-12-03）

前面 A–I 批只过了 `cargo check` + 单测，界面没真正跑起来过。这次补上：Xvfb 起一块
1600×1000 的虚拟屏（`-extension GLX`，否则 21.1.22 上 Xvfb 直接段错误），
`DISPLAY=:5 APIARIST_DATA_DIR=<独立目录>` 跑 `apiarist-view`，再用 XTEST（`xdotool`）点、打字、看截图。
选 Xvfb 而不是用户桌面：合成器（mutter/Wayland）里的 X 窗口收不到注入事件，点不动。

**核对通过（截图 + 磁盘/接口对账）**

| 项 | 结果 |
|---|---|
| rail 是图标而非文字；分组「工作 / 治理 / 能力」 | ✅ |
| 11 个一级页都能渲染，空态都有下一步提示 | ✅（归档页见下） |
| Ctrl+K 命令面板：居中、遮罩、17 条、打字可筛（`aud` → 2 条） | ✅ |
| 新建会话弹窗 / 切换项目弹窗 / 改绑项目目录弹窗 | ✅ |
| 新建项目 → 磁盘出现 `.apiarist/{industry/packs,knowledge/sources,orch/scopes,assets/scratch,trash/assets,audit,logs}` + `project.json` | ✅ |
| 绑定行业包 → `.apiarist/industry/packs/general-r1.json` | ✅（内容只有包头，见遗留） |
| `audit/list` 带 `projectId` 可查、项目列表按项目隔离 | ✅ |
| 状态条与标题栏不再出现「白板压页头」 | ✅（本次修） |

**走查抓到的真问题（已修）**

1. **会话列表永远为空** —— 内核 `session/list` 直接 `Invalid column index: 13`。
   列表 SQL 在加 `project_id / industry_rev` 时把 `asset_count` 子查询挤掉了，行映射仍读第 13 列。
   视图侧只看到 `Err`，于是「新建会话成功、左边一个都不显示」。修 + 加列序回归测试（`5dcd51a`）。
2. 状态条右半边露出根背景纯白，`内核状态` 像块白板压住页头（`9350f20`）。
3. 归档页只有一行「（暂无归档会话）」，没有标题与说明。
4. 资产页分页块是竖排（`分页 / 上一页 / 1 / 1 / 下一页`）且夹在空态文案中间。
5. 切换项目按行业分组时组名显示包 id `general` 而不是包名「通用底座」。

**走查覆盖不到的部分（下次借真机补）**

- 需要**点输入框拿焦点**才能验的路径：斜杠菜单 `/`、会话搜索框、登记文件表单。
  XTEST 注入的点击能到按钮/标签页，但落不到 `Input` 的焦点上（面板的输入框是程序 focus，所以能打字）。
  也就是说 I 批的斜杠菜单只有单测背书，没有实机截图。
- 需要数据才有意义：Scope 卡 → 参数坞（要现有 scope）、批量删除 → 收件箱审批（要现有资产）。
- 窗口拖动/双击最大化：Xvfb 无 WM，`begin_window_move` 无从验证。

**留作 polish（记在这，别丢）**

- 行业页「初始化目录」是 `px_2 py_1 border` 的小按钮，但紧贴输入框上沿，看着像字段标签。
- 行业包快照只落了 `revision.data`，内置 `general` 的 data 只有 id/name/summary/version，
  生命周期/业务流程/检查工具这些章节不在快照里 —— `.apiarist/industry` 还不能独立迁移。
- rail 的分组标题（工作/治理/能力）与条目同样式，只靠 8px 间距区分，扫读时容易当成入口。



---

## 5. 执行规范（每张卡都适用，必须先读这一节）

### 5.1 你的硬约束

| 项 | 值 |
|---|---|
| 单轮输出上限 | 32 768 token；**目标 ≤20 000**，超了先拆编辑块 |
| 思考模式 | **开到最大**。预算已按「思考占一半」留好余量 |
| 工具 | 你可以也应该 `read` / `grep -n` 仓库内的任何文件 |
| 单卡正常输出 | 6 000–12 000 token（读 150–600 行，改 5–40 行） |
| 禁止 | 凭记忆写代码。所有签名、字段名、颜色常量都必须来自你读到的原文 |

**输出 20k 以上的典型原因**（避免）：把读到的行整段复述、写解释性长文、一次改 5 个编辑块以上、试图一个卡完成一整页。

### 5.2 固定 6 步，不跳步

1. **读**：按卡片「前置阅读」给出的 `文件:行区间` 读（±20 行余量）。读完在 `[read]` 里报告「文件 行区间 行数 + 该区间首行原文」，证明你真读了。
2. **核锚点**：对每个锚点跑 `grep -n "<锚点原文>" <文件>`。要求**恰好 1 命中**。
   - 0 命中 → `[BLOCKED] 锚点不存在：<原文>`，停手。
   - 多命中 → 在 SEARCH 里补足上下文行数直到唯一，并在 `[anchor]` 里写明「补 N 行上下文后唯一」。
3. **逐块替换**：SEARCH 段必须**逐字复制**（含缩进、含 `;`、含逗号），且**必须包含后 2 行上下文**保证唯一；REPLACE 段里未点名的行**原样保留**。
4. **编译**：`cargo check -p apiarist-view`（core 卡用 `-p apiarist-core`）。有错就改，最多重试 3 次；仍不过 → `[BLOCKED] 编译不过：<错误首行>`。
5. **测试**：`cargo test -p apiarist-view`（core 卡 `-p apiarist-core`）。基线是「全通过」；你的改动不允许让任何既有测试变红。
6. **自检**：逐条跑「必须出现」里的 `grep -c`，把数字贴出来。

### 5.3 输出格式（严格照抄这个骨架）

```
### A1 编排 Scope 卡可选中

[read] crates/apiarist-view/src/main.rs 7440-7560 (121 行) 首行: "            let sid_for_meta = sid.clone();"（示例，按实际报）
[read] crates/apiarist-view/src/main.rs 6679-6770 (92 行) 首行: ...
[anchor] `let sid_for_meta = sid.clone();` → main.rs:7479 (1 hit)
[anchor] `scope_cards.push(` → main.rs:7480 (1 hit)

[block 1] main.rs:7479 前插入 2 行
SEARCH:
<逐字原文>
REPLACE:
<逐字新文>

[block 2] main.rs:7480-7488
SEARCH:
...
REPLACE:
...

[cmd] cargo check -p apiarist-view → ok（0 error，N warning 与改动前一致）
[cmd] cargo test -p apiarist-view → 39 passed; 0 failed
[check] grep -c "scope-card-" main.rs → 1
[check] grep -c "this.orch_selected_scope = Some(" main.rs → 1

[done] Scope 卡可点选，参数坞随之切换。
```

### 5.4 `[BLOCKED]` 停手条件（触发即停，不要绕）

- 锚点 0 命中，或补足上下文后仍多命中且无法唯一。
- 编译 3 次仍不过。
- 卡片的「必须出现」与现有代码语义冲突（例如该功能已存在，见 §3.2）。
- 卡片要求的改动会碰到卡片「禁做」里列出的区域。
- 需要改 `SCHEMA_VERSION`、`Cargo.toml`、新增依赖 —— 一律停手报告。

### 5.5 通用禁令

1. **只改卡片点名的位置。** 不重构、不"顺手优化"、不重排 `use`、不改缩进风格（本仓库 4 空格）。
2. **不改文案之外的任何中文串**；不改测试里的期望值来让测试变绿。
3. 生产代码禁止 `unwrap()` / `expect()` / `panic!()`；测试里允许。
4. 不删既有测试。改行为必须**在同一卡内**补一条测试（写明测试名）。
5. 不引入 `gpui_component::dialog`；弹窗一律自绘（与 `render_palette`、kernel overlay 同风格）。
6. 遮罩/浮层只用仓库既有写法：`.absolute().top_0().left_0().size_full()`（照抄 `main.rs:5283-5286`）；半透明用 `rgba(0xRRGGBBAA)`——`rgba` **已在作用域内**（`main.rs:83` 的 `use gpui_kit::*;` 会带出 `pub use ::gpui::*`，见 `gpui-pre-0.3.11/src/color.rs:20`），**不要新增 `use`**；不要用 `relative()` / `vh` / CSS 式单位。
7. 颜色只用 `main.rs` 顶部已有的常量（`ACCENT` / `BORDER` / `PANEL` / `TEXT` / `MUTED` / `WARN` / `OK` / `DANGER` / `BG` / `USER_BUBBLE`）。要新色先报告。

### 5.6 完整示例：A1 的成品提示词（可直接粘贴）

> 你是在 Rust/GPUI 项目 `apiarist` 里工作。只做下面这一张卡，不要做别的。
>
> **目标**：编排页点 Scope 卡 → 右侧参数坞从「未选中 scope」变为真实参数。
>
> **第一步（必做）**：用 read 工具读这四个区间，读完在 `[read]` 里报告行数与首行：
> - `crates/apiarist-view/src/main.rs` 7440-7560
> - `crates/apiarist-view/src/main.rs` 6679-6770
> - `crates/apiarist-view/src/main.rs` 470-500（字段声明区）
> - `crates/apiarist-view/src/main.rs` 1085-1100（初始化区）
>
> **第二步**：`grep -n` 逐字核对这两个锚点，必须恰好 1 命中，否则输出 `[BLOCKED]`：
> - `let sid_for_meta = sid.clone();`
> - `scope_cards.push(`
>
> **第三步**：改 3 个编辑块……
> （以下按 §5.3 格式输出，只输出编辑块与命令结论，不要复述文件内容。）
>
> **预算**：读约 200 行，改约 12 行，输出 ≤8k token。思考开到最大。
> **禁做**：不改 `render_scope_params` 内部；不动 `orch_tasks`；不动卡片里的按钮回调。

---

## 6. 执行卡

> 批次顺序：**A → B → C → D → E**，每批一次提交。卡片按依赖排序，A1 之前不要动 B 批（B 批的模态层会被 A2 复用）。
> 每张卡的「预算」是给执行者的软上限，超了就把该卡再拆一半。

### 6.1 批次 A：假接线修复（10 卡，先跑）

---

#### A1 编排 Scope 卡可选中，参数坞复活（B1）

- **目标**：点 Scope 卡 → 右侧参数坞从「未选中 scope」变成真实参数与「应用参数」按钮。
- **前置阅读**：`main.rs` 7440–7560（卡片循环与容器）；6679–6770（`render_scope_params` 如何读 `orch_selected_scope`）；470–500（字段声明）；1085–1100（初始化）。
- **锚点**：
  - `let sid_for_meta = sid.clone();` → `main.rs:7479`
  - `scope_cards.push(` → `main.rs:7480`
  - 卡容器 `.border_color(rgb(BORDER))` → `main.rs:7488`（**本文件多次出现**，SEARCH 必须带 7481–7488 共 8 行）
- **编辑块**：
  1. `let sid_for_meta = sid.clone();` **之前**插入 `let card_sel = sid.clone();` 和 `let card_view = view.clone();`
  2. `scope_cards.push(\n                div()\n                    .flex()` → `scope_cards.push(\n                div()\n                    .id(format!("scope-card-{sid}"))\n                    .flex()`（缩进保持）
  3. 7488 那处 `.border_color(rgb(BORDER))` 改成按选中态取色：`.border_color(rgb(if self.orch_selected_scope.as_deref() == Some(sid.as_str()) { ACCENT } else { BORDER }))`，并在其后追加 `.cursor_pointer()` 与 `.on_click(move |_, _, cx| { AppContext::update_entity(cx, &card_view, |this, cx| { this.orch_selected_scope = Some(card_sel.clone()); cx.notify(); }); })`
- **必须出现**：`scope-card-`；`this.orch_selected_scope = Some(`；`card_sel`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view` 全绿；手工点卡 → 参数坞变真实参数；点卡内「直接接管」仍能接管（若被容器 `on_click` 吞掉，报告 `[BLOCKED]`，不要自己去加 `stop_propagation`）。
- **禁做**：不改 `render_scope_params` 内部布局；不改 `orch_tasks`；不改卡内既有按钮回调。
- **预算**：读 ~200 行 / 改 ~12 行 / 输出 ≈7k。

---

#### A2 命令面板改成居中浮层（B2）

- **目标**：`Ctrl+K` 面板居中、背后变暗、点空白关闭。
- **前置阅读**：`main.rs` 1539–1612（`render_palette` 全体）；5278–5322（kernel overlay 的遮罩写法，**照抄它的定位组合**）。
- **锚点**：
  - `fn render_palette(&mut self, view: &Entity<Self>) -> AnyElement {` → 1540
  - 面板根 `div()` 起的 11 行（`        div()\n            .px_3()\n            .py_2()\n            .rounded_md()\n            .border_1()\n            .border_color(rgb(BORDER))\n            .bg(rgb(PANEL))\n            .child(\n                div()\n                    .text_xs()`）→ 1592
  - 尾巴 `.children(rows)\n            .into_any()\n    }` → 1609–1611
- **编辑块**（**只有 2 块**；`rgba` / `MouseButton` 已通过 `use gpui_kit::*;`（`main.rs:83` → `gpui-kit-0.9.0/src/lib.rs:101` 的 `pub use ::gpui::*`）在作用域内，**不要加任何 `use`**）：
  1. 1592–1598 的 `div()` 头部改为 `let panel = div().w(px(640.)).max_h(px(520.)).flex().flex_col().gap_1().p_3()`，保留 `.rounded_md().border_1().border_color(rgb(BORDER)).bg(rgb(PANEL))`；并追加 `.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())`（防止点面板内部误关）。
  2. 1609–1611 的 `.children(rows)\n            .into_any()\n    }` 改为 `.children(rows);` + 新增遮罩容器：
     `div().id("palette-scrim").absolute().top_0().left_0().size_full().flex().items_center().justify_center().bg(rgba(0x00000066)).on_mouse_down(MouseButton::Left, move |_, _, cx| { AppContext::update_entity(cx, &close_view, |this, cx| { this.palette.open = false; cx.notify(); }); }).child(panel).into_any()`
     （`close_view` = `view.clone()`，在函数开头取一次；`MouseButton` 已在作用域内）
- **必须出现**：`palette-scrim`；`rgba(0x00000066)`；`stop_propagation()`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`；手工 Ctrl+K → 居中 + 变暗，点空白关闭，Esc 仍关闭（Esc 逻辑在 803–804，不要改）。
- **禁做**：不改 `PaletteState`、`filter_items`、键盘分支；不改 `5405` 那行挂载。
- **预算**：读 ~120 行 / 改 ~20 行 / 输出 ≈8k。

---

#### A3 命令面板补「归档」「模型」（B3）

- **目标**：Ctrl+K 能搜到「归档」「模型」。
- **前置阅读**：`crates/apiarist-view/src/palette.rs` 1–100（全文件，只有 83 行）。
- **锚点**：`PaletteItem::builtin("设置", "settings", PaletteAction::Open(View::Settings)),` → `palette.rs:78`
- **编辑块**（1 块）：在该行之后插入两行
  `PaletteItem::builtin("归档", "archive 冷归档 归档", PaletteAction::Open(View::Archive)),`
  `PaletteItem::builtin("模型", "models model endpoint 探活", PaletteAction::Open(View::Models)),`
- **必须出现**：`View::Archive`；`View::Models`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`；手工输入「归档」「模型」各命中 1 条。
- **禁做**：不动 `filter_items`、不动顺序（放「设置」后）。
- **预算**：读 83 行 / 改 2 行 / 输出 ≈3k。

---

#### A4 收件箱列表显式传 `projectId`（B4）

- **目标**：收件箱列表与 rail 徽标用同一个项目口径。
- **前置阅读**：`main.rs` 2664–2700（`refresh_inbox`）；1936–1975（`refresh_inbox_pending`，看徽标怎么传）；`endpoint.rs` 1828–1850（确认内核参数名是 `projectId`）。
- **锚点**：`            let mut params = json!({});` → `main.rs:2669`
- **编辑块**（1 块）：`let client = self.client.clone();` 之后、`cx.spawn` 之前取 `let project_id = self.active_project.clone();`；在 `let mut params = json!({});` 之后插入 `if !project_id.is_empty() { params["projectId"] = json!(project_id); }`
  （若 `refresh_inbox` 需要闭包捕获，`project_id` 已被 move 进 async 块，**不要**在闭包里再读 `self`）
- **必须出现**：`params["projectId"]`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`；两个项目各有收件箱数据时，切换项目后列表条数与徽标数字一致。
- **禁做**：不改 `render_inbox`；不给 `audit/list` 传内核不认的参数（B5 未做）。
- **预算**：读 ~90 行 / 改 3 行 / 输出 ≈4k。

---

#### A5 批量删除走审批（B6）

- **目标**：资产批量删除不再立即销毁，改走 `asset/request-delete` 审批。
- **前置阅读**：`main.rs` 3789–3827（`asset_batch`）；3829–3850（单条 `asset_action` 的 `request-delete` 文案）；`endpoint.rs` 1134–1140（确认返回值）。
- **锚点**：
  - `    fn asset_batch(&mut self, action: &'static str, cx: &mut Context<Self>) {` → 3789
  - `.call(&format!("asset/{action}"), json!({ "assetId": id }))` → **本文件有 2 处**：`3803`（缩进 20 空格，在 `asset_batch` 里）与 `3833`（缩进 16 空格，在 `asset_action` 里）。**必须用缩进 + 上下文区分，只改 3803 那条**；SEARCH 带上 3801–3805 五行。
- **编辑块**：
  1. 在 `let ids: Vec<String> = ...` 之后把动作名归一化：`let ep = if action == "delete" { "request-delete" } else { action };`
  2. 3803 改为 `.call(&format!("asset/{ep}"), json!({ "assetId": id }))`
  3. 3809–3820 的成功文案：当 `ep == "request-delete"` 时写 `已提交审批 {ok} 项（审批后进回收区）`，失败照旧。
- **必须出现**：`"request-delete"`；`已提交审批`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`；手工批量删除 2 个资产 → 资产**不消失**，收件箱出现 2 条决策项。
- **禁做**：不改单条 `asset_action`；不改 `asset/list` 查询；不自动批准。
- **预算**：读 ~80 行 / 改 ~8 行 / 输出 ≈5k。

---

#### A6 4 处「教你敲 CLI」的空态改按钮指引（B9 之一）

- **目标**：空态不再让用户去命令行，改为指向界面上已有的按钮。
- **前置阅读**：`main.rs` 7350–7362、7975–7988、9283–9295、9834–9846（四处空态，各读 ±8 行即可，看有没有现成按钮）。
- **锚点**（4 条，逐字）：
  - `（当前项目暂无编排；可用 apiarist orch scope new 创建）` → 7357
  - `（暂无定时；可用 apiarist schedule create 新建，cron 5 段）` → 7981
  - `该项目还没有需求 Spec；可用 apiarist knowledge spec new 创建` → 9289
  - `当前没有知识卡；可用 apiarist knowledge card-add 追加` → 9840
- **编辑块**（4 块，各改 1 行字符串）：
  - 文案依次改为：`（当前项目暂无编排，用上方「新建编排」创建）` / `（暂无定时任务，用上方「新建定时」创建，cron 5 段）` / `该项目还没有需求 Spec，用上方「新建需求」创建` / `当前没有知识卡，用「新建知识卡」追加`
  - **已核实四个按钮都真实存在**：编排页 `render_create_panel`（`main.rs:7344` 就挂在空态上一行，标题「新建编排」`7042`）、`新建定时`（`2889`）、`新建需求`（`3971`）、`新建知识卡`（`4080`）。若你在当前代码里找不到对应按钮，该条改为 `（暂无…，用本页工具栏创建）` 并在 `[done]` 里注明。
- **必须出现**：`grep -c "可用 apiarist" crates/apiarist-view/src/main.rs` → `0`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`。
- **禁做**：不动布局、不加按钮（加按钮是 B 批的事）。
- **预算**：读 ~80 行 / 改 4 行 / 输出 ≈4k。

---

#### A7 不再编造「基础包 core-base」（B10）

- **目标**：项目未绑行业包时诚实显示「未绑定行业包」，不虚构包名。
- **前置阅读**：`shell.rs` 369–403（`project_pill`）；`main.rs` 10276–10292（面包屑）；`main.rs` 10740–10760（项目卡）。
- **锚点**：
  - `            let industry = p.industry.unwrap_or("基础包 core-base");` → `shell.rs:372`
  - `                    p.industry.as_deref().unwrap_or("基础包 core-base"),` → `main.rs:10283`
  - `                                    p.industry.as_deref().unwrap_or("基础包 core-base"),` → `main.rs:10749`（缩进更大，SEARCH 带上一行确认唯一）
- **编辑块**（3 块，各改 1 行字符串）：三处 `"基础包 core-base"` → `"未绑定行业包"`
- **必须出现**：`grep -rc "core-base" crates/apiarist-view/src/` → `0`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view` 全绿（注意：若有测试断言 core-base 文案，**不改测试**，报告 `[BLOCKED]`）。
- **禁做**：不改 `ProjectCapsule` 结构；不改行业页其它文案。
- **预算**：读 ~60 行 / 改 3 行 / 输出 ≈3k。

---

#### A8 过期提示：`state.db` 与「编辑需写意图接口」（B11 + B9 之一）

- **目标**：浮层显示真实库文件名；资产预览不再否认已实现的编辑能力。
- **前置阅读**：`main.rs` 1360–1375（浮层拼路径）；3680–3692（`render_asset_preview` 文档注释）；3736–3743（预览底部提示）；8733–8745（详情区已有「编辑正文」按钮，作为事实依据）。
- **锚点**：
  - `            format!("{}/state.db", data_dir.trim_end_matches(['/', '\\'])),` → 1368
  - `    /// 编辑按钮不实现（需内核写意图接口）。` → 3681
  - `                .child("编辑：需内核写意图接口")` → 3741
- **编辑块**（3 块）：
  1. `state.db` → `apiarist.db`（**只改这个字面量**，不动 `data_dir` 处理）
  2. 3681 文档注释改为 `/// 只读预览；正文编辑走详情区的「编辑正文」（asset/update）。`
  3. 3741 文案改为 `"编辑：在右侧详情区用「编辑正文」"`（`child` 接受 `&str` 与 `SharedString` 均可，保持原样）
- **必须出现**：`grep -c "state.db" crates/apiarist-view/src/main.rs` → `0`；`grep -c "需内核写意图接口" crates/apiarist-view/src/main.rs` → `0`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`；手工打开内核浮层，路径显示 `…/apiarist.db`。
- **禁做**：不真的去实现编辑（已实现）；不动 `asset/update` 调用。
- **预算**：读 ~60 行 / 改 3 行 / 输出 ≈4k。

---

#### A9 删掉会话页的「伪行业 chip」（B7）

- **目标**：不再呈现「看起来能选、实际只写一行 status」的假交互。
- **前置阅读**：`main.rs` 5828–5890（`industry_groups` / `industry_chips` / 左侧栏装配）；4310–4360（`new_session_industry_groups` 与 `create_session_with_industry`，确认它们另有调用者，**不要删函数**）。
- **锚点**：
  - `        let industry_groups = self.new_session_industry_groups();` → 5832
  - `        let mut industry_chips: Vec<AnyElement> = Vec::new();` → 5833
  - `                    .children(industry_chips),` → 5886
- **编辑块**：
  1. 删除 5832–5857（`industry_groups` 声明 + `industry_chips` 声明 + 整个 `for` 循环，到循环右花括号）。**删完 `grep -n "industry_chips"` 必须 0 命中。**
  2. 5886 `.children(industry_chips),` 改为 `.child(div().text_xs().text_color(rgb(MUTED)).child(SharedString::from("行业包继承当前项目，创建时自动装配"))),`
- **必须出现**：`grep -c "industry_chips" crates/apiarist-view/src/main.rs` → `0`；`行业包继承当前项目`
- **验收**：`cargo check -p apiarist-view`（**必须 0 error**；若因 `new_session_industry_groups` 变成 dead code 而报警告，可保留警告，不要为消警告删函数）；`cargo test -p apiarist-view` 全绿。
- **禁做**：不删 `new_session_industry_groups` / `create_session_with_industry`（A 批之后 C1 会重写它们）；不动「＋ 新建会话」按钮。
- **预算**：读 ~80 行 / 改 ~30 行（多数是删除）/ 输出 ≈6k。

---

#### A10 `set_view` 补刷新（B8）

- **目标**：切到模型页/归档页立刻有数据。
- **前置阅读**：`main.rs` 1718–1740（`set_view`）；`main.rs` 2148（`refresh_models` 已存在，**直接调用即可**）。
- **锚点**：`                _ => {}` → `main.rs:1734`（该 `match` 内唯一，SEARCH 带 1731–1735 共 5 行）
- **编辑块**（1 块）：在 `shell::View::Settings => self.refresh_settings(cx),` 之后插入两行：`shell::View::Models => self.refresh_models(cx),` 与 `shell::View::Archive => self.refresh_sessions(false, cx),`（**没有** `refresh_archive`，归档页数据源就是内存里的 `self.sessions`，不要新建空函数）。
- **必须出现**：`View::Models =>`、`View::Archive =>`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`；手工切到模型页，无需点刷新即有探活状态。
- **禁做**：不给其它分支加刷新（`_ => {}` 保留给未处理视图）。
- **预算**：读 ~30 行 / 改 2 行 / 输出 ≈3k。

---

### 6.2 批次 B：项目上下文（7 卡）

> B 批引入**模态层**，A2 的遮罩写法是它的模板。B1 不做完，B2–B7 全部无法验收。

---

#### B1 模态容器（状态 + 骨架 + Esc + 遮罩）（EB1）

- **目标**：有一个能挂任意弹窗内容的自绘模态层，Esc / 点遮罩都能关。
- **前置阅读**：`main.rs` 460–520（字段区，找 `permissions`）；1075–1115（初始化区）；5400–5412（root 装配）；760–840（键盘拦截链，看 palette 的 Esc 怎么写的）。
- **锚点**：
  - `    permissions: Vec<PermissionItem>,` → `main.rs:470`
  - `            permissions: Vec::new(),` → `main.rs:1083`
  - `        root = root.child(self.render_palette(&view));` → `main.rs:5405`
- **编辑块**：
  1. 文件顶部（`use` 之后、`pub struct ApiaristView` 之前）新增 `#[derive(Clone, Copy, PartialEq, Eq)] pub enum ModalKind { ProjectSwitch, NewSession, RebindDir }`
  2. 字段区 `permissions: Vec<PermissionItem>,` 之后加 `modal: Option<ModalKind>,`；初始化区 `permissions: Vec::new(),` 之后加 `modal: None,`
  3. `root = root.child(self.render_palette(&view));` 之后加 `root = root.child(self.render_modal(&view));`
  4. 新增方法 `fn render_modal(&mut self, view: &Entity<Self>) -> AnyElement`：`None` → `div().into_any()`；`Some(kind)` → 遮罩（`.absolute().top_0().left_0().size_full().flex().items_center().justify_center().bg(rgba(0x00000066))` + `on_mouse_down` 关闭）+ 卡片（`.w(px(720.)).max_h(px(560.)).p_4().rounded_md().border_1().border_color(rgb(BORDER)).bg(rgb(PANEL)).flex().flex_col().gap_2()` + `on_mouse_down` 里 `cx.stop_propagation()`），卡片内容先放一行 `match kind` 的占位标题（三选一），正文留空。
  5. 键盘拦截：在 palette 分支**之前**加一段——`let modal = ...read_with(cx, |v,_| v.modal);` 若有模态且 `key` 是 escape → `modal = None` 并 `cx.stop_propagation(); return;`
- **必须出现**：`enum ModalKind`；`fn render_modal(`；`modal: None`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`；手工（临时把 `modal` 初始成 `Some(ModalKind::ProjectSwitch)` 验证一次，**验证后必须改回 `None`**）：遮罩居中、Esc 关闭。
- **禁做**：不写三个弹窗的真实内容（B3/C1/C2 各写一个）；不用 `gpui_component::dialog`。
- **预算**：读 ~150 行 / 改 ~60 行 / 输出 ≈11k。

---

#### B2 标题栏项目胶囊可点击（EB2）

- **目标**：点胶囊打开项目切换弹窗；从胶囊上按下不会拖动窗口。
- **前置阅读**：`shell.rs` 145–200（`ProjectCapsule` / `DragArmed` / `titlebar` 签名）；`shell.rs` 360–405（`project_pill`）；`shell.rs` 190–240（`titlebar` 内 `on_mouse_down`/`on_mouse_move` 现状）；`main.rs` 5260–5280（调用处）。
- **锚点**：
  - `    drag: &DragArmed,` → `shell.rs:188`
  - `fn project_pill(project: Option<ProjectCapsule<'_>>) -> AnyElement {` → `shell.rs:369`
  - `        let titlebar = shell::titlebar(` → `main.rs:5270`
- **编辑块**：
  1. `titlebar` 参数表尾部（`drag: &DragArmed,` 之后）加 `on_project: impl Fn(&mut Window, &mut App) + 'static,`，并在函数体内 `let on_project: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(on_project);`（照抄 `rail` 在 426 行的同一写法）
  2. `project_pill` 增参 `on_click: Rc<dyn Fn(&mut Window, &mut App)>`，给 pill 加 `.id("project-pill").cursor_pointer().hover(|s| s.bg(rgb(PANEL)))`，并在 `.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())` 之后加 `.on_click(move |_, window, cx| on_click(window, cx))`
  3. `main.rs:5270` 调用处，在 `&self.titlebar_drag,` 之后传 `move |_, cx| { AppContext::update_entity(cx, &pill_view, |this, cx| { this.modal = Some(ModalKind::ProjectSwitch); cx.notify(); }); }`（`pill_view` 在调用前 `let pill_view = view.clone();`）
- **必须出现**：`on_project:`；`project-pill`；`ModalKind::ProjectSwitch`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`**必须全绿**（`shell.rs` 有 `titlebar_drag_arms_on_press_and_survives_rerender` 与 `every_view_has_label_glyph_and_key`，签名变了要同步改测试的构造调用——**这是唯一允许改测试的卡**，但只许改调用实参，不许改断言）；手工：点胶囊弹空模态，从胶囊按下拖动**不**移动窗口。
- **禁做**：不改窗口按钮逻辑；不改 `begin_window_move`；不改 rail。
- **预算**：读 ~180 行 / 改 ~25 行 / 输出 ≈10k。

---

#### B3 项目切换弹窗内容（EB3）

- **目标**：按行业分组的项目卡，点卡切项目。
- **前置阅读**：B1 新增的 `render_modal`；`main.rs` 3127–3160（`refresh_all_areas` / `select_project`）；`main.rs` 170–183（`struct ProjectItem` 字段，**已有 `session_count` / `asset_count` / `spec_count` / `root_dir` / `industry` / `industry_rev`，不要自己数**）。
- **锚点**：`ModalKind::ProjectSwitch` 所在的 `match` 分支（B1 写的占位，`grep -n "ProjectSwitch"`）
- **编辑块**：
  1. 新增 `fn render_project_switch(&self, view: &Entity<Self>) -> AnyElement`：按 `p.industry.clone().unwrap_or("未绑定行业包")` 分组，组头 `行业名 · N 个项目`；卡内四行：名称 + `当前` 徽标（`self.active_project == p.id` 时）、目录（`p.root_dir.as_deref().unwrap_or("—")`，用现有 `tail()` 截断）、`{p.session_count} 会话 · {p.asset_count} 资产 · {p.spec_count} 需求`、`rev {p.industry_rev}`；卡 `on_click` → 先关模态再 `this.select_project(id, cx)`。
  2. 底部一行：`当前项目：{name}` + 「关闭」按钮（`modal = None`）+ 「打开项目工作区」按钮（关模态 + `set_view(shell::View::Assets, cx)`）。
- **必须出现**：`fn render_project_switch(`；`select_project(`；`打开项目工作区`
- **验收**：`cargo check`；`cargo test`；手工两行业以上分组正确，切换后标题栏胶囊与资产页同步变。
- **禁做**：**不**直接写 `this.active_project = ...`（必须走 `select_project`）；不在弹窗里新建项目（原型放在行业页）。
- **预算**：读 ~120 行 / 改 ~70 行 / 输出 ≈12k。

---

#### B4 切项目后全量刷新 + 清空跨项目选择（EB4）

- **目标**：切换项目后不留上一个项目的选中态，各区域数据全换。
- **前置阅读**：`main.rs` 3126–3156（`refresh_all_areas` / `select_project`）；`main.rs` 3312（`refresh_orchestration` 已存在，**直接调用即可**）；`main.rs` 460–520（选择态字段全表）。
- **锚点**：
  - `    fn refresh_all_areas(&mut self, cx: &mut Context<Self>) {` → 3127
  - `                    this.active_project = project_id;` → 3146
- **编辑块**：
  1. `refresh_all_areas` 的 `match self.view` 里补 `shell::View::Orchestration => self.refresh_orchestration(cx),`（`Inbox` 分支已有 `refresh_inbox`，不要重复加）。
  2. `select_project` 成功分支 `this.active_project = project_id;` 之后加：`this.asset_selected.clear(); this.asset_detail = None; this.selected = None; this.messages.clear(); this.orch_selected_scope = None;`（字段名以你 grep 到的为准，缺失的跳过不写）
- **必须出现**：`asset_selected.clear()`；`orch_selected_scope = None`
- **验收**：`cargo check`；`cargo test`；手工：A 项目选 2 个资产 → 切 B → 资产仍是 B 的、选中数 0。
- **禁做**：不重写各 `refresh_*` 内部。
- **预算**：读 ~80 行 / 改 ~8 行 / 输出 ≈6k。

---

#### B5 项目作用域条（资产页）（EB5-a）

- **目标**：资产页顶部有统一的作用域条：`行业 › 项目 · 目录 · N 会话 · M 需求` + 两个跳转按钮。
- **前置阅读**：`render_assets` 开头（`grep -n "fn render_assets"` 后读 +80 行，**先报告现有项目 chips 的行区间再动手**）。
- **锚点**：由执行者第 1 步自己确定，并在输出里写明 `[anchor] 现有 chips 循环 → main.rs:NNNN (1 hit)`。
- **编辑块**：
  1. 新增 `fn project_scope_bar(&self, view: &Entity<Self>, current: shell::View) -> AnyElement`（`grep -n "fn render_assets"` 之前插入；`id` 用 `format!("scope-proj-{current:?}")` 需 `View: Debug`，若无则用固定 id `"scope-proj"`）。
  2. `render_assets` 顶部把现有 chips 循环整体换成 `self.project_scope_bar(&view, shell::View::Assets)`。
- **必须出现**：`fn project_scope_bar(`；`scope-proj`
- **验收**：`cargo check`；`cargo test`；手工切项目，作用域条计数同步。
- **禁做**：**只改资产页**（知识/编排由 B6/B7 各一卡）；不搬筛选控件进作用域条。
- **预算**：读 ~100 行 / 改 ~60 行 / 输出 ≈11k。

---

#### B6 项目作用域条（知识页）（EB5-b）

- 与 B5 同构：把 `render_knowledge` 顶部 chips 换成 `self.project_scope_bar(&view, shell::View::Knowledge)`。
- **前置阅读**：`grep -n "fn render_knowledge"` + 80 行。
- **必须出现**：`project_scope_bar(&view, shell::View::Knowledge)`
- **验收/禁做**：同 B5；**不得**修改 `project_scope_bar` 本身（那是 B5 的产物，只许调用）。
- **预算**：读 ~100 行 / 改 ~5 行 / 输出 ≈4k。

---

#### B7 项目作用域条（编排页）（EB5-c）

- 与 B6 同构，`shell::View::Orchestration`。
- **前置阅读**：`grep -n "fn render_orchestration"` + 80 行。
- **必须出现**：`project_scope_bar(&view, shell::View::Orchestration)`
- **验收/禁做**：同 B6。
- **预算**：读 ~100 行 / 改 ~5 行 / 输出 ≈4k。

---

### 6.3 批次 C：会话上下文（3 卡）

---

#### C1 新建会话弹窗 + 内核读 `name`（EC1）

- **目标**：能选项目、填名称、填目录地新建会话。**拆成两张子卡**，先 C1a（内核）再 C1b（界面）。

**C1a 内核 `session/new` 读 `params.name`**
- **前置阅读**：`endpoint.rs` 3208–3250（`new_session` 主体）；`grep -n '"新会话"' endpoint.rs` 必须确认**两处**（3240 与 4046），只改 3240。
- **锚点**：`    let sess = app.store.create_session(\n        "新会话",` → `endpoint.rs:3239-3240`
- **编辑块**（1 块）：`"新会话",` 改为 `params.get("name").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).unwrap_or("新会话"),`
- **必须出现**：`params.get("name")`
- **验收**：`cargo check -p apiarist-core`；`cargo test -p apiarist-core`（基线 146 通过）；补一条单测：`name` 传 `"需求评审"` 时 `create_session` 落库名称一致（写在 `endpoint.rs` 既有 `#[cfg(test)]` 区，命名 `new_session_honors_name_param`）。
- **禁做**：不动 4046 那处；不改 `resolve_project` / `assign_working_dir`。
- **预算**：读 ~120 行 / 改 ~5 行 / 输出 ≈7k。

**C1b 界面接上弹窗**
- **前置阅读**：`main.rs` 4320–4370（`create_session_with_industry` / `create_session`）；`main.rs` 5869–5880（「＋ 新建会话」按钮）；B3 的 `render_project_switch` 作为样式模板。
- **锚点**：`            let r = client.call("session/new", json!({})).await;` → 4334
- **编辑块**：
  1. `create_session_with_industry` 增参 `(name: String, project_id: String, working_dir: String)`，4334 改为 `let r = client.call("session/new", json!({ "name": name, "projectId": project_id, "workingDir": working_dir })).await;`（`working_dir` 为空串时内核走自动分配，**不要**在前端拼 `data_dir/workspaces`）
  2. `render_modal` 的 `NewSession` 分支新增 `fn render_new_session(...)`：名称输入（复用 `self.ind_rename_name` 同款 `TextInput` 构造方式）、项目只读显示当前项目、目录输入（留空=自动分配）、「创建」按钮调上面的函数并关模态。
  3. 「＋ 新建会话」按钮 `on_click` 改为 `modal = Some(ModalKind::NewSession)`。
- **必须出现**：`"projectId"`；`ModalKind::NewSession`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`；手工建两个会话挂不同目录，`session/list` 回读正确。
- **禁做**：不删 A9 留下的说明文案之外的东西；不改 `session/list` 解析。
- **预算**：读 ~150 行 / 改 ~70 行 / 输出 ≈12k。

---

#### C2 改绑工作目录（EC2）

- **目标**：会话检查器里「工作目录」旁有「改绑」，调 `_apiarist/session/workspace`。
- **前置阅读**：`main.rs` 13717–13733（检查器 `field_row("工作目录", dir)`）；`endpoint.rs` 3042 附近（`_apiarist/session/workspace` 参数与返回）；`main.rs` 4481–4505（`session/profile` 回读 `working_dir`）。
- **锚点**：`                    fields.push(field_row("工作目录", dir));` → `main.rs:13731`
- **编辑块**：
  1. 13731 之后插入一行「改绑」小按钮（`.id("rebind-dir")`，`on_click` → `this.modal = Some(ModalKind::RebindDir)`）。
  2. `render_modal` 的 `RebindDir` 分支新增 `fn render_rebind_dir(...)`：显示当前目录（只读）+ 新目录输入 + 说明「改绑后目录内免确认范围变化，历史授权记忆不迁移」+ 「保存」调 `_apiarist/session/workspace { sessionId, workingDir }`，成功后 `refresh_session_profile` 并关模态，失败把内核错误原文写进 `status`。
- **必须出现**：`"_apiarist/session/workspace"`；`RebindDir`
- **验收**：`cargo check`；`cargo test`；手工改绑到 `/tmp` 子目录成功、填相对路径时内核报错原文可见。
- **禁做**：不在视图层改 `sessions.working_dir`；不在前端做路径合法性判断（内核负责）。
- **预算**：读 ~140 行 / 改 ~60 行 / 输出 ≈12k。

---

#### C3 会话切换项目（EC3）

- **目标**：单个会话可换所属项目，不动全局 `active_project`。
- **前置阅读**：`endpoint.rs` 375–385（`_apiarist/session/project`）；C2 的检查器区域；B3 卡片样式。
- **锚点**：C2 新增的 `field_row("工作目录", ...)` 所在块（先 `grep -n "rebind-dir"`）。
- **编辑块**：
  1. 检查器加一行「所属项目」显示 `current.project_id` 对应项目名 + 「切换」按钮 → `modal = Some(ModalKind::SessionProject)`（需在 `ModalKind` 里加这个变体，同步 B1 的 `match`）。
  2. 对应 `render_modal` 分支：复用 B3 的项目卡列表，点卡调 `_apiarist/session/project { sessionId, projectId }`，成功后只刷新 `session/profile` 与 `session/list`。
- **必须出现**：`"_apiarist/session/project"`
- **验收**：`cargo check`；`cargo test`；手工：同一全局项目下两个会话可挂不同项目，`session/list` 回读一致，且 rail 徽标不变（全局项目未动）。
- **禁做**：不调 `select_project`；不改 `active_project`。
- **预算**：读 ~120 行 / 改 ~55 行 / 输出 ≈11k。

---

### 6.4 批次 D：`.apiarist` 项目私有目录（4 卡）

---

#### D1 内核 `project/scaffold`（ED1）

- **目标**：幂等地在项目目录建 `.apiarist/` 骨架并写 `project.json`。
- **前置阅读**：`endpoint.rs` 291–320（`project/create` 分支，作为新分支的写法定式）；`crates/apiarist-core/src/assets.rs` 100–140（怎么读 `project.root_dir` 与 `canonical()`）；`lib.rs` 15–43（`pub mod` 列表）。
- **锚点**：
  - `        "project/create" => {` → `endpoint.rs:291`（新分支插在它**上方**）
  - `pub mod paths;` → `lib.rs:31`
- **编辑块**：
  1. 新建 `crates/apiarist-core/src/project_dir.rs`：`pub fn scaffold(store: &Store, project_id: &str) -> Result<ScaffoldOutcome>`，`ScaffoldOutcome { dir: PathBuf, created: bool, wrote_project_json: bool }`；创建 `.apiarist/{industry/packs,knowledge/sources,orch/scopes,assets/scratch,trash/assets,audit,logs}`（`create_dir_all`）；`project.json` 存在则**不覆盖**（内容不同时写 `project.json.bak` 再返回 `wrote_project_json=false`）；`root_dir` 为空 → `bail!("项目未绑定工作目录")`。
  2. 同文件加 `#[cfg(test)]` 单测：连续调两次，第二次 `created == false` 且 `project.json` 字节数不变。
  3. `lib.rs` 的 `pub mod paths;` 之后加 `pub mod project_dir;`
  4. `endpoint.rs` 在 `"project/create" => {` 上方加 `"project/scaffold" => {` 分支：读 `projectId`，调 `project_dir::scaffold`，返回 `{ ok, dir, created }`。
- **必须出现**：`pub fn scaffold(`；`".apiarist"`；`"project.json"`；`"project/scaffold"`
- **验收**：`cargo check -p apiarist-core`；`cargo test -p apiarist-core` 新增单测通过；手工 `curl`/CLI 调两次端点，第二次 `created=false`。
- **禁做**：不在 `project/create` 里建目录（那是 D2）；不动 DB、不动 `SCHEMA_VERSION`。
- **预算**：读 ~120 行 / 改 ~90 行 / 输出 ≈13k（**这是本批最大的一张，超 13k 就把单测拆到 D1b**）。

---

#### D2 建项目自动 scaffold，失败不阻断（ED2）

- **目标**：新建项目后目录里就有 `.apiarist/`。
- **前置阅读**：`endpoint.rs` 315–320（`project/create` 成功返回）。
- **锚点**：`            match app.store.create_project_bound(name, root_dir, &pack_id) {\n                Ok(p) => result_frame(id, json!({ "project": p })),` → 315–316
- **编辑块**（1 块）：成功分支改为先 `let scaffold = crate::project_dir::scaffold(&app.store, &p.id);` 再返回 `json!({ "project": p, "warn": scaffold.err().map(|e| e.to_string()) })`（成功时 `warn` 为 `null`）。
- **必须出现**：`scaffold(`
- **验收**：`cargo check -p apiarist-core`；`cargo test -p apiarist-core`；手工把项目目录设成不可写 → 项目仍建成且 `warn` 有内容。
- **禁做**：不改 `project/create` 既有参数名与 `project` 字段；失败不回滚、不报错。
- **预算**：读 ~60 行 / 改 ~10 行 / 输出 ≈5k。

---

#### D3 行业包导出快照（ED3）

- **目标**：绑定/发布行业包后，项目 `.apiarist/industry/packs/<packId>-r<rev>.json` 出现快照。
- **前置阅读**：`endpoint.rs` 的 `"industry/bind"` 与 `"industry/publish"` 成功分支（`grep -n '"industry/bind"\|"industry/publish"'`）；`crate::industry::export` 或等价导出函数（`grep -n "pub fn export" crates/apiarist-core/src/industry.rs`）。
- **锚点**：由执行者第 1 步确定（两个分支的成功返回行），在 `[anchor]` 里报行号。
- **编辑块**（2 块，各在成功分支返回前插 3 行）：取项目 `root_dir` → 调既有导出函数拿 JSON → `std::fs::write` 到 `<root>/.apiarist/industry/packs/<packId>-r<rev>.json`；**任何失败只打 `eprintln!`，不影响返回值**。
- **必须出现**：`industry/packs/`；`eprintln!`
- **验收**：`cargo check -p apiarist-core`；`cargo test -p apiarist-core`；手工绑定后目录里能看到 JSON，内容与 `industry/export` 一致。
- **禁做**：不改包注册表；导出是**副本**；不新增端点。
- **预算**：读 ~140 行 / 改 ~15 行 / 输出 ≈8k。

---

#### D4 行业页显示 `.apiarist` 状态 + 初始化按钮（ED3 界面侧）

- **目标**：项目卡上能看到 `.apiarist` 是否就绪，未就绪可一键初始化。
- **前置阅读**：`main.rs` 10730–10770（项目卡渲染）；D1 的 `project/scaffold` 返回结构。
- **锚点**：`p.industry.as_deref().unwrap_or(` 所在的卡块（A7 已把它改成「未绑定行业包」，`grep -n "未绑定行业包" main.rs` 定位）。
- **编辑块**：
  1. 项目卡加一行 `.apiarist` 状态：`已就绪` / `未初始化`（状态来源先用 `project/scaffold` 的 `created=false` 判定，或简单按「是否已调用过」放入 `self.ind_scaffold_ok: HashSet<String>`）。
  2. `未初始化` 时显示「初始化目录」按钮 → 调 `project/scaffold { projectId }`，成功写 `status` 并刷新。
- **必须出现**：`未初始化`；`project/scaffold`
- **验收**：`cargo check -p apiarist-view`；`cargo test -p apiarist-view`；手工建项目 → 卡上出现「初始化目录」→ 点击后磁盘出现 `.apiarist/`。
- **禁做**：不在视图层写 `project.json`。
- **预算**：读 ~100 行 / 改 ~45 行 / 输出 ≈10k。

---

### 6.5 批次 E：原型对齐（5 卡，D 稳定后再做）

---

#### E1 资产搜索框 + 类型 chips（EE1）

- **目标**：资产页能按名称/路径/用途搜索，能按类型筛选。**内核已就绪**（`asset/list` 支持 `query` 与 `kind`，`endpoint.rs:1069-1074`），纯接线。
- **前置阅读**：`grep -n "fn render_assets"` 后读 +120 行（筛选行现状）；`grep -n "fn load_assets"` 读 +40 行（参数装配）。
- **锚点**：执行者第 1 步确定并报告。
- **编辑块**：1) `load_assets` 的 `params` 里加 `query` 与 `kind`（来自两个新字段 `asset_query: String` / `asset_kind_filter: String`，需在字段区与初始化区各加一行——**这是 3 个编辑块**）；2) 筛选行加输入框 + 5 个类型 chip（code/data/doc/script/binary）。
- **必须出现**：`"query"`；`asset_kind_filter`
- **验收**：`cargo check`/`cargo test`；手工搜「报告」只剩匹配项。
- **禁做**：不在前端过滤（内核已支持）；不改分页逻辑。
- **预算**：读 ~180 行 / 改 ~50 行 / 输出 ≈12k。

---

#### E2 资产排序（EE2）

- **目标**：可按最近/大小/名称排序。内核无 sort 参数 → **前端排序**（在当前页数据上）。
- **前置阅读**：`load_assets` 与列表渲染（`grep -n "self.assets"`）。
- **锚点**：执行者确定。
- **编辑块**：加 `asset_sort: String` 字段 + 三个 chip + 在渲染前对 `self.assets` 的克隆排序（`sort_by`，`size` 是 `Value`，用 `as_i64().unwrap_or(0)`）。
- **必须出现**：`asset_sort`
- **验收/禁做**：同 E1；**不要**给内核加 sort 参数。
- **预算**：读 ~100 行 / 改 ~35 行 / 输出 ≈9k。

---

#### E3 命令面板补三条动作（EE3）

- **目标**：Ctrl+K 能「切换项目 / 新建会话 / 改绑目录」。
- **前置阅读**：`palette.rs` 全文件；`main.rs` 的 `run_palette_action`（`grep -n "fn run_palette_action"`）。
- **锚点**：`PaletteAction::` 的 `enum` 定义（`palette.rs:6-14`）与 `run_palette_action` 的 `match`。
- **编辑块**：1) `PaletteAction` 加 `OpenModal(crate::ModalKind)`；2) `default_items()` 加三条；3) `run_palette_action` 加分支 → 设 `self.modal` 并返回 `true`。
- **必须出现**：`OpenModal`；`ModalKind::`
- **验收**：`cargo check`；`cargo test`；手工三个动作都能开对应弹窗（C 批完成后才全部可用，**本卡可提前合并**）。
- **禁做**：不改过滤逻辑。
- **预算**：读 ~80 行 / 改 ~20 行 / 输出 ≈7k。

---

#### E4 Slash 菜单（EE4）— **探索卡，先不实现**

- **第 1 步（只做这一步）**：读输入区的 `InputEvent::Change` 处理（`grep -n "InputEvent::Change"`），列出「候选来源端点」（`capability/list`、`knowledge/spec/list`）实际返回字段，输出一份 ≤40 行的实现方案（在哪插下拉层、如何定位、如何用方向键选）。
- **第 2 步**：等人工确认方案后另开实现卡。**本卡禁止改代码。**
- **预算**：读 ~200 行 / 改 0 行 / 输出 ≈6k。

---

#### E5 编排 Worker 抽屉（EE5）— **探索卡，先不实现**

- **第 1 步（只做这一步）**：读 `render_orchestration` 的 Task 行渲染 + `orchestration/task/list` 返回结构，回答四问：私有上下文在哪取、claim/verdict 字段名、产物在哪、抽屉该挂在哪一层。输出 ≤40 行方案。
- **第 2 步**：同上，等确认。**本卡禁止改代码。**
- **预算**：读 ~200 行 / 改 0 行 / 输出 ≈6k。

---

## 7. 卡片落地到 `TK` 与自检

现有编排器 `scripts/fix-unwired-orchestrator.py` 的 `TK` 字段与本规范一一对应：

| 本文 | `TK` 字段 |
|---|---|
| 前置阅读 | `files` + 写进 `spec` 首段（"先读 X–Y 行"） |
| 锚点 | `anchors`（逐字；多命中的在 `spec` 里注明要带几行上下文） |
| 必须出现 | `must_contain` |
| 编辑块数 | `min_edits` |
| 验收 | `accept` |
| 禁做 | `guard` |
| 目标 + 编辑块 | `spec` |

落地纪律：

1. **每张卡单独一次编排调用**，`CTX_BUDGET=28000`、`MAX_TOKENS=12000` 保持原值即可（本规范的卡单卡输出预期 3–13k，留足余量）。
2. `--validate` 必须先跑；锚点在 `6f28d81` 上 0 命中的卡**不准进队列**。
3. 并发保持 3；同一文件的卡（A1/A2/A4/A5/A6/A8/A9/A10 全在 `main.rs`）**必须串行**，否则补丁互相踩行号。

### 7.1 卡片规模自检表

| 卡 | 编辑块 | 目标代码行 | 跨文件 | 预算(k) | 判定 |
|---|---|---|---|---|---|
| A1 | 3 | ~12 | 1 | 7 | OK |
| A2 | 2 | ~20 | 1 | 8 | OK |
| A3 | 1 | 2 | 1 | 3 | OK |
| A4 | 1 | 3 | 1 | 4 | OK |
| A5 | 3 | ~8 | 1 | 5 | OK |
| A6 | 4 | 4 | 1 | 4 | OK |
| A7 | 3 | 3 | 2 | 3 | OK（都是 1 行改） |
| A8 | 3 | 3 | 1 | 4 | OK |
| A9 | 2 | ~30（多为删） | 1 | 6 | OK |
| A10 | 1 | 2 | 1 | 3 | OK |
| B1 | 5 | ~60 | 1 | 11 | 偏大 → 超时拆 B1a（容器）/B1b（Esc） |
| B2 | 3 | ~25 | 2 | 10 | OK |
| B3 | 2 | ~70 | 1 | 12 | 偏大 → 超时拆「分组列表」/「底部三按钮」 |
| B4 | 2 | ~8 | 1 | 6 | OK |
| B5–B7 | 2 | ~60/~5/~5 | 1 | 11/4/4 | OK |
| C1a | 1 | ~5 | 1 | 7 | OK |
| C1b | 3 | ~70 | 1 | 12 | 偏大 → 超时拆「参数改造」/「弹窗 UI」 |
| C2/C3 | 2 | ~60/~55 | 1 | 12/11 | 偏大 → 同上 |
| D1 | 4 | ~90 | 3 | 13 | **最大**，超时拆 D1a（模块+单测）/D1b（端点+lib） |
| D2/D3/D4 | 1/2/2 | ~10/~15/~45 | 1/1/1 | 5/8/10 | OK |
| E1/E2/E3 | 3/2/3 | ~50/~35/~20 | 1 | 12/9/7 | OK |

**判据**：任一张实际输出 >18k 或两次「没有输出编辑块」→ 按上表右列拆，**不要加 retries**。

---

## 8. 验收走查（10 分钟，按批次累积）

1. Ctrl+K：面板**居中**、有遮罩；能搜到「归档」「模型」；三条动作能开弹窗（A2/A3/E3）。
2. 编排页点一张 Scope 卡 → 参数坞出现真实参数（A1）。
3. 标题栏点胶囊 → 按行业分组 → 切项目：会话列/资产/知识/编排/收件箱徽标全变，旧选中清空（B2/B3/B4）。
4. 「＋ 新建会话」→ 选项目、填名称、填目录 → 会话归属与目录正确（C1）。
5. 检查器「工作目录」→ 改绑 → 目录更新且重启后仍在（C2）。
6. 批量删除 2 个资产 → 收件箱出现 2 条审批项，资产不立刻消失（A5）。
7. 新建项目到 `~/tmp/apiarist-proj-x` → 磁盘出现 `.apiarist/` 与 `project.json`（D1/D2）。
8. 行业页绑定包 → `.apiarist/industry/packs/` 出现 JSON（D3）。
9. 未绑行业包的项目，标题栏与行业页都显示「未绑定行业包」，不再出现 `core-base`（A7）。
10. 内核浮层路径是 `…/apiarist.db`（A8）。

## 9. 本轮明确不做

- P2 分库（`.apiarist/apiarist.db` 取代全局库）：需 ADR + 迁移脚本。
- 审计按项目过滤（B5）与 `project/delete` 级联（B12）：内核变更，见 §3.1。
- 项目目录改绑：`project/update` 不存在，先定语义。
- 重排 rail（是否把「资产」从 rail 拿掉）：等界面稳定再定。
- 引入 `gpui_component::dialog`：弹窗继续自绘。
- 新建项目弹窗（原 EE6）：与原型略有出入，属增强，暂不做。
- 消息级操作（重试/编辑/删除消息）、拖拽入文件、系统目录选择器：属新能力，另立需求。
