# 「会话」Tab 剩余问题修正计划（本地模型批量派发）

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 依据：`session-tab-gap-checklist.md`（102 项，已修复 19、剩余 83）与
> `session-tab-prototype-vs-actual-r3.md` §16（核实结论、根因 A/B、R1 复现）。
> 派发机制：`scripts/run_card.py` + `scripts/cards/*.json`（SEARCH/REPLACE 块、锚点唯一、
> `cargo check -p <crate>` + `cargo test -p <crate>` 门禁、失败自动回滚）。
> 端点：`http://localhost:8000/v1`，模型 `radiance`；**输入 ≤120k tokens、输出 ≤6k tokens**
> （跑卡时设 `APIARIST_CARD_MAX_TOKENS=6000`）。

## 1. 前置裁定（不可派发，必须先定）

| # | 待裁定 | 影响 | 建议 |
|---|---|---|---|
| D1 | 结构化消息卡的**内核生产者**是否补齐（`kind=plan/spec/dispatch/verify/approval` 目前无生产者，`kind` 枚举无 `skill`） | 决定根因 A 修完是否有数据 | **已裁定（2026-12-04）：本期不补生产者**，只修视图解析（门控按 `role` **或** `kind`）；生产者另立任务。**2026-12-05 用户确认 D1 全面解除**（「以完成、完善功能为目标」），W20 补 `approval` 生产者、W21 补 `plan`、W22 把余下五类按降级裁定删除、W23 补 `permission/resolved` 广播总线。§2「禁止派发」的对应条目同步作废（§30.1） |
| D2 | #138 `ModalKind::SessionProject` 删死代码还是补入口 | 决定 J7 是删除卡还是 UI 卡 | **已裁定（2026-12-04）：删除死代码**（原型无「会话换项目」），W2 J7 已执行 |
| D3 | 跨会话授权：采纳「不按会话过滤 + 卡片补会话标识 + 点击跳转」（§16.6.6 建议） | 决定 #137 与面板卡的方向 | 建议采纳；若改为过滤，必须同时修 #137 |
| D4 | 富文本（#60）、头像（#44）、倒计时（#50）等增强是否本期做 | 决定 W6 是否入列 | 建议本期只做 #60 最小富文本（代码块/换行），其余延后 |

## 2. 可派发性分级

- **可派发（机械、有确定验证）**：解析门控修正、字段补齐、纯函数抽取 + 单测、状态字段新增、
  按锚点插入渲染块、删除死代码、快捷键分支新增。
- **需先拆解再派**：涉及 2 个以上模块协同的（如 tool 卡「内核 tool_json → 视图 payload → 渲染」三段）
  由编排者切成 2–3 张单文件卡。
- **禁止派发（编排者/强模型做）**：改 RPC 语义、新增数据库迁移、并发语义改动、`unsafe`。
  原列于此的**「内核生产者补齐（D1）」已于 2026-12-05 全面解除**（W20 / W21 / W22 已执行，§30.1）。
  **「`Broker::with_store` 推 `permission/resolved`」W23 复核后仍裁定不做**，但理由已换：不再是「缺 `out_tx` 管线」（广播总线已建、管线现在存在），而是它发生在 `open_port()` **之前**、物理上没有连接可推（§30.4）。

## 3. 冲突组（同一组不得同波派发）

| 组 | 文件 | 说明 |
|---|---|---|
| G1 | `crates/apiarist-view/src/ui/helpers_parse.rs` | 根因 A/B 解析侧 |
| G2 | `crates/apiarist-view/src/ui/app/context_tool_status.rs` | 实时 tool 消息、rail 徽标 #137 |
| G3 | `crates/apiarist-view/src/permission_state.rs` + `ui/app/doc_view_state.rs` | R1 视图侧重建 |
| G4 | `crates/apiarist-view/src/ui/app/init_events.rs` | 快捷键 #105/#107/#108/#110 |
| G5 | `crates/apiarist-view/src/ui/app/session_render.rs` | 会话列 #1/#7/#8/#10/#11/#12/#16 与头部 #19–#31 |
| G6 | `ui/app/overlay_render.rs` + `menu_render.rs` + `modal.rs` | 弹窗 #78/#79/#83/#86/#87/#138 |
| G7 | `crates/apiarist-view/src/ui/app/palette.rs` + `src/palette.rs` | 命令面板 #92/#96–#101/#103 |
| G8 | `ui/app/message_card_*.rs` | 消息流 #44/#48/#50/#54/#60/#61 |
| G9 | `ui/app/inspector_*.rs` | 检查器 #70/#76 |
| G10 | `shell/*` + `ui/types/session.rs` | #29/#119/#117/#124/#130 |
| G11 | `crates/apiarist-core/**` | 内核侧（本期不派发） |

## 4. 波次表（每波 ≤4 卡，同波跨组）

| 波 | 卡 | 组 | 内容 | 验收要点 |
|---|---|---|---|---|
| W1 | J1 | G2 | #137 `needs_input_count()` 改为按会话统计待裁定授权 | 单测：非当前会话 pending 计入；当前会话口径不变 |
| W1 | J2 | G3 | #139 视图侧：重连合并改为「以内核为准重建」（新增 `rebuild_permissions` 纯函数 + 单测） | 单测：内核不再返回的 id 被清掉；`load_persisted_state` 调用它 |
| W1 | J3 | G1 | 根因 A：`parse_messages` 的 payload 门控从「按 `role`」改为「`role` **或** `kind` 命中」 | 单测：`role=assistant + kind=approval` 能解析出 payload |
| W1 | J4 | G4 | #110 重命名弹窗内 Enter 提交（订阅 `rename_state` 的 `PressEnter`） | 单测或人工：Enter 走 `submit_rename_session`；Esc 不提交 |
| W2 | J5 | G1 | 根因 B：解析 `tool_json`（`name/arguments/ok`）填入 `MessageItem.payload` | 单测：带 `tool_json` 的 tool 行能解析出工具名与参数 |
| W2 | J6 | G2 | 根因 B：实时 `tool/update` 消息补 `payload` 与 `created_at` | 单测：实时 tool 消息不再退化为纯文本、页脚有时钟 |
| W2 | J7 | G6 | #138 删除 `ModalKind::SessionProject` 死代码（需 D2 裁定删除） | `cargo check` 无引用；`menu_render.rs` 同步清理 |
| W2 | J8 | G4 | #105 Ctrl/Cmd+N 新建会话快捷键 | 单测或人工：触发打开新建会话弹窗 |
| W3 | J9–J12 | G5 | 会话列：#1 搜索占位符、#7 目录末段 + 相对时间、#10 「×」title、#11 归档计数、#16 目录末段 | 每卡单测覆盖纯函数（时间/末段提取） |
| W4 | J13–J16 | G5 | 头部：#20 目录 pill、#24 Spec pill、#26 未确认改动可点击、#28 临时资产 pill | 渲染块 + 跳转回调；不新增 RPC |
| W5 | J17–J20 | G5 | composer：#33 模型 chip、#34 工具 pill、#39 busy 提示条、#40 空态建议 | 纯渲染卡，禁改 `do_send` |
| W6 | J21–J24 | G8 | 消息流：#60 最小富文本、#61 空态建议、#48 MCP 来源标签、#50 已裁定态可达 | 富文本走纯函数 + 单测；禁引入新依赖 |
| W7 | J25–J28 | G6/G7 | 弹窗与面板：#83 Spec 选择器、#86 关于、#87 资产清单、#98 模型探活条目 | 每卡单文件；不新增 RPC 方法名 |
| W8 | J29–J32 | G9/G10 | 检查器与状态：#70 装配页升级按钮、#76 检查器内绑定 Spec、#29/#119 检查器显隐开关、#130 unread | 状态字段卡需同步 `init_state.rs` 与测试构造 |
| W9 | J33–J35 | G5/G4/G11 | 会话列排序与键盘：#8/#117 排序（active/name/assets）+ 持久化、#136 装配页改绑目录入口、#106/#107/#108/#122 Esc 逐层关闭 + 斜杠 Tab/Enter | 排序必须是可单测纯函数；#136 只复用 `open_rebind_dir_modal`，不新增 RPC；键盘改动只动 `init_events.rs` 一个冲突组 |
| W10 | J36–J37 + 手写 | G7/G5/G6 | 命令面板与头部收尾：#99 Skills 直达、#100 会话跳转（含面板限高滚动）、#19 头部状态点同源、#27「改动已确认」pill、#38 输入框占位符 | 新动作**必须有构造点**（否则 clippy dead_code 拦下）；`#[rustfmt::skip]` 单行长句内禁写 `//`；派发回滚必须是快照而不是 `git checkout --` |
| W11 | J38–J40 + 手写 | G8/G2/G5/G10 | 消息卡与上下文收尾：#47 ARGS/RESULT pretty JSON、#25 上下文用量条、#44 assistant 头像、#35 composer 安全边界 pill、#12 会话列收起（状态 + 持久化 + 渲染门） | **新文件由编排者创建**，卡只做委托接线；三卡 `files_allow` 互不相交；跨文件的状态接线不派发；`view_state` 新键的 round-trip 用例必须取**非默认值** |

| W12 | J41 + 手写 | G5 | 授权档位收尾：#36 三档从头部搬到 composer（原型 2084–2085 的 `.comp-top` 顺序）、#37 档位说明与硬边界的 tooltip 入口；#31 / #89 / #103 为核实更正 | 档位值/文案必须出自**内核门控代码**而非原型文案（原型写「AI 判断」与本仓实装名实不符）；`AUTH_MODES` 要与内核 `sessions.auth_mode` 的 CHECK 一致；tooltip 只能挂 `Button`；`#36` 搬移后点击仍走 `set_auth_mode` → `session/auth_mode`，不得新增 RPC |
| W13 | J42–J44 + 手写 | G7/G4/G5/G9 | 斜杠菜单 / 面板 / 装配页收尾：#122 desc 参与过滤并在菜单显示、#101 贡献命令预填 `/slug `、#21 改绑弹窗预填当前目录 + no-op 守卫、#129 `pack_rev_badge` 修订徽标；#2 / #14 核实更正；#91 正文侧逐行渲染 | 卡面必须写死「自由函数**不得**写进 `impl` 块」；`&mut Window` 穿通要同步 G4 拦截器 + G6/G7 面板 + G9 检查器四类调用点；`must_contain` 只打 WARNING，**半张卡必须人工核验**；`<300` 行门禁靠拆职责文件而不是压缩可读性 |
| W14 | J45 + 手写 | G6/G5 | 弹窗与头部收尾：#84 改动预览弹窗（目录聚合 + 文件列表 + 单文件 diff + 就地确认/驳回）、#24 Spec pill 就地绑定（点击开 SpecPicker、判据改 `overlay.spec_bound`）、#79 改绑弹窗补标签与常驻规则、#90 停机全屏补说明与重启中态；#128 核实更正 | `changeset/list` **不返回** `before_text/after_text`，弹窗必须按需 `changeset/get`，不要在客户端重算 diff；新文件测试模块带 `crate::ui::*` 时禁用 `use super::*`（`test` 宏递归）；`overflow_y_scroll` 要先 `.id()` 变 Stateful；零新增 RPC |
| W15 | J46 + 手写 | G5/G9 | 新建会话与设置收尾：#78 弹窗补项目选择（按当前行业过滤）/ 装配预览 / 模型服务端点选择，提交带 `projectId` + `providerRef`；#121 设置「恢复默认」（schema 默认值转补丁）；#125 / #127 核实更正 | 内核 `session/new` 只接受 `providerRef` 并取该端点**首个模型**，不要向用户承诺逐模型选择；`schema[].default` 是**字符串**，按 `kind` 解析且坏值跳过；恢复默认必须走 `settings/update` 校验，不能直接改本地镜像 |
| W16 | J47 + 手写 | G2 | 多会话流式与授权残留收尾：#124 切走的会话继续攒流式预览（`StreamAccum` + `stash`/`restore`），切回原样回填；#139 reply 失败按内核 pending 重建卡片；剩余 15 项复核后全部维持阻塞登记 | 流式增量必须按 sessionId 分流，**回执也要按会话归属取缓冲**，否则后台轮次的正文会被塞进当前会话；`apiarist_view.rs` 已 299/300 行，新字段只能挤 1 行注释；`Err` 分支不要匹配内核中文文案，改调 `permission/requests` 重建 |
| W17 | J48 + 手写 | G4 | #42 输入框结构性改造：`input_state` 从单行 `Entity<InputState>` 换成多行 `Entity<TextareaState>`，渲染换 `Textarea::new().w_full()`，`.rows(2)` 对齐原型，占位符照抄原型文案（#38 口径作废）；斜杠判定抽成 `ui/slash_query.rs` 纯函数 | `InputState` / `TextareaState` 是同一泛型 `InputBaseState<Mode>` 的别名，**API 全等**，改类型只需改 4 处声明；多行框**必须** `.submit_on_enter(true)`，否则 Enter 也变成插换行、发送键直接失灵；`init_events.rs` 的 `search_state` / `rename_name` 仍是 `InputState`，import 不能整行替换 |
| W19 | J49 + 手写 | G4 | IME 合成期 Enter 守卫（新增 `ui/composer_ime.rs::ime_composing`，`PressEnter` 分支早退）+ 输入框行为级无头测试 `ui/tests_composer_ime.rs`（6 个 `#[gpui::test]`）；同时裁定**部分解除 D1** | 合成态判据取公开口 `EntityInputHandler::marked_text_range`，不必碰 `pub(super) ime_marked_range`、不改上游；`gpui`（=gpui-pre）是 **dev-dependency**，生产代码只能经 `gpui_kit::*` 取 `EntityInputHandler` |
| W20 | J50 / J51 + 手写 | G2 | **内核 `approval` 生产者**（#48）：schema v20 给 `messages` 加 `dedup_key` 部分唯一索引；`permission/approval_card.rs` 在请求产生时即落 `kind="approval"` 会话流卡（pending），`reply` / 超时 / 取消 / 重启过期全部 **UPDATE 同一行**落终态；视图 `approval_settle.rs` 在点按钮后**就地结算** | 走 **Codex 式**（请求产生即落 pending + 重连可重建读路径），不改 Broker 阻塞执行流、零新增 RPC / JSON 字段 / 依赖；`permission_requests` 仍是唯一真值源，`messages` 只承载展示行；卡面状态字面量按视图**既有契约**（`pending/once/session/denied/timeout`）产出，不是反过来改 UI |
| W21 | J52 + J53 + 手写 | G2 | 内核 `plan` 生产者：schema **v21** 会话级单例表 `session_plan` + 内建工具 `update_plan`（全量替换）+ `session/load` 把清单**投影**成尾部 `kind="plan"` 行（#45）；**视图零改动** | §26.1 裁定 plan「不是消息」，故不进 `messages`：投影只在 `session/load` 响应里做，`list_messages`（模型上下文源）永不出这行；投影行 `id` 固定 `-1` 与自增正整数天然互斥 |
| W22 | J54 + 手写 | G3 | §26.1 的另一半：`spec` / `dispatch` / `verify` / `summary` / `skill` 五张**死卡降级删除**（#51 / #52 / #53 / #54 / #55）——`CardKind` 12 → **7** 变体、`message_card_special.rs` 整文件删除、payload 门控词表 9 → **4**；**内核一行未改** | 这五类内核**零生产者**，渲染分支从未拿到过一个字节的数据，留着只会把落库正文**伪装**成结构化卡；降级 = 已降级 kind 统一落 `CardKind::Text` 正文气泡，`/compact` 的 `[前文摘要]` 随即正常按正文显示——既不需要新 kind，也不需要动历史数据（D4） |

| W23 | J55 / J56 / J57 + 手写 | G11 | **D1 全面解除后的第一波内核改动**（#139）：`Broker` 新增权限通知**广播总线**（`out: broadcast::Sender<String>` + `subscribe()`），`reply` 成功与超时/取消收尾都把 `permission/resolved` 推给**每一条**已连 WS（`endpoint/ws.rs` 每连接一个接收端），`reason` 由二值扩为 `resolved` / `timeout` / `cancelled`；顺带 #50② 把视图 `cancelled` 从「已拒绝」拆成独立档位「已取消」 | 多播形状必须**照抄编排 outbox**（未握手不发、`Lagged → continue`），**不自创第二套**；广播范围含发起 `reply` 的那条连接——它本地已按 RPC 应答移除卡片，重复移除幂等无害；启动过期（`Broker::with_store`）**仍不推帧**，靠首个 `permission/requests` 永不返回脏 pending 收敛，**不要**为此加补推队列或环形缓冲回放 |
| W24 | J58 / J59 + 手写 | — | **会话未读 #130 全链路**：schema **v22** 给 `sessions` 加阅读游标 `last_read_at`（建列即 `UPDATE ... SET last_read_at = updated_at` 回填）；新 RPC `session/mark_read`（`Store::mark_session_read`，**只写游标不碰 `updated_at`**）；`session/list` 出参加 `unread_count`＝游标之后的**非 user** 消息条数；视图 `ui/session_unread.rs::unread_badge` 纯函数渲染徽标，`select_session` 与「当前会话本轮结束」两处上报 | **未读口径钉在内核**：`role != 'user' AND created_at > last_read_at`（严格大于——同秒落库算已读，宁少报不虚假），视图只渲染不计数；`NULL` 游标＝从未打开＝全未读，故**迁移必须回填**否则老库升级即红点风暴；**不用 `message_count` 冒充未读数**；徽标只加在名字行（`.flex().gap_1()` 包一层），选中会话不显示，失败按次要失败降级 |
| W25 | J60 / J61 + 手写 | G8 / G9 | **纯视图收尾 5 项**（#91 文档区侧栏 + #92 / #96 / #99 命令面板 + #85 改判）：新增 `ui/types/doc.rs::DocPaneState` 收拢文档 tab 状态、`ui/app/doc_side/`（`mod` / `fields` / `cards` / `pane` / `tests`）渲染原型 `dv-side` 的**六张元信息卡**、`PaletteAction::OpenSpecContext` 直达知识页 Spec 页签、「设置」统一改名「治理设置」；**内核零改动、零新增 RPC / JSON 字段 / 依赖** | **#91 的「侧栏没有数据源」与 #99 的「必须动内核」都是过期判决**（§32.1）：前者把 `dv-side` 读成了文件列表、实际字段全在 `asset/list` 行 + `asset/get` 的 `detail`；后者忽略了 Spec 的事实源本就在知识页。侧栏取数纪律：**`0` 不算缺失**、「详情未加载」≠「内核说没有」、资产行不在就**整块不画**、异步详情**按 id 比对**防串台 |
| W26 | J62 / J63 / J64 + 手写 | — | **`#50①` approval 倒计时——102 项收口**（**D4 于 2026-12-05 经用户裁定解除**）：内核 `permission/ask.rs` 把等待上限抽成 `APPROVAL_TIMEOUT_SECS = 300`，落卡时算 `expiresAt`（epoch 毫秒）写进卡片 **payload**（**不建 schema 列**）；`resolved_frame` 增加 `status` 参数；视图新增 `ui/approval_countdown.rs`（`countdown_text` / `has_live_countdown` 纯函数）与 `ui/app/approval_tick.rs`（秒级 tick），pending 卡多画一行「还剩 N 秒」，`init_task.rs` 的 `permission/resolved` 顺带改写会话流卡片 | **秒数只有一份、长在内核**，视图只读 `expiresAt` 不回算；**到点不自行判超时**——`left <= 0` 只说「即将按超时处理」，终态一律由内核广播驱动，`reason=resolved` 且缺 `status` 时视图**故意不猜**档位；老数据无 `expiresAt` → **整行不画**；tick 由 `has_live_countdown` 开关、无活卡自摊，不留常驻定时器。**两张卡首跑皆因卡面缺陷失败**（§33.2 / §33.3：调用形状没锁死、`serde_json` 键序被 `preserve_order` 的 feature 统一掀翻） |
| W27 | 未派发 + 手写 | — | **对标引出的两处收口**（§34）：① 内核 `AskResult` 增 `Timeout` 变体、`tools/auth.rs` 增 `DenyReason::{Refused, TimedOut}`——超时回执不再谎称「用户拒绝了此操作」；核实「超时后同一 scope 可重新开单」**成立**并加单测焊住 ② 治理设置数值项按 Pega stepper 口径补「**可键入 + 档位预设**」（`ui/app/settings_numeric.rs`），**滑杆仍不做**、零新增依赖 ③ `ApiaristView` 设置页六个散字段收进 `settings::SettingsPanel`（`apiarist_view.rs` 299 → 295）、`test_permissions.rs` 按「grants / 请求队列」拆两片 ④ 研究文档 `docs/research/agent-ux-benchmarks.md` 落地，`AGENTS.md` 补两条纪律（审批通道超时须 > 300s、颜色先入语义 token 且禁 `rgb(常量)`） | **超时 ≠ 拒绝**（教训 120：折叠成因的回执会让模型放弃本可重发的请求）；**贴线文件先收拢再加分**（121）；**回写输入框要挑时机**（122：`inputs_stale` 一次一对齐，否则吃掉用户半截键入）；**工具缓存 ≠ 磁盘**（123：改前抄快照、改后 `diff` 核对）。本波**零派发**——可机械化的部分与被测代码同生于一次判断，gpui 渲染路径本仓无 harness（§34.4） |

## 5. 单卡规格（沿用 runner 字段，映射 7 段式）

- `goal`（唯一目标）/ `facts`（现状证据，逐条带文件:行号与真实字段名）/ `where`（改动边界）
- `blocks_hint`（期望编辑块，逐块给出可照抄的代码形状）/ `forbid`（禁改清单）
- `must_contain`（验收标记，runner 会 grep）/ `max_blocks`（≤4）
- `read`（锚点 + 前后行窗口，**锚点必须在文件里恰好命中一次**）
- `files_allow`（白名单，≤2 文件）、`crate`、`mode: "patch"`
- 硬约束：单卡 1–2 文件、1–3 个可独立 `cargo check` 的函数、改动 ≤400 行；
  不写 `unwrap/expect/panic`（生产代码）、不新增依赖、不改 RPC 方法名与 JSON 字段。

## 6. 派发与验收流程

1. **起点必须干净**：当前工作区有未提交改动（代码 + 文档），先提交或 `git stash`，
   再 `git checkout -b refactor/session-tab-w1`。
2. **锚点预检**：`python3 scripts/run_card.py --card Jx --dry-run`，确认提示词生成成功
   （锚点失效会直接报错）；抽查提示词里的行号窗口是否覆盖完整函数体。
3. **正式跑**：`APIARIST_CARD_MAX_TOKENS=6000 python3 scripts/run_card.py --card Jx`
   （自动贴补丁 → `cargo check -p crate` → `cargo test -p crate` → `must_contain` 校验；
   任一失败自动回滚）。失败两轮即停，改为编排者手写。
4. **人工语义核验（必做）**：编译通过 + 字面标记**会放过半成品**。逐卡核对：
   调用链是否真接通、新增分支是否被实际路径命中、是否引入静默吞错。
5. **波末门禁**：`cargo test --workspace`（基线 239，只增不减）、`cargo fmt --all -- --check`、
   `cargo clippy --workspace --all-targets -- -D warnings`、`bash scripts/check_rs_lines.sh`、
   `python3 scripts/unwrap_scan.py --gate`。
6. **回写**：勾选 checklist 对应项、更新判定标签与头部统计、更新 r3 §16 结论、
   基线变化同步 `AGENTS.md`。

## 7. 风险与回滚

- **锚点漂移**：每波前重新校验锚点；上一波改动过同一文件时必须重算 `read` 窗口。
- **半成品**：模型可能只改一半（尤其跨函数调用链）→ 靠第 6.4 步人工核验拦截，
  不合格即 `git checkout --` 回滚重跑，不在损坏文件上打补丁。
- **同波冲突**：同组文件禁止同波；每波 ≤4 卡。
- **行为越界**：卡片 `forbid` 必须显式写「不改 do_send / 不改 RPC / 不新增依赖 / 不改既有分支逻辑」。
- **基线回退**：任何波末门禁失败，整波回滚，不留部分合入。

## 8. W1 执行记录（2026-12-04）

| 卡 | 方式 | 结果 | 语义核验 |
|---|---|---|---|
| J1（#137） | 本地模型派发 | 通过（2 块） | `pending_session_count()` 去重非空 `session_id`、跨会话统计；`needs_input_count()` 委托；3 个单测 |
| J2（#139 视图侧） | 本地模型派发 | 通过（6 块） | `rebuild_permissions()` 先 clear 再 upsert；旧 `merge_permissions` 已彻底移除（无 dead_code）；单测改为断言新语义 |
| J3（根因 A） | **编排者手写**（模型首轮编译失败并触发回滚） | 通过 | 门控改为 `role` **或** `kind` 命中同一白名单；单测放新建 `ui/tests_parse.rs`（`helpers_parse.rs` 已 295 行，无法再加测试模块） |
| J4（#110） | 本地模型派发（`--no-revert`） | 通过（3 块） | `init_events.rs` 订阅 `rename_name` 的 `PressEnter`（非 secondary / shift）→ `submit_rename_session(cx)`；`init.rs` 调用点同步 |

波末门禁：core 163 + 集成 6 + view 72 + doctest 2 = **243**；fmt / clippy `-D warnings` / 行数 / panic 扫描全绿。
基线已同步 `AGENTS.md`（239 → 243）。

### 教训（必须写进派发纪律）

1. **runner 失败回滚会把目标文件 `git checkout --` 到 HEAD**。在脏工作区（含未提交改动）会**直接毁掉既有改动**——
   J3 失败时就把 `helpers_parse.rs` 的未提交改动打回了 HEAD（已从 `/tmp` 备份恢复）。
   因此：**派发前必须备份目标文件 + `git diff > patch`**，或先提交；脏工作区下一律加 `--no-revert` 并人工恢复。
2. **runner 不跑 `cargo fmt`**：每张卡跑完必须补 `cargo fmt --all`，否则波末 fmt 门禁会红。
3. **单文件 300 行门禁会挤掉测试**：`helpers_parse.rs`（295 行）、`init_events.rs`（283 行）都装不下测试模块，
   需把测试放到 `ui/tests_*.rs` 这类独立测试模块并登记 `mod`（本次新增 `ui/tests_parse.rs`）。
4. **模型首轮失败不要硬retry**：J3 的失败是编辑形状问题（`&str` 不能 `|`），编排者手写更快且可预期。

## 9. W2 执行记录（2026-12-04）

| 卡 | 方式 | 结果 | 语义核验 |
|---|---|---|---|
| J5（#46/#47，根因 B） | 新模块 `ui/parse_tool.rs` **编排者手写** + 接线部分本地模型派发 | 通过（4 块） | `tool_row_payload` 把内核 `tool_json`（`toolCallId/name/arguments/ok`）投影成 `tool.name` / `status` / `arguments` / `result`；`parse_messages` 里 `tool_json` 优先于正文 JSON；4 个单测 |
| J6（#46/#59，根因 B） | 本地模型派发 | 通过（2 块） | `on_tool_update` 两条消息的 `created_at` 改为 `chrono::Local::now().to_rfc3339()`（页脚时钟生效），tool 消息 `payload` 接 `tool_event_payload(params)`；`phase=start` 状态 `running`、结束态 `done/failed` |
| J7（#138，D2=删除） | **编排者手写**（纯删除 142 行函数体，模型逐字复述风险太高） | 通过 | 删除链：`ModalKind::SessionProject` 变体 → `overlay_render.rs` 分支 → `menu_render.rs::render_session_project` → `project.rs::switch_session_project`（否则 dead_code 触发 clippy `-D warnings`）；全仓已无引用 |
| J8（#105） | 本地模型派发 | 通过（1 块） | `palette_interceptor` 在 Ctrl/Cmd+K 之后新增 Ctrl/Cmd+N 分支 → `open_new_session_modal(cx)` + `stop_propagation` + return；Ctrl+K / Esc / 面板按键逻辑未动 |

波末门禁：core 163 + 集成 6 + view 76 + doctest 2 = **247**；fmt / clippy `-D warnings` / 行数 / panic 扫描全绿。
基线已同步 `AGENTS.md`（243 → 247）。

### W2 新增教训

5. **runner 的锚点预检会读 `files_allow` 里的每一个文件**——白名单里列了还不存在的新文件会直接
   `FileNotFoundError` 崩掉（`grep_count` 无条件 `read_text`）。**新建文件必须由编排者先落地**，
   卡片退化为「登记 `mod` + 接线 + 补单测」。
6. **纯删除型卡片不要派发**：J7 要删的 `render_session_project` 有 142 行，SEARCH 必须逐字复述整段，
   模型抄错一个字符就整卡作废。删除/搬移类改动由编排者直接用编辑工具做，更快也更可靠。
7. **新加的 `pub(crate)` 函数如果本波还没接线，会立刻被 clippy `-D dead-code` 拦下**。
   J5 落地后 `tool_event_payload` 尚未被引用，clippy 报 `function is never used`；
   同一波内按依赖顺序派发即可（J5 → J6），不要跨波留悬空导出。
8. **派发前仍要备份**：本波开工前已做 `git diff > /tmp/apiarist_w2/wip.patch` +
   `tar` 未跟踪文件 + `cp -a crates/apiarist-view/src /tmp/apiarist_w2/src_backup`，全程 `--no-revert`。

## 10. W3 执行记录（2026-12-04）

| 卡 | 内容 | 方式 | 结果 |
|---|---|---|---|
| J9（#1） | 搜索占位符「搜索会话 / 目录… (Ctrl+K)」 | 本地模型派发 | 通过（1 块，`init_inputs.rs`） |
| J10（#11） | footer 追加「M 已归档」+ `archived_session_count`（ended/archived 与归档视图同口径） | **编排者手写**（DSL 巨行内子串替换） | 通过，含单测 |
| J11（#7/#15/#16 纯函数层） | `dir_tail` / `time_ago` / `session_meta_line` + 3 单测 | 模型返回 BLOCKED（臆造旧函数签名）**手写应用** | 通过 |
| J12（#7/#10 渲染接线） | 元行改走 `session_meta_line`；`×` 改 `Button::ghost().tooltip("结束并冷归档")` | **编排者手写**（session_render.rs 的 rustfmt::skip 巨行） | 通过 |

附带：`SessionItem` 新增 `updated_at`（内核 `SessionRow` 早已序列化，纯视图漏读，#15 一并关闭）；
`parse_sessions` 因 `helpers_parse.rs` 涨到 304 行触发 300 行门禁，**纯搬移**到新文件
`ui/parse_session.rs`，`ui/mod.rs` `pub(crate) use` re-export 保持调用方零改动
（顺带清掉 `session_lifecycle.rs` 因此变为 unused 的 `use crate::*;`）。

波末门禁：core 163 + 集成 6 + view 80 + doctest 2 = **251**；fmt / clippy `-D warnings` / 行数 / panic 扫描全绿。
基线已同步 `AGENTS.md`（247 → 251）。

### W3 新增教训

9. **跨会话恢复后 Read 结果可能与磁盘不符**（上下文重建快照失真）：本波最初读到的
   `visible_session_groups` 签名与磁盘不符，导致 J11 卡的 SEARCH 块写错、模型判 BLOCKED。
   **动刀前对目标函数重新 Grep/Read 一次**，以 grep 行号+内容为准，不信任何旧快照。
10. **gpui-component 的 tooltip 只在 Button 等组件上有公开 API**，`div` 挂 tooltip 的
    `managed_tooltip` 是 `pub(crate)`。要给纯文本节点加提示，就换成 `Button::ghost()`（公开
    `tooltip()`），其余交互语义保持不变。
11. **300 行门禁会被小增量触发**：给 `helpers_parse.rs` 加 5 行 parse 即破线。按「职责/表归属」
    拆文件（本次 `parse_session.rs`），re-export 保持调用点不动；搬移后 clippy 可能暴露
    原本被 glob import 掩盖的 unused `use crate::*;`，直接删除即可。

## 11. W4 执行记录（2026-12-04）

| 卡 | 内容 | 方式 | 结果 |
|---|---|---|---|
| J13（#20/#28 纯函数层） | `helpers_view.rs` 新增 `dir_pill_text` / `scratch_pill_text` + 2 单测 | 本地模型派发（`--no-revert`，1 轮通过） | 通过 |
| J14（#20 目录 pill） | 头部 pill → `open_rebind_dir_modal`（会话级改绑弹窗） | **编排者手写**（`session_render.rs` 第 125 行是 3.8k 字符 rustfmt::skip 巨行） | 通过 |
| J15（#24 Spec pill / #26 改动 pill） | Spec pill → 检查器「能力」页；改动 pill 由纯文本改可点 → 检查器「改动」页 | **编排者手写** | 通过（#24 仅到「部分」，见下） |
| J16（#28 临时资产 pill） | scratch pill → 检查器「资产」页；`select_session` 预取 `assets` 页数据；`load_inspector_assets` 回包补 `cx.notify()` | **编排者手写** | 通过 |

实现要点：`session_render.rs` 新增私有 `header_pill(view, id, label, tone, on_click)`，四个 pill 共用同一外观与
跳转封装，渲染块本身不发 RPC（跳转目标自己取数，符合本波「渲染块 + 跳转回调；不新增 RPC」的验收）。
计数一律复用既有口径：`pending_change_dirs`（`changes.rs`）与 `scratch_count`（`end_session.rs`）提升为
`pub(crate)` 后直接调用，没有写第二套「待审 / scratch」判定。

**#24 只交付一半（判「部分」）**：pill 的渲染与跳转已到位（跳检查器「能力」页，该页 `spec_bound()` 已展示关联态），
但**绑定/解绑做不到**——全仓没有「会话 ↔ Spec 绑定」的方法与 RPC（`chain/session_progress` 只回聚合进度，
视图连 `specId` 都没存），符合 §2「禁止派发：新增 RPC 语义」。绑定入口留给 W7 #83（Spec 选择器弹窗）与
W8 #76（检查器内绑定 Spec），届时一并补 pill 上的解绑动作。

波末门禁：core 163 + 集成 6 + view 82 + doctest 2 = **253**；fmt / clippy `-D warnings` / 行数 / panic 扫描全绿。
基线已同步 `AGENTS.md`（251 → 253）。

### W4 新增教训

12. **教训 9 再次命中**：本波开工时从上下文恢复的 `render_sessions_header` 快照与磁盘不符
     （快照里是 `session_status_label()` + 「重命名」，磁盘上是 `selected_running()` + `open_rename_modal` + `✎`），
     照快照写的 SEARCH 串 `grep -c` 直接 0。改法：**巨行用 python 打印切片**（`read_text().split("\n")[115]` +
     `str.find`/切片打印），比 Read 的分页输出更可靠；写完锚点串先 `grep -c` 确认恰好命中 1 次再动手。
13. **巨行内不能插入 `//` 注释**：行中的 `//` 会吞掉该行剩余全部 DSL。需要注释时放在巨行**上方的独立行**。
14. **`impl Fn` 参数被 `move` 内层闭包按值捕获 → E0507**（`gpui` 的 `on_click` 要 `Fn + 'static`，
     内层 `update_entity` 闭包又要 `'static`）。可复用封装统一改成 `Rc<dyn Fn>`：外层 `Rc::new(on_click)`，
     每次点击 `let f = on_click.clone();` 再把 `f` move 进 `update_entity` 闭包。
15. **异步回包不 `cx.notify()` 的取数不能直接喂渲染**：`load_inspector_assets` 原先 `this.update(...).ok();`
     从不重绘——检查器页靠用户点击才勉强可见，头部 pill 一旦消费同一份数据就会**恒显 0**。
     给这类「渲染要读」的 loader 补 `notify`；`ignore_with_log` 在 apiarist-view 里既无 import 也无先例，
     沿用同文件一致的 `.ok();`，不为一个调用点引入新惯例。
16. **`apiarist_view.rs` 已顶到 299 行**（门禁 <300）：本波靠「复用 `inspector.assets`、不加新字段」绕开，
     任何要往 `ApiaristView` 加字段的卡（#29/#119/#130 这类状态卡）都必须**先在该文件腾出行**，
     或把状态并入既有嵌套状态结构（`InspectorData` / `PaletteState`）。
17. **纯函数卡仍值得派发**：本波只有 1 张可派（其余是巨行接线），但把「文案口径」沉成带单测的纯函数
     （`dir_pill_text` / `scratch_pill_text`），巨行里只剩调用，既降低巨行风险也让口径可测。


## 12. W5 执行记录（2026-12-04）

| 卡 | 内容 | 方式 | 结果 |
|---|---|---|---|
| J17（#34/#40 纯函数层） | `helpers_view.rs` 新增 `mcp_tool_stats` / `tool_pill_text` / `empty_session_suggestions` + 3 单测 | 本地模型派发（`--no-revert`，1 轮通过，3 块） | 通过 |
| #33 本会话模型 | 底部模型 chip `cycle_model` → `open_switch_model_modal`（按端点分组的列表，本会话生效 + toast） | **编排者手写**（巨行子串替换） | 通过 |
| #34 工具 pill | 配置栏第 4 个 chip → 检查器「能力」页；`select_session` 预取 `caps`，`load_inspector_caps` 补 `cx.notify()` | **编排者手写** | 通过 |
| #39 运行提示条 | `selected_running()` 时在发送按钮左侧渲染「agent 正在工作…」 | **编排者手写** | 通过 |
| #40 空态三条建议 | 空态改「标题 + 说明 + 三条建议」，点击 → `do_send(sid, text, window, cx)`；`render_sessions_stream` 加 `view` 入参（1 个调用点） | **编排者手写** | 通过 |

**验收边界守住的地方**：`do_send` 一行未改（只被调用）；未新增 RPC 方法名与 JSON 字段；未新增依赖；
`cycle_model` 因 `render.rs:85`（超限/配额快速切换）仍在引用，故保留不删，避免 dead-code。

**#34 主动偏离原型**：原型写 `工具 N（6 + MCP M）`，其中「6」是原型自己写死的内置工具数；
内核 `_apiarist/mcp/list` 只回 `servers[].{enabled, toolCount}`，全仓没有内置工具数来源（`Grep BUILTIN_TOOLS|builtin_tools` 零命中），
按「不编造」原则文案改为「工具 · MCP N（M 个 server）」/「工具 · MCP 未接入」。

**顺带核实到的新缺陷（记入 #75，本波未动）**：检查器「能力」页 MCP 段读 `servers[].tools[].granted`
（`inspector_caps_page.rs:118-130`、`helpers_view.rs:61` `cap_mount_count`），而 `_apiarist/mcp/list` 实际给的是
`servers[].toolCount` 且**没有** `tools` 数组（`mcp/registry/mod.rs:58-72`）——该段「N 个工具」恒按 0 渲染。

波末门禁：core 163 + 集成 6 + view 85 + doctest 2 = **256**；fmt / clippy `-D warnings` / 行数 / panic 扫描全绿。
基线已同步 `AGENTS.md`（253 → 256）。

### W5 新增教训

18. **同一文件里的同形闭包块是 Edit 的地雷**：本波一次 Edit 误把 `load_inspector_grants` 的
    `this.update(cx, |this, _cx| match r { … })` 当成 `load_inspector_caps` 的闭包替换掉，当场把 grants 写成 caps 内容。
    两处只差字段名与 match 变量，`old_string` 单看那段闭包根本无法区分。
    **规则：改 loader / 渲染这类重复结构前，先 `grep -n` 拿到目标行号，`old_string` 必须带上该函数独有的串**
    （如 `match caps {` / `match r {`），改完立刻 Read 回读被改区域。
19. **E0507 的第二形态**（与教训 14 不同）：外层 `on_click` 是 `Fn`，若内层 `update_entity` 闭包要**按值吃掉**
    `String`，直接 `move` 会报 `cannot move out of text, a captured variable in an Fn closure`。
    修法是**在外层闭包体内先 clone 一次**再 move 给内层：`let text = text.clone();`。
    `Rc<dyn Fn>`（教训 14）解决的是「可复用封装的回调」，这里解决的是「一次性闭包捕获的所有权」。
20. **每个头部/底栏 pill 都在给切会话路径加预取**：W4 加了 `assets`，W5 加了 `caps`（3 个方法 + 1 次 MCP 子进程枚举），
    切会话成本已在肉眼可见地上升。后续 #29/#70/#76 这类卡若还要新数据，**先停下来**：要么走内核聚合 RPC（本期禁止），
    要么接受「首屏默认文案 + 回包 `notify` 后刷新」的降级，不要再无脑往 `select_session` 里加预取。
21. **巨行改动照样可测的部分要沉出去**：本波 4 项里 3 项是纯巨行接线（模型 chip / 工具 pill / busy 提示条）只能手写，
    但「MCP 计数口径」与「空态建议的门槛」沉成 3 个纯函数 + 3 个单测，巨行里只剩一次调用——
    与教训 17 一致，派发价值随巨行占比下降而下降。

## 13. W6 执行记录（2026-12-04）

波次内容：G8 冲突组（消息卡）——#60 最小富文本、#61 空态建议、#48 MCP 来源标签、#50 已裁定态可达。
验收要点「富文本走纯函数 + 单测；禁引入新依赖」全部守住。

| 卡 | 内容 | 方式 | 结果 |
|---|---|---|---|
| J21（#60 纯函数层） | 新文件 `ui/parse_rich.rs`：`RichSeg` + `rich_lines`（+ `rich_inline` / `find_run` / `push_plain`），`tests_parse.rs` +2 单测 | 本地模型派发（`--no-revert`，3 块） | 通过（唯一返工：测试里 `assert_eq!(rich_lines(""), Vec::new())` 无法推断类型 E0283，编排者改成绑定 `let none: Vec<Vec<RichSeg>>` ） |
| J22（#48 纯函数层） | `parse_tool.rs` 新增 `mcp_tool_source`，`tests_parse.rs` +1 单测 | 本地模型派发（`--no-revert`，3 块，一次通过） | 通过 |
| #60 渲染接线 | `message_card_simple.rs::rich_bubble` + `message_card_widgets.rs::inline_code`；user/assistant 气泡与实时流式气泡（`session_render.rs:80`）同源渲染 | **编排者手写** | 通过 |
| #48 来源标签接线 | 工具卡标题行：名称显示 `tool`、右侧 `MCP · {server}` chip（`message_card_widgets::tag`） | **编排者手写** | 通过 |
| #61 空态 | 核实：W5 的空态改造已覆盖（标题 + 说明 + 三条建议，与 #40 同一个 `empty_session_suggestions`），无第二套口径 | 核实 + 清单回写 | 记为已修复（偏差：无图形 logo） |
| J23 / J24 | **取消派发**：#48 剩余部分与 #50 全部卡在「内核无 approval 消息生产者」，没有任何可单测的纯函数可沉（教训 6/21） | — | 如实判「部分」 |

**根因 A 的最终证据（写死本期结论）**：内核 `add_message_typed` 的**全部**调用点只有 `kind:"text"`
（`state/sessions_messages.rs:180-187`）与 `kind:"system"`（`endpoint/prompt_round.rs:178-185`、
`endpoint/prompt.rs:124-131`、`endpoint/command.rs:185-192`）。`state/types_inputs.rs:175` 的注释虽然列了
`spec|dispatch|verify|approval`，但没有任何生产者。因此 `CardKind::Approval` 在消息流里永不出现，
#48 的三按钮与 #50 的已裁定态**不可达**；授权只在窗口级 `permission_panel` 里裁定。本期不新增 RPC、不补生产者（D1）。

**MCP 来源标签的数据源**：`mcp/registry/discovery.rs:119` 把 MCP 工具注册成 `{server}__{tool}`，
且与内建工具或已注册工具同名会硬排除（`discovery.rs:128-131`），所以按**第一个** `__` 切分是安全的
（工具名只允许 `[A-Za-z0-9_.-]`，自身可再含 `__`；内建工具名不含 `__`）。插件来源内核没有字段，未做。

**#60 的口径**：照原型 2951 `fmtRich` 做**最小**实现——换行、行内 code（单反引号包裹）、粗体（成对双星号）；
未闭合的标记原样退回纯文本（反引号只有开符、反引号紧邻成空串、双星号只有前置一对、单个星号四种情形都有单测覆盖），
不做嵌套、不做围栏代码块。
`rich_bubble` 保留「单段纯文本」快路径走原来的整条 `selectable`，选择/复制行为不变；只有带标记或多行才拆行渲染。

波末门禁：core 163 + 集成 6 + view 88 + doctest 2 = **259**；fmt / clippy `-D warnings` / 行数（最大 `message_card_simple.rs` 241 行）/ panic 扫描全绿。
基线已同步 `AGENTS.md`（256 → 259，view 85 → 88）。

### W6 新增教训

22. **重写整段 builder 链一定会丢链节**：替换 user/assistant 气泡那段时我整段重写，结果漏掉
    `.text_color(rgb(TEXT))`，靠回读才发现。规则：`old_string` 只锚定要动的那 1–2 行；
    实在要整段重写，改完必须把 new_string 与被替换的原文逐行比对一遍。
23. **同文件连续结构性编辑后立刻 `cargo check`**：三次编辑（补 import → 换气泡 → 插方法）后括号失衡，
    错误直到文件末尾才以 E0728 报出来，定位成本远高于一次 3 秒的 check。插方法用的锚点
    `    }\n\n    fn tool_card_body(` 把上一函数的收尾算进了上下文，是这类失衡的典型来源。
24. **兄弟模块要的是 `pub(super)` 而不是私有**：`message_card_simple.rs` 与 `session_render.rs` 同为 `ui::app`
    子模块，`fn rich_bubble` 私有会 E0624；升 `pub(super)` 即可，不必按惯例直接 `pub(crate)`（避免无谓扩大可见性）。
25. **分段 selectable 的 handle key 必须带下标**：一条消息拆成 N 段后 key 用 `msg-{key}-{li}-{si}`，
    否则多段共用同一个 handle；`main.rs:133-143 reclaim_text_handles` 会剪掉不在 live_keys 里的 handle，
    所以按帧渲染不会让 `text_handles` 无限增长。

## 14. W7 计划与核实结论（2026-12-04）

波次内容：G6/G7——#83 Spec 选择器、#86 关于、#87 资产清单、#98 检查全部模型。
验收要点「每卡单文件；不新增 RPC 方法名」。

### 14.1 数据源核实（决定本期口径）

- **Spec**：内核**没有** `_apiarist/spec*` 方法。可用的是 `knowledge/spec/list`（`endpoint/dispatch/knowledge_catalog.rs:48`
  → `{projectId, specs}`，`SpecRow` = `state/types_records.rs:41-47`：`id / project_id / name / status / created_at`，
  JSON 为 snake_case），视图侧已缓存在 `ApiaristView::kn_spec_list`（`ui/app/knowledge_spec.rs:208-227`）。
  **绑定有现成方法**：`chain/link`（`endpoint/dispatch/chain.rs:107-131`，入参 `specId / requirementId / kind / refId / segment`，
  返回 `{ok, inserted}`，并写审计 `chain.link`），按 `kind="session"` + `refId=sessionId` 即为「会话 ↔ Spec」绑定；
  读回用视图已在调的 `chain/session_progress`（`session_lifecycle.rs:102-135` 已经在读 `specId`，但只用来拼文案、没存下来）。
  **内核无 unlink**，所以原型的「解除当前绑定」按钮本期不做（新增 RPC 被禁）。
- **资产清单**：`asset/list`（`endpoint/dispatch/asset.rs:16`，入参 `projectId / state / kind / sessionId / query`）
  与 `AssetRow`（`state/types_core.rs:233-252`：`name / path / kind / state / size / session_id / restorable …`）齐备，
  按 `sessionId` 过滤的现成范式见 `ui/app/end_session.rs:38-52`。归档视图 `ui/app/archive_view.rs` 的卡上
  目前只有「恢复」按钮（`:86-103`），**没有清单入口**，`SessionItem` 也只有 `asset_count` 没有列表 → 弹窗自己拉。
- **模型探活**：内核**已有** `_apiarist/model/check`（`endpoint/dispatch/apiarist.rs:125`，入参 `{endpointId}`，
  返回 `CheckReport{endpoint_id, reachable, models, detail}`）；视图侧 `check_endpoint`（`ui/app/model.rs:76-110`）
  已封装单个端点。「检查全部」= 遍历 `self.endpoints` 逐个调用，**不需要新 RPC**。
- **入口位置**：全仓**没有顶栏菜单**（`menu_render.rs` 的 `render_slash_menu` 是输入框 `/` 候选菜单，
  真顶栏是 `shell/titlebar.rs:28-119` 且无菜单项）→ 四个新入口统一放**命令面板**（与原型 5215/5221 一致：
  原型也把「检查全部模型」「关于此原型」放在命令面板里）。

### 14.2 落地设计

| 卡 | 内容 | 方式 |
|---|---|---|
| J25（#83） | `ModalKind::SpecPicker` + 新文件 `ui/app/spec_picker.rs`：`open_spec_picker_modal`（按需补拉 `load_kn_spec_list`）、`render_spec_picker`（列 Spec：名称 / 状态 / 当前绑定标记）、`bind_session_spec`（`chain/link` → 成功后写 `session_spec_id` 并重跑 `load_session_progress`，头部 Spec pill 文案随之更新）；命令面板加「绑定 Spec 实施上下文」 | **编排者手写**（新文件 + 跨 3 处接线，教训 5） |
| J26（#86） | `ModalKind::About` + 新文件 `ui/app/about_modal.rs`：产品口径的静态说明（版本号 `CARGO_PKG_VERSION`、设计依据 ADR、外部调研借鉴、能力边界），入口命令面板「关于 apiarist」 | **编排者手写** |
| J27（#87） | 纯函数 `helpers_view::fmt_size` / `asset_state_label`（+单测进 `ui/tests_session.rs`）；`ModalKind::AssetManifest` + 新文件 `ui/app/asset_manifest.rs`（`asset/list` 按 sessionId 拉全量，渲染 名称/大小/状态 行 + 「恢复会话」）；归档卡加「资产清单」按钮 | 纯函数**派发**，渲染与入口**手写** |
| J28（#98） | `PaletteAction::CheckAllModels`（`src/palette.rs`）+ `run_palette_action` 分支 + `check_all_models(cx)`（切 `View::Models` 并遍历端点调既有 `check_endpoint`） | **编排者手写** |

弹窗外观照抄 `ui/app/model_switch.rs:71-180 render_switch_model`（标题行 + 右上关闭 + 只读列表行 + 底部说明），
外层遮罩/卡片复用 `overlay_render.rs:107-145 render_modal`；新分支加在 `overlay_render.rs:151-159`。

### 14.3 门禁风险（开工前必读）

- **`ui/apiarist_view.rs` 已经 299 行，距 300 行门禁只差 1 行**，而新弹窗的状态字段（清单资产、清单会话、
  绑定的 specId）都必须挂在 `ApiaristView` 上。做法：新字段收进新文件里的小结构体（按职责命名，不用 `misc`），
  `ApiaristView` 只加 1 个字段，并**同时**在该文件删/压 1–2 行注释把行数让出来；不要为了塞字段去动别的模块。
- `init_state.rs` 同步补默认值；每个新文件要在 `ui/app/mod.rs`（77 行）登记 `mod`。
- `ui/types/session.rs` 204 行、`overlay_render.rs` 244 行、`archive_view.rs` 152 行、`src/palette.rs` 127 行、
  `ui/app/palette.rs` 140 行——本波都有余量，只有 `apiarist_view.rs` 是雷。

### 14.4 W7 执行记录（2026-12-04）

波次内容：G6/G7 冲突组——#83 Spec 选择器、#86 关于、#87 资产清单、#98 检查全部模型。
验收要点「每卡单文件；不新增 RPC 方法名」守住：本波**零新增** RPC 方法名、JSON 字段与依赖。

| 卡 | 内容 | 方式 | 结果 |
|---|---|---|---|
| J27（#87 纯函数层） | 新文件 `ui/asset_format.rs`：`fmt_size` / `asset_state_label`（63 行，自带 3 单测） | 本地模型派发（`--no-revert`，一次通过） | 通过 |
| J27（#87 渲染与入口） | 新文件 `ui/app/asset_manifest.rs`：`open_asset_manifest_modal` / `load_asset_manifest`（`asset/list` 按 `sessionId`）/ `render_asset_manifest`；归档卡加 `archive-manifest-{id}` 按钮 | **编排者手写** | 通过 |
| J25（#83） | `ModalKind::SpecPicker` + 新文件 `ui/app/spec_picker.rs`（`open_spec_picker_modal` / `bind_session_spec` 走 `chain/link` / `render_spec_picker`）；`OverlayState::spec_bound` 由 `load_session_progress` 三分支维护 | **编排者手写**（新文件 + 跨 4 处接线，教训 5） | 通过（偏差：**无解绑**，内核无 unlink） |
| J26（#86） | `ModalKind::About` + 新文件 `ui/app/about_modal.rs`：版本号 `CARGO_PKG_VERSION` + 4 小节静态文案，ADR 标题逐条核对自 `docs/decisions/` | **编排者手写** | 通过 |
| J28（#98） | `PaletteAction::CheckAllModels` + `run_palette_action` 分支 + `model.rs::check_all_models`（切模型页 + 遍历端点调 `check_endpoint`） | **编排者手写** | 通过 |

接线面：`ui/types/session.rs`（3 个 `ModalKind` 变体 + `OverlayState`）、`ui/app/mod.rs`（3 个 mod）、
`overlay_render.rs`（`render_modal_body` 3 分支，顺带删掉 `let _ = view;`）、`apiarist_view.rs`（1 个 `overlay` 字段）、
`init_state.rs`（`overlay: OverlayState::default()`）、`session_lifecycle.rs`（`spec_bound` 维护）、
`archive_view.rs`（清单按钮）、`src/palette.rs` + `ui/app/palette.rs`（3 条命令 + 2 个分支）。
新入口全部落**命令面板**（全仓无顶栏菜单，`menu_render.rs` 只有 `render_slash_menu`）。

波末门禁：core 163 + 集成 6 + **view 91** + doctest 2 = **262**；fmt --check / clippy `-D warnings` /
行数（最大 `apiarist_view.rs` 仍 299 行，新文件最大 175 行）/ panic 扫描全绿。基线同步 `AGENTS.md`（259 → 262，view 88 → 91）。

### W7 新增教训

26. **不要猜 `Stateful<E>` 的对齐 API**：`asset_manifest.rs` 写 `.self_justify()` 直接 E0599（编译器只提示
    `self_start`）。跨模块要右对齐就在外层包 `div().flex().justify_end()`——`justify_end` 在全仓已有多处用例。
27. **新 `pub(crate)` 方法本波必须真被调用**：`open_about_modal` 只是「设 modal + notify」，而命令面板的通用
    `OpenModal` 分支已经做了这件事，于是它 dead_code 被 `-D warnings` 拦下。正确处理是**删掉**这个多余方法，
    而不是加 `#[allow(dead_code)]`（W2 教训 5 的镜像面：不止要接线，也不要造不需要接线的入口）。
28. **命令面板的通用 `OpenModal` 分支只设 `self.modal`，不取数**：需要预拉数据的弹窗（`RebindDir`、
    `SpecPicker`）必须在 `run_palette_action` 里特判走 `open_xxx_modal(cx)`。以后再加「要取数的弹窗」按同一模式加特判，
    不要指望渲染层去补拉。
29. **299 行文件的让位办法**：新状态收进 `ui/types/session.rs` 的 `OverlayState`，`ApiaristView` 只加 1 个字段，
    再把该文件里 1 条 doc 注释压成行尾注释——宁可改注释也不走白名单豁免（豁免要同时动
    `scripts/check_rs_lines.sh` 与 `refactor-tasks-for-local-model.md` 的登记表，成本更高、也更容易回退）。
30. **卡片 `read[]` 的键是 `path` 不是 `file`**：`run_card.py` 读 `rd["path"]`，写错立刻 `KeyError: 'path'`；
    正式派发前先 `--dry-run` 一次，几秒就能暴露。

---

## 15. W8（G9 / G10）：治理面板与装配页收尾

### 15.1 数据源核实（实施前）

| 项 | 内核侧 | 结论 |
|---|---|---|
| #70 装配页「升级」 | 唯一 upgrade 语义 RPC `session/upgrade_industry`（`endpoint/dispatch/session_lifecycle.rs:142-208`），视图封装 `upgrade_session_industry` 已存在 | 纯复用可做；**全仓无 `assembly` / `assemble` / `promote` 语义 RPC**，「升级」只能落在行业修订对齐这一种语义 |
| #76 检查器内绑定 | W7 已交付 `open_spec_picker_modal` / `bind_session_spec`（`chain/link`） | 只改一个闭包即可就地化 |
| #29 / #119 显隐开关 | 判据 `knowledge_spec.rs:10`（`view == Sessions && viewport_w >= 1100`），唯一渲染门 `session_render.rs:146`；全仓无手动折叠先例（`rail.rs` 零命中） | 需新状态字段 + 持久化，见 15.2 |
| #130 `unread` | `unread` 在 `.rs/.sql/.json` 全仓零命中；`read_at\|last_read\|is_read\|seen_at\|ack_at\|mark_read` 零命中；`sessions` 表历次增列仅 `working_dir` / `project_id` / `industry_rev`；175 条方法名内无「标记已读」 | **视图侧不可达**，判为不做（见 W8 执行记录） |

### 15.2 落地设计（折叠态的存放位置）

`apiarist_view.rs` 仍是 299/300 行，所以新字段**不进 ApiaristView**，落 `OverlayState::insp_collapsed`（ApiaristView 零新增字段），
持久化另走 `ViewState::inspector_collapsed`（写盘键 `inspectorCollapsed`）。手动折叠（用户意图，落盘）与
窄屏自动收起（每帧按宽度判定）**相互独立**，`inspector_visible()` 变三段判据。入口是会话头部 pill `insp-toggle-pill`。

### 15.3 W8 执行记录（2026-12-04）

波次内容：#70 装配页升级按钮、#76 检查器内绑定 Spec、#29 + #119 检查器显隐开关、#130 unread。
**本波派发 0 卡**——三项改动都是 UI 接线 / 跨文件字段接线，没有可独立单测的纯函数面（教训 5 的反向应用：
没有合适的纯函数切片就不派，不为派而派）。持久化的回归挂在既有 `view_state` round-trip 测试上：
把 `encode_parse_roundtrip` 的 `inspector_collapsed` 取 `true`，让它真正过一遍 encode/parse，**测试数不变（仍 262）**。

| 卡 | 改动 | 结果 |
|---|---|---|
| J31（#29 + #119） | `OverlayState::insp_collapsed` + `ViewState::inspector_collapsed`（types / encode / parse / `persist_view_state` / `refresh_sessions` 首次应用点 五处）+ `inspector.rs::toggle_inspector_panel` + `inspector_visible()` 三段判据 + 头部 pill | 通过（手写） |
| J30（#76） | `inspector_caps_page.rs`：未绑定 → `open_spec_picker_modal`；已绑定补「改绑其它 Spec…」；Spec 名按 `overlay.spec_bound` 查表（原固定取 `kn_spec_list.first()` 会显示错名字） | 通过（手写） |
| J29（#70） | `render_assembly_page` 改签名收 `&Entity<Self>` + 同步 `inspector_render.rs` 调用点 + `insp-assembly-upgrade` 按钮（判据 `industry_rev.is_some()`） | 通过（手写） |
| J32（#130） | **不改代码**，判为视图侧不可达并回写证据 | 取消 |

波末门禁：`cargo test --workspace` **262**（core 163 + 集成 6 + view 91 + doctest 2）、fmt --check、
clippy `-D warnings`、行数（无豁免）、panic 扫描全绿；**AGENTS.md 基线不变（262）**。
W1–W8 波次表至此走完：清单 102 项中已修复 **48** 项，剩余 **54** 项（多为 P2，需另排波次）。

### W8 新增教训

31. **带 ANSI 色码时 `grep -E "^error"` 会静默漏报**：`cargo check -p apiarist-view --all-targets 2>&1 | grep -E "^(error|warning)"`
    输出为空，我据此判定「编译干净」，实际有条 E0308 被行首 ANSI 转义序列挡住。cargo 一律加 `--color never`
    （或退一步 grep `error\[`）。这条直接造成一次门禁返工，是本次波末唯一的返工原因。
32. **`cargo check` 的沉默不等于测试目标可编译**：E0308 出在 `apiarist-view` 的 **test target**（`bin "apiarist-view" test`）。
    波末判定以 `cargo test --workspace` 为准，别拿 check 当证据。
33. **往 `Vec<AnyElement>` 里 push 可点 div 必须 `.into_any()`**：`child()` 会隐式转换，`Vec::push()` 不会——
    `Stateful<Div>` ≠ `AnyElement`。检查器各页往 `fields` / `out` 里加交互元素时都会踩到。
34. **`apiarist_view.rs` 299/300 行的第三次让位**：新状态字段塞进 `OverlayState`，ApiaristView **零新增字段**（比 W7 的
    「改注释腾一行」更彻底）。代价是在 `OverlayState` 的 doc 注释里写明「`insp_collapsed` 会落盘」这个例外。
35. **反向存储白拿 `#[derive(Default)]`**：默认应为「显示」的开关存成 `insp_collapsed`（默认 `false`）即可；
    照原型命名 `insp_open` 就得手写 Default impl。持久化字段的默认值方向值得先想清楚再落名。
36. **`ViewState` 加字段会因两处穷举字面量编译失败**（`view_state/tests.rs:141` / `:166`）——这是好事，
    编译器替你盯住了「新字段必须进测试构造」。完整接线清单是 5 处：types 字段、store encode、store parse、
    `persist_view_state`、`refresh_sessions` 首次应用点；`view_state::VERSION` 不用动（缺字段一律按默认处理）。
37. **内核零数据源就判不可达，不拿相近字段凑数**：#130 的邻近候选是 `message_count`（总条数）与 `inbox/count`
    （审批未处理数），两者都不是未读语义，用它渲染角标等于造假数字。回写时把三重零命中的**检索式与文件位置**
    一起写进清单，让下一轮不必重新查证。沿用 W4 / W6 的「宁可不改也不造假」。

---

## 16. W9（G5 / G4 / G11）：会话列排序与键盘收尾

> W9 不在原波次表内（表原本到 W8 为止），是 W8 收官后按剩余项新排的：**只挑还能真正落地的 4 组**，
> 其中 #136 是剩余唯一可实质推进的 P1。

### 16.1 数据源核实（实施前，全部读原型原文，不引用二手结论）

| 项 | 原型事实（`docs/design/apiarist-ui-prototype.html`） | 本仓现状 | 判定 |
|---|---|---|---|
| #8 排序 | `2848` `sorters={active:(a,b)=>b.last-a.last, name:(a,b)=>a.title.localeCompare(b.title,'zh'), assets:(a,b)=>sessAssets(b.id).length-sessAssets(a.id).length}`；`2849` `list.sort(sorters[S.sessSort])`；`2062` 下拉三档「最近活跃 / 名称 / 资产量」 | 全仓无排序；`helpers_view.rs:39` 注释「组内保持内核顺序」 | 可做：三档都有数据源（`updated_at` / `name` / `asset_count`） |
| #117 `S.sessSort` | `2733` 初值 `'active'` | 无 | 可做：随 `view_state` 落盘 |
| #106 Esc | `5726–5732` 顺序：**斜杠 → 面板 → modal → 总览 → 抽屉 → 内核浮层** | `init_events.rs` 里 modal 分支在 palette **之前**，斜杠在另一个拦截器里 | 可做：本仓只有前三层（总览/抽屉/内核浮层无对应物），把顺序摆正即可 |
| #107 Enter | `5738` `pickSlash(idx)` → `5022–5028` 把 `it.cmd+' '` 写回输入框、`closeSlash()`、`focus()`，**仅 `/spec` 例外才 `sendCurrent()`** | `init_events.rs:251-259` 已是「补全 `/{slug} ` + 关闭 + 不发送」 | **口径一致**：Enter 只补全是原型行为，原清单记的「缺失」不成立 |
| #108 Tab | `5739` `Tab` → 同 `pickSlash(idx)`，`preventDefault` | 无 Tab 分支 | 可做 |
| #122 `S.slash` | `2739` `{open, idx, items}`；`5012` items 由 `cmd+label+desc` 拼串过滤 | `slash_open/slash_query/slash_selected/slash_candidates`，按 `slug+title` 过滤 | 口径一致（少一个 desc 维度：本仓候选无 desc 字段，不编造） |
| #136 改绑入口 | 检查器「概览」页有改绑入口 | 五页签重写后入口丢失，仅命令面板 `palette.rs:116-125` 有 | 可做：装配页已有「工作目录」字段行，旁边补入口，`open_rebind_dir_modal(cx)` 现成（针对当前选中会话） |

**不纳入 W9 的相邻项（登记理由）**：#2 搜索匹配字段——原型 `2845` 只匹配 `title`/`dir`，本仓
`helpers_view.rs:30-37` 匹配 name/model/working_dir/id，是原型**超集**；裁剪成两字段是倒退，
扩到更多字段无数据源依据，故只记口径、不改代码，维持「部分」。

### 16.2 落地设计

- **排序纯函数**：新建 `ui/session_sort.rs`（`helpers_view.rs` 已 279 行，加不下了），放
  `SessionSort`（`Active`/`Name`/`Assets`，`ALL`/`label()`/`key()`/`from_key()`）与
  `apply_session_sort(list, sort)`。`Active` 是**空操作**——内核已按 `updated_at` 倒序返回，
  重排只会引入不稳定；`Name` 按 `name.to_lowercase()`（无中文排序依赖，如实按 Unicode 比较）；
  `Assets` 按 `Reverse(asset_count)`，同资产量再按名称，保证确定性。
- **持久化**：`ViewState.session_sort: String`（默认空串 = `active`，白拿 `#[derive(Default)]`，
  `VERSION` 不动）。沿用 W8 的 5 处接线 + `view_state/tests.rs` 两处穷举字面量。
- **UI**：会话列筛选 chips 下补一排三个小 chips（`session-sort-{key}`），与筛选 chips 同构，
  不用下拉——gpui 原生 select 会引入新组件依赖，且筛选区已是 chips 语言。
- **键盘**：Esc 的分层判定**收进 `palette_interceptor` 一个闭包**（拦截器之间的相对触发顺序不可靠），
  顺序改斜杠 → 面板 → modal；`slash_interceptor` 不再吃 Escape，并在面板/modal 打开时整体放行，
  避免斜杠菜单抢走面板的方向键。Tab 与 Enter 共用 `pick_slash(cx)`，`Tab` 分支 `stop_propagation`。

### 16.3 执行记录（2026-12-04）

**派发：0 卡（如实登记）**。本波三卡都不是可独立单测的纯函数切片：排序档必须与 `ViewState` 五处接线、
会话列渲染、`tests_session.rs` 四处调用点**同一轮**落地才能编译（拆开只会让 runner 拿到半套签名）；
#136 与键盘两卡分别是「一行入口接既有方法」与「同一拦截器的优先级重排」，没有可分离的纯函数部分。
纯函数部分（`apply_session_sort` / `esc_layer` / `slash_keys_owned`）手写并配 7 条单测，比派发-校验往返更省。

| 卡 | 项 | 改动文件 | 说明 |
|---|---|---|---|
| J33 | #8 / #117 | 新建 `ui/session_sort.rs`；`ui/mod.rs`、`ui/types/session.rs`（`SessionListState`）、`ui/apiarist_view.rs`、`ui/app/init_state.rs`、`ui/helpers_view.rs`、`ui/app/session_render.rs`、`view_state/{types,store,tests}.rs`、`ui/app/{doc_view_state,session_lifecycle}.rs` | 三档排序 + `sessionSort` 落盘 + `session-sort-{key}` chips |
| J34 | #136 | `ui/app/inspector_assembly_page.rs` | `insp-dir-rebind` → `open_rebind_dir_modal` |
| J35 | #106 / #107 / #108 / #122 | 新建 `ui/session_keys.rs`；`ui/app/init_events.rs`、`ui/app/palette.rs`（`pick_slash` / `slash_move`） | Esc 优先级摆正、斜杠不抢上层浮层按键、Tab 确认、Enter 收进 `pick_slash` |

**门禁（W9 末）**：`cargo test --workspace` **269 passed**（core 163 + 集成 6 + view 98 + doctest 2，较 W8 **+7**）·
`cargo fmt --all -- --check` 干净 · `cargo clippy --workspace --all-targets -- -D warnings` 零警告 ·
`check_rs_lines.sh` PASS 无豁免（`init_events.rs` 292 / `apiarist_view.rs` 299 / `helpers_view.rs` 283）·
`unwrap_scan.py --gate` 生产 panic 点 0。**未 commit**（工作区保持脏）。

**教训 38–45**

38. **300 行红线要在动手前算**：`helpers_view.rs` 已 279 行，往它加排序函数必然撞门禁。新纯函数一开始就落到
    `ui/session_sort.rs` / `ui/session_keys.rs`，省掉一次「报错—再拆—再验纯搬移」的往返。
39. `apiarist_view.rs` 299/300：会话列要加排序字段时，**按职责合并成 `SessionListState { filter, sort }`**（净增 0 行）
    比压缩注释更彻底。先 grep 引用面（`session_filter` 全仓仅 4 处）再决定拆/合，成本远低于预估。
40. 给 `visible_session_groups` 加参数会一次性暴露 4 处测试调用点（E0061）；测试里写**完整枚举值**
    `SessionSort::Active` 而不是 `Default::default()`，读测试就能看出测的是哪一档。
41. clippy `unnecessary_sort_by`：只要比较器形状是 `a.x.cmp(&b.x)`（哪怕两边各带一次 `to_lowercase()`）就必须改
    `sort_by_key`。本地 clippy 要与门禁同参数（`--workspace --all-targets -- -D warnings`），别把 lint 留给门禁。
42. 返回引用的测试辅助函数 `fn ids(groups: &[(Phase, Vec<&Item>)]) -> Vec<&str>` 触发 E0106（两个输入生命周期无法判定输出来自谁）
    ——**引用切片的辅助函数一开始就写显式生命周期** `fn ids<'a>(…) -> Vec<&'a str>`。
43. **清单里的「转述型判定」落代码前必须回原型验一次**：#107 记的是「Enter 只补全 `/slug ` → 缺失」，读
    `pickSlash`（5022–5028）后发现原型本身就是「写回 `cmd+' '` + 关菜单 + 不发送」（仅 `/spec` 特判），本仓早已一致
    → 原判不成立，勾为「已核实一致」。**差点为了迎合错误判定去改一个没坏的东西。**
44. Edit 是**字面精确匹配**，不规范化空白与换行：跨行 `old_string` 必须来自**当轮 Read 的原文**。本波在同一处连 miss
    三次——前两次拿记忆里的片段，第三次拿 grep 展示时自动折行的输出。同一处 miss 两次就立刻 Read，别继续猜。
45. `intercept_keystrokes` 之间的**注册顺序不构成优先级语义**：凡是「逐层关闭」这类需要优先级的键盘需求，
    把判定收敛进**单个拦截器 + 纯函数**（`esc_layer`），才谈得上可测与可推理；分散在多个拦截器里就是玄学。

## 17. W10（G7 / G5 / G6）：命令面板与头部收尾

> W10 同样是收官后新排的（原波次表到 W9 为止）。**本波第一次真正用上本地模型派发**（J36 / J37 两卡），
> 其余为编排者手写；派发与手写的分界与理由见 17.2。

### 17.1 数据源核实（实施前，逐条读原型原文 + 本仓代码）

| 项 | 原型事实（`docs/design/apiarist-ui-prototype.html`） | 本仓现状 | 判定 |
|---|---|---|---|
| #19 头部状态点 | `2871` `<span class="stdot '+s.state+'">`——按**会话状态**着色 | `session_render.rs` 头部 `dot_color(status_color(&status, self.selected_running()))`，`status` 取内核字符串（内核只有 active/ended） | 可做：`SessionPhase::color()` 早已存在（`types/session.rs:173-179`），会话列徽标 / 分组 / rail 待确认徽标都走它，只有头部状态点是第二套口径 |
| #27「改动已确认」 | `2877` `(unconf ? 警告 pill : '<span class="pill ok">✓ 改动已确认</span>')` | 恒显「未确认改动 N」+ MUTED 色，0 时也报「未确认改动 0」 | 可做：文案纯函数 + 0 时着 `OK` 色 |
| #38 输入提示文案 | `2087` `placeholder="给 agent 下达任务…（Enter 发送，Shift+Enter 换行，/ 唤起技能与命令）"` | 「输入消息…（Enter 发送）」 | **半可做**：见 #42——「Shift+Enter 换行」在本仓不成立 |
| #42 Enter / Shift+Enter | 原型输入框是 `<textarea rows=2>`（多行），Shift+Enter 插换行 | 会话输入框是 gpui **单行** `InputState`（`InputMode::MULTI_LINE = false`，gpui-base `input/base/kind.rs:358`；`insert_newline = is_multi_line() && (!submit_on_enter \|\| action.shift)`，`input/base/state.rs:2364`） | **不可做**：Shift+Enter 不产生换行。要真对齐得把 `input_state` 换成 `TextareaState`，牵动 `do_send` / 输入订阅 / 渲染三处类型，属结构性改动 |
| #97 关于 | `5221` 命令面板有「关于此原型」条目 | **本仓早有**：`palette.rs` 的「关于 apiarist」→ `OpenModal(ModalKind::About)`，`overlay_render.rs:158` 分派到 `about_modal.rs:30 render_about` | **清单条目过期** → 核实更正为已修复，无代码 |
| #99 Skills / Spec 直达 | `5217-5218`「打开 Skills」→ `S.capTab='skills'`；「打开 Spec 实施上下文」→ `S.capTab='specs'` | 只有「能力中心」一条无参数跳转；能力中心是 `cap_filter` 三档 chips（all/plugin/skill），**没有页签**；内核 `capability/list` 的 kind 只接受 `plugin`/`skill`（`state/capabilities.rs:25,83`） | Skills **可做**（切页 + 设筛选）；Spec **不可做**（无 spec 这一档，不编造筛选值） |
| #100 会话跳转 | `5229` `DB.sessions.map(s=>({t:'跳转：'+s.title, hint:目录末段, fn:selectSession(s.id)}))` 追加在命令之后 | 面板只有内置命令与能力贡献命令，无会话条目 | 可做；**配套问题**：面板结果列表无限高（`overlay_render.rs` 直接 `.children(rows)`），条目随会话数增长会把居中面板撑出屏幕（原型 `.pal-box` 是 `max-height:60vh` + `.pal-list{overflow-y:auto}`） |

### 17.2 派发与手写的分界（按需协调本地模型）

**派发 2 卡**（机械、有确定验收、单卡 ≤2 文件）：

- **J36**：命令面板两类新动作（`OpenCap` / `OpenSession` + `PaletteItem::session` + 分派分支 + 会话条目 + 单测），
  2 文件、卡面给了逐字 `blocks_hint` 与 9 条 `must_contain`。
- **J37**：输入框占位符文案（1 文件 1 处），照 J9（搜索框占位符）的同型卡。

**编排者手写 4 处**，理由逐条登记：

- **#19 / #27 的接线**在 `session_render.rs` 的**单行 `#[rustfmt::skip]` 长句**里——README「已知弱点」明写模型在这类
  几百列单行上容易误判，且本波已因在这行里插 `//` 注释踩过一次（教训 47）。
- **面板限高滚动**：8 行布局改动，且卡面 `SYSTEM` 提示词里写着「这个 gpui 版本**没有** `max_h()`」，与事实不符
  （`changes_diff.rs:53` 就在用）——让模型照抄一段与它自己系统提示矛盾的药方，不如自己改。
- **#27 的单测**：6 行，跟着纯函数一起落。
- **「打开 Skills」条目本身**：J36 卡面漏了它，模型照卡办事只加了变体与分派分支，被 clippy `dead_code` 拦下（教训 48）。

**登记不做（附理由，不为凑数硬做）**：

- **#101 Skill / 插件命令执行**：原型 `5223-5224` 是「切到会话页 + 把 `/slug ` 写回输入框 + 聚焦」。本仓 `set_value`
  需要 `&mut Window`，而 `run_palette_action` 没有 window，穿参要同时改 G4 拦截器与 G7 面板两处调用点；且 gpui 侧
  「聚焦输入框」不可靠（W9 已因同类理由把斜杠所有权改成「上方有无浮层」判定）。留作独立卡。
- **#21 改绑弹窗预填当前目录**：同样卡在 `open_rebind_dir_modal` 没有 window；且弹窗正文已经显示「当前目录：X」，
  预填同目录会让「保存」变成一次同目录 no-op 写 + 审计。
- **#42 输入框多行化**：见 17.1，属结构性改动。

### 17.3 事故：`run_card.py` 的 `git checkout --` 回滚在脏工作区里是破坏性的

J36 首轮 `cargo check` 失败（卡面自己的错：`dir_tail` 返回 `String`，构造器收 `&str`），runner 按老逻辑
`git checkout -- <touched>` 回滚——但本仓按纪律**全程不 commit**，工作区常年脏，于是 `src/palette.rs` 与
`ui/app/palette.rs` 被**打回 HEAD**，W7–W9 尚未提交的改动（`CheckAllModels`、`ModalKind::SpecPicker` 分派、
`slash_move`、`pick_slash`、「关于 apiarist」条目）全部消失。

恢复方式：这两个文件在本会话里**全文读过**，逐字写回后用 `cargo fmt --check` + `cargo test`（0 failed）+
`git diff --stat` 文件数与插入行数对账（43 files / 1239 → 恢复后 43 files / 1243 insertions，差额是本波另两处改动）。

修复（`scripts/run_card.py`）：新增 `backup()` / `restore()`，跑卡前把 `files_allow` 的内容抄到
`target/cards/backup/`，失败时按快照还原（跑卡前不存在的文件直接删除），**不再调用 git**。
教训见 17.6 第 46 条。

### 17.4 执行记录（2026-12-04）

| 卡 / 来源 | 项 | 改动文件 | 说明 |
|---|---|---|---|
| J36（派发） | #99 / #100 | `src/palette.rs`、`ui/app/palette.rs` | `PaletteAction::OpenCap(&'static str)` + `OpenSession(String)`、`PaletteItem::session()`、两个分派分支（OpenCap 区分「已在能力中心 / 不在」以免连发两次 `capability/list`）、`palette_items()` 追加会话跳转条目、2 单测 |
| 编排者补（J36 漏项） | #99 收尾 | `src/palette.rs` | 「打开 Skills」条目（`OpenCap("skill")`）+ 1 单测；clippy `variant OpenCap is never constructed` 拦下的就是它 |
| J37（派发） | #38 | `ui/app/init_inputs.rs` | 占位符改「给 agent 下达任务…（Enter 发送，/ 唤起技能与命令）」；**落盘后由编排者删掉照抄来的「Shift+Enter 换行」**（本仓单行输入框不成立） |
| 手写 | #19 / #27 | `ui/app/session_render.rs`、`ui/app/changes.rs` | 头部状态点改走 `phase_for_session`（#126 的 P0 残留就此清掉）；`changes_pill_text` 纯函数 + `pending_changes_text` 委托 + 1 单测；0 待审时 pill 着 `OK` 色 |
| 手写 | #100 配套 | `ui/app/overlay_render.rs` | 面板结果列表包进 `id("palette-list")` + `max_h(px(420.))` + `overflow_y_scroll()` |
| 修工具 | — | `scripts/run_card.py` | 回滚改为快照还原（见 17.3） |

**门禁（W10 末）**：`cargo test --workspace` **273 passed**（core 163 + 集成 6 + view 102 + doctest 2，较 W9 **+4**：
#27 一条、J36 两条、「打开 Skills」条目一条）· `cargo fmt --all -- --check` 干净 ·
`cargo clippy --workspace --all-targets -- -D warnings` **exit 0、零警告** ·
`check_rs_lines.sh` PASS 无豁免（`src/palette.rs` 210 / `ui/app/palette.rs` 213 / `changes.rs` 238 /
`overlay_render.rs` 257 / `session_render.rs` 156）· `unwrap_scan.py --gate` 生产 panic 点 0。
**未 commit**（`git status --short` 91 项）。

### 17.5 清单口径变更

- **#126 `session.state` 每会话独立**：清单里记的两处残留（头部状态点 #19、rail 徽标 #137）**至此全部清掉** → 升为已修复。
- **#97 关于**：原判「缺失 / 无条目」不成立，条目与弹窗分派早已在树里 → 核实更正为已修复（同 W9 的 #107）。
- **#42**：维持「部分」，根因从「斜杠 Enter 只补全」改为「本仓输入框是单行 `InputState`，Shift+Enter 不换行」。
- **#99**：升为「部分」——Skills 直达已落地，Spec 直达无内核筛选档，不做。
- **#92 内置条目集合**：条目数 17 → 21（+ 每会话一条跳转），仍差原型的「打开 Spec 实施上下文」与「治理设置弹窗」，维持「部分」。

### 17.6 教训 46–51

46. **派发脚本的回滚方式必须先于派卡确认**：`git checkout --` 在「全程不 commit」的工作区里等于**删除未提交改动**。
    J36 首轮一个 `E0308` 就抹掉了两个文件里三波的成果。已改成跑卡前快照 + 按快照还原。
    推论：任何「失败即回滚」的自动化工具，都要先问「回滚的目标状态是什么」——在本仓是**跑卡前**，不是 HEAD。
47. **`#[rustfmt::skip]` 的单行长语句里绝对不能插 `//` 注释**：`//` 会把该行**剩余部分**全部注释掉，整条
    `match` 表达式随之消失，而编译器报的是「unclosed delimiter」并把位置指到文件末尾的 `}`，
    与真实原因（一句注释）相去甚远。说明文字要写到函数**上方**的独立注释行。
48. **卡面只给「动作变体 + 分派分支」是不够的，还得有构造点**：模型严格照卡办事，于是留下一个没人构造的枚举变体，
    被 `clippy -D warnings` 的 `dead_code` 拦下。派卡时 `must_contain` 要包含**条目/调用点本身**的 grep 标记。
49. **照抄原型文案前先验本仓的组件能力**：J37 把原型 placeholder 里的「Shift+Enter 换行」一起抄了，
    但本仓输入框是单行 `InputState`，这个快捷键根本不存在。原型是 `<textarea rows=2>` 才成立。
    **界面不能承诺做不到的操作**——这条与 W5 拒绝写死「内置工具 6」是同一类错误。
50. **中断 / 拒绝的工具回执不等于文件状态**：被中断的那次 Edit，事后 Read 发现内容**已经在文件里**。
    判断「改没改」只认 Read，不认回执；本波据此才对上 98 → 99 的测试计数差。
51. **测试计数差值要当轮对账到条**：W9 记 269（view 98）、W10 末 273（view 102），差的 4 条逐条可归因
    （#27 一条、J36 两条、Skills 条目一条）。另外 `grep -c "#\[test\]"` **数不全**——本仓还有 `#[gpui::test]`
    （`shell/ui_tests.rs` 4 处），要数以 `cargo test -- --list | grep -c ": test"` 为准。

## 18. W11（G8 / G2 / G5 / G10）：消息卡与上下文收尾

> 原波次表到 W9 收官，W10 / W11 均为收官后按剩余项新排。本波派发 **J38 / J39 / J40 三卡**，
> 三卡 `files_allow` 互不相交可并行；#25 的纯函数层（新文件）与 #35 / #12 的跨文件接线由编排者手写。

### 18.1 数据源核实（实施前，逐条读原型原文 + 本仓代码）

| 项 | 原型事实（`docs/design/apiarist-ui-prototype.html`） | 本仓现状 | 判定 |
|---|---|---|---|
| #47 pretty JSON | `2905` `JSON.stringify(m.args, null, 2)` —— 参数以缩进 2 空格的 JSON 呈现 | `message_cards.rs::pretty()` 对 `Value::String(s)` 直出 `s`，内核把 `arguments` 当**字符串**塞进来时不会重排 | 可做：抽 `pretty_json_text()`，只对 object / array 缩进，**标量与非 JSON 原样**（否则 `"ok"` 会被写成裸 `ok`、日志正文会被误重排） |
| #25 上下文用量 | `2867` `pct = Math.min(100, Math.round(s.ctx / s.ctxMax * 100))`；`2875` `.ctxmeter` 文本 + 一根条 | `context_tool_status.rs` 只有一行文本 `上下文 ≈ N tok / max（估算）`，无百分比、无条 | 可做：纯函数层 + 头部条。**前提**：内核无「本轮真实 token」，全部是字符数估算，文案必须自带「估算」 |
| #44 assistant 头像 | `2893` 只在 assistant 分支渲染 `<div class="avatar">`，user 气泡无头像 | 消息卡纯气泡，无任何标识 | 可做：固定配色占位。**内核无头像 / 头像色字段**，不能伪装成用户画像 |
| #35 安全边界 pill | `2084` `title="ADR 0006：工作目录内读写免确认；目录外须授权；跨会话写入硬拒绝"` | composer 有 model / effort / temp / tools 四枚 chip，无安全边界说明 | 可做：文案已对 `docs/decisions/0006-*.md` 核实，非照抄原型 |
| #12 会话列收起 | `2870` 头部 `<span id="hamburger" data-action="toggle-sesscol">` | 会话列宽度固定 `shell::SESSION_COL_W`，无折叠入口，也无对应视图状态键 | 可做，但**入口位置必须改**：本仓头部只在**选中会话**时渲染，照搬 hamburger 会在「收起后无选中会话」时把自己锁死 |
| #92 命令面板条目 | 原型含「新建会话」「切换主题」 | `palette.rs::default_items()` **早有** `PaletteItem::new("新建会话", "Ctrl+N", OpenNewSession)`；本仓无主题切换设施 | **清单口径过期** → 更正，不改代码（同 #97 / #107） |

### 18.2 派发与手写的分界（按需协调本地模型）

**派发 3 卡**（机械、验收确定、单卡 ≤2 文件且互不相交）：

- **J38** `#47`：`message_cards.rs` 新增 `pretty_json_text()` + `pretty()` 委托 + 3 单测。卡面逐字给出
  「object/array 才 `to_string_pretty`、其余 `s.to_string()`」的判定形状与 `must_contain`。
- **J39** `#25` 接线：`context_tool_status.rs` 新增 `ctx_est()`、`context_usage_text()` 改委托、新增
  `context_usage_pct()`。**纯函数层 `ui/ctx_meter.rs` 由编排者先建好**（沿用 W10 教训：新文件不派发，
  模型会自己发明一份签名不同的实现，再在委托处对不上）。
- **J40** `#44`：`message_card_widgets.rs` 新增 `assistant_avatar()`、`message_card_simple.rs` 的
  `CardKind::Assistant` 分支用 flex 行包住气泡。卡面明写「只给 assistant，user 分支不动」。

三卡均通过 runner 的 `cargo check -p` → `cargo test -p` → `must_contain` grep（日志
`target/J38.log`、`J39.log`、`J40.log`；块数 2 / 1 / 2）。

**编排者手写 3 处**，理由逐条登记：

- **`ui/ctx_meter.rs`（新文件 + 5 单测）**：见上。
- **#35**：落在 composer 的 chip 链上，且需要判断「是否已绑目录」——`dir_tail(self.working_dir.trim()).is_empty()`
  这个判据是从 `dir_pill_text` 现有逻辑里读出来的，卡面无法可靠给出。
- **#12**：一条改动横跨 `types/session.rs`（`OverlayState`）、`view_state/types.rs`、`view_state/store.rs`
  （encode/parse）、`view_state/tests.rs`（两处穷举字面量）、`doc_view_state.rs`（快照）、
  `session_lifecycle.rs`（恢复）、`inspector.rs`（动作）、`session_render.rs`（渲染门 + 恢复窄条）**八个文件**，
  属跨层接线，不是机械替换，不派发。

**放弃候选（附理由，不硬凑）**：#89 / #37 / #91 / #84 / #130 需内核生产者或结构改造（D1 本期不补）；
#92 核实为清单口径过期，无代码可改。

### 18.3 三处有意差异（与原型的偏离，逐条登记）

- **#12**：折叠入口是头部 pill「隐藏会话列表」，**恢复入口是常驻 34px 窄条**上的「»」（`session_column_reopen_bar()`）。
  原型只有一个 hamburger，因为它头部恒在渲染；本仓头部只在选中会话时渲染，照搬会在「收起 + 无选中会话」
  时**再无入口**。窄条带 `tooltip("显示会话列表")`，不改变其余布局。
- **#35**：原型是带 `title` 的 `div`，本仓 `div` 无公开 `tooltip()`，故用 `Button::new("cfg-security").ghost().tooltip(...)`。
  tooltip 语义不变，代价是多一个可聚焦控件。
- **#25**：`maxTokens` 未知（`None` / `0`）时**只出文本、不画条**——没有分母的进度条会让人误判余量；
  配色只用两档（≥90 走 `WARN`、否则 `ACCENT`），`ui/constants.rs` 没有橙色档，**不为这一个条新增颜色常量**。
- **#44**：头像是固定配色 + 「AI」字的**占位**，内核无头像数据；只表达「这是 agent 在说话」。

### 18.4 执行记录（2026-12-04）

| 卡 / 来源 | 项 | 改动文件 | 说明 |
|---|---|---|---|
| 编排者（新文件） | #25 | `ui/ctx_meter.rs`（新建，117 行）、`ui/mod.rs` | `ctx_est_tokens` / `ctx_pct` / `ctx_usage_text` / `ctx_meter_label` + `ctx_bar_color`，5 单测 |
| J38（派发） | #47 | `ui/app/message_cards.rs` | `pretty_json_text()` + `pretty()` 的 `Value::String` 分支委托 + 3 单测 |
| J39（派发） | #25 | `ui/app/context_tool_status.rs` | `ctx_est()`、`context_usage_text()` 委托、新增 `context_usage_pct()` |
| J40（派发） | #44 | `ui/app/message_card_widgets.rs`、`ui/app/message_card_simple.rs` | `assistant_avatar()` + `CardKind::Assistant` 分支包 flex 行 |
| 手写 | #25 | `ui/app/session_render.rs` | 头部文本换 `ctx_meter_label(&self.context_usage_text(), self.context_usage_pct())` |
| 手写 | #35 | `ui/app/session_render.rs` | composer 在 `tools_chip` 后加 `cfg-security` ghost 按钮 + ADR 0006 tooltip |
| 手写 | #12 | `types/session.rs`、`view_state/{types,store,tests}.rs`、`doc_view_state.rs`、`session_lifecycle.rs`、`inspector.rs`、`session_render.rs` | `OverlayState::sess_col_collapsed`（反向存储）→ `ViewState::session_list_collapsed` → JSON 键 `sessionListCollapsed` → 快照 / 恢复 → `toggle_session_column()` → 渲染门 + 恢复窄条 |

**编译期踩到的三个真错**（都在派发产物之外，由门禁暴露后手修）：

1. `E0425 cannot find value ORANGE`（`ctx_meter.rs`）——配色表里没有橙色档，降为两档；
2. `E0277 f32: From<u32> is not satisfied`——`f32::from(p)` 改 `p as f32`；
3. `E0061 this method takes 1 argument but 2 arguments were supplied`——在 `#[rustfmt::skip]` 巨行里把新 pill
   直接插进 `.child(` 后面，变成 `.child(a, b)`；必须是链式 `.child(a).child(b)`。

**门禁（W11 末）**：`cargo test --workspace` **281 passed**（core 163 + 集成 6 + view 110 + doctest 2，较 W10 **+8**：
`ctx_meter` 5 条 + `pretty_json_text` 3 条）· `cargo fmt --all -- --check` 干净（runner 不跑 fmt，由编排者补跑）·
`cargo clippy --workspace --all-targets -- -D warnings` 无输出 · `check_rs_lines.sh` **PASS 无豁免**
（`context_tool_status.rs` 289 / `message_cards.rs` 280 / `message_card_simple.rs` 258 / `ctx_meter.rs` 117，
J39 落盘时曾**正好 300 行**贴线，删掉冗余注释后为 289）· `unwrap_scan.py --gate` 生产 panic 点 0。
**未 commit**（`git status --short` 95 项）。

### 18.5 清单口径变更

- **#92 内置条目集合**：清单写「无『新建会话』条目」不成立——`default_items()` 早有该条目（含 `Ctrl+N` 别名），
  「切换主题」本仓无主题设施。维持「部分」，但把差异原因改写为**主题类条目缺失**，不再算作「新建会话缺失」。
- **#47**：W2 的降级理由（「完整 pretty JSON 不成立」）已消除 → 升为已修复。
- **#44**：原判「缺失」→ 已修复，但**限定为固定配色占位**，不写成「用户头像」。

### 18.6 教训 52–56

52. **巨行 `#[rustfmt::skip]` 上动手前，先用 `grep -o '.\{N\}锚.\{M\}'` 取真实子串**：从 Read / grep 的**显示输出**里
    复制片段会带上不存在的缩进，Edit 必然「String to replace not found」。行内取唯一片段作为 `old_string` 最稳。
53. **在巨行里插元素只能改成链式调用，不能塞进同一个 `.child(` 的参数位**：`div` 的 `child()` 是单参数，
    `.child(a, b)` 报的是 `E0061 takes 1 argument but 2 were supplied`，而真实问题是**漏了一个 `.child`**。
54. **旧快照里的字段名一律重新 grep**：本轮按记忆使用 `self.dir_bound`、`session_dir_text`、`tools_pill`、
    `let send_label = if self.busy` 全部落空，真实是 `self.working_dir`、`dir_pill_text`、`dir_tail`、
    `model_chip / effort_chip / temp_chip / tools_chip`。**行号与局部变量名不属于可跨会话携带的事实**，
    只有函数签名与 RPC 字段名才值得照抄。
55. **贴线文件要当场腾出余量**：J39 落盘后 `context_tool_status.rs` **正好 300 行**，`check_rs_lines.sh` 是
    严格 `< 300`，靠删冗余注释降到 289 才过。派卡时把「目标文件当前行数」写进 `facts`，让模型自己留出余量。
56. **穷举字面量的 round-trip 用例必须取非默认值**：`view_state/tests.rs` 的构造点补 `session_list_collapsed` 时，
    round-trip 那处特意写 `true`——默认 `false` 时**即使 encode/parse 漏了键也测不出来**，等于白加一个字段。

## 19. W12（G5）：授权档位收尾（2026-12-04）

> 本波只改 **2 个文件**（`ui/constants.rs`、`ui/app/session_render.rs`），剩余 32 项里绝大多数要么需内核
> 生产者（D1 本期不补），要么已在长期「部分 / 不做」登记表里。W12 的另一半产出是**三条核实更正**
> （#31 / #89 / #103），其中 #103 推翻了上一波自己写的「不可做」判定。

### 19.1 数据源核实（实施前，逐条读内核代码 + 原型原文）

| 项 | 事实 | 判定 |
|---|---|---|
| 三档该在哪 | 原型 `2085` `<span class="seplabel">授权</span><div id="authSeg">` 位于 composer 的 `.comp-top`，**紧跟 2084 的安全边界 pill** | 本仓把三档挂在**头部**＝位置错。可做：整段搬到 composer chips 行 |
| 三档真实语义 | `tools/fs/gate.rs:35`（confirm 连目录内也问）、`gate.rs:61-66`（auto 目录内直接放行 + 审计 `permission.auto_allowed`）、`tools/auth.rs:30-34`（**只有 `mode=="memory"` 才查 `permissions` 表**） | 说明文案按此三条写；`auto` 档必须写「目录外仍逐次授权**且不查记忆**」，否则是给用户假承诺 |
| 合法档位值 | `sessions.auth_mode` 的 `CHECK (confirm\|memory\|auto)`、`sessions_records.rs:212-215` 白名单，默认 `memory` | 视图不再硬编码档位，抽 `AUTH_MODES` 常量表 |
| 原型档位文案 | 原型 `3217` `AUTH_MODES[].d` 写「AI 判断」 | **不照抄**——本仓没有任何「由 AI 判断」的门控代码，属名实不符 |
| #89 | 原型 2399 / 5182 的 kv 就是「端点、运行时长、数据目录、停机入口」四项，**原型没有「重新检查」**；本仓 `kernel_lifecycle.rs` 另有「状态库路径」+ 二段式确认停机 | 清单拿不存在的控件当缺口 → 升已修复 |
| #31 | 头部 `Button::new("apiarist-upgrade-industry")` 门控 `industry_rev.is_some()`，**W8 已落地** | 清单行号漂移 → 升已修复 |
| #103 | `capability/types.rs:44` `pub kind: String`；`assemble.rs:23` `kind: cap.kind`（Skill）、`plugin.rs:64` `"plugin"`；`endpoint/dispatch/capability.rs:206-216` 原样下发 `commands`；视图 `palette_items()` 已按 `kind` 写来源、`overlay_render.rs:57` 已渲染 | **推翻上一波「不可做」**：三档来源（内置 / Skill / 插件）早已齐备 → 升已修复，未改代码 |

### 19.2 派发与手写的分界

**派发 1 卡 J41**（`scripts/cards/j41.json`，日志 `target/J41.log`，`files_allow` 只有 `ui/constants.rs`）：
模型产出 `AUTH_MODES`（`[(&str,&str,&str);3]`）+ `auth_mode_hint()` + `AUTH_MODE_BOUNDARY` +
`AUTH_MODE_UNKNOWN_HINT` + 4 个单测，一次通过 runner 的 `cargo check -p` → `cargo test -p` → `must_contain`。

- **文案是编排者的活**：三档说明、硬边界、回落文案**逐字写进卡面 `facts`**，并写「一个字都不要改」。
  理由：文案的正确性来自内核门控代码与 ADR 0006，模型只会顺着手感润色，而原型那句「AI 判断」正是这种润色的产物。
- 反向把口径钉进测试：卡面要求单测断言四段文案**不含**「AI」与「判断」二字（`auth_mode_copy_says_no_ai_judgement`）。

**编排者手写**：`session_render.rs` 的两处巨行改动（头部删三档、composer 插「授权」标签 + 三档）——
`#[rustfmt::skip]` 单行 DSL 里 `child()` 单参数、行内禁写 `//`、锚点要从文件里 `grep -o` 取真实子串，
模型连续两波在这类巨行上出错（教训 53 / 54），不派发；另给两个新常量补 `///` 文档注释。

**只有 1 卡的原因（不硬凑）**：W12 的另两项（#89 / #31 / #103）核实后**无代码可改**；#36 / #37 的实质
改动全在巨行上，可派发的机械部分就是那份纯数据层。为凑卡数去改无关文件属于本计划明确禁止的行为。

### 19.3 执行记录

| 卡 / 来源 | 项 | 改动文件 | 说明 |
|---|---|---|---|
| J41（派发） | #36 / #37 | `ui/constants.rs`（25 → 85 行） | 档位表 + `auth_mode_hint()` + 边界/回落文案 + 4 单测 |
| 手写 | #36 | `ui/app/session_render.rs` | 头部删 `auth_buttons` 整段与 `.child(auth_buttons)`；composer 在 `cfg-security` pill 后插 `auth_seg_label` + `auth_seg`（遍历 `AUTH_MODES`，`Button::ghost().tooltip()`，`debug_selector` 仍为 `auth-mode-{mode}`） |
| 手写 | #37 | `ui/app/session_render.rs` | 「授权」标签 tooltip = `AUTH_MODE_BOUNDARY` + `当前档位：{auth_mode_hint(&self.auth_mode)}` |
| 核实更正 | #31 / #89 / #103 | 仅文档 | 清单口径过期 / 判错，无代码改动 |

**门禁当场抓住的两个真问题**（都在派发产物之外）：

1. `E0308 expected &str, found String` ×4——`for (mode, label, hint) in AUTH_MODES` 解构出的字段**已是 `&str`**，
   编排者按 `&&str` 的直觉写了 `*label` / `*hint`，多解引用一层变成 DST `str`。数组按值迭代解构即字段本身。
2. `dead_code: func auth_mode_hint is never used`——查表函数建好却没人消费者。这不是「测试引用就算用」：
   `#[cfg(test)]` 里的引用不进入正式构建。**修法不是加 `#[allow(dead_code)]`**，而是补上真正的消费点：
   「授权」标签的 tooltip 并入 `当前档位：auth_mode_hint(&self.auth_mode)`——未知档位只可能从 `self.auth_mode`
   出现（旧库 / 外部写入），那里恰是回落文案的用武之地，`AUTH_MODE_UNKNOWN_HINT` 也随之一并被用。

### 19.4 有意差异（登记）

- 三档从 `div`（头部）改为 `Button::ghost()`（composer）：**本仓 `div` 无公开 `tooltip()`**（W11 #35 已登记同一约束），
  说明入口只能挂 Button，代价是 composer 多 4 个可聚焦控件；选中态沿用 `ACCENT` / `USER_BUBBLE` 配色，未引入新色值。
- 档位说明不照抄原型（原型「AI 判断」与本仓门控代码不符）；`auto` 档如实写明「目录外仍逐次授权、不使用授权记忆」。
- 未知档位不伪装：三档按钮按 `self.auth_mode` 等值高亮，未知值时**一个都不高亮**，并在「授权」标签 tooltip 里给回落文案。

### 19.5 门禁（W12 末）

`cargo test --workspace` **285 passed**（core 163 + 集成 6 + view 114 + doctest 2，较 W11 **+4**，全部来自 J41）·
`cargo fmt --all -- --check` 干净 · `cargo clippy --workspace --all-targets -- -D warnings` 无输出 ·
`check_rs_lines.sh` **PASS 无豁免**（`constants.rs` 85 / `session_render.rs` 211）· `unwrap_scan.py --gate` 生产 panic 点 0。
**未 commit**（本仓常年脏，多波改动不提交，按用户指令保持不 commit）。

### 19.6 教训 57–60

57. **判「内核缺字段」必须查到结构体，不能只看 manifest 解析函数**：#103 的 `kind` 由**装配层**
    （`capability/assemble.rs:23`）补齐，只读 `capability/plugin.rs` 的解析路径就会得出「没有 kind」的错判，
    并把一项**早已完成**的功能登记为「不可做」。凡是判数据源缺失，沿 RPC 回执反查到 `Serialize` 结构体字段为止。
58. **「原型里没有的控件」不能当缺口**：#89 拿「重新检查」扣分，而原型 kv 表从来没有该按钮；本仓实现还是原型口径的超集。
    清单里的「缺 X」先 `grep` 原型原文，确认 X 真存在过。
59. **按值迭代数组元组时字段已是目标类型**：`for (a,b,c) in [(&str,&str,&str);3]` 里 `a` 就是 `&str`，
    写 `*a` 直接 `E0308`。写 `*` 之前先想清楚解构层级，别靠编译器试。
60. **新建的纯函数必须当场找到消费者**：`auth_mode_hint` 建完即 `dead_code`，靠 `#[allow]` 或「测试里有引用」糊过去
    等于交付死代码。正确做法是回到需求（#37 的「当前档位」说明）把它接上，让回落文案有真实触发路径。

## 20. W13（G7/G4/G5/G9）：斜杠菜单、命令面板与装配页收尾（2026-12-05）

> 本波是「剩余 32 项」里**最后一批纯视图侧可动**的项：4 项改代码（#122 / #101 / #21 / #129）、2 项核实更正
> （#2 / #14）、1 项落了能做的一半（#91 正文侧）。**内核 `apiarist-core` 零改动、零新增 RPC、零新增 JSON 字段、零新增依赖。**
> 关键前提：W10 登记的「`&mut Window` 穿不通」在本波被打通，`#101` / `#21` 因此从「本期不做」转为已修复。

### 20.1 数据源核实（实施前，逐条读内核代码 + 原型原文）

| 项 | 事实 | 判定 |
|---|---|---|
| #122 desc 从哪来 | 内置命令的描述**内核已有唯一权威来源** `apiarist-core/src/endpoint/command_consts.rs` 的 `HELP_TEXT`（8 条命令逐条中文说明）；贡献命令在 `capability/contributions` 回执里带 `description` | 不自己编说法：内置 8 条**逐字**取 `HELP_TEXT`，贡献命令取 `c["description"]`；候选结构从二元组升为三元组 `slash_candidates: Vec<(String,String,String)>`（`apiarist_view.rs:186`） |
| #122 菜单显示 | 原型 `5017` 在标题下方 `<small>` 一行描述，`5019` 还有一列 `kind` | 描述行照做；**kind 列不做**（见 20.4） |
| #101 命令执行语义 | 原型 `pickSlash`（`5022-5028`）只把 `it.cmd+' '` 写回输入框并关菜单，仅 `/spec` 特判才 `sendCurrent()` | 「预填不代发」即与原型一致；`PaletteAction::Hint` → **`FillInput(String)`**（`src/palette.rs:22`），消费端 `run_palette_action` 的 `FillInput` 分支（`ui/app/palette.rs:90`） |
| #21 预填依据 | 原型 `5123` 改绑弹窗 `value="'+esc(s.dir)+'"` | 预填照做；**no-op 顾虑另解**：发 RPC 前比 `dir == working_dir.trim()`，相等直接关窗写「目录未变化，未提交」，不产生 no-op 写与 `session.working_dir.set` 审计噪音 |
| #129 修订口径 | 会话侧只有 `industry_rev`（固定档），项目当前修订在 `chain/session_progress` 回执里；原型 `2981` 写 `(pack.rev \|\| 1)`，把「未知」当「rev 1」 | 抽 `ui/industry_rev.rs::pack_rev_badge(pinned, project_rev)`；**拒绝 `\|\| 1` 兜底**——项目修订未知时只写「固定 rev N」，不宣称「已是最新」也不给升级按钮 |
| #91 侧栏数据源 | 原型文档侧栏要「每文件的行数/状态」等字段；视图侧 `asset/list` 与 `doc/*` 回执都没有对应字段 | **侧栏不做**，只落正文侧逐行 + 行号；不拿现有字段凑数，#91 维持「部分」 |
| #2 搜索字段 | 原型 `2845` 只匹配 `s.title` / `s.dir`；本仓 `session_matches`（`helpers_view.rs:29-37`）匹配 name / model / working_dir / id，大小写不敏感，已有 `tests_session.rs` 用例 | 本仓是原型**超集** → 原判「部分」把「字段名不同名」当成缺字段，**改判已修复，未改代码** |
| #14 项目过滤 | 视图 `refresh_sessions`（`ui/app/session_lifecycle.rs:9-17`）按 `active_project` 传 `projectId`；内核 `session/list`（`endpoint/dispatch/session_lifecycle.rs:17-30`）据此走 `list_sessions_in_project(pid)`，仅 project 为空才退回全量 | 过滤**已在内核侧生效**，视图再过滤一遍属重复过滤（还会掩盖内核漏过滤）→ **改判已修复，未改代码** |

### 20.2 派发与手写的分界

**派发 3 卡**（`scripts/cards/j42.json`、`j43.json`、`j44.json`；日志 `target/J42.log` 等），`files_allow` 互不相交：

| 卡 | 目标 | 结果 |
|---|---|---|
| J44 | 新纯函数 `ui/industry_rev.rs::pack_rev_badge` + 4 单测 | **一次通过**（函数 + 测试齐活） |
| J43 | `doc_line_rows(text, limit)` 纯函数 + 4 单测 | **半张**：函数落盘、**单测漏写**，4 个单测编排者补 |
| J42 | `slash_matches` 自由函数 + 单测 | **两轮同因失败** → 编排者手写 |

**编排者手写**：`&mut Window` 的三处调用点穿通（`init_events.rs:113` 面板拦截器、`overlay_render.rs:39` 面板条目、
`inspector_assembly_page.rs` 检查器）+ `session_render.rs` 巨行内 6 个 `header_pill` 闭包签名升级 + `#21` 预填与
no-op 守卫 + `#101` 的 `FillInput` 分支与状态栏文案 + `#129` 装配页按钮与页头 pill 接线 + 新文件 `doc_lines.rs` 的
`mod` 登记。理由与前几波一致：**跨文件接线与 `#[rustfmt::skip]` 巨行不派发**（教训 53 / 54 / 60）。

### 20.3 执行记录

| 卡 / 来源 | 项 | 改动文件 | 说明 |
|---|---|---|---|
| J44（派发） | #129 | `ui/industry_rev.rs`（新，67 行） | `pack_rev_badge` + 4 单测；`match pinned { Some→…, None→return None }` 被 clippy `question_mark` 拦下，改 `let pinned = pinned?;` |
| J43（派发）+ 手写补测 | #91 | `ui/app/doc_lines.rs`（新，71 行） | `doc_line_rows(text, limit) -> (Vec<(usize,String)>, bool)`；`DOC_BODY_MAX_LINES = 1000` |
| 手写 | #91 | `ui/app/doc_view_state.rs` | `render_doc_body` 改「右对齐行号列 + 正文列」（原型 4625 的 `no` / `lc`），容器 `flex_1 + min_h(0) + overflow_y_scroll`；截断时末尾写「…已截断，仅显示前 1000 行（共 N 行）」；空行以空格占位保住行距 |
| 手写（J42 失败） | #122 | `ui/app/palette.rs`、`ui/apiarist_view.rs`、`ui/app/menu_render.rs` | `slash_matches` 三路小写包含；候选升三元组；菜单标题下补一行灰色描述 |
| 手写 | #101 | `src/palette.rs`、`ui/app/palette.rs`、`init_events.rs`、`overlay_render.rs` | `Hint` → `FillInput(String)`；`run_palette_action(.., window, cx)` 内 `cx.update_entity(&self.input_state, \|st, st_cx\| st.set_value(format!("/{cmd} "), window, st_cx))` + 关面板 + 状态栏「已填入 /xxx，补完参数按 Enter 发送」 |
| 手写 | #21 | `ui/app/rebind_dir.rs`、`ui/app/session_render.rs`、`inspector_assembly_page.rs` | 弹窗打开预填当前目录；`validate_work_dir` 之后、发 RPC 之前加 no-op 守卫；`open_rebind_dir_modal(window, cx)` 新签名 |
| 核实更正 | #2 / #14 | 仅文档 | 取证见 20.1，无代码改动 |

**J42 两轮失败的同一根因（本波最重要的模型行为观察）**：卡面要求「新增一个自由函数 `slash_matches`」，
模型两轮都把它写进了 `impl ApiaristView { … }` 块**内部**，于是它成了关联函数；单测按裸名 `slash_matches(...)` 调用，
`cargo test` 报 `E0425: cannot find function slash_matches in this scope`。锚点窗口本身是含 `impl ApiaristView` 起始行的，
模型「顺手」往里塞。**第三轮没再试**——按「失败两轮即停」的纪律改编排者手写，并在测试模块写
`use super::slash_matches;` 把「自由函数」这一事实钉进代码。后续卡面凡要求新增自由函数，`facts` 里必须显式写
「放在 `impl ApiaristView` **之外**（文件顶层）」，并把锚点窗口挪到 `impl` 块之前。

**runner 的 `must_contain` 只打 WARNING、不回滚**：J43 缺 4 个单测仍 `exit 6` 放行，`cargo test -p` 自然也不会失败
（少测试不减通过数）。**「编译过 + 字面标记在」≠「交付完整」**——6.4 步的人工语义核验必须逐卡比对
「卡面承诺的单测是否真在文件里」（`grep -c '#\[test\]'` 与卡面数字对账）。

### 20.4 有意差异（登记）

- 斜杠菜单**不加 kind 列**（原型 5019）：本仓菜单只有 8 条内置 + 少量贡献命令，来源列信息量低，且加一列要动整行 DSL 宽度；描述行才是 #122 的扣分点。
- 面板条目**不做键盘选中态**：本仓面板每次按键重建节点，hover 色已与原型 `.item:hover` 等价；做选中态需引入焦点索引并处理重建后丢失，收益不及成本。
- `pack_rev_badge` **拒绝原型的 `|| 1` 兜底**：项目修订取不到时不显示「已是最新」、不给升级按钮——宁可少说，不宣称无法证实的状态。
- 页头升级 pill 判据从「有 `pinned` 就显示」改为「**behind 才显示**」，与装配页按钮同一函数（`pack_rev_badge`）同一判据；#31 遗留的「两处刷新条件不一致」随之消掉。
- #21 预填后**允许原值提交吗**：不允许——no-op 守卫明确回「目录未变化，未提交」并关窗，避免把审计日志刷成噪音。

### 20.5 门禁（W13 末）

`cargo test --workspace` **297 passed**（core 163 + 集成 6 + **view 126** + doctest 2，较 W12 **+12**：#122 4 + #91 4 + #129 4）·
`cargo fmt --all -- --check` 干净 · `cargo clippy --workspace --all-targets -- -D warnings` 无输出 ·
`check_rs_lines.sh` **PASS 无豁免**（`doc_view_state.rs` 拆出 `doc_lines.rs` 后 282；`apiarist_view.rs` 299；`init_events.rs` 292；`rebind_dir.rs` 293）·
`unwrap_scan.py --gate` 生产 panic 点 0。**未 commit**（按用户指令全程不提交，工作区保持脏）。

### 20.6 教训 61–65

61. **要求「自由函数」必须显式禁止写进 `impl` 块**：模型默认把新函数塞进相邻的 `impl`，编译期表现为
    关联函数，测试表现为 `E0425`。卡面写「文件顶层 / `impl` 之外」+ 锚点窗口避开 `impl` 起始行，可一次过。
62. **`must_contain` 不合格不回滚，半张卡会被当成通过**：`exit 6` 只 WARNING。每张卡跑完 `grep -c '#\[test\]'`
    与卡面承诺对账，缺测试即视为未完成、当场补齐（本波 J43 的 4 个单测即此）。
63. **`<300` 行门禁要靠拆职责文件，不是压缩可读性**：`doc_view_state.rs` 309 行，正确解法是把「正文行切分」
    抽成 `doc_lines.rs`（纯函数 + 自己的测试模块），而不是删注释或压行；拆完 282 + 71，两边都留出余量。
64. **升级闭包签名要一次性数清消费点**：`header_pill` 从 `Fn(&mut Self, &mut Context<Self>)` 升到带 `&mut Window`
    牵动 6 个闭包 + 检查器 + 面板共 8 处调用点。先 `grep -n 'header_pill'` 全量列出再改，改到一半 `cargo check`
    只会报第一个，逐个补最费往返。
65. **「内核已经做了」也是一项修复结论**：#14 的过滤、#2 的搜索字段都在内核/视图侧**早已成立**，
    代价是必须读到内核 dispatch 才敢下结论。核实更正同样要写清取证路径（文件:行号），否则下一波会再判一遍。

## 21. W14（G6/G5）：弹窗与头部收尾（2026-12-05）

> 剩余 26 项里，绝大多数要么需要内核生产者（#45/#48/#50–#55/#130/#139，D1 本期不补），要么是
> 结构性改造（#42 换 `TextareaState`）。本波挑的是**纯视图侧、零新增 RPC** 的 5 项：一个缺失弹窗
> （#84）、两处入口/说明补齐（#24 / #79）、一处全屏页说明（#90），外加一条口径更正（#128）。

### 21.1 数据源核实（实施前，逐条读内核代码）

| 项 | 事实 | 判定 |
|---|---|---|
| #84 单文件 diff 从哪来 | `changeset/list`（`state/changes.rs:97-122`）SELECT 的 `before_text/after_text` 恒为 `NULL`，只有 `additions/deletions` 等元数据；全文只在 `changeset/get`（`state/changes.rs:124-137`）返回并由内核 `crate::diff::unified` 生成 `diff` | 弹窗按需对选中文件发一次 `changeset/get`；**不在视图侧重算 diff**（会导致两套 diff 口径） |
| #84 目录状态从哪来 | `changeset/summary`（`state/changes.rs:139-164`）LEFT JOIN `change_reviews`，`state` 取 `pending/approved/rejected` | 目录头与弹窗共用同一状态；抽 `dir_review_state` 纯函数 |
| #24 绑定状态 | `chain/session_progress` 回执含 `specId`，W7 起就落在 `overlay.spec_bound`（`session_lifecycle.rs:107-149`） | 页头 pill 的判据改用它；点击直接开 `SpecPicker` |
| #24 解绑 | 内核只有 `chain/link`，无 unlink | 继续不做，登记为内核能力边界 |
| #79 原型字段 | 原型 `5121-5124`：当前目录 / 新目录（绝对路径）/ 常显 `.err` 规则 / 取消 + 确认改绑 | 补标签、常驻规则与按钮文案；校验逻辑不动 |
| #90 原型全屏 | 原型 `2201-2206`：logo + 「内核已停机」+ 两行说明（父子绑定 / 数据已落库可无损续接）+ 重新启动按钮；重启中按钮禁用并显示「连接中」 | 补说明与重启中态；`ensure_kernel()` 同步阻塞，不做旋转动画 |
| #128 会话级绑定 | `overlay.spec_bound` 是**当前选中会话**的绑定 id，切换会话即重载 | 原判「无会话级绑定状态」已过期 → 核实更正，不改代码 |

### 21.2 派发与手写的分界

**派发 1 卡 J45**（`scripts/cards/j45.json`，`files_allow` 只有新建的 `ui/app/changes_preview.rs`）：
模型产出 `group_changes_by_dir` + `dir_review_state` + 4 单测。

- **首轮失败（已按快照回滚）**：测试模块写 `use super::{dir_review_state, group_changes_by_dir};`，
  测试里 `let changes: [Value; 0] = [];` 找不到 `Value` → `E0425`。卡面补「测试模块用 `use super::*`」后
  **二轮通过**。随后编排者给该文件补弹窗渲染的 `use crate::ui::*;`，测试模块的 `use super::*` 把 gpui 的 `test`
  宏带进作用域，`#[test]` 递归展开（`recursion limit reached`）→ 测试改为精确导入
  `use super::{dir_review_state, group_changes_by_dir, Value};`。
- **产物的落位调整**：函数先落在 `changes_preview.rs`（301 行，破 300 行门禁），按「拆职责文件」把两个纯函数
  原样搬到新文件 `ui/app/changes_group.rs`（85 行），弹窗渲染留 213 行；`changes_logs.rs` 的目录分组同时改为
  复用这对函数，删掉本地 `HashMap` 分组（行为不变：目录按首次出现顺序）。

**编排者手写**：`ModalKind::ChangesPreview` / `OverlayState::preview_dir` / 弹窗渲染与入口、Spec pill 的点击与
判据、改绑弹窗标签与说明、停机全屏说明与 `kernel_restarting` 状态。理由与历波一致：跨文件接线、gpui 巨行 DSL、
状态字段新增不派发。

### 21.3 执行记录

| 卡 / 来源 | 项 | 改动文件 | 说明 |
|---|---|---|---|
| J45（派发，二轮） | #84 | `ui/app/changes_group.rs`（新，85 行） | `group_changes_by_dir`（保序聚合）+ `dir_review_state`（approved/rejected/其余 pending）+ 4 单测 |
| 手写 | #84 | `ui/app/changes_preview.rs`（新，213 行）、`ui/app/overlay_render.rs`、`ui/app/modal.rs`、`ui/types/session.rs`、`ui/app/changes_logs.rs`、`ui/app/inspector_changes_page.rs` | `ModalKind::ChangesPreview` + `preview_dir` + 两处入口（检查器「diff 预览」改开弹窗、会话改动页目录头「预览」）；文件行点选复用 `select_change`，diff 复用 `render_changes_diff`；底部确认/驳回走 `changeset/review`；只展示同目录 diff |
| 手写 | #24 | `ui/app/session_render.rs` | pill 点击 → `open_spec_picker_modal(cx)`；高亮判据 → `!overlay.spec_bound.is_empty()`；删除页头下方重复的 spec 文本行（含渲染期写字段的副作用） |
| 手写 | #79 | `ui/app/rebind_dir.rs`（294 行） | 补「新目录（绝对路径）」标签、常驻规则说明、「确认改绑」按钮 |
| 手写 | #90 | `ui/render.rs`、`ui/app/kernel_lifecycle.rs`、`ui/app/init_task.rs` | 停机页两行说明 + 重启中标题/按钮；`kernel_restarting` 防重复拉起，Ready / Reconnected 复位 |
| 核实更正 | #128 | 仅文档 | 绑定状态早已存在（见 21.1），未改代码 |

### 21.4 有意差异（登记）

- #84 不做「一次性列出所有文件完整 diff」：`changeset/list` 不返正文，N 个文件要 N 次 `changeset/get`；
  改为点文件按需拉取，交互上等价于「先看文件清单、再看单个 diff」。
- #84 弹窗确认后**不自动关闭**：留在弹窗里看到状态从「待确认」翻成「已确认」，比关窗后只留一句状态栏更可核验。
- #24 解绑仍不做（内核无 unlink）；pill 没有 tooltip（本仓 `div` 无公开 `tooltip()`，同 W11 #35 / W12 #36）。
- #90 不画旋转动画：`ensure_kernel()` 是同步阻塞调用，动画没有渲染时机；也不写死「schema v3」。
- #128 的会话列表项仍不带 `specId`：原型只在 `cur()` 的页头用它，本仓按选中会话加载即可。

### 21.5 门禁（W14 末）

`cargo test --workspace` **301 passed**（core 163 + 集成 6 + **view 130** + doctest 2，较 W13 **+4**，全部来自 J45）·
`cargo fmt --all -- --check` 干净 · `cargo clippy --workspace --all-targets -- -D warnings` 无输出 ·
`check_rs_lines.sh` **PASS 无豁免**（`changes_preview.rs` 213 / `changes_group.rs` 85 / `render.rs` 277 /
`types/session.rs` 253 / `rebind_dir.rs` 294 / `apiarist_view.rs` 299）· `unwrap_scan.py --gate` 生产 panic 点 0。
**未 commit**（按用户指令全程不提交，工作区保持脏）。

### 21.6 教训 66–69

66. **带 `crate::ui::*` 的模块，测试里不能 `use super::*`**：gpui 的 `test` 宏会经 glob 进入作用域，
    `#[test]` 被递归展开（`recursion limit reached`）。用精确导入，或把测试搬到 `ui/tests_*.rs`。
67. **破 300 行的第一选择是拆纯函数，不是删测试**：`changes_preview.rs` 301 行时，把「聚合 + 状态」原样搬到
    `changes_group.rs`，两边都留出余量，且 `changes_logs.rs` 还能一并复用。
68. **`overflow_y_scroll` 只挂在 `StatefulInteractiveElement` 上**：普通 `Div` 直接调用会 `E0599`，
    链上先 `.id("…")` 变 `Stateful<Div>`；同文件里别人能编译，不代表你这段能。
69. **「缺失弹窗」先查数据链路再动手**：`changeset/list` 不返正文这条事实决定了弹窗必须按需 `changeset/get`；
    若在视图侧重算 diff，会与内核 `diff::unified` 形成两套口径。先读 dispatch，再定交互。

## 22. W15（G5/G9）：新建会话与设置收尾（2026-12-05）

> 剩余 21 项里再挑 4 项纯视图侧：一个弹窗补齐（#78）、一个设置动作（#121），外加两条口径更正
> （#125 / #127）。**零新增 RPC、零新增 JSON 字段、零新增依赖，`apiarist-core` 零改动。**

### 22.1 数据源核实

| 项 | 事实 | 判定 |
|---|---|---|
| #78 项目下拉 | `session/new` 接受 `projectId`（`endpoint/session.rs:44`）；`ProjectItem` 带 `industry`（`types/session.rs:72-82`），可按当前行业过滤 | 做成胶囊选择；当前/已选项目始终保留，避免选空 |
| #78 模型 | `session/new` 只接受 `providerRef`，模型取该端点 `models.first()`（`endpoint/session.rs:26-41`），没有 `model` 参数 | 选择粒度是**端点**，标签写「端点名 · 首个模型」，不承诺逐模型 |
| #78 预检 | 建会话后内核异步推 `session/checks` 通知（`endpoint/session.rs:63-77`），视图已在 `init_task.rs:83-92` 写状态栏 | 不新增提交前预检（无对应 RPC） |
| #78 装配预览 | 原型 `5112` 是静态说明（上下文/工具各由哪几层组成，「声明不等于授权」） | 文案照做，风险提示保留 |
| #121 五键 / 默认值 | 内核 `settings.rs::specs()` 正好五项，覆盖原型的回收/归档/容量/续用/清单；`schema[].default` 是字符串（`s.default.to_string()`），`settings/update` 会逐项校验后再落库 | 「无五键」是清单口径过期；恢复默认可用 `default` 生成补丁并走 `settings/update` |
| #125 `S.project` | 视图 `active_project`；`session/list` 按 `projectId` 走 `list_sessions_in_project`；原型额外 `projByIndustry` 只用于行业页切回上次项目（`3463/3475/4283`） | 会话 Tab 口径已等价；行业页的便捷状态不属本清单 |
| #127 授权/改动确认 | 授权卡已裁定文案完整（`message_card_simple.rs:216-221`）；改动侧 `change_dirs.state` 三态 | 比原型 `confirmed` 布尔更细，无缺口 |

### 22.2 派发与手写的分界

**派发 1 卡 J46**（`scripts/cards/j46.json`，`files_allow` 只有新建的 `ui/app/settings_defaults.rs`）：
`settings_default_patch(schema: &[Value]) -> Map<String, Value>` + 4 单测。**首轮即通过**（卡面写明 `default` 是字符串、
按 `kind` 解析、坏值跳过，模型没有臆造数字默认值）。

**编排者手写**：`render_new_session` 整段搬到新文件 `ui/app/new_session_modal.rs` 并扩成项目/端点胶囊；`OverlayState`
加 `ns_project` / `ns_endpoint`；`create_session_with_industry` 加 `provider_ref`；`new_session_industry_groups` 改为
按项目 id 取行业；设置页「恢复默认」按钮与 `apply_settings_patch` 复用。理由同历波：跨文件接线与 GPUI DSL 不派发。

### 22.3 执行记录

| 卡 / 来源 | 项 | 改动文件 | 说明 |
|---|---|---|---|
| J46（派发，一次过） | #121 | `ui/app/settings_defaults.rs`（新，106 行） | `settings_default_patch`：`int` → `i64`、`bool` → `true/false`；未知类型/缺 key/default/解析失败跳过；4 单测 |
| 手写 | #121 | `ui/app/settings.rs`、`ui/app/settings_render.rs` | 「恢复默认」按钮（`settings-restore-defaults`）；`update_setting` 与恢复默认共用 `apply_settings_patch`，成功后以内核回执刷新 |
| 手写 | #78 | `ui/app/new_session_modal.rs`（新，234 行）、`ui/app/overlay_render.rs`（258 → 176）、`ui/app/modal.rs`、`ui/types/session.rs`、`ui/app/session_lifecycle.rs`、`ui/app/industry_binding.rs` | 项目胶囊（按当前行业过滤）、行业包行、装配预览、端点胶囊；提交带 `projectId` + `providerRef`；自动建会话传 `None`；创建成功后 `active_project` 跟随所选项目（否则新会话不在当前项目列表） |
| 核实更正 | #125 / #127 | 仅文档 | 取证见 22.1，无代码改动 |

### 22.4 有意差异（登记）

- #78 模型选择粒度是**端点**而非模型：内核 `session/new` 没有 `model` 参数，标签明确写「取该端点首个模型」。
- #78 工作目录保留单输入（留空＝自动分配），代替原型两张 radio 卡；自动分配的路径本就不该由前端拼。
- #78 预检在建会话后由 `session/checks` 通知回报，不是提交前弹窗（内核无提交前检查 RPC）。
- #121 键名与范围以内核 schema 为准，不照抄原型的五个裸键；恢复默认逐项走内核校验，坏默认值不提交。

### 22.5 门禁（W15 末）

`cargo test --workspace` **305 passed**（core 163 + 集成 6 + **view 134** + doctest 2，较 W14 **+4**，全部来自 J46）·
`cargo fmt --all -- --check` 干净 · `cargo clippy --workspace --all-targets -- -D warnings` 无输出 ·
`check_rs_lines.sh` **PASS 无豁免**（`new_session_modal.rs` 234 / `settings_render.rs` 245 / `settings_defaults.rs` 106 /
`types/session.rs` 257 / `apiarist_view.rs` 299）· `unwrap_scan.py --gate` 生产 panic 点 0。
**未 commit**（按用户指令全程不提交，工作区保持脏）。

### 22.6 教训 70–74

70. **改 `mod.rs` 的模块列表要用「前后两行」做锚点**：只锚 `pub(crate) mod modal;` 一行并替换，会顺手把相邻模块名
    改掉（本次一度把 `modal` 换成 `new_session_modal`，编译前核对列表时发现）。插入新模块时把上一行与下一行一起写进
    old_string，或者用「插入到 X 之后」的两行锚点。
71. **内核 API 的粒度就是 UI 的粒度**：`session/new` 只有 `providerRef`，就别在界面上做逐模型选择；标签写清
    「该端点首个模型」，比做一个会被内核忽略的下拉框诚实。
72. **schema 的 `default` 可能是字符串**：`SettingSpec.default` 是 `String`，恢复默认要先按 `kind` 解析、坏值跳过；
    直接用 `Value::from(default)` 会把 `"7"` 提交成字符串，被内核 `int` 校验拒绝。
73. **「恢复默认」必须走内核校验**：即使视图已经知道默认值，也要把补丁交给 `settings/update`，让范围校验、落库与审计
    在同一处发生；不要在视图里直接改 `settings_values`。
74. **弹窗里能改「作用域」时，提交后要同步视图的当前作用域**：新建会话可切项目，创建成功后必须把 `active_project`
    跟随过去，否则列表按旧项目过滤，新会话「建了但看不见」——原型 `5603` 也是这么做的。

## 23. W16（G2）：多会话流式与授权残留收尾（2026-12-05）

> 剩余 17 项逐条复核后，只有两项是纯视图侧可做：**#124**（切走的会话不再攒流式预览）与
> **#139 的视图侧一层**（reply 失败不清卡）。其余 15 项维持 W8–W15 的阻塞登记：#45 / #48 / #50–55 / #130
> 内核无生产者或属 D1，#42 需把单行 `InputState` 换成 `TextareaState`（结构性改造，本期不做），#85 / #96
> 是设置页形态，#91 / #92 / #99 缺数据源或设施，#139 内核侧要内核推 `permission/resolved`。
> **零新增 RPC、零新增 JSON 字段、零新增依赖，`apiarist-core` 零改动。**

### 23.1 数据源核实

| 项 | 事实 | 判定 |
|---|---|---|
| #124 事件归属 | `session/update` 已带 `sessionId`，原逻辑非当前会话直接 `return`（`init_task.rs:48-57`）；`select_session` 把 `streaming` 清成 `None`（`session_messages.rs:15-16`） | 数据已在事件里，纯视图可做：加一张 sessionId → 累积值的 map |
| #124 渲染侧 | 流式气泡只认 `self.streaming` / `self.streaming_reasoning`（`session_render.rs:76`），不看 `busy` | 回填字段即恢复气泡，渲染零改动 |
| #124 后台落库 | 轮次正文由内核在轮次结束时落库，切回时 `load_messages` 会取到 | 后台回执**不得**再 push 本地 assistant 消息，否则切回看到两条 |
| #124 工具卡 | `on_tool_update` 明确忽略非当前会话（注释写明切回走内核重载） | 不为工具卡再造后台缓冲，登记口径即可 |
| #139 reply 错误语义 | 内核 reply 对不在 pending 的 rid 返回「权限请求不存在或已结束」（`permission/ask.rs:151-156`）；`Broker::with_store` 过期只写审计、不推 `permission/resolved`（`permission/grants.rs:37-64`） | 视图不匹配中文文案，改为按 `permission/requests {"state":"pending"}` 重建；内核侧残留维持「部分」 |
| #139 重建入口 | `rebuild_permissions()` 先 clear 再 upsert（`permission_state.rs:32-39`），`load_persisted_state` 已有同款取数写法 | 复用现成入口，不新造合并逻辑 |

### 23.2 派发与手写的分界

**派发 1 卡 J47**（`scripts/cards/j47.json`，`files_allow` 只有新建的 `ui/app/bg_stream.rs`）：
`StreamAccum { text, reasoning }` + `push_text` / `push_reasoning` / `is_empty`，加两个模块级自由函数
`stash_stream` / `restore_stream` + 6 单测。**首轮失败**——卡内单测期望自相矛盾（增量为「想」「考」却断言
「思考」），模型忠实照写导致 `assertion failed`，被 runner 按快照回滚；**是卡面缺陷，不是模型缺陷**。
把期望改成「思」「考」后**二轮通过**，自由函数没有写进 `impl` 块（教训 46 的旧坑未复发）。

**编排者手写**：`ApiaristView::bg_streams` 字段与 `init_state` 初始化、`session/update` 三分支分流、
`Disconnected` 清 map、`stash_active_stream()`、`select_session` 收/回填、`session/prompt` 回执按会话归属、
`session/close` 与行业页建会话两处条目清理、`refresh_pending_permissions`。理由同历波：跨文件接线不派发。

### 23.3 执行记录

| 卡 / 来源 | 项 | 改动文件 | 说明 |
|---|---|---|---|
| J47（派发，二轮） | #124 | `ui/app/bg_stream.rs`（新，133 行） | `StreamAccum` + `stash_stream`（两字段全空则 `remove`，不留空壳）+ `restore_stream`（`remove` 后空串转 `None`）+ 6 单测 |
| 手写 | #124 | `ui/apiarist_view.rs`（仍 299 行）、`ui/app/init_state.rs`、`ui/app/init_task.rs`、`ui/app/session_messages.rs`、`ui/app/composer_prompt.rs`、`ui/app/end_session.rs`、`ui/app/industry_binding.rs`、`ui/app/mod.rs` | 字段 `bg_streams`；事件按 sessionId 三分（缺 id 兼容 / 当前会话原逻辑 / 后台只累积）；切走前 `stash_active_stream`、切入后 `restore_stream`；回执按归属取缓冲且后台不 push 消息；断开与归档清 map |
| 手写（卡后补丁） | #124 | `ui/app/bg_stream.rs` | `stash_stream` 改调 `acc.is_empty()`：否则 `is_empty` 只有测试在用，`clippy -D warnings` 报 `dead_code` |
| 手写 | #139 | `ui/app/settings.rs`（206 → 236 行） | `Err` 分支追加 `refresh_pending_permissions(cx)`；新方法走 `permission/requests` pending + `rebuild_permissions`，不做中文字符串匹配 |

### 23.4 有意差异（登记）

- #124 后台会话的**工具卡不实时渲染**：`session/tool` 事件仍只接当前会话，切回时由内核重载；
  清单与代码注释都写明这条口径，不用假缓冲伪装「实时」。
- #124 后台轮次的状态栏另起文案（「后台会话本轮结束（…）/ 后台会话出错：…」），不覆盖当前会话文案。
- #124 不为「缺 `sessionId` 的旧内核事件」做跨会话猜测，仍按当前会话处理（兼容行为不变）。
- #139 只做「回复失败」这一条对齐路径；未重连且用户不点回复时，过期卡片仍会短暂存在，等重连或下一次操作对齐。

### 23.5 门禁（W16 末）

`cargo test --workspace` **311 passed**（core 163 + 集成 6 + **view 140** + doctest 2，较 W15 **+6**，全部来自 J47）·
`cargo fmt --all -- --check` 干净 · `cargo clippy --workspace --all-targets -- -D warnings` 无输出 ·
`check_rs_lines.sh` **PASS 无豁免**（`bg_stream.rs` 133 / `settings.rs` 236 / `composer_prompt.rs` 262 /
`init_task.rs` 153 / `session_messages.rs` 106 / `apiarist_view.rs` 299）· `unwrap_scan.py --gate` 生产 panic 点 0。
**未 commit**（按用户指令全程不提交，工作区保持脏）。

### 23.6 教训 75–78

75. **卡面单测期望必须自证一致**：J47 首轮失败的原因是我在 `facts` 里让模型 `push_reasoning("想") + push_reasoning("考")`
    却断言 `== "思考"`。模型忠实照写、`assert_eq!` 挂掉、runner 回滚整卡——**模型没错，错在卡**。派发前把每条断言
    在脑中跑一遍（尤其中文分字拼接、字符串长度这类「人眼会脑补」的期望），比多跑一轮省时间得多。
76. **纯函数模块里「只有测试在用」的方法会撞 `dead_code`**：J47 交付的 `is_empty` 被 `stash_stream` 内部的
    `text.is_empty() && reasoning.is_empty()` 绕过，生产侧零调用，`clippy -D warnings` 直接红。修法不是加
    `#[allow(dead_code)]`，而是让生产路径真的用它（`stash_stream` 先构造 `acc` 再 `acc.is_empty()`）。
    写卡时就应该要求「纯函数之间互相复用」，而不是各写一份判断。
77. **同一模块里近似命名要区分作用域**：`settings.rs` 已有的 `refresh_permissions` 刷的是**授权档位**
    （`permission/list` → `permission_grants`），与 pending 卡片毫无关系。新函数取名 `refresh_pending_permissions`
    而不是复用或改名，避免把两个数据源混成一个；接线前先 `grep` 一遍同名方法，别假设「这个名字肯定没人占」。
78. **`apiarist_view.rs` 的 299/300 是硬约束**：本波只加一个字段就会顶到 302 行。解法不是拆结构体（牵动大量使用点），
    而是把 `streaming` / `streaming_reasoning` / `bg_streams` 三个字段的注释合并成一行——**同族字段共用一条注释**
    既保住行数，也没删任何信息。加字段前先 `wc -l`，别等 `check_rs_lines.sh` 报红再临时找地方塞。

## 24. W17（G4）：#42 输入框结构性改造（2026-12-05）

> 用户点名「先做 #42 结构性改造」，本波只做这一项：会话页底部对话输入框从单行 `Entity<InputState>`
> 换成多行 `Entity<TextareaState>`，保住 Enter 发送、把 Shift+Enter 变成真换行（原型 2087 的
> `<textarea rows=2>` 口径），顺带让占位符敢照抄原型。**零新增 RPC、零新增 JSON 字段、零新增依赖，
> `apiarist-core` 零改动**（草稿表 `draft/set` / `draft/list` 原样复用）。

### 24.1 改造面核实（动手前逐项查库源码）

| 关注点 | 事实 | 判定 |
|---|---|---|
| 两个类型的关系 | `InputState = InputBaseState<InputMode>`、`TextareaState = InputBaseState<TextareaMode>`，只差 `InputModeKind::MULTI_LINE` 常量（`gpui-base input/base/kind.rs:358/367`） | **drop-in**：`value()` / `set_value()` / `replace_all()` / `insert()` / `placeholder()` 签名全等，`do_send`、草稿 stash/restore、发送按钮读数全部零改动 |
| Enter 语义 | `state.rs:2364 insert_newline = is_multi_line() && (!submit_on_enter || shift)`，`submit_on_enter` 默认 `false`；两条路径都会发 `InputEvent::PressEnter { secondary, shift }` | 必须 `.submit_on_enter(true)`；订阅侧的 `!secondary && !shift` 判定原样保留，Shift+Enter 走库的插换行分支后仍发事件但被 `shift` 挡掉 |
| 高度从哪来 | 多行时 element 设 `flex_grow=1`、`min_size.height = mode.max_rows().min(mode.rows()) * line_height`（`element.rs:2965-2971`）；`rows()` 是 `#[doc(hidden)]` 但公开可用 | 不需要按仓内惯例写 `.h(px(N))`，`.rows(2)` 就是原型口径；composer 是内容高度的 flex 列，`flex_grow` 无多余空间可吃 |
| 粘贴多行 | `state.rs:3257-3262`：单行模式 paste 会 `new_text.replace('\n', "")`，多行模式整段插入 | 需求里的「支持粘贴多行」由库满足，视图侧**不写一行代码**，也不给库能力造包装 |
| 斜杠菜单 | 开启条件是「以 `/` 开头且整段无空白」（`ui/app/palette.rs:148`），换行属于空白 | 多行化后天然在换行处关闭菜单，行为正确但不可测；抽成 `ui/slash_query.rs` 纯函数 + 5 单测把这条语义锁死 |
| IME 合成期 | `gpui-base/src/input` 全目录零 `composing` 判定 | 合成期按 Enter 仍可能直接发送，属**既有**待办（`docs/design/tech/remaining-design-draft.md:278`），本波不做、也不写进占位符之外去暗示已解决 |

### 24.2 派发与手写的分界

**派发 1 卡 J48**（`scripts/cards/j48.json`，`files_allow` 只有新建的 `ui/slash_query.rs`）：
模块级自由函数 `pub(crate) fn slash_query(text: &str) -> Option<String>`（`None` ＝ 菜单关闭）+ 5 单测，
其中 `newline_closes_menu` 正是 #42 引入的新语义。**一轮通过**（`dry-run` 预检 → 派发 → 编译 + 单测全绿），
自由函数没有写进 `impl` 块。

**编排者手写**：字段类型（`apiarist_view.rs`、`init_inputs.rs::Inputs`）、创建处的 `.rows(2)` +
`.submit_on_enter(true)` + 占位符、`init_subscriptions` 形参、渲染侧 `Textarea::new(...)`、
`ui/mod.rs` 的 `mod` + 重导出、`refresh_slash_menu` 改用纯函数。理由同历波：跨文件接线不派发。

### 24.3 执行记录

| 卡 / 来源 | 项 | 改动文件 | 说明 |
|---|---|---|---|
| J48（派发，一轮） | #42 | `ui/slash_query.rs`（新，42 行） | `slash_query` 纯函数 + 5 单测（裸 `/`、大小写归一、空格/全角空格关闭、**换行关闭**、非斜杠与空串关闭） |
| 手写 | #42 | `ui/apiarist_view.rs`（仍 299 行）、`ui/app/init_inputs.rs`（109 → 111）、`ui/app/init_events.rs`（292 行不变）、`ui/app/session_render.rs`、`ui/mod.rs` | 类型 `Entity<TextareaState>`；创建处 `.rows(2).submit_on_enter(true)`；渲染 `.child(Textarea::new(&self.input_state).w_full())`；`Input` 仍保留给会话列搜索框 |
| 手写 | #42 | `ui/app/palette.rs`（274 → 275） | `refresh_slash_menu` 改 `let Some(query) = slash_query(text) else { … }`，行为与旧内联判定等价 |
| 手写 | #38 | `ui/app/init_inputs.rs` | 占位符补回「Shift+Enter 换行」，W10 那条「本仓不成立故删掉」的理由随 #42 作废 |

### 24.4 有意差异（登记）

- 高度用 `.rows(2)`（原型字面口径），**不用** `auto_grow(min, max)`：原型就是固定 2 行、内容超出后内部滚动，
  不做「越长越胖」的输入框；库两种都支持，改一个调用即可。
- 斜杠菜单的键归属（上下键 / Tab / Enter）与 Esc 分层完全没动：`slash_keys_owned` / `esc_layer` 判定不依赖输入控件类型。
- IME 合成期 Enter 无守卫维持原状（既有待办），GUI 人工验收仍需人跑一遍中文输入 + 多行粘贴 + 草稿跨会话保护。

### 24.5 门禁（W17 末）

`cargo test --workspace` **316 passed**（core 163 + 集成 6 + **view 145** + doctest 2，较 W16 **+5**，全部来自 J48）·
`cargo fmt --all -- --check` 干净 · `cargo clippy --workspace --all-targets -- -D warnings` 无输出 ·
`check_rs_lines.sh` **PASS 无豁免**（`slash_query.rs` 42 / `apiarist_view.rs` 299 / `init_events.rs` 292 /
`palette.rs` 275 / `init_inputs.rs` 111）· `unwrap_scan.py --gate` 生产 panic 点 0。
**未 commit**（按用户指令全程不提交，工作区保持脏）。

### 24.6 教训 79–83

79. **先确认是不是「同一泛型的别名」再估算改造面**：`InputState` 与 `TextareaState` 都是
    `InputBaseState<Mode>` 的类型别名，方法集完全相同——真正的改动面只有 4 处类型声明 + 1 处渲染元素。
    如果按「单行换多行」的直觉去重写 `do_send` 与草稿读写，就是白做功还可能引新 bug。
    查一次别名定义与 `MULTI_LINE` 常量，比读半个 input 模块便宜得多。
80. **换类型会把「默认值语义」一起换掉，而且编译器不报错**：`submit_on_enter` 默认 `false`，
    多行模式下 Enter 变成插换行——只改类型不加这个开关，症状是**Enter 失灵**（既不发送也不报错）。
    这类「默认值翻转」只能读源码确认，`cargo build` 全绿也照样是坏的。
81. **整行替换 import 会误伤同类型的兄弟字段**：我先把 `init_events.rs` 的
    `{InputEvent, InputState}` 整行换成 `{InputEvent, TextareaState}`，而同一函数签名字里的 `search_state` /
    `rename_name` 仍是 `InputState`，靠编译器才抓回来。改类型前先在该文件里 `grep` 一遍旧类型名的全部出现点。
82. **行数顶格的文件，新注释只能走行尾**：`apiarist_view.rs` 常年 299 行（门禁 `>= 300` 即红），
    给换类型的字段加一条 `///` 就顶格。最终写成 `pub(crate) input_state: Entity<TextareaState>, // 会话输入框：多行（#42）`。
    与教训 78 同源：**顶格文件里每一行都是预算**，注释位置也是设计决定。
83. **动手前先确认哪些是库已经做的**：需求里「支持粘贴多行」看起来要写代码，实际 `insert_clipboard`
    在单行模式 `replace('\n', "")`、多行模式整段插入——换个类型就白得这个能力。
    同理高度、滚动、Shift+Enter 插换行都在库里。视图侧只需要**开开关**，不要给库的能力写包装。

## 25. W18（核实波，零代码）：#139 内核侧一条被否 + 根因 A 台账过期（2026-12-05）

> 本波准备给 `Broker::with_store` 补 `permission/resolved` 推送，动手前查库，查出两条**推翻既有判断**的事实，
> 于是**不写一行码**：一条是「这条路根本不可能生效」，一条是「7 行台账的阻塞理由早已失效」。
> 台账回写见 checklist 第 23–26 行（W18 记录）与 #139 行（该行原本被截断在 `rebuild_permissions()` 处，已补全）。

### 25.1 否掉的方案：`Broker::with_store` 推 `permission/resolved`

| 查证点 | 事实 | 结论 |
|---|---|---|
| Broker 构造时机 | `server.rs:83` 的 `Broker::with_store(store.clone())` 在 `open_port()` **之前** | 过期发生时不可能有客户端连接，通知必然丢弃——**结构性无效**，不是「没接线」 |
| 要做对需要什么 | 按连接延迟补推队列（记录 expired ids，首条订阅后再逐连接发出） | 属新设施，非「一处事件」；与「不为无可达消费者的路径写管线」冲突 |
| 唯一可见场景是否已闭合 | 重启内核 → 视图 `Disconnected` → `Reconnected`（`init_task.rs:38-42`）→ `load_persisted_state` → `refresh_pending_permissions` → `rebuild_permissions()`（clear + upsert） | 僵尸卡片**已经**会在重连时消失，视图侧无需再改 |

**#139 的剩余部分从「内核侧待修」降级为「协议一致性项，无可达消费者」**（`03-protocol-api.md:495` 定义的
`permission/resolved` 仍未实现，但当前无任何客户端会因缺它而表现异常）。

### 25.2 根因 A 的台账过期

W1 修的门控仍在：`helpers_parse.rs:151-173` 判定「`role` **或** `kind` 命中白名单」才解析 payload，
并由 `tests_parse.rs:23-25` 锁死（`kind=approval` / `kind=plan` 解析出 payload、普通文本不解析）。
但 checklist 的 #45 / #48 / #51 / #52 / #53 / #54 / #55 七行仍写着「受**根因 A** 影响 `payload` 恒空」——
那是 W1 之前的结论，历波只在 #48/#54/#55 行尾追加过别的内容，没人回头复核这句。
**真实阻塞只有一个**：内核没有 `kind="plan|skill|spec|dispatch|verify|approval"` 生产者（D1 已裁定本期不补）。
#55 另有独立原因：`replace_with_summary`（`sessions_messages.rs:278-282`）落库的 content 是
`[前文摘要] …` **纯文本**而非 JSON 对象，所以 stats 恒空与视图解析无关——门控已认 `kind="summary"`，
生产者改写 JSON 即直接生效，视图侧零改动。

### 25.3 教训 84–85

84. **写通知前先确认「有没有人在线听」**：`Broker::with_store` 跑在 `open_port()` 之前，
    这条路径上 `out_tx` 恒空。判断方法很简单——**看构造函数在监听之前还是之后**；
    比这更省事的办法是先问「这条通知要修掉谁的哪个症状」，答不出具体症状就别写管线。
85. **修完根因要回头改台账，否则它会变成下一波的假阻塞**：根因 A 在 W1 已修，七行台账却仍拿它当理由，
    连着好几波都因此没去复核真实阻塞（其实只剩内核无生产者）。
    **台账里的每一句「阻塞原因」都是待复核的断言**，不是永久事实。



---

## 26. W19（G4）：IME 合成期 Enter 守卫 + 输入框行为级测试；D1 部分解除（2026-12-05）

> 触发：用户「检索网络资料给我合适的建议」→ 两路外部先例检索 + 本地事实复核 → 用户「按照建议解除，继续后续开发」。
> 本波做掉的是**不依赖内核**的那部分（建议里的第 1、2 步），内核生产者留给 W20 起。

### 26.1 外部先例校准（决定 D1 只解除到哪一步）

| 参照 | 关键事实 | 对本仓的裁定 |
|---|---|---|
| ACP（Zed Agent Client Protocol） | `session/request_permission` 是阻塞 RPC，选项带 `optionId/name/kind`（allow_once / allow_always / reject_once / reject_always），outcome 只有 selected / cancelled；`plan.entries[{content,priority,status}]` 走 `session/update`，**会话级单例、全量替换，不是消息** | `approval` 值得补生产者；`plan` 值得补但**不进 append-only `messages`**，另开会话级 `session_plan` 行 |
| Codex app-server | `item/commandExecution/requestApproval{approvalId}` + 「capable client 重连时 replay approval，无 capable 连接即拒」；条目带 `{firstUnread, revision}` 乐观锁 | 终态走 **UPDATE 不追加新行**；重启时 pending 要么 replay 要么显式落 `expired`，禁止「静默过期」 |
| Claude Code | 没有 plan / approval 消息类型：todo 就是 `TodoWrite` 的 `tool_use`（v2.1.268 起换 TaskCreate/Get/Update/List，仍是工具）；授权走 `canUseTool` / `permissionMode` | `spec` / `dispatch` / `verify` / `summary` / `skill` **不配独立 kind**，降级为 tool 卡或 markdown |
| OpenHands | 事件日志 append-only，文档明令 `Event.source` 与 LLM `role` **正交**，禁止由 role 反推语义 | `helpers_parse.rs` 的门控不能再看 `role`，**只认 `kind`** |
| MCP 2026-07-28 | 删掉 session / SSE 重投递 / `elicitationId`，退回 MRTR + `tasks/get` 轮询 | 「预定义枚举 + 推送」被回收的实例；佐证 §25.1 的 #139 降级 |
| 四家共同点 | 没有一家靠纯推送 + 客户端缓存，全部提供**重连即可重建的读路径** | `Reconnected → rebuild_permissions()` 是正解，`permission/resolved` 不必做 |

**D1 裁定（2026-12-05，覆盖 2026-12-04 的「本期全不解除」）**：只允许为 `approval`、`plan` 两类补内核生产者；`kind` 枚举收敛为 `text|system|tool|approval|plan`。

### 26.2 IME 合成期 Enter 守卫（手写）

`crates/apiarist-view/src/ui/composer_ime.rs`：`ime_composing(&Entity<TextareaState>, &mut Window, &mut App) -> bool`，
内部 `state.update(cx, |s, cx| s.marked_text_range(window, cx).is_some())`。接线点
[init_events.rs](/crates/apiarist-view/src/ui/app/init_events.rs) 的 `PressEnter` 分支首行早退（+4 行，文件 296 行）。

判据来源：gpui-base 的 `enter()` 只看 `is_multi_line() && (!submit_on_enter || shift)`，**没有任何合成态守卫**
（`escape()` 反而会把 `ime_marked_range` 清掉）；`ime_marked_range` 本身 `pub(super)` 读不到，
但 `EntityInputHandler::marked_text_range` 是公开 trait 方法、直接返回它。Linux/IBus 会吃掉候选确认键，
Windows/macOS 的 IME 却可能把它同时投给输入框——不守卫就会把半截拼音发出去。

### 26.3 行为级无头测试基座（本波真正的增量）

`ui/tests_composer_ime.rs`：`ComposerHarness` 用 `cx.add_window_view` 真实建窗，`cx.subscribe_in` 订阅
`InputEvent::PressEnter`，判定逻辑与生产分支同构（合成态早退 → 判空 → 记入 `sent`）。预编辑态用
`replace_and_mark_text_in_range` 真实置位，不手工改字段。6 个用例：
`plain_enter_submits_draft`、`ime_composition_blocks_enter`、`committed_preedit_submits_on_next_enter`（手写探针），
`shift_enter_inserts_newline_without_submitting`、`empty_draft_enter_does_not_submit`、
`composition_guard_leaves_preedit_untouched`（**J49 派发，一轮通过**）。

顺带把 W17 #42 的「Enter 发送 / Shift+Enter 换行 / 空草稿不发」从待人工验收转成自动回归——
`plain_enter_submits_draft` 断言正文不含换行，正面证明了 `.submit_on_enter(true)` 确实生效。

### 26.4 门禁（W19 末）

`cargo test --workspace` **322 passed**（core 163 + 集成 6 + **view 151** + doctest 2；316 + 6）；
`cargo fmt --all -- --check` 干净；`cargo clippy --workspace --all-targets -- -D warnings` 无输出；
`bash scripts/check_rs_lines.sh` PASS 无豁免（新文件 55 / 236 行）；`unwrap_scan.py --gate` 生产 panic 点 0。**未 commit**（HEAD 仍 `7b7b7ee`）。

### 26.5 教训

86. **`simulate_keystrokes("enter")` 会额外投一份 `'\n'` 字符**：第一次探针跑出 `sent == ["跑一遍冒烟测试\n"]`，
    乍看像 `submit_on_enter` 失灵，实际是测试平台把 enter 又当字符输入投了一遍（在 IME 场景还会顺手替换掉选区，
    于是「你」直接消失）。**要断言提交语义就直投 action**：`window.dispatch_action(Box::new(Enter { secondary, shift }))`，
    `Enter` 经 `gpui_kit::component::input` 可达（上游自己的测试也是直接调 action，不模拟按键）。
87. **`VisualTestContext` 的 app 是字段不是方法**：`vcx.cx` 写字段（`vcx.cx()` 报 E0599），
    且 `vcx` 存活期间外层 `cx` 已被可变借用，读实体一律 `read_with(&vcx.cx, ..)`。
    `add_window_view` 返回 `(&Entity<V>, &mut VisualTestContext)`——用例体里的 `vcx` **已经是引用**，
    往 helper 里传时直接 `press_enter(&harness, vcx)`，别再 `&mut`。
88. **`gpui` 在 apiarist-view 是 dev-dependency**：生产代码 `use gpui::…` 编不过，
    必须走 `gpui_kit::*`（它把 `gpui_base` 的 `EntityInputHandler` 等一并再导出）。
    写跨 test/生产边界的辅助函数前先确认这一点，否则会顺手把 dev-dep 漏进 lib。

## 27. W20（G2）：内核 `approval` 生产者 —— #48（2026-12-05）

> 触发：§26.1 已裁定 `approval` 是 D1 部分解除后的两个许可生产者之一；#48 的字面症状是
> 「三个裁定按钮永不渲染」——根因是内核**从不往 `messages` 写 `kind="approval"` 行**，
> 视图 `parse_payload` 拿不到 `payload`，`requestId` 恒空，按钮连渲染条件都不满足。

### 27.1 落点裁定：Codex 式 pending，而不是 ACP 式阻塞

上一轮留给用户二选一的问题（落库时机走 ACP 阻塞式还是 Codex 式 pending + 可重建读路径）
按「执行吧」自行裁定，取 **Codex 式**，理由：

| 维度 | ACP 阻塞式（请求落库即阻塞执行流） | **采纳：Codex 式（请求产生即落 pending）** |
|---|---|---|
| 改动面 | 要改 Broker 授权执行流，等 reply 才继续 | 只在既有写点**旁挂**一次落库，执行流一字不改 |
| 重连语义 | 依赖推送，无 capable 连接即丢 | 与 §25.1 已闭合的 `Reconnected → rebuild_permissions()` 同构 |
| 本仓约束 | 需要新 RPC 方法名 / 新 JSON 字段 | 零新增 RPC、零新增 JSON 字段、零新增依赖 |

**真值源不变**：`permission_requests` 表仍是唯一权威（pending/终态、审计、`permission/requests` 读路径都在这）；
`messages` 里那行只承担**会话流展示**职责。因此「同一 approvalId 幂等 + 终态 UPDATE 不追加新行」（§26.1 硬要求）
必须落在 messages 行上——用 v20 新增的 `dedup_key` 部分唯一索引实现，**不另开表**：approval 卡要出现在
会话流时序里，就只能是 `messages` 行（教训 91）。

### 27.2 schema v20：`messages.dedup_key` 部分唯一索引

[schema_base_migrations.rs](/crates/apiarist-core/src/state/schema_base_migrations.rs)
`SCHEMA_VERSION` 19 → **20**，新增 `MIGRATION_V20`：`ALTER TABLE messages ADD COLUMN dedup_key TEXT`
+ `CREATE UNIQUE INDEX ... ON messages(dedup_key) WHERE dedup_key IS NOT NULL`。
配套三处同步（教训 92）：[migrations.rs](/crates/apiarist-core/src/state/migrations.rs)
的 `if current < 20 && !has_column(..)` 块、
[backup_maintenance.rs](/crates/apiarist-core/src/state/backup_maintenance.rs)
账本 `(20, MIGRATION_V20)`、`MessageInput` 新增 `dedup_key: Option<&'a str>`（三处既有构造点补 `None`）。

索引从原设计的 `(session_id, dedup_key)` 复合键改成**单列**：`requestId` 是 v4 UUID 全局唯一，
单列既够幂等，又能让启动清理不必先知道 session_id。
[sessions_messages.rs](/crates/apiarist-core/src/state/sessions_messages.rs)
的 `add_message_typed` 改 `INSERT OR IGNORE`，命中重复时 `n == 0` 直接 `return Ok(0)`——**幂等重放不得
再移动 `sessions.updated_at`**，否则一次重复落库就把会话顶到列表最前。
`messages` 没有 append-only 触发器（只有 `assets` / `session_events` 有），所以终态可以直接 UPDATE。

### 27.3 内核生产者：`permission/approval_card.rs`

[sessions_approval.rs](/crates/apiarist-core/src/state/sessions_approval.rs)（43 行，
因 `permissions_grants_requests.rs` 已 247 行另开）给 `Store` 加
`set_approval_card_status(dedup_key, status) -> Result<bool>`：读 content → 非 JSON 对象 `Ok(false)`
→ 状态相同 `Ok(true)` 短路 → UPDATE。**不刷 `sessions.updated_at`**（结算不是新消息）。

[approval_card.rs](/crates/apiarist-core/src/permission/approval_card.rs)（98 行）
挂在 `PermissionRequest` 上：`card_dedup_key()` = `"approval:{id}"`、`card_payload(status)` 产
`requestId / sessionId / kind / status / summary / detail / scope`、`record_card(&Store)`、
`resolve_card_by_request_id(rid, &Store, status)`；`card_status_of(Decision)` 把
`AllowOnce|AllowSession|Deny` 映射成 `once|session|denied`。
**字段名与状态字面量以视图既有契约为准**（`message_card_simple.rs:198-253` 早就认
`requestId` / `reason|summary|detail` / `scopeLabel|scope` 和 `pending|once|session|timeout`）——
生产者去就 UI，而不是反过来改 UI 契约。

四个写点全部接线，覆盖「禁止静默过期」（§26.1）：
`ask()` 请求落库成功后 `record_card`（pending 进会话流）；`ask()` 无 outcome 分支按
`reason` 落 `cancelled` / `timeout`；`reply()` 按 `card_status_of(decision)` 落终态；
`grants.rs` 的 `with_store` 启动过期把遗留 pending 卡一并落 `timeout`。

### 27.4 视图就地结算：`ui/approval_settle.rs`

只改内核会留一个可见缺陷：视图手上的 `messages` 是早先 `session/load` 进来的，点完按钮到本轮
`load_messages` 之前卡片仍显示「等待确认」——#48 的症状原样复现。故新增
[approval_settle.rs](/crates/apiarist-view/src/ui/approval_settle.rs)（55 行）：
`approval_status_of_decision()` 与 `settle_approval_card(&mut [MessageItem], rid, status) -> usize`，
在 [settings.rs](/crates/apiarist-view/src/ui/app/settings.rs)
`reply_permission` 的 `Ok` 分支紧跟 `drop_permission` 调用。
只认 `kind=="approval"` 且 `payload.requestId` 相等；空 rid 直接返回 0，非对象 payload 跳过——
**结算函数不许把坏 payload 改写成对象**。

### 27.5 有意未做（如实登记）

`helpers_parse.rs:151-173` 的 payload 门控**仍保留 `role` 兜底**，没收敛成「只认 `kind`」
（§26.1 外部先例那一行的应做项）。理由三条：① 既有测试 `tests_parse.rs:60`
`payload_gate_still_accepts_role` 明确锁死 role 兜底；② 内核 tool 行**就是靠 role 命中**的，
收紧即回归；③ approval 生产者自带 `kind="approval"`，OR 门控不阻塞本波目标。
即「改它纯属纯化、且带回归风险」，本波不做。**W21+ 若要收，必须连带处理那条测试与 tool 行**（教训 95）。

`cancelled` 终态目前**并入视图「已拒绝」显示**（`approval_card_body` 的已裁定态只认
`once/session/deny/timeout`），视图不猜语义、也不为这一个态新增分支——登记为 P2 待办。
倒计时按 D4 继续延后，不进 schema。

### 27.6 门禁（W20 末）

`cargo test --workspace` **336 passed**（core **172** + 集成 6 + **view 156** + doctest 2；322 + 14）；
`cargo fmt --all -- --check` 干净；`cargo clippy --workspace --all-targets -- -D warnings` 无输出；
`bash scripts/check_rs_lines.sh` PASS 无豁免（新生产文件 43 / 98 / 55 行）；
`unwrap_scan.py --gate` 生产 panic 点 0。**未 commit**（HEAD 仍 `7b7b7ee`）。

新增 14 个用例：内核 `state/test_approval_message.rs` 5 个（dedup_key 幂等 / 终态不追加行 /
缺 key 无害 / 非 JSON 正文不动 / 普通消息不带 dedup_key）+ `permission/tests_card.rs` 3 个
（落 pending → reply 改写同一行 / 同 requestId 幂等 / 重启把孤儿卡落 timeout）+
v20 迁移断言 1 个（`PRAGMA table_info` + `sqlite_master` 查部分索引的 WHERE 子句）；
视图 `ui/tests_approval_settle.rs` 5 个（只改命中卡 / decision 词表 / 别种 kind 与缺 payload 不动 /
非对象 payload 跳过 / 空 rid 无操作）。派发 **J50**（`state/test_approval_message.rs` 追加 4 用例）
与 **J51**（`ui/tests_approval_settle.rs` 追加 4 用例），**均一轮通过**。

### 27.7 教训

89. **`ignore_with_log` 会把外键违反变成「静默无卡」**：3 个 `tests_card` 用例一律挂在
    `assert_eq!(cards.len(), 1)` 实得 0，日志里连报错都没有。根因是 `messages.session_id` 有
    `REFERENCES sessions(id) ON DELETE CASCADE`、store 又开 `PRAGMA foreign_keys=ON`，而
    `record_card` 用 `ignore_with_log` 把 INSERT 失败吞成了中文 warn。修法是测试先
    `ensure_default_project` + `create_session` 建**真会话**再落卡。**写卡/落库类测试前先确认外键链**。
90. **卡面 `must_contain` 能被全路径满足，留下未用 import**：J51 要求出现
    `approval_status_of_decision`，模型用 `crate::ui::approval_settle::approval_status_of_decision(..)`
    满足，文件顶部那条 `use` 就成了 `unused_imports`——runner 放行，只有
    `clippy -D warnings` 才暴露。**卡面写符号名约束时，同时说明「以 import 形式使用」**。
91. **approval 卡必须是 `messages` 行**：另开表能拿到幂等和终态 UPDATE，但进不了会话流时序。
    `messages` 本身没有 append-only 触发器（只 `assets` / `session_events` 有），所以「幂等靠部分唯一索引 +
    `INSERT OR IGNORE`，终态靠 UPDATE」这条在 `messages` 上完全成立，不需要为它新造表。
92. **`SCHEMA_VERSION` 升版是三处同步**：`SCHEMA_VERSION` 常量 + `MIGRATION_VNN` 常量定义
    （V17/V18/V19 实际都住在 `schema_base_migrations.rs`，**不在**文件名暗示的 `migrations.rs`）+
    `migrations.rs` 的 `if current < N && !has_column(..)` 块 + `backup_maintenance.rs` 的账本元组。
    账本测试 `migrations_ledger_covers_every_version` 断言 `n == SCHEMA_VERSION - 1`，会自动跟随，
    所以漏账本不会静默、漏 `migrations.rs` 块才会真出错。
93. **`apiarist-view` 是 bin crate、`MessageItem` 无 `Default`**：跑视图测试必须
    `cargo test -p apiarist-view <filter>`，加 `--lib` 直接报无 lib target；造 `MessageItem` 只能全字段
    字面量（`key / role / kind / content / raw_content / reasoning / reasoning_open / tool_open /
    created_at / payload`），别指望 `..Default::default()`。
94. **内核 `permission/tests.rs` 已 267 行**：再加用例就顶 300 门禁，另开
    `permission/tests_card.rs` 并把 `temp_store()` 升 `pub(crate)` 复用。目录模块（`permission/`）下
    兄弟模块可直接读私有项，不必把 `Broker` 的字段批量升 `pub(crate)`。
95. **「纯化门控」不是零风险改动**：`helpers_parse.rs` 的 OR 门控看着该收成「只认 `kind`」，
    但一条测试（`payload_gate_still_accepts_role`）和内核 tool 行的命中方式都长在 `role` 上。
    本波生产者自带 `kind`，OR 门控并不阻塞目标，于是**有意不做**并在此登记——
    纯化和功能修不是一波的事，硬凑会把回归风险混进功能波次。

---

## 28. W21（G2）：内核 `plan` 生产者 —— #45（2026-12-05）

§26.1 放行的第二类生产者。它和 W20 恰好落在裁定的**另一端**：approval 必须是 `messages` 行
（教训 91），plan 必须**不是** `messages` 行——同一个「外部先例校准」结论，两个方向都得照做。

### 28.1 落点裁定：会话级单例 + 读路径投影，而不是消息

§26.1 已经裁死形态（ACP / Gemini CLI / Kilo / OpenCode 四家一致：plan 是会话级单例，通知**全量替换**
而非增量，也不是消息；Claude Code 的 todo 同样是工具），本波只补最后一段拼图——**读路径**。

| 候选落点 | 判定 | 原因 |
|---|---|---|
| 往 `messages` 追加 `kind="plan"` 行 | **否** | 与 §26.1 直接冲突：清单会变历史，一轮 `update_plan` 调三次就留三行，还得再发明「改写旧行」的幂等键（W20 那套），而全量替换本身根本不需要历史 |
| 新 RPC 方法 `session/plan` | **否** | 违「零新增 RPC」；且视图要在 `load_messages` 之外多挂一条读路径 |
| **`session_plan` 单例表 + `session/load` 投影** | **采用** | 真值源干净（一会话 ≤1 行、`ON DELETE CASCADE` 随会话删）、重连即可重建（§26.1「四家共同点」）、响应仍是既有 `messages` 数组、字段全部沿用，**视图一行不改**就能命中它早就写好的 JSON `items` 分支 |

投影行的形状完全按视图既有契约倒推（`message_cards.rs::plan_items` 认 `items[].text` / `items[].done`，
`helpers_parse.rs` 认 `kind="plan"` 且非 tool 时直接把 `content` 当 payload）：**生产者去就 UI**。

### 28.2 schema v21 与 `state/sessions_plan.rs`

`session_plan(session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE, items_json TEXT, updated_at TEXT)`。
升版仍是教训 92 的三处同步（`SCHEMA_VERSION=21` + `MIGRATION_V21` 定义在 `schema_base_migrations.rs`
+ `migrations.rs` 的 `if current < 21` + `backup_maintenance.rs` 账本元组），账本测试自动跟随。

`state/sessions_plan.rs` 三个方法：`set_session_plan`（`INSERT .. ON CONFLICT DO UPDATE`，空清单=删行）、
`session_plan`（读回 `Vec<PlanTask>`）、`session_plan_row`（投影行）。和 approval 卡同一档处理：
**不刷 `sessions.updated_at`**——清单是一轮里要替换好几次的进行中状态，每刷就把会话顶到列表最前。
正文损坏只 `log::warn!` 并按「无清单」处理，不把整次会话加载打断。

### 28.3 生产者：`update_plan` 工具

内核没有任何别的清单事实源（没有 ACP 式 plan 事件、没有 todo 工具，正文里的 `- [ ]` 又属于消息、
天然一次性），所以 plan 只能由模型声明：新增第 7 个内建工具 `update_plan`，**免授权**
（不碰文件系统、不起进程，只写自己会话的一行状态）。`tools/plan.rs::parse_tasks` 负责归一模型的写法
（文案收 `text|content|title|task|name|label`，完成态收 `done` 布尔或 `status` 状态串，也收裸字符串数组），
上限 40 项；参数不合契约按**工具失败**返回中文提示让模型重试，不往上抛内核错误。

工具调用本身仍会照常落一条 `role="tool"` 行（`run_tool_batch` 的既有语义）——那是**过程审计**，
不是清单状态，与「plan 不进 messages」不矛盾。

### 28.4 有意未做（如实登记）

- **轮内不即时刷新**：清单卡在本轮结束 `load_messages` 时更新。内核通知只有 `session/update`
  （text/reasoning 增量）与 `tool/update`，想轮内刷 plan 卡必须新增通知类型/字段——与「零新增
  JSON 字段」正面冲突。轮内可见性由 `update_plan` 的 tool 卡承担（模型每调一次，流里就多一张
  `update_plan · done`）。列 P2。
- **`/clear` 不清清单**：清单是会话状态、不是消息；清空后残留一张当前清单卡是可解释的，
  且下一次 `update_plan` 自会替换。
- **CLI 原样打印投影行**：`apiarist-cli session show` 把 `messages` 逐条按 `role: content` 打印，
  投影行会显示成一行 JSON 正文。CLI 是调试面，本波不动它，登记为展示口径待办。
- **不回填历史会话**：v21 之前没有清单数据可迁移，历史会话读出来就是没有清单卡（正常态）。

### 28.5 门禁（W21 末）

`cargo test --workspace` **343 passed**（core **179** + 集成 6 + **view 156** + doctest 2；336 + 7）；
`cargo fmt --all -- --check` 干净；`cargo clippy --workspace --all-targets -- -D warnings` 无输出；
`bash scripts/check_rs_lines.sh` PASS 无豁免（新生产文件 116 / 96 行）；
`unwrap_scan.py --gate` 生产 panic 点 0。**未 commit**（HEAD 仍 `7b7b7ee`）。

新增 7 个用例全在内核：`state/test_session_plan.rs` 6 个（读写往返 / 第二次**全量替换** / 空清单清空 /
投影行契约逐项 / 无清单不投影 / 投影行绝不出现在 `list_messages`）+ v21 迁移断言 1 个
（`sqlite_master` 查 `session_plan` 建表 SQL + 版本对齐）。前 2 个手写并先跑通（给模型一个正确的
harness 与写法基准），其余派发 **J52**（追加 4 用例）与 **J53**（追加 1 迁移用例），**均一轮通过**。

### 28.6 教训

96. **`Read` 可能给出与磁盘不符的旧结构，别在它上面写 `old_string`**：本波第一次读
    `tools/mod.rs` 拿到的是一份「`mod search/text/tool_profile` + `Tool { name: .. }` 字面量」的结构，
    按它写的两处 Edit 全部匹配失败；文件真身是 `def(..)` 助手 + `auth::authorize` 三段式，
    `search.rs` / `text.rs` 根本不存在（`tool_profile` 住在 crate 根而非 `tools/`）。
    **Edit 连续匹配失败就怀疑读到的内容**，用 `Grep -C` + `git diff --stat` 重新对齐事实，
    不要在臆想的结构上继续试。
97. **投影做在 `list_messages` 里就会污染模型上下文**：`context.rs::build_messages` 的角色白名单是
    `user|assistant|tool`，一条 `kind="plan"`、`role="assistant"` 的行会原样进上下文——清单不是对话内容，
    既占 token 又容易被模型当历史事实复述。投影只能长在 `session/load` 的响应组装处。
98. **建表迁移不能套 `has_column` 守卫**：`migrations.rs` 的既有范式是
    `if current < N && !has_column(..)`，那只对 `ALTER TABLE ADD COLUMN` 成立；`session_plan` 是建表，
    语句自带 `CREATE TABLE IF NOT EXISTS`，再套 `has_column` 条件永远为假、表永远建不出来。
99. **投影行的 `id` 要挑一个天然互斥的值**：SQLite 自增 id 恒为正整数，取 `-1` 一石三鸟——
    单例卡的视图 key（`db--1`）跨刷新稳定、永不与真实行相撞、并让「投影行不在消息表里」
    变成可直接断言的性质（`rows.iter().all(|m| m.id != -1)`）。
100. **「空清单」有两种语义，必须分开**：`set_session_plan(&[])` 是**清空**（删行，合法入参），
     而 `parse_tasks` 缺 `tasks` 数组是**非法入参**（返回 `None` → 工具失败提示）。合成一个就会
     让模型写错参数时静默抹掉用户正在看的清单卡。
101. **「不进消息」和「卡片能出现」靠读路径缝合**：只要投影是纯读逻辑（无状态、幂等、失败只降级成
     「不显示清单卡」），单例表和消息流的时序就能对得上，且不需要任何新协议。反过来，若为实时性
     新增通知类型，就把读路径的干净换成了协议膨胀——本波明确选了前者。

---

## 29. W22（G3）：五种死 `kind` 卡的降级落地 —— #51 / #52 / #53 / #54 / #55（2026-12-05）

§26.1 的裁定有**两半**：`plan` 与 `approval` 值得补生产者（W20 / W21 已做），`spec` / `dispatch` /
`verify` / `summary` / `skill` **不配独立 `kind`**，降级为 tool 卡或 markdown。本波做后半段，
是十余个波次里**唯一一行内核都没碰**的一次——因为要修的东西在内核里根本不存在。

### 29.1 复核：五类零生产者，死渲染的危害是「伪装」

| `kind` | 内核生产者 | 死渲染的实际表现 |
|---|---|---|
| `skill` | **无**（`add_message_typed` 只写 `text` / `system` / `approval`，加 `plan` 投影） | 三段进度恒 `01 高亮、02/03 灰`，看着像「激活到第 1 步」 |
| `spec` | **无**（`chain/project.rs:36` 的 `kind: "spec"` 是**引用链接**的 kind，不是消息 kind） | 标题「Spec 进度」+ `名称 · 0%`，任务列表恒空 |
| `dispatch` | **无**（`endpoint/dispatch/` 是 RPC 扇出实现，不往会话流写行） | `scope · join` 两个空字段 |
| `verify` | **无** | stats 与 verdict 行一段都没跑过 |
| `summary` | **仅 `/compact`**（`sessions_messages.rs:264-274` 裸 SQL，`role="user"` + 纯文本） | 专用卡对它只剩 `plain_text(content)`，等于「有卡壳、没卡内容」 |

关键认识：payload 门控是**按 kind 放开**的，所以只要 `kind="spec"` 的行存在（哪怕来自历史脏库或外部写入），
视图就会把它的 JSON 正文渲染成一行**看起来像进度**的文本。死渲染的真实代价不是「少一块内容」，
而是**给不存在的能力做背书**——这也是台账里 #68 会被写成「证据由 verify 卡承载」的原因（见 29.4）。

### 29.2 改动清单（纯视图）

| 文件 | 动作 | 说明 |
|---|---|---|
| `ui/app/message_cards.rs` | `CardKind` 12 → **7** 变体 | 删 `Skill` / `Spec` / `Dispatch` / `Verify` / `Summary`，`from_message` / `title` / `color` 三处 match 同步；顺带删除**只有这五张卡会用的** `list_field` 与 `stat_pairs` |
| `ui/app/message_card_render.rs` | system 卡就地渲染 | `CardKind::System => vec![plain_text(&m.content)]`，渲染行为逐字不变 |
| `ui/app/message_card_special.rs` | **整文件删除**（113 行）+ `ui/app/mod.rs` 去 mod 声明 | 删完五张卡后它只剩 system 一个分支，不值得再占一个「special」杂物间文件名 |
| `ui/helpers_parse.rs` | payload 门控词表 9 → **4** | 收成 `plan \| tool \| approval \| system`；**教训 95 的「`role` 或 `kind` OR 门控」原样保留**，只删已无消费方的词 |
| `state/types_inputs.rs` | **无改动** | W19 写下的降级注释（L175-177：`kind` 只剩 `text \| system \| approval \| plan`，`summary` 是 `/compact` 存量写入，其余四类不再新增生产者）本波之前对内核就是**真话**，本波之后对视图也是真话——注释无需动 |

降级后的路由不是一句「不认了」，而是踩在**既有承接面**上：`from_message` 用 `kind` 优先、
未命中再退 `role`、最后 `_ => Self::Text`——这条既有顺序（被 `card_kind_prefers_kind_then_role`
锁死）正好让五种已降级 kind 全部落 `CardKind::Text` 正文气泡，**正文一个字不丢**。

### 29.3 #55 为什么能零内核改动

`/compact` 的落库形态是 `role="user"`、`kind="summary"`、正文 `[前文摘要] …` 纯文本
（`sessions_messages.rs:264-274`）。两侧读路径都**不关心 kind**：模型上下文按正文前缀过滤
（`context_window.rs:284`），会话流渲染走 `CardKind::Text` → `rich_bubble` 逐行。
所以删掉 `Summary` 变体只是让这张「只剩壳」的卡恢复成它本来就在显示的东西——用户可见的**唯一**变化
是标题从「回合摘要」变成「消息」，不需要新 kind、不需要改 `/compact`、更不需要数据迁移。

### 29.4 有意未做与连带更正（如实登记）

- **不改写历史行的 kind**：给老库里 `kind="spec"` 之类的行做 UPDATE 迁移违 **D4**（不迁移既有会话数据），
  而降级本来就只改**读法**——历史脏行自然落 `Text`，正文照旧可见。
- **不收敛 `role`/`kind` OR 门控**：教训 95 原样生效，本波只删词、不动门控形状。
- **#68 判据更正（两处）**：表行与正文原写「证据由消息流 verify 卡承载（`message_card_special.rs`）」，
  载体正是本波删掉的死卡。已改注为「工具卡 RESULT 全文（#46 / #47）」；**移除空转证据页**这件事本身不受影响。
- **需要动内核 schema/RPC 的残留项不碰**：#85（`spec_progress` 快照事件）、#96、#130 仍待 D1 进一步解除。
- **CLI 无影响**：`apiarist-cli` 只按 `role: content` 打印，五种 kind 从来都只是普通行。

### 29.5 门禁（W22 末）

`cargo test --workspace` **347 passed**（core 179 + 集成 6 + **view 156 → 160** + doctest 2）；
`cargo fmt --all -- --check` 干净；`cargo clippy --workspace --all-targets -- -D warnings` 无输出；
`bash scripts/check_rs_lines.sh` PASS 无豁免；`unwrap_scan.py --gate` 生产 panic 点 0。
**未 commit**（HEAD 仍 `7b7b7ee`，快照 `target/snap/w22/`）。

+4 用例全在视图：手写 `message_cards.rs::card_kind_degrades_retired_kinds_to_text`
（五种 kind + `/compact` 摘要行的落点）先跑通，再派发 **J54** 给 `ui/tests_parse.rs` 追加 3 个
（已降级 kind 不再解析 payload / 结构化 kind 与 role 兜底不回归 / 摘要正文 `content` 与 `raw_content` 原样），
**一轮通过**。模型把三例插在文件中部 use 语句之后而非末尾——**位置不违规、既有 8 例逐字未动**，接受。

### 29.6 教训

102. **删死渲染必须连喂它的门控词一起删**：只删 `CardKind` 分支，`helpers_parse.rs` 仍会照 kind
     把正文解析成 payload 存着——数据面在解析、显示面没人用。留一个恒假的解析器，
     下一个波次就会有人以为这条链路在跑。
103. **删代码顺着「唯一消费方」让编译器带你删到底**：五张卡删完，`list_field` / `stat_pairs` 立刻
     dead_code（`-D warnings` 直接红），`message_card_special.rs` 只剩一个分支。**先删调用、
     按编译器报的死代码回收**，比先手写依赖清单再删更可靠，也不会多删。
104. **「降级」要给看得见的东西留一条正文路**：删 `Summary` 之前必须先确认未知 kind 的既有路由是
     `kind` 优先 → 未命中退 `role` → `_ => Text`。若顺序反过来（`role` 优先），`/compact` 的
     `[前文摘要]` 就会被 `role="user"` 抢去渲染成「我说的话」——摘要**看起来**还在，语义已经错了。
     既有测试 `card_kind_prefers_kind_then_role` 锁死的正是这次的承接面，**先读它再动手**。
105. **「已修复」的判据本身可能是死代码**：#68 记的「证据由 verify 卡承载」指向一张从未有数据的卡。
     删死代码要顺手回查**把它当判据引用的其它条目**（`grep` 文件名是最便宜的一步），
     否则台账会把一个不存在的载体长期记成能力。
106. **摘掉 `mod` 声明不等于删掉文件**：本波先删了 `ui/app/mod.rs` 里的声明，编译、clippy、测试
     当场全绿，于是文档里顺手写下「整文件删除」——而 `message_card_special.rs` 还躺在磁盘上，
     只是不参编。它会继续被 300 行门禁统计、继续被下一个读代码的人（和下一个 agent）当成现状。
     **删文件的动作要显式做，并用 `ls` / `git status` 复核**，别拿「编译通过」当「文件没了」的证据。

## 30. W23（G11）：#139 内核侧授权僵尸卡片 —— D1 全面解除后的第一波（2026-12-05）

用户裁定原文：**「确认解除，以完成，完善功能为目标，继续」**。这是本计划唯一一次**主动改内核并发语义**
的波次，也是 §2「禁止派发」名单第一次被正式改写。

### 30.1 解除的边界（写清楚哪些没跟着解除）

| 项 | 状态 | 说明 |
|---|---|---|
| D1（内核生产者 / 内核侧改动） | **全面解除** | 本波动 `crates/apiarist-core/**`：`permission/` 与 `endpoint/ws.rs`。§1 D1 行、§2 名单已同步 |
| D4（增强类：倒计时 #50①、富文本 #60、头像 #44） | **未解除** | 用户只解除 D1。#50① 倒计时仍延后——schema 里仍无 deadline 字段 |
| schema 迁移 | **零** | 本波一行迁移都没写。广播总线是纯内存通道，终态早就在 `permission_requests` 里 |
| RPC 方法名 / JSON 字段 / 依赖 | **零新增** | `tokio::sync::broadcast` 是既有依赖；`permission/resolved` 是既有通知名，只扩了 `reason` 的取值 |

### 30.2 复核：登记的缺口是假的，真缺口在「多播」

checklist 的 #139 原文写着「内核从未推 `permission/resolved`」。**不成立**：

- 生产者侧：`permission/ask.rs` 的**超时**与**取消**两条路径一直在 `out_tx.send(resolved_frame)`；
- 消费者侧：视图 `ui/app/init_task.rs` 一直在处理 `permission/resolved`。

真正缺的是两件事，且都不是「有没有实现这条通知」：

1. `Broker::reply` 裁定成功后**不广播**——A 窗口点了允许，B 窗口的卡片永久停在「等待确认」，
   只能等重连（W1 / W16 的视图侧重建路径）救回来；
2. `Broker` **不持任何发送端**——启动过期路径（`Broker::with_store`）连推帧的通道都没有，
   所以 W18 那条「降级为协议一致性项」的判断在当时是**对的**，只是理由被记错了。

### 30.3 实现：多播形状照抄编排 outbox，不自创第二套

| 文件 | 改动 |
|---|---|
| `permission/types.rs` | `Broker` 新增字段 `out: broadcast::Sender<String>` |
| `permission/notify.rs`（新建 48 行） | `notify_channel()`（容量 **64**）、`resolved_frame(request_id, reason)`、`Broker::subscribe()`、`Broker::broadcast_notify()` |
| `permission/grants.rs` | `Broker::new()` / `with_store()` 各加一行 `out: notify_channel(),` |
| `permission/ask.rs` | `reply` 成功后广播 `resolved`；超时/取消分支的内联 `json!` 帧改调 `resolved_frame()` 并**同时** `out_tx` + 广播 |
| `endpoint/ws.rs` | `let mut perm_rx = app.broker.subscribe();` + 一条 select 分支（未握手不发、`Lagged → continue`、`Err → break`） |
| `permission/approval_card.rs` | `CARD_CANCELLED` 与 `card_status_of` 的注释更正（不再并入「已拒绝」） |
| `ui/app/message_card_simple.rs` | 档位表抽成纯函数 `approval_status_label()`，`cancelled` → **「已取消」**（#50②） |

`Orchestrator` 的 outbox（`orch/mod.rs` + `ws.rs` 的 `app.orch.subscribe()`）是全仓**唯一**既有的多播范式，
本波逐条对齐：同样的 `broadcast::Sender<String>`、同样的「未握手不发」、同样的 `Lagged → continue`。
唯一差别是容量 **64** 而不是 512——权限终态是极低频事件，写在一行注释里。

### 30.4 时序裁定：发起端会收到两次终态，这是故意的

`ask()` 的超时/取消路径**保留** `out_tx` 推送，**另加**广播。于是发起 `reply` 的那条连接会同时拿到
RPC 应答帧和 `permission/resolved` 通知帧，超时路径会同时拿到 `permission/request` 之后的通知与应答。

- **为什么保留 `out_tx`**：它与该请求的 `permission/request` 严格同序，是「请求 → 终态」这条会话内
  因果链的载体。改成只广播会让同一连接上的帧序变成竞态。
- **为什么幂等无害**：视图按 `requestId` 移除卡片，移除两次与移除一次同果（`rebuild_permissions` 同理）。
- **明确不做**：① 启动过期补推队列——`Broker::with_store` 早于 `open_port()`，那一刻不可能有连接，
  而首个 `permission/requests {"state":"pending"}` **永不**返回脏 pending，视图「先清后写」自然收敛；
  ② `Broker` 环形缓冲回放——连接期间的漏帧由重连拉齐覆盖，YAGNI。

### 30.5 同域违规一并补齐（AGENTS.md §3）

- `ask.rs` 两处 `let _ = out_tx.send(...)` 补上「为何静默」注释（对端已消失）；
- 待审批项落库失败由 `log::warn!` 改 `.ignore_with_log("待审批项落库（授权面板与会话流卡片会缺这一条）")`。

### 30.6 派发与门禁（W23 末）

| 卡 | 内容 | 结果 |
|---|---|---|
| J55 | `permission/tests_notify.rs`：reply 广播到达每个订阅端 / 未知 id 不广播 / 无订阅端不报错 + 帧形状 | 一轮通过 |
| J56 | 端到端 `tests/permission_notify.rs`：两条真实 WS，A 裁定 → B 收到 `permission/resolved` | **首跑失败**，二轮通过（教训 107） |
| J57 | `ui/tests_card_labels.rs`：`cancelled` 不与「已拒绝」同档 / 未知态回落 / 已允许各档互不相同 | 一轮通过 |

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | **356** passed（core **183** + 集成 **8** + view **163** + doctest **2**）；基线 347 → **356** |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过（模型代码 2 处：`map_or(false, …)` → `is_some_and`、显式计数循环 → `for req_id in 10i64..60`；`assert!(false, …)` 主动改 `matches!`） |
| `bash scripts/check_rs_lines.sh` | 通过（新建的 `notify.rs` 48 行、`tests_notify.rs` 与视图测试均在阈内） |
| `python3 scripts/unwrap_scan.py --gate` | 通过（生产 panic 点 **0**） |

**未 commit**：HEAD 仍 `7b7b7ee`，快照 `target/snap/w23/`。

### 30.7 教训

107. **全广播之后，同一条连接既拿 RPC 应答又拿通知帧，帧序不保证**——J56 首跑就是这么死的：
     A 连接自己也在广播范围内，测试发完 `permission/reply` 直接 `recv_json` 取到的是
     `permission/resolved` 通知帧，`ack["id"]` 取出 `Null`，断言 `== json!(99)` 当场失败。
     广播类端到端测试**必须**「循环读帧直到命中目标帧」（按 `id` 找应答、按 `method` 找通知），
     并把这条要求**写进卡面的 `blocks_hint`**——这是模型自己不可能想到的领域约束（首轮失败即返工一轮）。
108. **「早已实现」和「没人用」可以同时为真**：台账写着「内核从未推 `permission/resolved`」，
     而它有生产者（超时/取消）、有消费者（`init_task.rs`），缺的只是**多播**。
     动手前把**生产者与消费者两侧都 grep 一遍**（`grep -rn 'permission/resolved' crates/`），
     比照着台账的措辞直接新建一条通知便宜得多——否则这条通知会被实现两遍，且两个版本语义分叉。
109. **多播优先复用仓内既有形状**：编排 outbox 已经把「`broadcast::Sender<String>` + `subscribe()` +
     ws select 分支」这套跑通了，本波逐条照抄，评审面只剩「容量 64」一处差异。
     自创第二套（比如给 Broker 挂 `Vec<mpsc::Sender>` 自己管生命周期）在功能上等价，
     但会把「断连要不要摘订阅端」「慢消费者怎么处理」这两个已经被回答过的问题重新问一遍。
110. **精确替换类工具在含中文注释的改动上不可靠**：`Edit` 反复报
     "not a valid diff format"，而实际行为不一致——`ws.rs` 那次报错**却已写入**，`ask.rs` 那次报错
     **且重复写入了 3 份** `broadcast_notify`。改 Rust（改动含中文注释行）一律走 python 脚本：
     **先断言 `count()==1` 再 replace**，写完用 `grep` / Read 复核计数。
     本仓「常年脏」，没有 git 兜底，重复写入不会被任何门禁拦下——只有复核计数会。

---

## 31. W24：会话未读（#130）——第三次带 schema 迁移的波次

### 31.1 原判的时效性：「不可达」是冻结期的产物，不是设计结论

W8（2026-12-04）把 #130 判为「视图侧不可达」，依据是内核 `unread|read_at|last_read|is_read|seen_at|ack_at|mark_read` 全仓零命中 + `session/list` 拿不到游标。**事实当时成立，结论有条件**：那句判断隐含「D1 不动内核」这个前提。D1 于 2026-12-05 全面解除（§30.1）后，同一项就变成「差三件套」：一列游标、一个上报口、一个回执字段。**复核清单里「不可达」条目时，先问它当初被冻在哪条裁定上**——W16 登记为「全部剩余项均不可达」的 15 项里，W20（#48）、W21（#45）、W23（#139）、W24（#130）四条都是同一类误判的产物。

### 31.2 口径裁定：谁数未读、什么算未读、点一下会不会置顶

- **计数在内核，视图只渲染**。`session/list` 的 `unread_count` 是一条相关子查询，与 `asset_count` 同串接进既有 SELECT，视图侧 `parse_sessions` 拿数字、`unread_badge` 决定显示与否。若在视图数，就得把消息全量拉回每个会话，且与内核游标两份真值必然分叉（同 §30.2「生产者与消费者只有一处」的教训）。
- **`role != 'user'`**：用户自己写的不算未读，否则自己发一条消息给自己的会话就亮了红点。口径与「助手侧产出」对齐（`assistant` / `system` 均计入）。
- **严格大于 `created_at > last_read_at`**：同秒落库的回复算已读。取舍写在 `mark_session_read` 的注释里——宁可少一个红点，也不要在用户**刚打开**的会话上凭空多一个（本轮回复与打开动作常落在同一秒）。
- **`mark_session_read` 不碰 `updated_at`**：会话列按 `updated_at DESC` 排序，顺手刷时间戳等于「点一下会话就置顶」，这是用户能直接感知的行为回归，已用单测钉死。
- **`NULL` = 从未打开 = 全未读**，所以 v22 迁移在建列后立刻回填 `updated_at`。不回填的后果是**升级即全库红点风暴**，而且无法回退（用户点开一轮后游标就都推进了）。

### 31.3 落点

| 层 | 文件 | 内容 |
|---|---|---|
| schema | `state/schema_base_migrations.rs` / `migrations.rs` / `backup_maintenance.rs` | `SCHEMA_VERSION 21 → 22`、`MIGRATION_V22`（加列 + 回填）、迁移台账 `(22, MIGRATION_V22)`（台账测试断言 `n == SCHEMA_VERSION - 1`） |
| 内核读路径 | `state/sessions_messages.rs` / `sessions_records.rs` / `types_records.rs` | `unread_count` 子查询 + `SessionRow.unread_count`；`get_session` 第 14 列原本重复算一遍 `asset_count`（无消费者），顺势换成未读 |
| 内核写路径 | `state/sessions_records.rs::mark_session_read` | 单列 `UPDATE`，`n == 0` 报「会话不存在」 |
| RPC | `endpoint/dispatch/session_lifecycle.rs`、`endpoint/frames.rs` | `session/mark_read`；`domain_area_for_method` 归 `sessions` 区，多端窗口靠既有领域事件刷新 |
| 视图 | `ui/types/session.rs`、`ui/parse_session.rs`、`ui/session_unread.rs`（新）、`ui/app/session_messages.rs`、`ui/app/composer_prompt.rs`、`ui/app/session_render.rs` | 字段 + 解析 + 徽标纯函数 + 两处上报 + 名字行渲染 |

**接线只挂一处入口**：`activate_session` 是选开会话的唯一入口，它内部调 `select_session`，故 `mark_session_read` 挂在 `select_session` 即覆盖点击 / 键盘切换 / 重载全部路径；轮末那处**只在该会话仍是当前选中时才补标**（切走的会话留未读，正是 #130 要的效果）。缓存已是 0 就直接返回，不发空 RPC；上报失败 `ignore_with_log`——徽标偏多是可容忍的，会话切换被打断不是。

### 31.4 有意不做

- 徽标点击跳转、「全部标记已读」、未读与系统通知联动：**D4 增强类未解除**，与 #50① 倒计时同一档；
- 游标的多端合并/设备间差分：内核单用户单库，多窗口看的是同一个游标，做差分是凭空造复杂度；
- `apiarist-cli` 暴露未读：CLI 不消费 `asset_count`，也不该只为一列改展示口径（同 W21 的 CLI 登记口径）。

### 31.5 派发与门禁（W24 末）

| 卡 | 内容 | 结果 |
|---|---|---|
| J58 | 内核 `state/test_session_unread.rs`：只数非 user / `mark_read` 后清零 / **只动游标不动 `updated_at`** / 未知 id 报错 | 一轮通过 |
| J59 | 视图 `ui/tests_session_unread.rs`：`unread_count` 三口径（正常照收、缺失记 0、脏值记 0 且负数透传后仍不出徽标） | **首跑失败**（5×`E0308`），修卡面后二轮通过（教训 111） |

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | **367** passed（core **187** + 集成 **8** + view **170** + doctest **2**）；基线 356 → **367**（+4 内核 / +7 视图） |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过（本波模型产出零改动） |
| `bash scripts/check_rs_lines.sh` | 通过（无文件超 300 行、无豁免；`sessions_messages.rs` 299 行为**下一条必须拆的文件**） |
| `python3 scripts/unwrap_scan.py --gate` | 通过（生产 panic 点 **0**） |

**未 commit**：HEAD 仍 `7b7b7ee`，快照 `target/snap/w24/`。

### 31.6 教训

111. **卡面措辞的优先级高于贴给模型的源码窗口**——模型不会用窗口去推翻卡里的话。J59 首跑：我在 `facts` 把签名写成 `parse_sessions(items: &[Value])`（实为 `(v: &Value)`，入参是整个应答对象），`blocks_hint` 写了调用 `parse_sessions(&[item])`，`must_contain` 还要求文件里必须 grep 到 `parse_sessions(&[`——**同一处错误加固三遍**，而正确签名就在窗口第 7 行。修卡要点两条：签名**逐字抄**并显式写「写成 X 会 `E0308`」；`must_contain` **只留函数名、不留调用形状**（它会被模型当成规范去凑）。首轮 5 个 `E0308` 是卡面缺陷，不是模型缺陷（同教训 75）。
112. **建卡前先算目标测试文件的行数预算**：`state/test_sessions.rs` 已 269 行，卡面追加 ~65 行必破「单文件 <300」门禁——而这道门禁在模型跑完之后才红，白烧一轮。改成编排者先建新文件骨架并在 `state/mod.rs` 注册模块，卡只负责**追加用例**，「300 行」与「一张卡只改一个文件」同时成立（W20/W22/W23 的 `*_card.rs`、`tests_notify.rs` 都是这个套路）。
113. **游标类功能有两个隐性坑，都得写成单测**：① 新增可空游标列**必须同批回填**，否则「`NULL` = 从未打开 = 全未读」这个正确语义在升级瞬间变成全库红点风暴，而且用户点一轮就再也回不去；② 上报口**绝不能顺手 `updated_at = now`**，列表按 `updated_at DESC` 排序，那等于「点一下会话就置顶」。两条分别由 `null_cursor_counts_every_assistant_message`（先 `mark_read` 再把游标手工打回 `NULL`）与 `mark_session_read_moves_cursor_but_not_updated_at` 钉住——**只写注释不写测试，下一个波次就会改回去**。

---

## 32. W25：文档区侧栏 + 命令面板直达收尾（#91 / #92 / #96 / #99 / #85）（2026-12-05）

### 32.1 动手前先推翻两条过期判断（教训 108 的又一次生效）

W16 曾登记「剩余项均不可达」，本波复核其中两条，**都是误判**，代价是各挂了两波：

| 项 | 原判（W13 / W10） | 复核结论（W25） |
|---|---|---|
| #91 侧栏 | 「侧栏**文件列表**在视图侧没有数据源」 | 原型 `dv-side`（`apiarist-ui-prototype.html:4623-4626`）要的不是文件列表，而是**这份文档的元信息六张卡**（标签 / 修改信息 / 来源会话 / 变动分析 / 什么时候可以删除 / 引用信号）。字段全部现成：前三张来自 `asset/list` 的资产行（`kind` `state` `origin` `size` `content_hash` `ref_count` `created_at` `updated_at` `session_id` `path`），后三张来自 `asset/get` 的 `detail`（`events` / `delete_condition` / `refs` / `restorable`）。**清单的口径本身写错了**，不是缺数据 |
| #99 Spec 直达 | 「内核 `capability/list` 的 kind 只有 `plugin`/`skill`，加 spec 档属内核改动，本期不做」 | Spec 的事实源本来就不在能力中心，而在**知识页的 Spec 页签**（`kn_tab == "spec"` + `kn_spec_list`，RPC `knowledge/spec/list`）。直达 = 切页 + 切页签，**一行内核都不用动** |

判「不可达」的正确粒度是：**原型那段 DOM 到底要哪些字段，这些字段出现在哪条 RPC 的应答里**。停在「我记得侧栏是文件列表」这个粒度上，就会把一个纯视图改动登记成内核阻塞项。

### 32.2 落地

| 层 | 文件 | 内容 |
|---|---|---|
| 视图状态 | `ui/types/doc.rs`（新）、`ui/types/mod.rs` | `DocPaneState { tabs, active, detail }`；`detail: Option<(String, Value)>` **带 id**，异步回填时要能识别「这份详情属于哪个 tab」 |
| 装配 | `ui/apiarist_view.rs`、`ui/app/init_state.rs`、`ui/app/modal.rs`、`ui/app/doc_view_state.rs` | 两个散字段 `doc_tabs` / `active_doc_tab` 收成一个 `doc` 字段（顺带把常年顶在 299 行的 `apiarist_view.rs` 腾出 2 行）；`open_doc_tab` / `close_doc_tab` 改为写状态后调 `activate_doc_tab` |
| 侧栏 | `ui/app/doc_side/`（新目录模块） | `mod.rs` 常量 + `DocCard` + `doc_side_cards` 装配；`fields.rs` 取值口径；`cards.rs` 六张卡；`pane.rs` `activate_doc_tab` / `load_doc_detail` / `render_doc_side`；`tests.rs` |
| 布局 | `ui/app/session_render.rs` | 文档区外层由 `flex_col` 改 `flex_row`：正文 `flex_1` + 侧栏 `w(px(280.)) flex_shrink_0`，两侧各自 `min_h(0) + overflow_y_scroll` |
| 面板 | `palette/`（原 `palette.rs` 转目录模块）、`ui/app/palette.rs`、`ui/app/settings_render.rs` | `PaletteAction::OpenSpecContext` + 条目「打开 Spec 实施上下文」；条目「设置」→「治理设置」；一级页标题同步改名 |

**取数纪律（写进断言，不只写注释）**：缺字段一律「—」，**`0` 不算缺失**（`ref_count: 0`、`size: 0` 必须照写数字）；`detail` 未回写「详情未加载」——它和「内核说没有」是两件事，混写就等于把「还没查」谎报成「查了没有」；`events == []` 写「无记录」、`refs == []` 写「无引用」；资产行都不在时**整块不画**并给一句实话。`asset/get` 回填**按 assetId 比对**，用户已切走就丢弃。详情拉不到只影响侧栏——正文读的是本地文件，不该被它拖住，故 `Err` 分支走 `ignore_with_log` 而不是 `?`。

### 32.3 两个新文件都超 300 行 → 按职责拆目录模块

`doc_side.rs` 初稿就写到 533 行，`palette.rs` 被 J61 追加用例后 323 行，两者都撞门禁。拆分：`doc_side.rs` → `doc_side/{mod,fields,cards,pane,tests}.rs`（最大 185 行）、`palette.rs` → `palette/{mod,tests}.rs`（184 / 133 行）。拆法沿用 `permission/{mod,tests,tests_card,tests_notify}.rs` 的先例（`#[cfg(test)] mod tests;` 与生产文件同级）。拆分**必须是纯搬移**：把改动前快照（`target/snap/w25b/doc_side.rs.533`、`target/snap/w25c/palette.rs.323`）与新文件集各自规范化（去空行、去 `use`、`pub(super) fn` → `fn`）后做 `difflib` 比对，只允许出现「文件头 doc 注释」与「`mod tests {}` 的收尾括号」两类差异；**函数计数两侧必须相等**（533 行那份：23 个函数）。

唯一被迫的可见性调整：兄弟模块要用的取值函数升 `pub(super)`（`fields.rs` 五个），并把 `cards.rs` 的导入写成 `use super::fields::{...}`——`pub(super)` 项在父模块作用域**不自动可见**，`use super::text` 会 `E0432`，必须带模块名。

### 32.4 有意不做 / 有意不同（需用户否决才算定案）

- **#50① 倒计时**：D1 全面解除**没有**顺带解除 D4，富文本增强继续延后。
- **#92 主题类条目**：本仓无主题切换设施（颜色以 `rgb(常量)` 散布上百文件，没有 token 层），属结构性改造，**本期不做**；面板条目数 21 → **22**。
- **#85 两处形态差异**：① 治理设置是**一级页**而不是原型的模态弹窗（阈值改动要即时看到状态栏回执与审计，弹窗压在会话上反而打断）；② 数值项是 **−/+ 步进器**而不是滑块——`gpui-kit 0.9.0` **不导出 Slider**，为一条 P2 自绘滑块要往渲染层引新组件不值，`(cur + delta).clamp(min, max)` + 即时提交在功能上等价。字段集与默认值已与内核 `settings/get` 的 `schema`（5 项）逐项对齐，本波**未改功能代码**，只统一命名，故 #85 由「部分」改判「已修复」。

### 32.5 派发与门禁（W25 末）

| 卡 | 内容 | 结果 |
|---|---|---|
| J60 | `doc_side` 侧栏口径 4 条：详情齐备时三张卡照写 / 缺字段渲染「—」而不是「0」/ `ref_count: 0` 不是缺失 / 列表封顶 5 条且空列表写「无记录」「无引用」 | **一轮通过** |
| J61 | `palette/tests.rs` 3 条：Spec 直达条目带 `OpenSpecContext` / 「治理设置」替换旧「设置」且关键字仍可搜 / 三条搜索词的**条数**契约 | **首跑 BLOCKED**，修卡面后二轮通过（教训 114） |

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | **376** passed（core **187** + 集成 **8** + view **179** + doctest **2**）；基线 367 → **376**（+9，全在视图） |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `bash scripts/check_rs_lines.sh` | 通过（拆分后无文件超 300 行、无豁免） |
| `python3 scripts/unwrap_scan.py --gate` | 通过（生产 panic 点 **0**） |

**未 commit**：HEAD 仍 `7b7b7ee`，快照 `target/snap/w25{,b,c}/`。

### 32.6 教训

114. **卡面里的每个数字都要先在真实数据上数一遍**——尤其断言「命中 N 条」这种。J61 首跑 BLOCKED：卡面写「`filter_items("spec")` 应命中 1 条」，实际面板里有「打开 Spec 实施上下文」**和早就存在的**「绑定 Spec 实施上下文」两条标题都含 `spec`，真实答案是 2。模型没有为了让断言变绿去改期望值，而是 BLOCKED 报出实际集合——**这是正确行为，BLOCKED 的 reason 要当卡面缺陷读，不是当模型借口读**（对比教训 111：那次模型忠实照抄错误签名导致编译失败，这次它拒绝了错误断言；两种表现都是卡面的错）。修法是**把契约写实**：`"spec"` 恰好 2 条并锁死标题集合，另加一条 `"打开 spec"` 恰好 1 条（连续子串能把两条区分开）。副作用是这条测试从此还能挡住「有人偷偷删掉一条 Spec 命令」。
115. **清单里的「不可达 / 本期不做」是带有效期的判决**，每次开波先复核一遍最省钱。本波两条（#91「侧栏没有数据源」、#99「Spec 直达必须动内核」）都是 W10 / W13 写的，各自挂了两波，实际**零内核改动**就能做。复核要落到「原型那段 DOM 要哪些字段 + 字段在哪条 RPC 应答里」的粒度；只要还有一条 D1 类冻结被解除，所有以「动内核才行」为由的登记项都应重开（W20 / W21 / W23 / W24 已是同一类）。
116. **300 行门禁要在下笔前算，不是写完了再拆**。`doc_side.rs` 一次写成 533 行、`palette.rs` 被卡加到 323 行，两轮纯搬移拆分本可避免——初稿就该按「取值口径 / 卡片内容 / 状态与渲染」分成目录模块写。教训 112 管的是「建卡前算测试文件预算」，本条管生产代码：**新文件的职责边界就是文件边界**，写完再拆要多付一次「快照 + 逐行比对 + 可见性调整」的成本，还容易在搬移中夹带改动。

## 33. W26：approval 倒计时 `#50①`——102 项收口（2026-12-05）

### 33.1 裁定：D4 解除

W23 / W24 / W25 三度在清单里登记「D1 全面解除**没有**顺带解除 D4」，`#50①` 因此是唯一还压着的条目。本波用户明确裁定 **D4 于 2026-12-05 解除**，倒计时随之开工，**102 项全部收口**。

D4 当年压住的是「展示增强」（倒计时 / 富文本 / 头像 / 徽标联动）。回看这四类：富文本（#60）、头像（#44）、未读徽标（#130）都已分别在 W6 / W11 / W24 以「不违当时的 D1」的方式落地，D4 实际只剩倒计时一项从未动过——**闸门解除的成本几乎为零，因为它早已名存实亡**。这与教训 115 同源：**登记项是有有效期的判决**。

### 33.2 口径：秒数只有一份，长在内核

原实现把 300 秒埋在 `permission/ask.rs` 的 `tokio::time::sleep` 参数里，视图侧要显示倒计时就只有两种坏选择：复制一份常量（两处必然分叉），或从消息时间戳回算（内核从没承诺过"从落库那刻起 300 秒"）。落地方案：

- 内核 `ask.rs` 抽 `pub(crate) const APPROVAL_TIMEOUT_SECS: u64 = 300`，超时分支与算截止时刻**同读这一个常量**；落库前算 `expires_at_ms = chrono::Utc::now().timestamp_millis() + 300 * 1000`，随 `record_card(store, expires_at_ms)` 写进卡片 payload。
- **`schema` 不建 deadline 列**——原判决（外部先例四家亦无一家把倒计时写进持久 schema）继续有效。当初把「不建列」误读成「倒计时做不了」，其实只否掉了「为它加一列」：截止时刻是卡片本来就带的元信息，跟着 payload 走即可；值得持久化的是**截止时刻**，不是**还剩几秒**。
- 视图 `ui/approval_countdown.rs` 是纯函数（`countdown_text` / `has_live_countdown`，`now_ms` 注入，无 gpui 依赖），文件里**一个秒数都不出现**。
- 终态改写 `set_approval_card_status` 是 `json(?) || json '{"status":?}'` 的深合并，实测 `expiresAt` 原样存活——这条不是"显然成立"，J63 专门用一个用例锁住。

### 33.3 到点不自行判超时

`countdown_text` 在 `left <= 0` 时返回**「即将按超时处理」**而不是「还剩 0 秒」，视图也不把「到点」当成「已超时」：内核的超时收尾（落库 + 广播）与视图收到广播之间总有毫秒到秒级的间隙，这段时间卡片**确实**还是 pending，说「已超时」是编造，说「还剩 0 秒」会被读成既成事实。真正的档位一律等内核 `permission/resolved{reason,status}` 广播，视图 `resolved_card_status` 只认 `status`；`reason=resolved` 而 `status` 缺失时**返回 `None` 不猜**——猜错就是把「本次允许」显示成「已拒绝」。

`status` 字段是本波新增到 `resolved_frame(request_id, reason, status)` 的第三参数。顺带修掉一个**真缺陷**：`init_task.rs` 处理 `permission/resolved` 时原先只清权限面板、**不碰会话流里的卡**，于是别的窗口（或重进会话）会永远留着一张「等待确认」的死按钮——这正是 §26.1 反复强调的「禁止静默过期留下假状态卡」，此前只在重启路径修过（`kernel_restart_settles_orphan_card_to_timeout`），广播路径漏了。

其余：老数据无 `expiresAt` → 整行不画（**宁缺不假**，不拿本地时钟编一个内核没承诺过的截止点）；`has_live_countdown` 同时是秒级 tick 的唯一开关，`approval_tick_seq` 代号让链在「没有活卡」时自摊，不留常驻定时器。

### 33.4 派发与门禁（W26 末）

| 卡 | 内容 | 结果 |
|---|---|---|
| J62 | `tests_approval_countdown.rs` 6 条：无 `expiresAt` 不显示 / 向上取整四档 / 到点说「即将按超时处理」/ 非正数与字符串型截止时刻忽略 / tick 开关的六种组合 / 缺 `status` 按 pending | **首跑 2 失败**，修卡面后二轮通过（教训 117） |
| J63 | 内核 3 条：`card_payload` 八键契约且带 `expiresAt` / 终态改写不丢截止时刻 / `resolved_frame` 带 `status` | **首跑 1 失败**、**二轮仍在 `--workspace` 红**，三派发 J64 修（教训 118） |
| J64 | 把 J63 的键集断言改成「先 `sort_unstable()` 再比」 | **一轮通过** |

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | **385** passed（core **190** + 集成 **8** + view **185** + doctest **2**）；基线 376 → **385**（+9：内核 +3 / 视图 +6） |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `bash scripts/check_rs_lines.sh` | 通过（`ui/apiarist_view.rs` 299 / 300，新字段压成「文档注释 + 字段」2 行；无豁免） |
| `python3 scripts/unwrap_scan.py --gate` | 通过（生产 panic 点 **0**） |

**未 commit**：HEAD 仍 `7b7b7ee`，快照 `target/snap/w26/`。

### 33.5 教训

117. **卡面写了「期望值」却没写「调用形状」，模型就会自己编一个形状**。J62 首跑 2 失败：`blocks_hint` 只写「`json!(now + 30_000)` → `还剩 30 秒`」，模型于是写 `countdown_text(Some(&json!(now + 30_000)), now)`——把**截止时刻数字本身**当成 payload 传进去，`payload.get("expiresAt")` 自然取不到，返回空串。最阴的是同卡另外四个「期望空串」的用例和全部 `has_live_countdown` 用例**照常绿**，掩盖了错误。修法是**在骨架里把调用形状焊死**（`fn text(status, expires_at, now_ms)` 一个辅助函数），卡面只允许「造卡 + 传卡」这一种写法，并把它列进 forbid。**推广**：被测函数只要有一个参数是「从别的对象里取出来的引用」，卡面就必须给出取值链路，否则模型必然挑最近的那个字面量填进去。
118. **`serde_json` 的键序不是契约，`-p <crate>` 绿不代表门禁绿**。J63 卡面先写死「八键按未排序顺序」（模型收集成 `BTreeSet` 后必挂），我改成「字典序字面量」后**runner 报告通过**、`cargo test --workspace` 却红：`cargo tree -i serde_json -f "{p} {f}"` 显示 `preserve_order` 是被**依赖图的 feature 统一**打开的（本仓 Cargo.toml 一个字都没写它），`Map` 底层是 IndexMap → `keys()` 是**插入序**；而 runner 单跑 `cargo test -p apiarist-core` 时它没被统一进来，`Map` 退化成 BTreeMap → 字典序，**同一条断言在两种构建集下翻转**。两条通用结论：① 断言 JSON **键集**一律先排序再比，别把顺序写进契约（顺序变了视图照样能渲染，写死只会制造假故障）；② **跑卡脚本自带的 `-p <crate>` 测试会系统性掩盖构建集相关失败**，最终判定必须是 `cargo test --workspace`——本仓门禁早就是这么规定的，这次是它救了一张"看起来通过"的卡。
119. **卡面里的技术事实也要验证，不能只验证名字和行号**。教训 114 管的是「断言的数字要数一遍」、教训 111 管的是「签名要抄不要造」，本波暴露第三类：卡面写「`serde_json::Map` 按键排序，所以期望值必须是已排序的字面量」——这句话本身是**错的**（它取决于 feature）。写涉及第三方库行为的 facts 前，先 `cargo tree` / 读一眼依赖声明，或者干脆把断言写成对该行为**不敏感**的形式（排序后比较、集合比较）。顺带：`ui/apiarist_view.rs` 这类**贴着 300 行上限的文件**加字段，先量余量再下笔（余 1 行就把文档注释压成一行），别指望写完再拆——一个字段拆不出一个模块（教训 116 的生产代码版）。

## 34. W27：审批超时语义收口 + 治理设置数值控件对标（2026-12-05）

清单 102 项在 W26 已全部收口，本波不再动清单主表，做两件**由对标引出的收口**：① 内核把「超时」与「用户拒绝」混成一条文案；② 治理设置的数值项只有 −/+ 步进器，拿不到精确值。另有一项治理设置挂账（#140）。

### 34.1 超时不是拒绝：`AskResult::Timeout` 与 `DenyReason`

先核实用户提出的问题——**超时后同一 scope 能不能重新问**？结论是**能**，且本来就该能：超时与拒绝都不写 `permission_grants`、不动内存授权镜像（`permission/ask.rs` 的超时分支只 `resolve_permission_request(..., "timeout", None)`），`tools/auth.rs::authorize` 每次都用新 requestId 开单，没有任何「同一 scope 已超时故抑制」的路径。内核侧加了一条单测把这条语义焊住（`test_permission_requests.rs::timeout_resolution_allows_requeue_without_grant`：超时 → 无授权记忆 → 同 scope 重新开单可登记）。

**真缺陷在工具层文案**：`AskResult` 只有 `Allowed` / `Denied`，超时分支被归进 `Denied`，工具回执于是对模型说「**用户拒绝了此操作**」。这不是措辞问题——模型据此会判定「用户反对此事」，进而放弃或改换方案，而事实是**没人应答**；对照 iapeer 的超时排序红线（超时 ≠ 拒绝，超时应当可再问），这是同一类错误。落地：

- `permission/decision.rs` 的 `AskResult` 增 `Timeout` 变体；`ask.rs` 超时分支 `return AskResult::Timeout`（终态落库、落卡文案**一字未改**，只改返回给工具层的语义）。
- `tools/auth.rs` 增 `pub(super) enum DenyReason { Refused, TimedOut }` 与 `Authz::Denied(DenyReason)`，`denied(reason, summary)` 分档文案：超时档写「审批等待**超时**，用户未作应答；可**重新发起**该请求」，拒绝档保留「用户拒绝」。fs 硬边界（目录外读写等）仍走 `Refused`——那是策略判定，不是人的应答。
- 两条内联单测把文案钉住：超时档必须含「超时」「重新发起」且**不得**含「用户拒绝」，拒绝档反之。

### 34.2 治理设置数值项：可键入 + 档位预设（不做滑杆）

对标结论（`docs/research/agent-ux-benchmarks.md` §3）：**大范围或需要精确值的设置项必须可键入优先**；滑杆只适合小范围低精度，且必须同时给数字框。`gpui-kit 0.9.0` 不导出 Slider，本仓也不为一个 P2 控件往渲染层引组件——于是按 Pega 的 stepper 口径落地「**居中可键入框 + 两端 −/+ + 档位预设**」：

- `ui/app/settings_numeric.rs`：`parse_setting_int(raw, min, max)`（非法 → `None` 让调用方回退；越界 → 夹到边界，与 −/+ 到边界的表现一致）与 `preset_tiers(key, min, max)`（回收窗 1/3/7/14/30、冷归档 7/30/60/90、容量 1/2/5/10）。**档位按设置项语义登记**，不按 min/max 现算——现算会给出「48 天」这种没有业务含义的档位；**未登记的键不显示预设**，只留输入框与 −/+，宁缺不臆造。
- 提交时机：输入框**回车 / 失焦**提交；非法输入回退当前值并写 status 提示，越界先夹再提交，值未变化**不发 RPC**（少一条无意义的审计）。
- 输入框按 key **懒建**（键集来自内核 `settings/get` 的 schema，视图不硬编码），订阅随 `_subscriptions` 存活、每 key 只挂一次；**内核回包后置 `inputs_stale` 才把权威值写回输入框**——无条件回写会把用户正在键入的「1」（想打 15）吃掉。`render_settings` 因此要接 `window`（建 `InputState` 需要它）。
- 内核是边界与默认值的唯一真值：0 值**不是**「关闭」，三项的 `min` 分别是 1 / 7 / 1，越界一律夹取，视图不自造语义。

### 34.3 300 行上限上的两处收口

`ui/apiarist_view.rs` 本已 299 行，加 2 个字段（含注释）直接 303；`state/test_permissions.rs` 加 1 条单测到 302。两处都按**拆职责**处理而不是删别人的注释腾地方：

- 设置页的六个散字段（`settings_values` / `settings_schema` / `permission_grants` / `permissions_loaded` + 本波两个输入框字段）收进 `ui/app/settings.rs::SettingsPanel`，`ApiaristView` 只留一个 `settings` 字段——**先例是 `palette: palette::PaletteState`**，同一职责的页级状态归一处，之后再加字段不再顶线。引用点 13 处全部机械改名，编译器兜底。
- `test_permissions.rs` 把「请求队列」两条测试原样搬到 `state/test_permission_requests.rs`（220 / 90 行），`git show HEAD:<旧文件>` 式的逐行比对用快照做：搬移块与新文件正文 `diff` 为空（**丢失 0 / 变化 0**）。

### 34.4 未派发本地模型（W27g 判定）

本波**零派发**。理由：可机械化的部分只有「纯函数 + 文案断言」，而它们与被测代码**同生于一次判断**（超时语义要不要分档、档位取哪几档），派发出去等于让模型抄我的答案；gpui 输入框那段是渲染路径，本仓没有 `ApiaristView` 的 headless 渲染 harness，模型同样测不了。要补的机械测试应等**跨会话待批收件箱（#140）**这类有真实数据源与状态机的条目——那才是 J 卡的甜区。

### 34.5 门禁（W27 末）

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | **393** passed（core **193** + 集成 **8** + view **190** + doctest **2**）；基线 385 → **393**（+8：内核 +3 / 视图 +5） |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `bash scripts/check_rs_lines.sh` | 通过（`apiarist_view.rs` 295 / `settings_render.rs` 279 / `settings_numeric.rs` 184 / `test_permissions.rs` 220；无豁免） |
| `python3 scripts/unwrap_scan.py --gate` | 通过（生产 panic 点 **0**） |

**未 commit**：HEAD 仍 `7b7b7ee`，快照 `target/snap/w27/`。

### 34.6 教训

120. **「超时」和「拒绝」是两种事实，混成一条文案就会让下游做出错误的下一步**。工具层原来只有 `Denied`，超时走进去后模型读到的是「用户拒绝了此操作」——它会放弃这件事，而真相是没人应答、可以重发。凡是把**多种成因折叠成一个枚举变体**的回执都要当场检查：下游是否会因成因不同而选不同的下一步？会，就必须分变体（本波 `AskResult::Timeout` + `DenyReason::{Refused, TimedOut}`），并且用**文案断言**把语义钉住（超时档必须含「超时」「重新发起」、必须不含「用户拒绝」）——只断言枚举变体挡不住下次有人把文案改回去。
121. **贴线的 <300 行文件加字段，先收拢再加分，别删别人的注释腾地方**。`apiarist_view.rs` 早就是 299 行，这次 4 行注释 + 2 个字段直接顶到 303。正确解法不是压缩既有的解释性注释（那是删知识），而是按职责把六个页级散字段收进子结构（`SettingsPanel`，**先例 `palette::PaletteState` 就在同一个 struct 里**）：一次收拢换来 6 行永久余量，还顺手让「设置页状态」有了名字。测试文件同理——`test_permissions.rs` 按「grants vs 请求队列」切成两片，比把两条测试改短更对。
122. **回写输入框要挑时机，否则编辑器会吃掉用户的半截键入**。数值框做「内核权威值对齐」时，最直觉的写法是每帧把 `values` 写回 `InputState`——结果用户想打 15、刚打「1」就被回写成旧值 7。收口成两条：① 只有**内核回包后**置一个 `inputs_stale` 标记、下一次渲染消费它（一次一对齐）；② 提交路径自己把夹取结果写回框内，保证「显示的就是将生效的」。顺带一条 gpui 口径：`InputState::new` / `set_value` 都要 `&mut Window`，所以懒建输入框的渲染函数必须接 `window`，订阅只在建实体时挂一次并塞进 `_subscriptions`。
123. **工具缓存不等于磁盘：改文件前用快照/`diff` 复核，别拿会话早期读到的内容当现状**。本波一次 `Edit` 失败暴露：同一文件在会话里先读到「A 版」（`call_kernel` 在 `settings.rs`、带四行 import），实际磁盘是「B 版」（该函数早已拆走）。若按 A 版继续下 Edit，就会在**不存在的锚点**上反复失败，甚至把无关行改错。收口做法：动手前把目标文件抄进 `target/snap/w27/`，改完 `diff -u 快照 现状` 逐块核对自己的真实改动——这是教训 116「回滚必须回到快照」的**前半段**：快照既是回滚点，也是「我知道自己刚改了什么」的唯一凭据。
