# 「会话」Tab 不一致功能清单（基于 r3 细粒度核对）

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 来源：`docs/design/session-tab-prototype-vs-actual-r3.md`（130 个可比点，全部带原型行号与实现文件:行号）。
> 口径：本清单只收 **部分 / 不一致 / 缺失** 三类，原 **98** 项（部分 47 / 不一致 7 / 缺失 44）；2026-12-04 核实后新增 4 项（#136–#139），共 **102** 项。
> 已排除：一致 27、增强 5、结构偏移 5。快照含本日 P0 修复（冷归档确认弹窗、未确认改动计数口径、改绑目录预校验）。
> 优先级：P0 3 项 / P1 24 项 / P2 71 项。勾选框供逐项修复推进。
> 原进度（核实前）：P0 3 项 + P1 17 项 + P2 7 项已修复，剩余 71 项。
> **进度（2026-12-04 核实后）：21 项标记为已修复（较原 27 项下调 9 项、上调 3 项），剩余 81 项（含新增 4 项）。**
> **W2 已执行（2026-12-04）：再修复 4 项（#46 / #59 / #105 / #138），累计已修复 25 项，剩余 77 项。**
> **W3 已执行（2026-12-04）：再修复 6 项（#1 / #7 / #10 / #11 / #15 / #16），累计已修复 31 项，剩余 71 项。**
> **W4 已执行（2026-12-04）：再修复 3 项（#20 / #26 / #28），#24 由「缺失」升「部分」（pill 与跳转到位、绑定/解绑仍缺），累计已修复 34 项，剩余 68 项。**
> **W5 已执行（2026-12-04）：再修复 4 项（#33 / #34 / #39 / #40），累计已修复 38 项，剩余 64 项。**
> **W6 已执行（2026-12-04）：再修复 2 项（#60 / #61），#48 补进 MCP 来源标签但整体仍「部分」、#50 复核后确认不可达，累计已修复 40 项，剩余 62 项。**
> **W7 已执行（2026-12-04）：再修复 4 项（#83 / #86 / #87 / #98），全部复用既有 RPC 未新增方法名；#83 因内核无 unlink 只做绑定/改绑，累计已修复 44 项，剩余 58 项。**
> **W8 已执行（2026-12-04）：波次 4 卡中修复 4 项（#70 / #76 / #29 / #119），累计已修复 48 项、剩余 54 项；#130 判定为视图侧不可达（内核无 unread 数据源），W1–W8 波次表已走完。**
> **W9 已执行（2026-12-04）：波次 3 卡修复 6 项（#8 / #106 / #107 / #108 / #117 / #136），累计已修复 54 项、剩余 48 项；#107 经原型核实为「原判缺失不成立」，#2 / #122 维持「部分」（口径已登记）；单测基线 262 → 269。**
> **W10 已执行（2026-12-04）：命令面板与头部收尾修复 6 项（#19 / #27 / #38 / #97 / #100 / #126），累计已修复 60 项、剩余 42 项；#97 经核实为「原判缺失不成立」（条目与弹窗早已在树里，同 #107 的口径错误），#19 落地后 #126 的两处 P0 残留全部清掉故升已修复；#42 根因更正为本仓输入框是单行 `InputState`、Shift+Enter 根本不换行；#99 只落 Skills 直达（内核无 spec 筛选档）；#42 / #101 / #21 登记本期不做并附理由；单测基线 269 → 273；派发 J36 / J37 两卡，并修复 `run_card.py` 的破坏性回滚。**
> **W11 已执行（2026-12-04）：消息卡与上下文收尾修复 5 项（#12 / #25 / #35 / #44 / #47），累计已修复 65 项、剩余 37 项；派发 J38 / J39 / J40 三卡（不同文件、互不冲突），#25 的纯函数层 `ui/ctx_meter.rs` 与 #35 / #12 的状态-持久化-渲染接线由编排者手写；#92 核实为清单口径过期（「新建会话」条目早已在 `palette.rs`），未改代码；单测基线 273 → 281（+5 ctx_meter、+3 pretty_json_text）。**
> **W12 已执行（2026-12-04）：授权档位收尾 5 项（#36 / #37 改代码；#31 / #89 / #103 核实更正），累计已修复 70 项、剩余 32 项；#31 / #89 / #103 均为「原判过期」——升级 pill 早在 W8 落地、原型根本没有「重新检查」按钮、内核 `CommandContribution` 本来就有 `kind`（**推翻上一波对 #103 的「不可做」判定**）；派发 J41 一卡（`ui/constants.rs` 授权档位表 + 说明文案 + 4 单测），composer 巨行的删档/插档由编排者手写；单测基线 281 → 285（+4 授权档位）。**
> **W13 已执行（2026-12-05）：命令面板 / 斜杠菜单 / 装配页收尾 6 项（#122 / #101 / #21 / #129 改代码；#2 / #14 核实更正），累计已修复 76 项、剩余 26 项；#91 落了正文侧（逐行 + 行号 + 1000 行封顶 + 滚动），侧栏文件列表在视图侧无数据源故维持「部分」；派发 J42 / J43 / J44 三卡——J44 一次通过、J43 只回半张（单测手写补）、J42 两轮 `E0425` 改手写；单测基线 285 → 297（view 114 → 126）。**
> **W14 已执行（2026-12-05）：弹窗与头部收尾 5 项（#24 / #79 / #84 / #90 改代码；#128 核实更正），累计已修复 81 项、剩余 21 项；#84 新增改动预览弹窗并把目录聚合抽到 `changes_group.rs`（派发 J45，首轮漏测试模块的 `Value` 导入、二轮通过）；#24 的 Spec pill 改成就地绑定；单测基线 297 → 301（view 126 → 130）。**
> **W15 已执行（2026-12-05）：新建会话与设置收尾 4 项（#78 / #121 改代码；#125 / #127 核实更正），累计已修复 85 项、剩余 17 项；#78 弹窗搬到 `new_session_modal.rs` 并补项目选择/装配预览/模型服务；#121 补「恢复默认」（派发 J46 的 schema 默认值纯函数）；单测基线 301 → 305（view 130 → 134）。**
> **W16 已执行（2026-12-05）：多会话流式与授权残留收尾 2 项（#124 改代码转已修复；#139 视图侧再补一层、整体仍「部分」），累计已修复 86 项、剩余 16 项；#124 新增 `ui/app/bg_stream.rs`（派发 J47，首轮因**卡内单测期望自相矛盾**失败、修卡后二轮通过），事件分流与回执归属由编排者手写；#139 的 reply 失败侧改按内核 pending 重建，不做中文字符串匹配；单测基线 305 → 311（view 134 → 140）。剩余 16 项全部登记为视图侧不可达或本期不做（内核无生产者 / 缺数据源 / 结构性改造）。**
> **W17 已执行（2026-12-05）：#42 输入框结构性改造（唯一一项，`部分` → `已修复`），累计已修复 87 项、剩余 15 项；会话输入框 `Entity<InputState>` → `Entity<TextareaState>`（同一泛型的类型别名，drop-in）+ `Textarea` 渲染 + `submit_on_enter(true)` + `.rows(2)`，占位符照抄原型（#38 的「不写 Shift+Enter」口径同时作废）；斜杠判定抽成 `ui/slash_query.rs`（派发 J48 **一轮通过**）；零新增 RPC / JSON 字段 / 依赖，未动 `apiarist-core`；单测基线 311 → 316（view 140 → 145）。**
> **W18 核实（2026-12-05，零代码改动）**：为 #139 内核侧动手前查库，查出两条**推翻台账**的事实，本波因此不写码（详见计划文档 §25）。
> ① **`Broker::with_store` 推 `permission/resolved` 这条路结构性无效**：`server.rs:83` 在 `open_port()` **之前**构造 Broker，此刻不可能有任何客户端连接，通知必然丢弃；要做对得先有「按连接延迟补推」队列。而唯一可见场景（重启内核后的僵尸卡片）已由视图侧闭合——`Reconnected` → `load_persisted_state` → `refresh_pending_permissions` → `rebuild_permissions()`（先 clear 再 upsert，W16 落地），内核启动 expire 掉的 pending 不会回来。**结论：#139 剩余部分降级为「协议一致性项，无可达消费者」，不做**。
> ② **根因 A 早在 W1 就修了，7 行的阻塞理由已过期**：`helpers_parse.rs:151-173` 的 payload 门控现在是「`role` **或** `kind` 命中白名单」，并被 `tests_parse.rs:23-25` 锁死；#45 / #48 / #51 / #52 / #53 / #54 / #55 各行仍写「受根因 A 影响 `payload` 恒空」是 W1 之前的旧结论未复核。**真实阻塞只剩内核无 `kind` 生产者**（D1 已裁定本期不补）；#55 另有一条：`/compact` 的 `replace_with_summary`（`sessions_messages.rs:278-282`）写的是**纯文本** `[前文摘要] …` 而非 JSON 对象，故 stats 恒空与视图解析无关——视图侧已就绪（门控认 `kind="summary"`），等生产者改写 JSON 即可直接生效。

> **W19 已执行（2026-12-05）：IME 合成期 Enter 守卫 + 输入框 Enter 语义行为级测试**。用户裁定**部分解除 D1**（外部先例校准，详见计划文档 §26）：只有 `approval` 与 `plan` 两类允许补内核生产者，`spec` / `dispatch` / `verify` / `summary` / `skill` 降级为 tool 卡或 markdown，`kind` 枚举收敛为 `text|system|tool|approval|plan`。
> ① 新增 `ui/composer_ime.rs::ime_composing`（手写），在 `ui/app/init_events.rs` 的 `PressEnter` 分支早退——输入法候选词未上屏时，Enter 不再把半截拼音当消息发出去。判据取公开口 `EntityInputHandler::marked_text_range`（背后即 `pub(super) ime_marked_range`），不改上游、零新增 RPC / JSON 字段 / 依赖。
> ② 新增 `ui/tests_composer_ime.rs`：`ComposerHarness` 用 `add_window_view` **真实建窗**并复刻 `PressEnter` 判定；Enter 一律用 `window.dispatch_action(Box::new(Enter { .. }))` 投递（`simulate_keystrokes("enter")` 会额外投一份换行符字符，断言失真）。3 个手写用例 + 3 个派发用例（**J49 一轮通过**），顺带把 W17 #42 的「Enter 发送 / Shift+Enter 换行 / 空草稿不发」从人工验收转成自动回归。
> ③ 单测基线 **316 → 322**（core 163 + 集成 6 + **view 151** + doctest 2）。五条门禁全绿（fmt / clippy `-D warnings` / 行数 PASS 无豁免 / 生产 panic 点 0）。**未 commit**。

> **W20 已执行（2026-12-05）：内核 `approval` 生产者落地，#48 `部分` → `已修复`**，累计已修复 **88** 项、剩余 **14** 项。这是 D1 部分解除（§26.1）后的第一个内核生产者波，也是清单里第一条**需要动 `apiarist-core`** 的残留项。
> ① **落点走 Codex 式**（请求产生即落 pending + 重连可重建读路径），不改 Broker 阻塞执行流；**零新增 RPC 方法名 / 零新增 JSON 字段 / 零新增依赖**。`permission_requests` 表仍是唯一真值源，`messages` 只承载会话流展示行（设计与先例对照见计划文档 §27.1）。
> ② schema **v20**：`messages.dedup_key` + `WHERE dedup_key IS NOT NULL` 部分唯一索引；`add_message_typed` 改 `INSERT OR IGNORE`，命中重复即 `Ok(0)` 返回、**不移动 `sessions.updated_at`**。§26.1 的「同 approvalId 幂等、终态 UPDATE 不追加新行、禁止静默过期」四条全部成立（`messages` 无 append-only 触发器，可直接 UPDATE）。
> ③ 内核新增 `permission/approval_card.rs`：`ask()` 落 pending 卡、`reply()` 落 `once/session/denied`、取消与超时分别落 `cancelled/timeout`、Broker 启动过期把孤儿卡落 `timeout`。字段名与状态字面量**以视图既有契约为准**（`message_card_simple.rs` 早就认 `requestId` / `pending|once|session|timeout`），生产者去就 UI。
> ④ 视图新增 `ui/approval_settle.rs`，`reply_permission` 成功后**就地结算**——不这么做，点完按钮到本轮 `load_messages` 之前卡片仍显示「等待确认」，#48 的症状原样复现。**跨端一致依赖内核同一行的终态**，视图只做本地补写，不新造状态。
> ⑤ **有意未做并登记**：`helpers_parse.rs` 的 payload 门控仍保留 `role` 兜底，没收敛成「只认 `kind`」——`tests_parse.rs:60` 锁死 role 兜底、内核 tool 行靠 role 命中，而 approval 生产者本就自带 `kind`，改它纯属纯化且带回归风险（理由全文见 §27.5）。`cancelled` 终态目前并入视图「已拒绝」显示，登记为 P2 待办；倒计时按 D4 继续延后。
> ⑥ 单测基线 **322 → 336**（core **172** + 集成 6 + **view 156** + doctest 2；+9 内核 / +5 视图）。派发 **J50 / J51** 两卡，**均一轮通过**。五条门禁全绿。**未 commit**（HEAD 仍 `7b7b7ee`）。

> **W21 已执行（2026-12-05）：内核 `plan` 生产者落地，#45 `部分` → `已修复`**，累计已修复 **89** 项、剩余 **13** 项。D1 部分解除（§26.1）放行的第二类生产者，也是 `kind` 枚举收敛后**最后一条**需要动 `apiarist-core` 的残留项。
> ① **落点照 §26.1 裁定，plan 不进 `messages`**：schema **v21** 新增 `session_plan` 表（`session_id` 主键 + `ON DELETE CASCADE`，一会话**最多一行**），工具每次调用**全量替换**；会话流那张 `kind="plan"` 卡由 `session/load` **读路径投影**成尾行（`id` 固定 `-1`），重连即可重建。**零新增 RPC 方法名 / 零新增 JSON 字段 / 零新增依赖，视图侧一行未改**。
> ② **生产者只有一个**：内建工具 `update_plan`（免授权，不碰文件系统也不起进程）。内核没有 ACP 式 plan 事件、也没有别的清单事实源，正文里的 `- [ ]` 又属于消息、天然一次性——所以清单必须由模型声明。`state/sessions_plan.rs` 承担落库与投影，`tools/plan.rs` 承担参数归一（`text|content|title|task|name|label` 收文案、`done` 布尔或 `status` 状态串收完成态、上限 40 项、`tasks: []` 即清空）。
> ③ **模型上下文不含清单**：投影只发生在 `session/load` 的响应里，`list_messages`（模型上下文与消息表真值源）永不出这一行——清单不是对话内容，回灌只会占上下文并被模型当历史事实复述。
> ④ **有意留待并登记**：清单卡在**本轮结束 `load_messages` 时**才刷新（轮内实时性靠同轮的 `update_plan` tool 卡可见性兜底）；`/clear` 只清消息**不清清单**（清单是会话状态不是消息，下一次 `update_plan` 自会替换）；`apiarist-cli session show` 会把投影行按 JSON 正文原样打印，登记为 CLI 展示口径待办，**本波不改 CLI**。
> ⑤ 单测基线 **336 → 343**（core **179** + 集成 6 + **view 156** + doctest 2；+7 全在内核：2 手写 + 5 派发）。派发 **J52 / J53** 两卡，**均一轮通过**。五条门禁全绿。**未 commit**（HEAD 仍 `7b7b7ee`）。
>
> **W22 已执行（2026-12-05）：`spec` / `dispatch` / `verify` / `summary` / `skill` 五张死卡按 §26.1 降级裁定删除，#51 / #52 / #53 / #54 / #55 转「已修复（W22 · 降级裁定）」**，累计已修复 **94** 项、剩余 **8** 项；内核 `kind` 词表与视图 `CardKind` 至此**逐字对齐**（`text | system | tool | approval | plan` + `role` 兜底）。**纯视图侧删除，内核一行未改。**
> ① **删的全是死代码**：`add_message_typed` 的全部调用点只写 `text` / `system` / `approval`（外加 `session_plan_row` 的 `plan` 投影），这五种 `kind` **零生产者**——skill 三段、spec 进度、dispatch 扇出、verify/summary 的 stats 行**从未渲染出一个字节的数据**（W1「根因 A」说的就是这件事）。降级后这五种 `kind` 落 `CardKind::Text` 正文气泡，**正文一个字不丢**；`/compact` 的 `[前文摘要]` 因此按正文逐行显示（#55，**零内核改动**——模型上下文注入读的是正文，与卡片渲染无关）。
> ② **连带清理都是同一裁定的后果，不是顺手扩面**：专用卡删完只剩 `system` 一个分支，已内联进 `message_card_render.rs` 并删除 `message_card_special.rs`；只有这五张卡会用的 `list_field` / `stat_pairs` 一并删除（留着 dead_code 会让 clippy `-D warnings` 直接红）；`helpers_parse.rs` 的 payload 门控词表由 9 词收到 `plan | tool | approval | system` 4 词——**教训 95 的「`role` 或 `kind` OR 门控」原样保留**，只删已无消费方的词。**用户可见行为的唯一变化**：`/compact` 摘要行的标题从「回合摘要」变成「消息」。
> ③ **#68 判据更正**：#68 原写「证据由 verify 卡承载」，载体正是这张死卡——表行与正文两处已改注为「工具卡 RESULT 全文」；移除空转证据页这件事本身不受影响。
> ④ 单测基线 **343 → 347**（core 179 + 集成 6 + **view 156 → 160** + doctest 2；+4 全在视图：1 手写降级路由 + 3 派发）。派发 **J54** 一卡，**一轮通过**。五条门禁全绿（fmt / clippy / 300 行 / panic 点 0）。**未 commit**（HEAD 仍 `7b7b7ee`，快照 `target/snap/w22/`）。
> **W23 已执行（2026-12-05）：#139 内核侧授权僵尸卡片修复（`Broker` 权限通知广播总线），#139 转「已修复」**，累计已修复 **95** 项、剩余 **7** 项。**D1 已由用户于 2026-12-05 确认全面解除**（见计划文档 §1），本波是第一波按「把功能做完」的目标动内核的改动——但仍**零 schema 迁移、零新 RPC 方法名、零新 JSON 字段、零新依赖**（`tokio::sync::broadcast` 是既有依赖）。
> ① **真实缺口与登记不符**：本条原文写「内核未推 `permission/resolved`」，复核后发现该通知**早已实现**（`permission/ask.rs` 超时/取消路径在发、视图 `ui/app/init_task.rs` 已在消费）。真正缺的是两件事：`Broker::reply` 裁定后**不广播**（其它窗口的卡片因此永久停在「等待确认」）、`Broker` **不持任何发送端**（启动过期路径根本没有推帧通道）。
> ② **多播形状照抄编排 outbox，不自创第二套**：`Broker.out: broadcast::Sender<String>`（`permission/types.rs`）+ `Broker::subscribe()`（`permission/notify.rs`），`endpoint/ws.rs` 每条连接 `app.broker.subscribe()` 加一条 select 分支，与既有的 `app.orch.subscribe()` **同形**（未握手不发、`Lagged` → continue）。唯一差别是容量 **64** 而非 512——权限终态是极低频事件。
> ③ **广播范围＝全部已连窗口，含发起 `reply` 的那条**：它本地已按 RPC 应答移除卡片，重复移除幂等无害，换来「任何窗口裁定、所有窗口同帧收敛」。**明确不做**：启动过期补推（它早于 bind，无连接可推；且首个 `permission/requests` 永不返回脏 pending，视图先清后写自然收敛）、`Broker` 环形缓冲回放（YAGNI）。
> ④ **`reason` 由二值扩到三值**：协议原只定义 `timeout | cancelled`，`reply` 路径新增 **`resolved`**；`03-protocol-api.md` 通知表与 `06-permission-security.md` 读图要点同步（后者原文就写着「所有路径都推」，本波让它**真的成立**）。视图不看 `reason`，行为不变，但语义必须真。
> ⑤ **#50② 顺带落地**：`cancelled` 从「已拒绝」拆出独立档位「已取消」，并把整张档位表从渲染函数里抽成纯函数 `ui/app/message_card_simple.rs::approval_status_label`（渲染路径依赖 gpui 上下文，测不了）。**#50① 倒计时仍延后**——D4 未随 D1 一起解除，schema 里仍无 deadline 字段。
> ⑥ **同域违规一并补齐**（AGENTS.md §3）：`ask.rs` 两处 `let _ = out_tx.send(...)` 补上「为何静默」注释、待审批项落库失败由 `log::warn!` 改 `ignore_with_log`。
> ⑦ 单测基线 **347 → 356**（core **179 → 183** + 集成 **6 → 8** + view **160 → 163** + doctest 2）。派发 **J55 / J56 / J57** 三卡：J55、J57 一轮通过；**J56 首跑失败**——A 连接自己也在广播范围内，测试先读到通知帧、`ack["id"]` 取出 `Null`，按「应答帧与通知帧到达顺序不保证」改写后二轮通过（**教训 107**）。另修两处 clippy：`map_or(false, …)` → `is_some_and`、`for _ in 0..50` 显式计数 → `for req_id in 10..60`。五条门禁全绿（fmt / clippy / 300 行 / 生产 panic 点 0）。**未 commit**（HEAD 仍 `7b7b7ee`，快照 `target/snap/w23/`）。
> **W24 已执行（2026-12-05）：会话未读 #130 全链路落地——schema **v22** 阅读游标 + 新 RPC `session/mark_read` + `session/list` 出参 `unread_count` + 会话列徽标**，累计已修复 **96** 项、剩余 **6** 项。D1 全面解除（§1）后第二波内核改动，也是继 v20 / v21 之后**第三次带 schema 迁移**的波次；仍**零新增依赖、零改动既有 RPC 方法名与 JSON 字段**（`session/mark_read` 是纯新增）。
> ① **原判「视图侧不可达」是 D1 冻结期的结论**（W8 当时内核 `unread|read_at|last_read|seen|ack` 全仓零命中，且不许动内核），不是设计上的不可能。解除后按原方案补齐三件套：**列**（`sessions.last_read_at`）、**回执字段**（`session/list.unread_count`）、**上报口**（`session/mark_read`）。**不接受用 `message_count` 冒充未读数**这条原判据继续成立——本波也没走那条路。
> ② **口径全部在内核**：未读 = `role != 'user' AND created_at > last_read_at`。取**严格大于**是刻意取舍——同一秒落库的回复算已读，宁可少一个红点，也不要在用户刚打开的会话上凭空多一个。视图只渲染 `unread_count`，**不自己数**。
> ③ **迁移必须回填游标**：v22 建列后立刻 `UPDATE sessions SET last_read_at = updated_at WHERE last_read_at IS NULL`。`NULL` 语义是「从未打开过 → 全算未读」，不回填的话**老库一升级，每条历史消息都成未读**，会话列瞬间全是红点。`mark_session_read` **只写游标、不碰 `updated_at`**——否则每点一次会话都把它顶到列表最前（列表按 `updated_at DESC` 排序）。
> ④ **视图侧徽标是纯函数** `ui/session_unread.rs::unread_badge(unread, active)`：选中会话与 `<= 0` 一律 `None`、超过 99 收敛成「99+ 未读」（渲染路径依赖 gpui 上下文，测不了，故抽出来——同 W23 的 `approval_status_label`）。上报两处：`select_session`（打开即已读，徽标本地先归零、不等下一轮列表刷新）与本轮结束（**仅当该会话仍是当前选中**才补标，切走的会话保留未读）。上报失败按次要失败 `ignore_with_log` 降级——它只让徽标偏多，不该打断会话切换；缓存已是 0 时**不发空 RPC**。多端一致性靠 `domain_area_for_method("session/mark_read") = "sessions"` 走既有领域事件刷新。
> ⑤ **有意不做并登记**：徽标不附带点击跳转、「全部标记已读」按钮、未读与系统通知联动——属 D4 增强类，**D4 未随 D1 解除**；`#50①` 倒计时同样继续延后。游标是**设备本地**事实（内核单用户、无多端游标合并），多窗口看到的是同一个内核游标，不做端间差分。
> ⑥ 单测基线 **356 → 367**（core **183 → 187** + 集成 8 + view **163 → 170** + doctest 2；+4 内核 / +7 视图）。派发 **J58 / J59** 两卡：J58 **一轮通过**；**J59 首跑失败**——卡面把 `parse_sessions` 的签名写成 `&[Value]`（实为 `&Value`，入参是整个应答对象），`must_contain` 又硬性要求 `parse_sessions(&[`，模型忠实照写出 5 个 `E0308`（**教训 111**）；修卡面后二轮通过。五条门禁全绿（fmt / clippy / 300 行 / 生产 panic 点 0）。**未 commit**（HEAD 仍 `7b7b7ee`，快照 `target/snap/w24/`）。
> **W25 已执行（2026-12-05）：文档区侧栏与命令面板直达收尾 5 项（#91 / #92 / #96 / #99 改代码；#85 核实改判）**，累计已修复 **101** 项、剩余 **1** 项（只剩 `#50①` 倒计时，按 **D4** 延后——D1 全面解除**没有**顺带解除 D4）。**零新增 RPC、零新增 JSON 字段、零新增依赖，内核 `apiarist-core` 零改动**；单测基线 **367 → 376**（view **170 → 179**）。
> ① **#91 的「侧栏没有数据源」是清单口径错误**：原判把原型的 `dv-side` 读成了「文件列表」，而它要的是**这份文档的元信息六张卡**（标签 / 修改信息 / 来源会话 / 变动分析 / 什么时候可以删除 / 引用信号）。字段其实**全部现成**——前三张来自 `asset/list` 的资产行，后三张来自 `asset/get` 的 `detail`（`events` / `delete_condition` / `refs` / `restorable`），一行内核都不用动。落地 `ui/app/doc_side/`（`mod.rs` 常量与装配 / `fields.rs` 取值口径 / `cards.rs` 六张卡 / `pane.rs` tab 状态与渲染 / `tests.rs`），tab 状态从 `ApiaristView` 两个散字段收进 `ui/types/doc.rs::DocPaneState`（与会话 tab 分开、不持久化，顺带把 `apiarist_view.rs` 从 299 行上限里腾出 2 行）。
> ② **侧栏的取数纪律**：缺字段一律「—」，**`0` 不算缺失**（`ref_count: 0`、`size: 0` 都得照写）；详情还在路上写「详情未加载」——它和「内核说没有」是两件事；`detail.events == []` 写「无记录」、`refs == []` 写「无引用」；资产行都不在时**整块不画**并给一句实话。`asset/get` 详情异步回填**按 assetId 比对**，用户已切走就丢弃，免得把上一份的来源挂到这一份上。
> ③ **#99 的「Spec 直达本期不做」被推翻**：原判卡在「内核 `capability/list` 的 kind 只有 `plugin`/`skill`」，但 Spec 的事实源本来就不在能力中心，而在**知识页的 Spec 页签**（`kn_tab == "spec"` + RPC `knowledge/spec/list`）——直达不必动内核。新增 `PaletteAction::OpenSpecContext`，分派时 `set_view(Knowledge)` 后**仅当** `kn_tab != "spec"` 才 `select_kn_tab("spec")`（同页签早退、`set_view` 只在真换页时刷新，两处都不重复拉列表）。
> ④ **#96 / #85 命名与形态**：命令面板条目与一级页标题统一成**「治理设置」**（原型 5128 / 5219 的标题就是它）。#85 改判为已修复：五项阈值全部由内核 `settings/get` 的 `schema` 驱动 + 每项「默认」+ 页头「恢复默认」，与内核逐项对齐；两处**有意差异已在清单行内登记并请用户否决**——形态是一级页而非模态弹窗、数值项是 −/+ 步进器而非滑块（`gpui-kit 0.9.0` **不导出 Slider**）。#92 唯一的残留「主题类条目」登记为**本期不做**（本仓无主题设施，颜色以 `rgb(常量)` 散布上百文件）；条目数 **21 → 22**。
> ⑤ 单测基线 **367 → 376**（view 170 → 179；+6 侧栏 / +3 面板）。派发 **J60 / J61** 两卡：J60 **一轮通过**；**J61 首跑 BLOCKED**——卡面断言 `filter_items("spec")` 命中 1 条，实际面板里有「打开 Spec 实施上下文」与「绑定 Spec 实施上下文」**两条**都含 `spec`，模型没有为了让断言变绿而篡改期望、直接 BLOCKED 报告（**教训 114**：写过滤类断言前先把全表同前缀条目数出来；模型拒绝写假断言是对的，错在卡面）。把契约改成「`spec` 命中恰好 2 条 + `打开 spec` 恰好 1 条」后二轮通过。两个新文件都超 300 行，按职责拆目录模块（`doc_side.rs` 533 → `doc_side/{mod,fields,cards,pane,tests}.rs`、`palette.rs` 323 → `palette/{mod,tests}.rs`），拆完做逐行比对确认**纯搬移**。五条门禁全绿（fmt / clippy / 300 行 / 生产 panic 点 0）。**未 commit**（HEAD 仍 `7b7b7ee`，快照 `target/snap/w25{,b,c}/`）。
> **W26 已执行（2026-12-05）：`#50①` approval 倒计时落地——102 项全部收口，剩余 0 项**。用户裁定 **D4 于 2026-12-05 解除**（此前 W23 / W24 / W25 三度登记「D1 解除不顺带解除 D4」，D4 是清单里唯一还压着的展示增强闸门）。单测基线 **376 → 385**（core **187 → 190** + view **179 → 185**）；**零新增 schema 列、零新增 RPC、零新增 JSON 顶层字段、零新增依赖**（`expiresAt` 只进 approval 卡的 payload JSON）。

> **W27 已执行（2026-12-05）：对标引出的两处收口——超时不再冒充拒绝 + 治理设置数值项可键入**。清单 102 项已收口，本波不动主表，只落地外部对标暴露的两处修正。① **超时 ≠ 拒绝**：`AskResult` 增 `Timeout` 变体、`tools/auth.rs` 增 `DenyReason::{Refused, TimedOut}`，超时回执不再谎称「用户拒绝了此操作」；并核实**超时后同一 scope 可以重新开单**（内核不因超时留任何抑制），加单测把这条语义焊住。② 治理设置数值项按 Pega stepper 口径补「**可键入输入框 + 档位预设**」（`ui/app/settings_numeric.rs`：非法输入回退当前值、越界夹到边界、内核回包后按权威值对齐），**滑杆仍不做**、零新增依赖（#85 ② 已回写）。旁支：`ApiaristView` 设置页六个散字段收进 `settings::SettingsPanel`、`state/test_permissions.rs` 拆出 `test_permission_requests.rs`。基线 **385 → 393**（core **190 → 193** + view **185 → 190**）。对标依据见 `docs/research/agent-ux-benchmarks.md`，复盘见 plan §34。**新挂账 1 项：#140 跨会话待批收件箱**（依赖 token 层，本期不做）。
> ① **秒数只有一份，长在内核**：`permission/ask.rs` 把原先散在 `tokio::time::sleep` 里的 300 秒抽成 `pub(crate) const APPROVAL_TIMEOUT_SECS: u64 = 300`，落卡时顺手算出 `expiresAt = now_ms + 300_000` 写进卡片 payload。**视图不复制这个秒数、不回算截止时刻**——两端口径没法分叉。
> ② **`schema 不含 deadline 列` 的原判决继续有效**（外部先例四家亦无一家把倒计时写进持久 schema），但原委只在「不建列」这一层：倒计时是**渲染期派生信息**，跟着卡片 payload 走即可，值得持久化的是「截止时刻」而不是「还剩几秒」。终态改写 `set_approval_card_status` 是 `json(?) || json '{"status":?}'` 的**深合并**，实测只换 `status`、`expiresAt` 原样保留（这条由 J63 的 `record_card_keeps_expiry_across_terminal_rewrite` 锁死）。
> ③ **到点不自行判超时**：`left <= 0` 时视图只说**「即将按超时处理」**——内核的超时收尾与广播之间总有毫秒到秒级的间隙，说「还剩 0 秒」会把还没发生的事说成既成事实。真正的终态一律由内核广播 `permission/resolved{reason,status}` 驱动；`status` 字段是**这轮新增**的，视图从此不必从 `reason` 猜档位（`reason=resolved` 且无 `status` 时 `resolved_card_status` **故意返回 None**，不猜）。顺带修掉一个真缺陷：`init_task.rs` 的 `permission/resolved` 原先只清权限面板、**不改会话流里的卡**，多开窗口就会留下一张点了没反应的「等待确认」死按钮。
> ④ **老数据宁缺不假**：W20 之前落的 approval 卡没有 `expiresAt` → 整行不画，**不拿本地时钟编一个内核没承诺过的截止点**。`has_live_countdown` 同时是秒级 tick 的唯一开关：没有「pending 且未到点」的卡就不拉起定时器，链自感知收摊（`approval_tick_seq` 代号 0），不留常驻重绘。
> ⑤ 派发 **J62 / J63 / J64** 三卡，**前两张首跑都失败，且都是卡面缺陷而非模型缺陷**：J62 的 `blocks_hint` 只写了「`json!(now + 30_000)` → `还剩 30 秒`」**没写调用形状**，模型把**截止时刻数字本身**当 payload 传（`countdown_text(Some(&json!(..)), now)`），四个期望空串的用例「恰好通过」掩盖了错误——骨架内置 `fn text(status, expires_at, now)` 把形状锁死后二轮通过（**教训 117**）。J63 卡面写死「8 个键按未排序顺序的数组」，二轮改成「字典序字面量」后**仍**在 `--workspace` 红：`cargo tree` 证实 `serde_json` 的 `preserve_order` 是被**依赖图 feature 统一**打开的（本仓 Cargo.toml 没写它），`Map` 底层是 IndexMap → `keys()` 是插入序，而 `-p apiarist-core` 单独跑时它退化回 BTreeMap → 字典序，**同一条断言在两种构建集下翻转**（**教训 118**：`serde_json` 的键序不是可依赖的契约，键集断言必须先排序再比；跑卡脚本自带的 `-p <crate>` 测试会掩盖这类构建集相关失败，门禁必须跑 `--workspace`）。第三张 **J64** 专修该断言，一轮通过。`ui/apiarist_view.rs` 只剩 3 行余量，新字段压成「文档注释 + 字段」2 行过门禁。五条门禁全绿（fmt / clippy / 300 行 / 生产 panic 点 0）。**未 commit**（HEAD 仍 `7b7b7ee`，快照 `target/snap/w26/`）。

## 核实记录（2026-12-04，对当前工作区代码逐项复核）

- 复核范围：`crates/apiarist-view/src/**` 与 `crates/apiarist-core/src/**` 当前工作区（含未提交改动）。
- 结论：98 项中 **9 项「已修复」标记需降级为「部分」**（#45 / #46 / #47 / #51 / #52 / #53 / #55 / #59 / #126，
  渲染骨架已写但数据链路未接通），**3 项断言已过期需更正**（#20 / #110 / #118，其中 #118 改为已修复），
  另 **新增 4 项**清单未收录的问题（#136–#139，其中 #139 为 §16.6 运行态复现的僵尸卡片）。
- 判定标签现状（核实后，102 项）：部分 53 / 缺失 32 / 不一致 2 / 已修复 15 —— 头部「部分 47 / 不一致 7 / 缺失 44」
  是修复前 98 项的分布，已被修复标注与本轮降级覆盖，不再成立。
- 优先级标签现状（核实后，102 项）：`P0` 3 / `P1` 11 / `P2` 68 / `P0/P1/P2` 20 —— 20 项修复时改用了复合标签，
  头部「P0 3 / P1 24 / P2 71」已无法从正文标签还原。
- **W16 已执行（2026-12-05）**：多会话流式与授权残留收尾 2 项（**#124 改代码**转已修复、**#139 视图侧再补一层**），**零新增 RPC、零新增 JSON 字段、零新增依赖，内核 `apiarist-core` 零改动**；单测基线 **305 → 311**（view 134 → 140）。**本波是剩余清单的收尾波**：逐条复核后，除这两项外其余 15 项均已在 W8–W15 登记为视图侧不可达（内核无生产者 / 缺数据源）或本期不做（#42 需 `TextareaState` 结构性改造、#85 / #96 设置页形态），无纯视图可做项。
  **派发 / 手写分界**：派发 **J47 一卡**（`scripts/cards/j47.json`，只允许改新建的 `ui/app/bg_stream.rs`）——**首轮失败**：卡内单测期望自相矛盾（我让模型 `push_reasoning("想") + push_reasoning("考")` 却断言 `== "思考"`），模型忠实照写、`assertion failed` 被 runner 回滚；**这是卡面缺陷不是模型缺陷**（教训 75）。把增量改成 `"思" / "考"` 后**二轮通过**，产出 `StreamAccum`（`text` / `reasoning` + `push_text` / `push_reasoning` / `is_empty`）与 `stash_stream` / `restore_stream` 两个自由函数 + 6 单测，一次到位没有写进 `impl` 块（教训 46 的旧坑本轮未复发）。接线全部编排者手写：`ApiaristView::bg_streams` 字段、`session/update` 事件分流、`Disconnected` 清 map、`select_session` 收/回填、`session/prompt` 回执按会话归属、`session/close` 清条目、行业页建会话前的收档。**唯一手写补丁**：把 `stash_stream` 里的 `text.is_empty() && reasoning.is_empty()` 改为调用 `acc.is_empty()`——原样留着会让 `is_empty` 只有测试在调、`clippy -D warnings` 报 `dead_code`（教训 76）。
  **#124 多会话流式累积**：原现状是非当前会话的 `session/update` 直接 `return`（`init_task.rs`），`select_session` 又把 `streaming` 清成 `None`，切回来生成中的预览就没了。现按 sessionId 三分：**缺 id** 的旧事件仍按当前会话（兼容不变）；**当前会话** 走原逻辑（`scroll_to_bottom` + `note_gen_progress`）；**非当前会话** 只 `bg_streams.entry(sid).or_default().push_*()`，不动当前界面的滚动位置与状态栏。切走前 `stash_active_stream()` 必须排在改写 `selected` 之前（收的是「此刻选中」的会话），切入后 `restore_stream` 回填两个字段——`render_sessions_stream`（`session_render.rs:76`）只认 `self.streaming`，回填即恢复气泡，无需渲染侧改动。回执侧：后台轮次取走缓冲后**不 push 到 `self.messages`**（正文内核已落库，切回时 `load_messages` 取到，重复 push 会出现两条 assistant），状态栏另起「后台会话本轮结束（…）/ 后台会话出错：…」，不冒充当前会话的「已停止 / 本轮结束」。`/new` 命令分支不收档也不受影响（回执开头已 `take()` 走 `streaming`）。**有意不做**：后台会话的 `session/tool` 卡不实时渲染——`on_tool_update` 维持忽略非当前会话，切回由内核重载，避免为工具卡再造一套后台缓冲（清单已登记口径）。
  **#139 视图侧再补一层**：`reply_permission` 的 `Err` 分支原先只写 status，卡片永久残留。内核事实（只读核实）：reply 对不在 pending 的 rid 返回「权限请求不存在或已结束」（`permission/ask.rs:151-156`），而 `Broker::with_store` 过期时只写审计不推 `permission/resolved`（`permission/grants.rs:37-64`）。**不按中文错误文案匹配**（内核改一个字就失效），改为新增 `refresh_pending_permissions(cx)`：调既有 `permission/requests` `{"state":"pending"}` → `PermissionItem::from_params` → `rebuild_permissions`（先 clear 再 upsert），内核不再返回的 rid 自然消失。命名避重：`settings.rs` 里既有的 `refresh_permissions` 刷的是**授权档位** `permission_grants`（`permission/list`），与本波的 pending 卡片是两回事，故新方法叫 `refresh_pending_permissions`（教训 77）。**内核侧残留不变**：未重连且用户不点回复时，过期卡片仍会短暂存在——需内核推 `resolved`，属 D1 本期不做，#139 维持「部分」。
- **W15 已执行（2026-12-05）**：新建会话与设置收尾 4 项（#78 / #121 改代码，#125 / #127 核实更正），**零新增 RPC、零新增 JSON 字段、零新增依赖，内核 `apiarist-core` 零改动**；单测基线 **301 → 305**（view 130 → 134）。
  **派发 / 手写分界**：派发 **J46 一卡**（`scripts/cards/j46.json`，只允许改新建的 `ui/app/settings_defaults.rs`）——模型**一次通过**，产出 `settings_default_patch(schema)` + 4 单测（int/bool 字符串默认值还原，未知类型/缺字段/解析失败一律跳过）。其余为编排者手写：跨文件接线（`OverlayState` 两个新字段、`create_session_with_industry` 加 `providerRef`、`new_session_industry_groups` 改按项目取行业）与 GPUI 弹窗 DSL 不派发。
  **#78 新建会话弹窗**：`render_new_session` 从 `overlay_render.rs` 搬到新文件 `ui/app/new_session_modal.rs`（234 行，原文件 258 → 176）。项目改为**胶囊选择**，只列当前行业下的项目实例（当前/已选项目始终保留）；行业包行显示「项目 → 行业包」；新增装配预览说明；模型改为**模型服务（端点）选择**，标签是 `端点名 · 首个模型`，提交时传 `providerRef`。**有意差异**：内核 `session/new` 只接受端点并取该端点首个模型（`session.rs:26-41`），不能像原型那样逐模型挑；目录保持单输入（留空＝自动分配）代替两张 radio 卡；预检沿用 `session/checks` 通知在建会话后写状态栏（`init_task.rs:83-92`），不是提交前弹窗。
  **#121 恢复默认**：核实内核 `settings.rs::specs()` 恰好五项且 `schema[].default` 原样下发（字符串），「无五键」是清单口径过期；新增 `settings_default_patch`（J46）+ 设置页「恢复默认」按钮，`update_setting` 与恢复默认共用 `apply_settings_patch`（失败仍不改本地镜像）。
  **#125 / #127 核实更正**：#125 的 `active_project` 与原型 `S.project` 等价（会话由内核按 `projectId` 过滤），原型 `projByIndustry` 只服务行业页、不在本清单；#127 的授权已裁定文案已在 `message_card_simple.rs:216-221` 完整实现，改动侧 `change_dirs.state` 三态覆盖并细于原型 `confirmed` 布尔。两项均未改代码。
- **W14 已执行（2026-12-05）**：弹窗与头部收尾 5 项（#24 / #79 / #84 / #90 改代码，#128 核实更正），**零新增 RPC、零新增 JSON 字段、零新增依赖，内核 `apiarist-core` 零改动**；单测基线 **297 → 301**（view 126 → 130）。
  **派发 / 手写分界**：派发 **J45 一卡**（`scripts/cards/j45.json`，只允许改 `ui/app/changes_preview.rs`）——模型产出「按目录聚合 `group_changes_by_dir` + 目录裁定状态 `dir_review_state` + 4 单测」。**首轮失败**：测试模块只 `use super::{…}`，漏了 `Value` 类型导入，`cargo test` 报 `E0425` 并回滚；卡面补「测试模块用 `use super::*`」后**二轮通过**。随后编排者给该文件补弹窗渲染的 `use crate::ui::*;`，测试模块的 `use super::*` 会把 gpui 的 `test` 宏带进来、`#[test]` 递归展开，测试改为精确导入 `use super::{dir_review_state, group_changes_by_dir, Value};`。为守 <300 行再把这两个纯函数原样搬到新文件 `ui/app/changes_group.rs`（85 行），`changes_preview.rs` 只留弹窗渲染（213 行）；`changes_logs.rs` 的目录分组改为复用同一对函数，删掉本地 `HashMap` 分组。
  **#84 改动预览弹窗**：`ModalKind::ChangesPreview` + `OverlayState::preview_dir`；入口是改动页每个目录头的「预览」按钮；弹窗内文件行点击复用 `select_change`（`changeset/get`）与 `render_changes_diff`，底部「稍后 / 驳回 / 确认本目录」走既有 `changeset/review`，确认后留在弹窗内看状态翻转。**只展示同目录的 diff**，避免切目录后串台。**有意差异**：原型在弹窗里一次列出每个文件的完整 diff；本仓按需取单文件（`changeset/list` 不回 `before_text/after_text`，一次 N 个 `changeset/get` 不划算），交互上是「点文件看 diff」。
  **#24 Spec pill**：点击改 `open_spec_picker_modal(cx)`（就地绑定/改绑），高亮改用 `overlay.spec_bound`；删除页头下方重复的 spec 文本行（原型只有 pill）。**解绑不做**：内核无 unlink（W7 已登记）。
  **#79 改绑弹窗**：补「新目录（绝对路径）」标签、常驻校验规则说明（原型 `5122` 的 `.err` 常显）与「确认改绑」按钮文案；校验逻辑未动。
  **#90 停机全屏**：补两行说明（父子绑定 / 数据已落库可无损续接）与重启中态（`overlay.kernel_restarting`，Ready / Reconnected 复位，防重复拉起）；`ensure_kernel` 同步阻塞，不放旋转动画。
  **#128 核实更正**：`overlay.spec_bound` 自 W7 起就是会话级绑定 id（`chain/session_progress.specId`），原判「无会话级绑定状态」已过期，未新增代码；本波只把页头 pill 的判据并到同一字段。
- **W13 已执行（2026-12-05）**：命令面板 / 斜杠菜单 / 装配页收尾 6 项（#122 / #101 / #21 / #129 改代码，#2 / #14 核实更正），**零新增 RPC、零新增 JSON 字段、零新增依赖，内核 `apiarist-core` 零改动**；单测基线 **285 → 297**（view 114 → 126）。
  **派发 / 手写分界**：派发 **J42 / J43 / J44 三卡**（`scripts/cards/j42.json`、`j43.json`、`j44.json`），`files_allow` 互不相交。**J44（新文件 `ui/industry_rev.rs` 的 `pack_rev_badge` + 4 单测）一次通过**；**J43（`doc_lines.rs` 的 `doc_line_rows`）只回半张**——函数落盘、4 个单测漏写，runner 的 `must_contain` 只打 WARNING、`exit 6` 也不触发回滚，半成品被放行，单测由编排者补；**J42（`slash_matches`）两轮同因失败**——模型把自由函数写进 `impl ApiaristView` 块内成了关联函数，测试裸调用报 `E0425`，按「两轮即停」改**编排者手写**（测试显式 `use super::slash_matches;`）。
  为守 300 行门禁把正文行切分拆到**新文件** `ui/app/doc_lines.rs`（`doc_view_state.rs` 309 → <300）；`apiarist_view.rs` 的新字段写成行尾注释以维持 299 行；`session_render.rs` 巨行内 6 个 `header_pill` 闭包按新签名 `impl Fn(&mut Self, &mut Window, &mut Context<Self>)` 穿 `window`。逐项取证、有意差异与教训 61+ 见计划文档 §20。
- **W12 已执行（2026-12-04）**：授权档位收尾 5 项（#36 / #37 改代码，#31 / #89 / #103 核实更正），**零新增 RPC、零新增 JSON 字段、零新增依赖**；单测基线 **281 → 285**（view 110 → 114）。
  **派发 / 手写分界**：派发 **J41 一卡**（`scripts/cards/j41.json`，日志 `target/J41.log`，只允许改 `ui/constants.rs`）——模型产出「授权档位表 `AUTH_MODES` + `auth_mode_hint()` + `AUTH_MODE_BOUNDARY` + 4 个单测」；**三档说明文案由编排者逐字给定**（依据 `tools/fs/gate.rs:35,61-66`、`tools/auth.rs:30-34`、ADR 0006 U4），并在卡面明写「一个字都不要改」，防止模型把档位语义润色成原型那句名实不符的「AI 判断」（原型 3217 档位表）；卡面还要求单测断言文案里**不含**「AI」「判断」二词，把这条口径钉进测试。编排者手写 ①从 `render_sessions_header` 巨行删掉三档 ②在 composer chips 行 `cfg-security` pill 之后插入「授权」标签 + 三档 ③给两个新常量补 `///` 文档注释。**首轮 `cargo check` 报 4 个 `E0308`**（`for (mode, label, hint) in AUTH_MODES` 解构出来的字段已是 `&str`，模型写的调用方 `*label` / `*hint` 多解引用一层）——门禁当场抓住，编排者修掉；J41 后新增的 `auth_mode_hint` 一度 `dead_code`，说明「查表函数」缺真消费者，最终把「当前档位」并入「授权」标签的 tooltip（未知档位只有从 `self.auth_mode` 才可能出现，那里正是查表函数的用武之地），既消除警告又让 #37 的说明入口真正成立。
  **#36 授权三档归位**：三档原本挂在**头部**（`render_sessions_header` 巨行内的 `auth-buttons`），而原型 2084–2085 的 `.comp-top` 顺序是「安全边界 pill → `seplabel 授权` → 三档」，即三档属于 **composer**。本波把整段搬到 composer chips 行的 #35 pill 之后，档位值/短名/说明改取 `AUTH_MODES`（与内核 `sessions.auth_mode` 的 `CHECK (confirm|memory|auto)` 同源，视图不再硬编码档位）。**点击行为一字未改**：仍是 `set_auth_mode(m, cx)` → RPC `session/auth_mode`；`debug_selector` 仍是 `auth-mode-{mode}`，既有手测路径不变。
  **#37 授权说明入口**：每档 `Button::ghost().tooltip(hint)`；「授权」标签 tooltip = `AUTH_MODE_BOUNDARY` + `当前档位：{auth_mode_hint(&self.auth_mode)}`。档位说明按内核实装写：确认＝**连目录内读写也逐次问**；记忆（默认）＝目录内免确认，目录外 / 脚本 / 环境变量首次授权后按路径前缀与类别在**本会话内**免问、内核重启即失效；自动＝目录内直接放行并记审计（`permission.auto_allowed`），目录外仍逐次授权**且不查记忆**（`authorize()` 仅在 `mode == "memory"` 时查 `permissions` 表）。未知档位回落 `AUTH_MODE_UNKNOWN_HINT`，界面不把未知伪装成已知。**有意差异**：本仓 `div` 无公开 `tooltip()`（同 W11 #35），故标签与三档都是 ghost Button，代价是多 4 个可聚焦控件。
  **#103 推翻上一波判定（重要）**：上一波记「内核无 `kind`、视图侧不可达」**是错的**——`capability/types.rs:44` 有 `pub kind: String`，装配层填 `cap.kind`（Skill）/ `"plugin"`（插件命令），`capability/contributions` 原样下发；`ui/app/palette.rs::palette_items()` 早已据此写 `Skill · {capability_id}` / `插件 · {capability_id}`，内置条目固定「内置」，来源列在 `overlay_render.rs:57` 渲染。三档来源齐备，**未改代码**。教训：判「数据源缺失」前必须顺着 RPC 回执查到**结构体字段**，只看 manifest 解析函数会漏掉装配层补的字段。
- **W11 已执行（2026-12-04）**：消息卡与上下文收尾 5 项（#12 / #25 / #35 / #44 / #47），**零新增 RPC、零新增 JSON 字段、零新增依赖**；单测基线 **273 → 281**（view 102 → 110）。
  **派发 / 手写分界**：派发 **J38 / J39 / J40 三卡**（`scripts/cards/j38.json`、`j39.json`、`j40.json`，日志 `target/J38.log`、`J39.log`、`J40.log`），三卡 `files_allow` 分别是 `message_cards.rs` / `context_tool_status.rs` / `message_card_widgets.rs`+`message_card_simple.rs`，**互不同文件**可并行；编排者手写 ①#25 的纯函数层**新文件** `ui/ctx_meter.rs`（新文件必须由编排者创建，J39 只做委托接线——W10 教训沿用）②#35 安全边界 pill ③#12 的「状态 → 持久化 → 渲染门」全链路（跨 `types/session.rs`、`view_state/{types,store,tests}.rs`、`doc_view_state.rs`、`session_lifecycle.rs`、`session_render.rs` 七处，跨文件接线不适合机械派发）。
  **#25 上下文用量条**：新建 `ui/ctx_meter.rs`——`ctx_est_tokens(chars)=chars/4`、`ctx_pct(est,max)`（四舍五入 + clamp 0..=100；`max` 为 `None`/`0` 返回 `None`）、`ctx_usage_text()` 文案**强制自带「估算」字样**（内核不提供本轮真实 token 数，估算值不能冒充精确值）、`ctx_meter_label()` 文本 + 64×6px 条。**有意差异**：`maxTokens` 未知时**只出文本不画条**——画一根没有分母的假进度条会让人误判余量；配色只用两档（≥90 走 `WARN`、否则 `ACCENT`），`ui/constants.rs` 没有独立橙色档，**不为这一个条新增颜色常量**。`context_tool_status.rs` 的 `context_usage_text()` 改为委托纯函数，新增 `context_usage_pct()`。
  **#47 pretty JSON**：`pretty()` 的 `Value::String` 分支委托新函数 `pretty_json_text()`，只对 object / array 缩进、标量与非 JSON 原样（见正文 #47）。
  **#44 assistant 头像**：`message_card_widgets::assistant_avatar()`，只给 assistant 画（原型 2893 同样只给 assistant）。**有意差异**：内核无头像字段，这是固定配色占位、不是用户画像。
  **#35 安全边界 pill**：composer 在 `tools_chip` 后加 `Button::new("cfg-security").ghost().tooltip(ADR 0006 原文)`；折叠判据用 `dir_tail(self.working_dir.trim()).is_empty()` → 「未绑工作目录」/「目录内免确认」。**有意差异**：原型是带 `title` 的 `div`，本仓 `div` 无公开 `tooltip()`，故用 `Button::ghost().tooltip()`——tooltip 语义（悬停看边界说明）不变，代价是多一个可聚焦控件。**ADR 0006 文案已对 `docs/decisions/0006-*.md` 核实**，不是照抄原型。
  **#12 会话列收起**：`OverlayState::sess_col_collapsed`（反向存储，默认「显示」）+ `ViewState::session_list_collapsed` + `view_state` encode/parse（键 `sessionListCollapsed`）+ 快照/恢复接线 + `toggle_session_column()`。**有意差异**：原型 hamburger 在头部（2870），而本仓头部**只在选中会话时渲染**——照搬会造成「隐藏会话列后若无选中会话就再也点不回来」，故**折叠入口留在头部 pill、恢复入口做成常驻 34px 窄条**（`session_column_reopen_bar()`）。round-trip 用例特意取非默认值 `true`，否则测不到键。
  **#92 口径更正**：清单写「命令面板缺新建会话条目」不成立——`palette.rs::default_items()` 早有 `PaletteItem::new("新建会话", "Ctrl+N", OpenNewSession)`；「切换主题」本仓无主题切换设施。属清单口径过期，**未改代码**，与 #97 / #107 同类。
- **W10 已执行（2026-12-04）**：命令面板与头部收尾 6 项（#19 / #27 / #38 / #97 / #99 / #100 + 面板限高），**零新增 RPC、零新增 JSON 字段、零新增依赖**；单测基线 **269 → 273**（+3 palette、+1 pill）。派发 **J36 / J37 两卡**（`scripts/cards/j36.json`、`j37.json`），其余 4 处编排者手写，分界理由见计划文档 §17.2。
  **#19 头部状态点同源**：`session_render.rs` 头部那行 `#[rustfmt::skip]` 长句里的 `dot_color(status_color(&status, self.selected_running()))` 改为 `dot_color(phase_for_session(&sid, &self.run_sessions, &self.permissions).color())`——与会话列分组 / rail 徽标 / 筛选同一函数（`session_phase.rs`），r3 §13「头部状态点不再各算各的」自此**与代码相符**。
  **#126 随之升已修复**：其降级理由正是「头部状态点（#19）与 rail 徽标（#137）仍只看当前会话」，两处 P0 残留现已全部清掉（#137 由 W1 修复）。
  **#27「改动已确认」pill**：抽 `changes.rs::changes_pill_text(pending)` 纯函数（0 → 「改动已确认」走 OK 绿，>0 → 「未确认改动 N」走 WARN），`pending_changes_text` 委托它，头部 pill 配色同步；+1 单测。
  **#99 Skills 直达（部分）**：新增 `PaletteAction::OpenCap(&'static str)` + 条目「打开 Skills」（关键词 `skills skill 能力中心 按需加载`），分派时**区分「已在能力中心 / 不在」**——已在则只 `set_cap_filter`，不在才 `set_view`（`doc_view_state.rs:127` 的 `set_view` 只在视图变化时刷新，否则连发两次 `capability/list`）。**Spec 直达本期不做**：内核 `capability/list` 的 kind 只接受 `plugin` / `skill`（`state/capabilities.rs:25,83`），`ApiaristView::cap_filter` 也只有 `all/plugin/skill` 三档，加 spec 档属内核改动（D1 本期不补）。
  **#100 会话跳转**：`PaletteAction::OpenSession(String)` + `PaletteItem::session(...)` 构造器（来源列取目录末段，空则退回「会话」），`palette_items()` 按当前会话列表动态追加条目；分派 = 切 `View::Sessions` + `select_session(id)`。配套把面板结果行包进 `max_h(px(420.)) + overflow_y_scroll`，否则条目一多就顶出屏幕。+3 单测（可搜性 / 目录缺失回退 / Skills 条目带筛选）。
  **#38 输入提示文案**：占位符改为「给 agent 下达任务…（Enter 发送，/ 唤起技能与命令）」。**删掉原型的「Shift+Enter 换行」——本仓不成立**：会话输入框是 `InputState` 且 `InputMode::MULTI_LINE = false`（gpui-base `input/base/kind.rs:358`），`insert_newline = self.is_multi_line() && …`（`input/base/state.rs:2364`），单行模式永远返回 false；原型能换行是因为它用的是 `<textarea rows=2>`（原型 2871/2877）。
  **#97 原判「缺失」不成立**：「关于 apiarist」条目与 `ui/app/about_modal.rs` 早已在树里（W7 #86 落地），本次核实为清单口径错误，勾为已修复，未改代码——与 #107 同类。
  **#42 根因更正**：原判「Shift+Enter 换行已实现」不成立，真实根因同 #38——单行 `InputState`。要做成真换行必须把输入框换成 `TextareaState`（结构性改造，牵动 `do_send`、斜杠菜单焦点、占位符与高度自适应），**本期登记不做**；#101（`set_value` 需 `&mut Window`，穿参要同改 G4/G7）、#21（同缺 window，且预填同目录会造成 no-op 写 + 审计噪音）一并登记不做。**W13 已落地**：`&mut Window` 穿通后 #101 / #21 均已修复（#21 的 no-op 顾虑用「目录未变化，未提交」守卫解决）；#42 仍是单行 InputState，维持不做。
  ⚠️ **run_card.py 破坏性回滚事故**：J36 首轮 `cargo check` 报 `E0308: expected &str, found String`（`dir_tail(&s.working_dir)` 漏 `&`），runner 用 `git checkout --` 回滚 → `src/palette.rs` 与 `ui/app/palette.rs` **被打回 HEAD**，W7–W9 的全部未提交改动消失。已凭会话内已读全文逐字恢复（`git diff --stat` 对账 + fmt + test 全绿），并把 runner 的 `git checkout --` 换成 **跑卡前快照还原**（`backup()` 抄 `files_allow` 到 `target/cards/backup/`，`restore()` 逐文件写回、跑卡前不存在的新建文件直接删除）。教训 46–51 见计划文档 §17.6。
- **W8 已执行（2026-12-04）**：G9/G10 冲突组 5 项（#70 / #76 / #29 / #119 / #130），**零新增 RPC、零新增依赖**，测试基线不变（**262**）。
  **#70 装配页升级按钮**：内核唯一「升级」语义 RPC 是 `session/upgrade_industry`（`endpoint/dispatch/session_lifecycle.rs:142-208`，入参 `sessionId`/可选 `rev`，回执 `ok/changed/packId/fromRev/rev`，
  落审计 `session.industry_rev.upgrade`），视图侧 `upgrade_session_industry` 早已存在 → 装配页「会话概览」补同款按钮即复用；**不存在任何「装配/assemble/promote」语义的 RPC**，
  故 #70 只能落到「行业修订升级」这一种语义。代价：`render_assembly_page` 原来只收 `&self`，加按钮必须改签名收 `&Entity<Self>` 并同步 `inspector_render.rs:61`。
  **#76 检查器内绑定 Spec**：`inspector_caps_page.rs` 的 `insp-spec-bind` 原本只是 `self.view = Knowledge` 整页跳转，现改为就地 `open_spec_picker_modal`（复用 W7 的 #83），已绑定态补「改绑其它 Spec…」。
  顺带修一处显示错误：Spec 名原来固定取 `kn_spec_list.first()`，改绑非首个 Spec 会显示错名字，现按 `overlay.spec_bound` 查表。内核无解绑 → 依旧没有「解绑」按钮。
  **#29 + #119 检查器显隐开关**：原判据只有 `view == Sessions && viewport_w >= 1100`（`knowledge_spec.rs:10`，唯一渲染门 `session_render.rs:146`），全仓**没有任何手动折叠先例**（`rail.rs` 零命中 collapse/toggle）。
  新增 `OverlayState::insp_collapsed`（反向存储，让 `#[derive(Default)]` 默认「显示」；放 `OverlayState` 而非 `ApiaristView` 是因为 `apiarist_view.rs` 已 299/300 行）+
  `ViewState::inspector_collapsed`（写盘键 `inspectorCollapsed`，encode/parse/persist/apply 四处接线；`view_state/tests.rs` 两处穷举字面量必须同步，否则编译失败）+ 头部 pill `insp-toggle-pill`。
  手动折叠与窄屏自动收起**互不覆盖**：前者是用户意图并落盘，后者仍每次按宽度判定。
  **#130 `session.unread`：视图侧不可达**。内核零痕迹——`.rs/.sql/.json` 全仓 `unread` 零命中，别名 `read_at|last_read|is_read|seen_at|ack_at|mark_read` 亦零命中；
  `sessions` 表历次增列只有 `working_dir` / `project_id` / `industry_rev`，`messages` 表无已读位；175 条 RPC 方法名全枚举内无任何「标记已读」；`SessionItem` 只有 `message_count`（总条数）。
  语义最邻近的 `inbox/count` 是审批收件箱未处理数，与会话未读无关。要做成真未读需新增 sessions 列 + `session/list` 回执字段 + `session/mark_read` RPC，属内核改动（D1 本期不补内核生产者能力），
  **不接受用 `message_count` 冒充未读数**。
- **W9 已执行（2026-12-04）**：会话列排序 + 键盘收尾 6 项（#8 / #117 / #106 / #107 / #108 / #136），**零新增 RPC、零新增依赖**；
  单测基线 **262 → 269**（+4 排序、+3 键盘分层）。W9 是 W8 收官后**新排**的波次（原波次表到 W8 为止），设计依据见计划文档 §16。
  **#8 + #117 会话列排序**：原型 `apiarist-ui-prototype.html:2848` 的 `sorters` 三档（`active` 按 `last` 时间戳、`name` 按 `title.localeCompare(…,'zh')`、`assets` 按资产数），
  `2733` 初值 `'active'`。本仓落为 `ui/session_sort.rs`（新建：`helpers_view.rs` 已 279 行，加不下）——`SessionSort::{Active,Name,Assets}` + `apply_session_sort`，
  在 `visible_session_groups` 分组**之后**对每组生效（原型 2849–2850 也是先排序后切组，语义等价）；**`Active` 是空操作**：内核 `session/list` 已按 `updated_at` 倒序返回，
  再排一次只会把同时间戳会话排乱。名称档**不引入中文排序依赖**，按小写英文 + Unicode 序（如实登记，非逐字照抄 `localeCompare('zh')`）。
  持久化 `ViewState::session_sort`（写盘键 `sessionSort`，默认空串 = 默认档，`VERSION` 不动）；UI 用与筛选 chips 同构的三枚 chips（`session-sort-{key}`），
  **不做原生下拉**——gpui 侧引入 select 组件属新依赖面，且筛选区已是 chips 语言。#117 的字段名按本仓口径叫 `session_sort`，与 `S.sessSort` 一一对应。
  **#106 / #107 / #108 键盘**：`esc_layer()` 与 `slash_keys_owned()` 抽成 `ui/session_keys.rs` 纯函数（可无头单测），Esc 的**三层判定收进同一个拦截器**
  （多拦截器之间的触发顺序不是可依赖语义，分散处理会退化成「谁先注册谁吃键」），顺序按原型 5726–5732 摆正为 **斜杠 > 面板 > modal**（原代码 modal 在面板之前），
  三层都关不掉时**放行**不 `stop_propagation`；斜杠拦截器不再吃 Esc，并在面板/modal 打开时整体放行（原型用 `e.target.id==='input'` 判定，本仓焦点判定不可靠，改以「上方有无浮层」判定）。
  **#107 原判「缺失」不成立**：原型 `pickSlash`（`5022–5028`）本身就是把 `it.cmd+' '` 写回输入框后关闭菜单、仅 `/spec` 特判才 `sendCurrent()`，
  本仓 Enter 早已是「补全 `/slug ` + 关闭 + 不发送」→ 口径一致，现补 `Tab` 分支（原型 `5739`）并与 Enter 共用 `pick_slash`；候选为空时 Enter 也**不再穿透去发消息**（对齐原型早退）。
  ↑↓ 保持**循环**而非原型的夹取，与命令面板统一手感（已在代码注释登记为有意差异）。
  **#136 装配页补改绑入口**：`insp-dir-rebind`「改绑目录…」→ 既有 `open_rebind_dir_modal(cx)`（作用于当前选中会话），不新增 RPC；命令面板入口保留。
  **相邻项 #2 搜索匹配字段维持「部分」**：原型 `2845` 只匹配 `s.title`/`s.dir`，本仓 `session_matches`（`helpers_view.rs`）匹配 name / model / working_dir / id，是原型**超集**
  且已有用例覆盖（`tests_session.rs::search_matches_name_model_dir_and_id_case_insensitively`）——裁剪成两字段是倒退、扩字段无数据源依据，W9 只记口径不改代码。**（W13 据同一取证改判已修复，未改代码）**
  **#122 维持「部分」**：状态字段齐（`slash_open/query/selected/candidates`），但过滤只覆盖 slug+title，原型 `5012` 还匹配 `desc`，本仓候选无 desc 字段，不编造。**（W13 已修复：候选补 desc 第三元、`slash_matches` 三路匹配，desc 逐字取内核 `HELP_TEXT`）**
- **W7 已执行（2026-12-04）**：弹窗与命令面板 4 项（#83 / #86 / #87 / #98），全部复用**既有** RPC，未新增方法名与 JSON 字段。
  **#83 Spec 选择器**：`ModalKind::SpecPicker` + `ui/app/spec_picker.rs`——列表取 `knowledge/spec/list`（缓存 `kn_spec_list`）、当前绑定取 `chain/session_progress`
  （新增 `OverlayState::spec_bound`，由 `load_session_progress` 的三个分支统一维护），写入走内核**已存在**的 `chain/link`（`kind:"session"` + `refId=会话 id`，幂等、返回 `inserted`）；
  **内核没有 unlink，原型里的「解除当前绑定」本期不做**，只提供绑定/改绑。入口放在命令面板（全仓无顶栏菜单，`menu_render.rs` 只有斜杠菜单）。
  **#86 关于**：`ui/app/about_modal.rs` 静态 4 小节（形态 / 设计依据 ADR 0003–0010·0014 / 外部借鉴 / 能力边界并指向本清单），版本号取 `CARGO_PKG_VERSION`，ADR 标题逐条核对自 `docs/decisions/`。
  **#87 资产清单**：`ui/app/asset_manifest.rs` 走 `asset/list` 按 `sessionId` 过滤（不带 `state` = 全量），入口是归档卡新增的「资产清单」按钮，弹窗内「恢复会话」复用 `reopen_session`；
  大小与状态文案拆到新文件 `ui/asset_format.rs`（`fmt_size` / `asset_state_label`，+3 单测），因为 `helpers_view.rs` 已 279 行放不下。
  **#98 检查全部模型**：`PaletteAction::CheckAllModels` + `model.rs::check_all_models`——切模型页后对**每个**端点各发一次 `_apiarist/model/check`（复用 `check_endpoint`），无端点时给中文提示。
  门禁：`cargo test --workspace` **262 passed**（view 88 → 91）、fmt / clippy `-D warnings` / 单文件 < 300 行 / 生产 panic 点 0 全绿。
- **W6 已执行（2026-12-04）**：消息卡 4 项（#60 / #61 / #48 / #50）。**#60 富文本**：新增 `ui/parse_rich.rs`（`RichSeg` + 纯函数 `rich_lines`，+2 单测），按原型 2951
  `fmtRich` 的口径做**最小**实现——换行、行内 `` `code` ``、`**粗体**`，未闭合标记原样保留、不做嵌套也不做围栏代码块；渲染 `message_card_simple.rs::rich_bubble`
  在「单段纯文本」时仍走原来的整条 `selectable`（选择/复制行为零变化），否则逐行拆成内联片段行（code → `message_card_widgets::inline_code` 浅底描边小块、粗体 → `FontWeight::BOLD`），
  实时流式气泡（`session_render.rs:80`）改用同一函数，避免流结束时的重排跳变。**#48 的 MCP 来源标签**：内核把 MCP 工具注册成 `{server}__{tool}`
  （`mcp/registry/discovery.rs:119`，与内建工具同名会硬排除），新增纯函数 `parse_tool::mcp_tool_source`（按第一个 `__` 切，+1 单测），工具卡标题行显示工具名 + `MCP · {server}` 标签；
  插件来源内核无字段，未做。**#61** 经核实由 W5 的空态改造覆盖（标题 + 说明 + 三条建议，与 #40 同一函数），仅缺图形 logo → 记为已修复并标注偏差。
  **根因 A 的最终证据**（决定 #48 / #50 只能「部分」）：内核 `add_message_typed` 的**全部**调用点只写 `kind:"text"` 与 `kind:"system"`，无 `approval` / `permission` 消息生产者，
  授权只走窗口级 `permission_panel`，因此消息流里的 approval 卡（三按钮、已裁定态）永不出现。派发记录与教训见 `session-tab-fix-plan-for-local-model.md` 第 13 节。
- **W5 已执行（2026-12-04）**：composer 输入区 4 项修复。底部配置栏的模型 chip 由「盲循环 `cycle_model`」改为打开
  `open_switch_model_modal`（按端点分组的本会话模型列表，落 `set_config_option` 带 `sessionId`，与头部模型 pill 同一入口）；
  配置栏新增「工具」pill，文案由 `helpers_view::tool_pill_text` + `mcp_tool_stats` 生成（只统计 `_apiarist/mcp/list`
  真实给的 `enabled` 与 `toolCount`，**内核不提供内置工具数，故不写原型里那个固定值「6」**），点击 → 检查器「能力」页；
  `select_session` 追加 `load_inspector_tab("caps")` 预取并给 `load_inspector_caps` 回包补 `cx.notify()`
  （原先 `_cx` 不重绘，pill 会恒显「未接入」）；busy 时配置栏右下角新增「agent 正在工作…」提示（与「插话 / 停止」按钮并存，
  `do_send` 一行未动）；空会话由单行文案改为「标题 + 说明 + 三条建议」，建议来自 `empty_session_suggestions`
  （未选会话或已有消息时为空），点击即以该文本调用 `do_send` 直接发送。
  ⚠️ 顺带核实：检查器「能力」页的 MCP 段读的是 `servers[].tools[].granted`，而 `_apiarist/mcp/list`
  实际返回 `servers[].toolCount`（无 `tools` 数组），该段的「N 个工具」恒按 0 渲染 —— 属 #75 范围，本波未动。
  派发记录与教训见 `session-tab-fix-plan-for-local-model.md` 第 12 节。
- **W1 已执行（2026-12-04）**：#137 / #110 已修复；根因 A（payload 门控按 `role` → `role` 或 `kind`）已修，
  但内核侧仍无 `kind=plan|approval|spec|dispatch|verify` 生产者，故 #45 / #48 / #50 / #51 / #52 / #53 / #55
  仍为「部分」；#139 视图侧已修（`rebuild_permissions`），内核侧未推 `permission/resolved` 仍残留。
  派发记录与教训见 `session-tab-fix-plan-for-local-model.md` 第 8 节。
- **W2 已执行（2026-12-04）**：**根因 B 已修** —— 新增 `ui/parse_tool.rs`（`tool_row_payload` / `tool_event_payload`），
  把内核 `tool_json`（`toolCallId/name/arguments/ok`）与实时 `tool/update` 参数统一投影成工具卡要读的
  `tool.name` / `status` / `arguments` / `result`；`parse_messages` 里 `tool_json` 优先于正文 JSON。
  #46 升为已修复（DIFF 仍无内核生产者、MCP 来源标签仍未实现）；#59 升为已修复（实时与 flush 消息
  的 `created_at` 改为 `chrono::Local::now().to_rfc3339()`）；#105 已修复（Ctrl/Cmd+N → `open_new_session_modal`）；
  #138 已修复（`ModalKind::SessionProject` 死代码链整条删除）。#47 仍为「部分」：ARGS 现在显示的是真实
  `arguments` 全文，但它是模型给的原始 JSON 串、未做 pretty 重排。
  派发记录与教训见 `session-tab-fix-plan-for-local-model.md` 第 9 节。
- **W3 已执行（2026-12-04）**：会话列 6 项修复。`SessionItem` 新增 `updated_at`（内核 `SessionRow` 早已序列化
  `updated_at`，纯视图侧漏读）；`helpers_view.rs` 新增纯函数 `dir_tail` / `time_ago` / `session_meta_line` /
  `archived_session_count`（+4 单测，`tests_session.rs`）；会话项元行与底部计数改走这些函数；
  `×` 按钮换成带 tooltip 的 ghost Button；搜索占位符对齐原型。`parse_sessions` 因 `helpers_parse.rs` 破
  300 行门禁搬移到新文件 `ui/parse_session.rs`（纯搬移，`mod.rs` re-export 保持调用方不变）。
  派发记录与教训见 `session-tab-fix-plan-for-local-model.md` 第 10 节。
- **W4 已执行（2026-12-04）**：会话头部 4 个可点 pill。`session_render.rs` 新增私有 `header_pill`（统一「状态 + 跳转」外观，
  不发 RPC），头部右侧接入目录 / Spec / 改动 / 临时资产四个 pill：目录 → 会话级改绑弹窗；Spec → 检查器「能力」页；
  改动 → 检查器「改动」页；临时资产 → 检查器「资产」页。文案纯函数 `dir_pill_text` / `scratch_pill_text` 落在
  `helpers_view.rs`（+2 单测，`tests_session.rs`）；`pending_change_dirs` 与 `scratch_count` 提升为 `pub(crate)` 供头部复用，
  未新增第二套计数逻辑。为让 scratch 数在会话视图可见，`select_session` 预取 `inspector` 的 `assets` 页数据，
  并给 `load_inspector_assets` 回包补 `cx.notify()`（原先无重绘，pill 会恒显 0）。
  派发记录与教训见 `session-tab-fix-plan-for-local-model.md` 第 11 节。
- **根因 A**（影响 #45 / #48 / #50 / #51 / #52 / #53 / #55）：`helpers_parse.rs:198-215` 的 payload 门控按
  **`role`** 白名单判断，而内核落库形态是 `role="assistant"` + `kind="plan|spec|dispatch|verify|approval|summary|system"`
  （`prompt_round.rs:176-188`、`types_inputs.rs:175`），因此这些卡的 `payload` 恒为 `None`，专用字段与授权按钮全部拿不到。
- **根因 B**（影响 #46 / #47）**已于 W2 修复**：内核工具元数据写在 `tool_json`（`tools.rs:19-31`、
  `types_records.rs:212-214`），原先视图 `parse_messages` 不读该字段、实时 `tool/update` 路径直接构造纯文本
  tool 消息（`payload: None`、`created_at` 空串）。现由 `ui/parse_tool.rs` 的 `tool_row_payload` /
  `tool_event_payload` 统一投影成 `tool.name` / `status` / `arguments` / `result`。

## 语义级不一致（7 项，优先看）
| ID | 功能点 | 差距 |
|---|---|---|
| #5 | 分组「需要确认 / 进行中 / 空闲」 | ✅ 已修复：阶段按 sessionId 归类，分组与筛选同源 |
| #6 | 会话项徽标「待确认 / 运行中」 | ✅ 已修复：徽标复用同一 `phase_for` |
| #63 | 页签集合 | ✅ 已修复：五页签改为装配 / 资产 / 改动 / 授权 / 能力（`inspector_data.rs:13-19`） |
| #64 | 标题 | ✅ 已修复：标题改为「会话治理」，「只读」小字已移除（`inspector_render.rs:76-81`） |
| #68 | 证据页 | ✅ 已修复：固定空转的证据页已移除，证据由消息流工具卡的 RESULT 全文承载（原判据的 verify 卡是死渲染，W22 已删） |
| #118 | `S.inspTab` | ✅ 已修复（核实更正）：`INSPECTOR_TABS` 已是 `assembly/assets/changes/grants/caps`，与原型一致 |
| #126 | `session.state` 每会话独立 | ✅ 已修复（W10）：`run_sessions` + 授权请求自带 sessionId + rail 徽标跨会话（#137，W1）+ 头部状态点同源（#19，W10）——两处 P0 残留已清 |

## 清单

### 左侧会话列（12 项）

- [x] **#1 搜索框占位符** — `已修复` `P2` — W3 修复：占位符改为原型的「搜索会话 / 目录… (Ctrl+K)」（`init_inputs.rs`）；搜索本已匹配 name/model/working_dir/id
- [x] **#2 搜索匹配字段** — `已修复（核实更正）` `P2` — W13 改判，**未改代码**：原型 `2845` 只匹配 `s.title`/`s.dir`，本仓 `session_matches`（`helpers_view.rs:29-37`）匹配 name / model / working_dir / id 且大小写不敏感，是原型**超集**，已由 `tests_session.rs::search_matches_name_model_dir_and_id_case_insensitively` 覆盖。原判「部分」把「字段名不同名」当成了缺字段，裁到两字段是倒退
- [x] **#5 分组「需要确认 / 进行中 / 空闲」** — `不一致` `P0` — 已修复：`phase_for` 改用 `session_phase::phase_for_session`，按 sessionId 归类运行态与授权请求
- [x] **#6 会话项徽标「待确认 / 运行中」** — `不一致` `P0` — 已修复：与 #5 共用同一 `phase_for`，徽标不再恒判空闲
- [x] **#7 会话项元信息** — `已修复` `P2` — W3 修复：元行改由 `helpers_view::session_meta_line` 生成「模型 · N 条 · 目录末段 · N 资产 · 相对时间 · 阶段」，缺数据段跳过
- [x] **#8 排序下拉** — `已修复（W9）` `P2` — `ui/session_sort.rs` 三档（最近活跃/名称/资产量）+ `visible_session_groups(…, sort, …)` 组内生效；UI 为 `session-sort-{key}` 三枚 chips（与筛选 chips 同构，不做原生下拉）
- [x] **#10 `×` 的 title 提示** — `已修复` `P2` — W3 修复：`×` 改为 `Button::ghost().tooltip("结束并冷归档")`（gpui-component 公开 tooltip API，div 无等价物），点击行为不变仍走冷归档确认
- [x] **#11 底部计数** — `已修复` `P2` — W3 修复：footer 追加「· M 已归档」（`archived_session_count`，ended/archived 与归档视图同口径）；总数仍含归档（与侧栏可见行数一致）
- [x] **#12 头部 hamburger 收起会话列** — `已修复（W11）` `P2` — `OverlayState::sess_col_collapsed` + `ViewState::session_list_collapsed`（写盘键 `sessionListCollapsed`，encode/parse/persist/apply 四处接线，round-trip 用例取非默认值）；`render_sessions` 折叠时改渲染 34px 窄条 `apiarist-sess-col-expand`（»），头部补 `sess-col-toggle-pill`。**有意差异**：原型是 `#hamburger` 图标（`2870`），本仓沿用 W8 的头部 pill 语言；折叠入口在头部（只有选中会话才渲染），故恢复入口做成**常驻窄条**，避免「隐藏后没选会话」把自己锁死
- [x] **#14 项目过滤** — `已修复（核实更正）` `P2` — W13 改判，**未改代码**：过滤**已在内核侧生效**——视图 `refresh_sessions`（`ui/app/session_lifecycle.rs:9-17`）按 `active_project` 传 `projectId`，内核 `session/list`（`endpoint/dispatch/session_lifecycle.rs:17-30`）据此走 `list_sessions_in_project(pid)`，只有 project 为空才退回全量。原判「部分」要求视图侧再过滤一遍，属重复过滤（还会掩盖内核漏过滤）
- [x] **#15 会话项相对时间** — `已修复` `P2` — W3 修复：`SessionItem` 新增 `updated_at`（内核 SessionRow 本就序列化该字段，`parse_session.rs` 灌值）；`time_ago` 输出「刚刚/N 分钟前/N 小时前/N 天前/MM-DD」，解析失败留空
- [x] **#16 会话项目录末段** — `已修复` `P2` — W3 修复：元行含 `dir_tail(working_dir)` 末段（`helpers_view.rs`，带单测）

### 会话头部（12 项）

- [x] **#18 重命名入口** — `缺失` `P1` — 已修复：头部标题旁铅笔按钮打开 `ModalKind::RenameSession`，输入框预填当前标题
- [x] **#19 头部状态点口径** — `已修复` `P2` — W10 修复：头部状态点改走 `phase_for_session(&sid, &self.run_sessions, &self.permissions).color()`（`session_render.rs`），与会话列分组 / rail 徽标 / 筛选同一个函数，不再取内核 status 字符串自算；r3 §13「头部状态点不再各算各的」自此与代码相符
- [x] **#20 目录 pill（点击改绑）** — `已修复` `P2` — W4 修复：头部新增目录 pill，文案走 `dir_pill_text`（目录末段，无目录时写「未设置目录」），点击 → `open_rebind_dir_modal`（会话级改绑弹窗，入口不再只有命令面板）；#21 弹窗字段预校验另计
- [x] **#21 改绑弹窗字段** — `已修复（W13）` `P2` — 在原有「当前目录 + 输入 + 条件错误行 + 不迁移说明」之上，`open_rebind_dir_modal(window, cx)` 打开时把**当前目录预填**进输入框（原型 `5123` 的 `value="'+esc(s.dir)+'"`），用户只改末段不必整条重打。**W10 的反对理由已解**：`rebind_session_dir` 在 `validate_work_dir` 之后、发 RPC 之前加 no-op 守卫——`dir == working_dir.trim()` 直接关窗写「目录未变化，未提交」，不产生 no-op 写与审计噪音；字段校验仍优先，空值/越界/受保护目录照原样报错。`&mut Window` 经 `header_pill` 新签名 `impl Fn(&mut Self, &mut Window, &mut Context<Self>)` 与检查器 / 命令面板 / 面板拦截器调用点穿通
- [x] **#23 模型 pill + 切换弹窗** — `缺失` `P1` — 已修复：头部模型改为可点 pill，打开按端点分组的模型列表弹窗
- [x] **#24 Spec pill + 绑定/解绑** — `已修复（W14）` `P1` — 头部 pill 的点击从「跳检查器能力页」改为**就地打开 Spec 选择器**（`open_spec_picker_modal(cx)`，复用 W7 的 #83），已绑定态直接改绑；高亮判据从文案启发式 `spec_bound(&ind_import_status)` 换成**会话级绑定 id** `!overlay.spec_bound.is_empty()`（`chain/session_progress` 的 `specId`，与 #128 同源）。同时删除页头下方那条重复的 spec 文本行（原型 `2868` 只有 pill、没有第二行），空状态文案在渲染时回落「未关联需求」而不再在渲染里写字段。**解绑仍不做**：内核只有 `chain/link`、没有 unlink（W7 已登记），不是视图侧缺口
- [x] **#25 上下文计量** — `已修复（W11）` `P2` — 新建 `ui/ctx_meter.rs`（`ctx_est_tokens` / `ctx_pct` / `ctx_usage_text` / `ctx_meter_label` + 5 单测，含夹取与配色分档），`context_usage_text()` 改委托并新增 `context_usage_pct()`；头部由纯文本换成「文本 + 64px 用量条」（原型 2867 `pct` + 2875 `.ctxmeter`）。`maxTokens` 未知时 `ctx_pct` 返回 None → **只出文本不画条**，不画没有分母的假进度；文案仍带「估算」字样（内核不提供精确 token）
- [x] **#26 未确认改动 pill（可点）** — `已修复` `P1` — W4 修复：纯文本改为可点 pill，文案仍是 `pending_changes_text()`（`changeset/summary` pending 目录数），有待审目录时着 WARN，点击 → 检查器「改动」页（`set_inspector_tab("changes")` → `refresh_changes`）
- [x] **#27 「改动已确认」ok pill** — `已修复` `P2` — W10 修复：抽 `changes.rs::changes_pill_text(pending)` 纯函数——`pending == 0` 返回「改动已确认」并着 `OK` 绿，否则「未确认改动 N」着 `WARN`；`pending_changes_text` 委托同一函数（文案不分叉），+1 单测
- [x] **#28 临时资产 pill** — `已修复` `P1` — W4 修复：头部新增 scratch pill，计数复用 `ApiaristView::scratch_count`（state=scratch 且非子产物）对 `inspector.assets` 求值；`select_session` 追加 `load_inspector_tab("assets")` 预取，`load_inspector_assets` 回包后补 `cx.notify()`（否则 pill 恒显 0）；点击 → 检查器「资产」页
- [x] **#29 治理面板开关** — `缺失` `P2` — 已修复：会话头部补「隐藏/显示检查器」pill（`insp-toggle-pill` → `inspector.rs::toggle_inspector_panel`），折叠位与窄屏自动收起相互独立，`inspector_visible()` 变为三段判据
- [x] **#31 升级行业修订** — `已修复（W12 核实更正）` `P2` — 原判「部分」的口径过期：头部升级 pill 早在 **W8** 落地（`session_render.rs` 头部巨行内 `Button::new("apiarist-upgrade-industry")`，门控 `current.as_ref().and_then(|s| s.industry_rev).is_some()`，点击 `upgrade_session_industry` → RPC `session/upgrade_industry` + 审计 `session.industry_rev.upgrade`）。清单行号 `session_render.rs:118` 已随多次拆分行号漂移。与 #97 / #107 / #92 同类，**未改代码**

### composer 输入区（9 项）

- [x] **#33 本会话模型选择** — `已修复` `P2` — W5 修复：底部模型 chip 不再盲循环 `cycle_model`，改为打开 `open_switch_model_modal`（按端点分组的模型列表，可点选/搜索/Esc），选定后落 `set_config_option`（带 `sessionId`，本会话生效）并提示「本会话模型已切换为…」，与头部模型 pill 同一入口；`cycle_model` 仅保留给「超限/配额」提示旁的快速切换按钮
- [x] **#34 工具 pill** — `已修复` `P2` — W5 修复：配置栏新增「工具」pill（模型/思考/温度之后），文案走 `helpers_view::tool_pill_text` + `mcp_tool_stats`，点击 → 检查器「能力」页（MCP/Skill/Spec 集中页）。**与原型的偏差**：内核 `_apiarist/mcp/list` 只给 `enabled` 与 `toolCount`、没有内置工具数来源，故文案写「工具 · MCP N（M 个 server）」、无 server 时写「工具 · MCP 未接入」，不照抄原型里写死的「6」
- [x] **#35 安全边界 pill** — `已修复（W11）` `P2` — composer 工具 pill 后补 `cfg-security`：已绑目录时「目录内免确认」、未绑时如实写「未绑工作目录」（判据 `dir_tail(self.working_dir.trim()).is_empty()`，不硬承诺）；tooltip 逐字取 ADR 0006 三句「工作目录内读写免确认 / 目录外读写须逐次授权 / 跨会话写入硬拒绝」。**有意差异**：原型是 `pill ok` + `title`（`2084`），本仓 gpui 的 div 挂不了公开 tooltip，沿用 W3 的 `Button::ghost().tooltip()` 先例
- [x] **#36 授权三档位置** — `已修复（W12）` `P2` — W12 修复：三档从**头部**移到 composer 的 chips 行，紧跟 #35 安全边界 pill（原型 2085 `.comp-top` 就是「安全 pill → 授权标签 → 三档」的顺序）；档位值/短名/说明不再硬编码在渲染巨行里，统一取 `ui/constants.rs::AUTH_MODES`（与内核 `sessions.auth_mode` 的 CHECK 约束同源）；RPC 仍走 `session/auth_mode`，**零新增方法名 / JSON 字段 / 依赖**
- [x] **#37 授权说明入口** — `已修复（W12）` `P2` — W12 修复：每档 `Button::ghost().tooltip()` 给按内核门控代码核实的档位说明（确认＝**连目录内读写也逐次问**，见 `tools/fs/gate.rs:35`；记忆＝目录内免确认、目录外/脚本/环境变量按路径前缀与类别在本会话内记忆，见 `tools/auth.rs:30-34` + ADR 0006 U4；自动＝目录内直接放行并记审计、目录外仍逐次授权**且不查记忆**），「授权」标签的 tooltip 再给三档共用的硬边界 + **当前档位**说明（`auth_mode_hint()`，未知档位回落到专门文案，不把未知伪装成已知）。**有意差异**：原型是三档 `title` + 一行 `seplabel`，本仓 `div` 无公开 `tooltip()`，故标签与说明都挂 ghost Button（多两个可聚焦控件，tooltip 语义不变）。**不照抄原型文案**——原型档位表 `apiarist-ui-prototype.html:3217` 写「AI 判断」，与本仓「按目录边界 + 分级记忆」的实装不符，名实不副
- [x] **#38 输入提示文案** — `已修复` `P2` — W10 修复：占位符改为「给 agent 下达任务…（Enter 发送，/ 唤起技能与命令）」。**不照抄原型的「Shift+Enter 换行」**——本仓输入框是单行 `InputState`（`InputMode::MULTI_LINE = false`，gpui-base `input/base/kind.rs:358`；`insert_newline = is_multi_line() && …`，`input/base/state.rs:2364`），Shift+Enter 永不换行；换行能力另计 #42。**W17 更新**：#42 已把输入框换成多行 `TextareaState`，占位符照抄原型「给 agent 下达任务…（Enter 发送，Shift+Enter 换行，/ 唤起技能与命令）」，本条的删减理由作废
- [x] **#39 运行提示** — `已修复` `P2` — W5 修复：`selected_running()` 时配置栏右下角（发送按钮左侧）渲染「agent 正在工作…」提示，与「插话 / 停止」按钮并存；纯渲染，`do_send` 与按钮语义未改
- [x] **#40 空会话三条建议** — `已修复` `P2` — W5 修复：消息流空态由单行文案改为「新会话已就绪 + 免确认说明 + 三条建议」，建议来自 `helpers_view::empty_session_suggestions`（未选会话或已有消息时返回空，单测覆盖），点击即以该文本调用 `do_send` 直接发送（`do_send` 本体未改）
- [x] **#42 Enter / Shift+Enter** — `已修复` `P2` — **W10 根因更正**：原判「Shift+Enter 换行已实现」不成立——会话输入框是单行 `InputState`，`insert_newline = self.is_multi_line() && (!submit_on_enter || shift)` 在单行模式恒为 false（gpui-base `input/base/kind.rs:358`、`input/base/state.rs:2364`），按键事件根本没有换行落点；原型能换行是 `<textarea rows=2>`（原型 2871/2877）。Enter 发送与「斜杠菜单打开时 Enter 只补全」均已实现（W9 `pick_slash`）。**W17 结构性改造已落地**：`input_state` 由 `Entity<InputState>` 换成 `Entity<TextareaState>`（两者是同一泛型 `InputBaseState<Mode>` 的类型别名，仅 `InputModeKind::MULTI_LINE` 不同，`value()` / `set_value()` / `replace_all()` / `insert()` 全部原样可用，`do_send` 与草稿 stash/restore 零改动），渲染换 `Textarea::new(...).w_full()`，高度 `.rows(2)` 对齐原型（element 侧 `min_size.height = rows * line_height`，`gpui-base input/base/element.rs:2970`）。**关键开关 `submit_on_enter(true)`**：多行框默认让 Enter 与 Shift+Enter 都插换行（`state.rs:2364`），不开等于把「Enter 发送」丢掉；开了之后 Enter 发送、Shift+Enter 换行，占位符才照抄原型（#38 原口径同时作废）。粘贴多行由库保证：单行 paste 会 `replace('\n', "")`（`state.rs:3258`），多行整段插入。斜杠菜单「整段无空白才算命令」的判定抽成 `ui/slash_query.rs` 纯函数（+5 单测），换行即关闭菜单。**未覆盖**：IME 合成期的 Enter 无守卫（`gpui-base` input 目录零 `composing` 判定，既有待办见 `docs/design/tech/remaining-design-draft.md:278`，本次未涉及）；GUI 人工验收待做

### 消息流（15 项）

- [x] **#44 assistant 卡** — `已修复（W11）` `P2` — 头像落地：`message_card_widgets::assistant_avatar()`（20px 圆 + 边框 + 「AI」字），`message_card_simple.rs` 的 `CardKind::Assistant` 分支用 flex 行把头像与气泡并排，**只给 assistant**（原型 2893 也只给 assistant 画 `.avatar`，user 气泡不动）。如实登记：内核没有头像/头像色字段，这是**固定配色占位**，只表达「这是 agent 在说话」，不是用户画像。时钟见 #59（仅落库消息生效）
- [x] **#45 plan 任务清单卡** — `已修复（W21）` `P0/P1/P2` — 卡片与文本 `- [x]` 行解析早已落地（`message_card_simple.rs`、`message_cards.rs::plan_items`），缺的一直是**内核生产者**。**W21 落地**（详见计划文档 §28）：schema **v21** 新增会话级单例表 `session_plan`，内建工具 **`update_plan`** 每次调用**全量替换**该会话清单（§26.1 裁定：plan 不是消息，不进 append-only `messages`）；`session/load` 读路径把它投影成排在末尾的 `kind="plan"` 行（`content = {"items":[{"text","done"}]}`、`id` 固定 `-1`），**正好命中视图既有的 JSON `items` 分支**——JSON `items` 首次真正生效，文本行解析退化为纯文本会话的兜底。**登记**：轮内不即时刷新（本轮 `load_messages` 时刷新）；`/clear` 不清清单；CLI `session show` 原样打印投影行正文
- [x] **#46 tool 卡展开 ARGS/diff/RESULT** — `已修复` `P0/P1/P2` — W2 修复：根因 B 已通（`ui/parse_tool.rs` 投影 `tool_json`），工具名取 `tool.name`、状态取 `done/failed/running`、ARGS 取真实 `arguments`、RESULT 取工具输出全文；**仍缺**：DIFF（内核 `tool_json` 无 `diff` 字段）；MCP 来源标签已于 W6 落地（工具卡标题行右侧 `MCP · {server}` chip），插件来源仍无内核字段
- [x] **#47 工具参数截断与全文复制** — `已修复（W11）` `P0/P1/P2` — W2 后：ARGS 已显示真实 `arguments` 全文（不再是截断 800 字的正文）、整条消息复制全文仍成立；W11 补上最后一块「完整 pretty JSON」：新增 `message_cards::pretty_json_text(s)`——`serde_json::from_str` 成功**且解析结果为 object / array** 时才 `to_string_pretty`（缩进 2 空格，对齐原型 2905 的 `JSON.stringify(m.args,null,2)`），标量（`"42"` / `"null"`）与非 JSON 字符串一律**原样返回**，不把 `"ok"` 变成裸 `ok`、也不把日志正文重排；`pretty()` 的 `Value::String` 分支委托它，ARGS 与 RESULT 两处同时受益；+3 单测（对象重排 / 非 JSON 与标量原样 / `pretty()` 端到端）。派发 **J38** 一卡完成
- [x] **#48 approval 卡字段** — `已修复（W20）` `P2` — **W20 内核生产者落地**（详见计划文档 §27）：`permission/approval_card.rs` 在授权请求产生时即往会话流写 `kind="approval"` 行（`status="pending"`），payload 带 `requestId / sessionId / summary / detail / scope`，视图 `parse_payload` 门控（认 `kind`）当场命中 → **三个裁定按钮真正渲染**，理由 / 范围 / 等待态不再恒空。幂等与终态走 schema v20 的 `messages.dedup_key` 部分唯一索引（`INSERT OR IGNORE` + 同一行 UPDATE），`reply` / 取消 / 超时 / 重启过期四个写点全部落终态；视图 `ui/approval_settle.rs` 在点按钮后就地改写本地卡片，不等 `load_messages`。**登记**：`cancelled` 终态并入视图「已拒绝」显示（视图不为这一个态新增分支），列 P2 待办；插件来源标签仍无内核字段（W6 已登记，本波不涉及）
- [x] **#50 approval 倒计时与已裁定态** — `已修复（W26）` `P2` — W20 后**已裁定态已可达**：内核现在会往会话流写 `kind="approval"` 并把 `status` 从 `pending` 改成 `once/session/denied/timeout`，`message_card_simple.rs` 的已裁定态分支（原先因根因 A 永不可达）随之生效，重启遗留 pending 也会落 `timeout`。**W23 补掉 ②**：档位表抽成纯函数 `ui/app/message_card_simple.rs::approval_status_label`，`cancelled` 独立成档显示**「已取消」**——它是本轮取消后裁定作废，不是用户点的拒绝，合并显示会让用户以为是自己拒的。**W26 补掉 ①**（详见计划文档 §33）：内核 `permission/ask.rs` 把等待上限抽成常量 `APPROVAL_TIMEOUT_SECS = 300`（**唯一真值**），落卡时算出 `expiresAt`（epoch 毫秒）写进卡片 **payload**；**schema 仍不加 deadline 列**——原判决有效，只是「payload 承载」这条路径此前没写清。视图 `ui/approval_countdown.rs`（纯函数 `countdown_text` / `has_live_countdown`）只读 `expiresAt`、不回算秒数，pending 卡多画一行「还剩 N 秒」（向上取整），到点显示「即将按超时处理」而**不自作主张判超时**，终态仍由内核 `permission/resolved{reason,status}` 广播驱动。老数据没有 `expiresAt` → 整行不画（宁缺不假）。秒级 tick 由 `app/approval_tick.rs` 按 `has_live_countdown` 拉起、无活卡自摊，不留常驻定时器。**顺带修掉真缺陷**：`init_task.rs` 的 `permission/resolved` 原先只清权限面板、不改会话流卡，多开窗口会留下「等待确认」的死按钮。派发 **J62 / J63 / J64**
- [x] **#51 skill 三段激活卡** — `已修复（W22 · 降级裁定）` `P0/P1/P2` — ⚠️ **按 §26.1 裁定降级、不作为缺陷修**：内核 `kind` 词表（`types_inputs.rs:177`）没有 `skill`，`add_message_typed` 的全部调用点只写 `text` / `system` / `approval`（外加 `session_plan_row` 的 `plan` 投影），三段进度恒 0 的根因是**从来没有数据**，不是渲染 bug。**W22 落地**：删 `CardKind::Skill` 与 `message_card_special.rs::skill_card_body`，`kind="skill"` 落 `CardKind::Text` 正文气泡（正文一个字不丢，但不再伪装成结构化进度卡）。将来若真要做 skill 事件，落点是 **tool 卡**，不是新增 kind
- [x] **#52 spec 进度卡** — `已修复（W22 · 降级裁定）` `P0/P1/P2` — ⚠️ 同 §26.1 降级：内核无 `kind="spec"` 消息生产者（`chain/project.rs:36` 的 `kind: "spec"` 是**引用链接**的 kind，与会话消息无关），进度与任务列表恒空的根因还是无数据。**W22 落地**：删 `CardKind::Spec` 与 `spec_card_body`。spec 的真实进展由 `spec_progress` 快照事件供给，那是 **#85**（要动内核 schema/RPC，违 D1，本波不碰）
- [x] **#53 dispatch 扇出卡** — `已修复（W22 · 降级裁定）` `P0/P1/P2` — ⚠️ 同 §26.1 降级：`endpoint/dispatch/` 是 RPC 扇出的实现，**不往会话流写卡**，内核零 `kind="dispatch"` 生产者。**W22 落地**：删 `CardKind::Dispatch` 与 `dispatch_card_body`（scope / join 恒空即由此而来）
- [x] **#54 verify 合并核对卡** — `已修复（W22 · 降级裁定）` `P2` — ⚠️ 同 §26.1 降级：verify 与 summary 共用一个 `summary_card_body`，内核零 `kind="verify"` 生产者，stats 与 verdict 行**一段都没跑过**。**W22 落地**：删 `CardKind::Verify` 与该共用 body。**连带更正 #68**（原判据「证据由 verify 卡承载」指向的正是这张死卡，已改注为工具卡输出）
- [x] **#55 summary 回合摘要卡** — `已修复（W22 · 降级裁定）` `P0/P1/P2` — ⚠️ 同 §26.1 降级：唯一生产者 `/compact`（`sessions_messages.rs:264-274` 裸 SQL）写的是 `role="user"` + `kind="summary"` + **纯文本** `[前文摘要] …`，专用卡对它只剩 `plain_text(content)` 一行，等于「有卡壳、没卡内容」。**W22 落地（零内核改动）**：删 `CardKind::Summary`，摘要行落 `CardKind::Text` 走 `rich_bubble` 逐行显示，`[前文摘要]` 前缀保留；模型上下文注入仍读正文（`context_window.rs:284`），与卡片渲染无关
- [x] **#56 system 系统卡** — `已修复` `P0/P1/P2` — 核实属实：系统卡独立渲染并附时钟（`message_card_render.rs`）；`kind="system"` 有内核生产者（`prompt_round.rs:176-188`），走 `plain_text` 不依赖 payload。**W22 顺带**：专用卡文件只剩它一个分支，已就地内联进 `message_card_render.rs`，渲染行为逐字不变
- [x] **#59 时间戳** — `已修复` `P0/P1/P2` — W2 修复：`on_tool_update` 里 flush 出来的 assistant 消息与追加的 tool 消息，`created_at` 都改为 `chrono::Local::now().to_rfc3339()`（`context_tool_status.rs`），`clock_text` 取到 `HH:MM:SS`；落库消息时钟早已生效
- [x] **#60 富文本** — `已修复` `P2` — W6 修复：正文按原型 2951 `fmtRich` 的口径做最小富文本——切分纯函数 `ui/parse_rich.rs::rich_lines`（文本 → 行 → `Text/Code/Bold`，未闭合标记按原文保留，+2 单测），渲染在 `message_card_simple.rs::rich_bubble`：换行真正成行、行内 `` `code` `` 走浅底描边小块、`**粗体**` 加粗；单段纯文本仍走原来的整条 selectable（选择/复制行为不变），实时流式气泡同源渲染。**未做**：围栏代码块与嵌套（原型也没有）
- [x] **#61 空态** — `已修复` `P2` — W5 已把 `session_render.rs:80` 的单行文案换成居中「标题 + 说明 + 三条建议」（建议来自 `empty_session_suggestions`，点击即 `do_send`），与 #40 同一函数、无第二套口径；W6 核实到位。**与原型的偏差**：原型 2956-2957 带 logo 图，本仓无图片资产，空态只落文字标题（无图形 logo）

### 右侧检查器（13 项）

- [x] **#63 页签集合** — `已修复` `P0/P1/P2` — 五页签改为装配 / 资产 / 改动 / 授权 / 能力（`inspector_render.rs`）
- [x] **#64 标题** — `已修复` `P0/P1/P2` — 标题改为「会话治理」，移除「只读」小字（`inspector_render.rs`）
- [x] **#66 上下文页** — `已修复` `P0/P1/P2` — 上下文信息并入装配页，含端点 / 契约档位 / 思考强度 / Token（`inspector_assembly_page.rs`）
- [x] **#67 工具页** — `已修复` `P0/P1/P2` — 工具消息数并入装配页「上下文与工具」区块（`inspector_assembly_page.rs`）
- [x] **#68 证据页** — `已修复` `P0/P1/P2` — 固定空转的证据页移除。**W22 更正判据**：原判「证据由消息流 verify 卡承载」指向的是一张**死渲染**（内核从无 `kind="verify"` 生产者，`message_card_special.rs` 已于 W22 按 §26.1 降级裁定删除）——移除证据页这件事本身不受影响，会话流的证据由**工具卡的 RESULT 全文**承载（#46 / #47）
- [x] **#69 装配页四层** — `已修复` `P0/P1/P2` — 四层上下文改为 token 条形图 + 数值（`inspector_assembly_page.rs`）
- [x] **#70 装配页升级按钮** — `部分` `P2` — 已修复：装配页「会话概览」补 `insp-assembly-upgrade` 按钮，与会话页头共用 `upgrade_session_industry`（`session/upgrade_industry`），判据同样要求 `industry_rev.is_some()`；`render_assembly_page` 为此改签名收 `&Entity<Self>`。**全仓只有「行业修订升级」这一种升级语义**，无通用「装配升级」RPC
- [x] **#71 资产页** — `已修复` `P0/P1/P2` — 核实属实：成果 / 临时分组、保留、归档已落地（`inspector_assets_page.rs`）；「打开」是跳一级资产视图并选中（`inspector_assets_page.rs:42-48`），非会话内抽屉
- [x] **#72 改动页** — `已修复` `P0/P1/P2` — 核实属实但措辞收紧：按目录聚合、确认、驳回已落地；「diff 预览」实际是跳到主区「改动」页签并选中该目录**首条**改动（`inspector_changes_page.rs:11-27`），非页内 diff、非目录级完整 diff
- [x] **#73 授权页** — `已修复` `P0/P1/P2` — 授权页列出本会话授权记忆并支持逐条撤销（`inspector_grants_page.rs`）
- [x] **#74 能力页** — `已修复` `P0/P1/P2` — 能力页展示 Spec / 插件 / Skill / MCP 授权并可撤销 MCP（`inspector_caps_page.rs`）
- [x] **#75 页签角标** — `已修复` `P0/P1/P2` — 页签角标：资产 / 待审阅改动 / 授权 / 挂载能力数（`inspector_render.rs`）
- [x] **#76 检查器内「绑定 Spec」** — `部分` `P2` — 已修复：`insp-spec-bind` 从「整页跳知识页」改为就地打开 Spec 选择器弹窗（#83），已绑定态补「改绑其它 Spec…」；顺带修 Spec 名取值——按 `overlay.spec_bound` 查 `kn_spec_list`，不再固定取第一条

### 弹窗与浮层（12 项）

- [x] **#78 新建会话弹窗** — `已修复（W15）` `P2` — 弹窗搬到 `ui/app/new_session_modal.rs` 并按原型 `5109-5116` 补齐：**项目选择**（只列当前行业下的项目实例，点击即切换，行业包随之显示「项目 → 行业包」）、**装配预览**说明、**模型服务**选择（按端点列出 `端点名 · 首个模型`，即内核 `session/new` 的 `providerRef`）；工作目录仍是单输入（留空＝内核自动分配），代替原型的两张 radio 卡；预检沿用既有 `session/checks` 通知（建会话后写状态栏）。创建成功若选了别的项目，`active_project` 跟随到该项目（否则新会话不在当前项目列表里，与原型 `5603` 一致）。**有意差异**：内核新建只接受端点（取该端点首个模型），不能逐模型挑选；预检在建会话后回报而非提交前弹窗
- [x] **#79 改绑目录弹窗** — `已修复（W14）` `P2` — W13 已补预填与 no-op 守卫（#21）；本波补齐原型的字段与说明：输入框上方加「新目录（绝对路径）」标签，常驻一行静态校验规则（「目标须已存在，不得与其他会话目录（含历史自动分配目录）互相包含，不得绑定内核数据目录或其上级」，原型 `5122` 的 `.err` 常显），主按钮文案改「确认改绑」（原型 `5124`）。校验逻辑本身未变
- [x] **#81 切换模型弹窗** — `缺失` `P1` — 已修复：`ModalKind::SwitchModel`，含在线点/ provider /当前标记/后续回合说明
- [x] **#82 重命名弹窗** — `缺失` `P1` — 已修复：`ModalKind::RenameSession`，保存走 `_apiarist/session/rename` 并同步本地列表
- [x] **#83 Spec 选择器弹窗** — `缺失` `P1` — 已修复：`ModalKind::SpecPicker`（`ui/app/spec_picker.rs`）+ 命令面板入口；列表 `knowledge/spec/list`、当前绑定 `chain/session_progress`、写入复用 `chain/link`（`kind=session`）。内核无 unlink → **只支持绑定/改绑，无解绑**
- [x] **#84 改动预览弹窗** — `已修复（W14）` `P2` — 新增 `ModalKind::ChangesPreview`（`ui/app/changes_preview.rs`）：入口两处——检查器「改动」页的「diff 预览」（原型 `5146` 的主要入口，原为跳会话改动页）与会话改动页每个目录头的「预览」；弹窗内按目录列文件（路径 + `+add/-del`），点文件复用既有 `changeset/get` 与 `render_changes_diff` 展示单文件 diff，底部「稍后 / 驳回 / 确认本目录」直接走 `changeset/review`，已裁定目录只显示状态。数据全部来自已加载的 `changes` / `change_dirs` / `changes_detail`，**零新增 RPC**。目录聚合与裁定状态抽到新文件 `ui/app/changes_group.rs`（`group_changes_by_dir` / `dir_review_state` + 4 单测，派发 J45）
- [x] **#85 治理设置弹窗** — `已修复（W25 · 改判）` `P2` — 独立一级页 + **内核 schema 驱动**表单：`settings/get` 的 `schema` 渲染 5 项阈值（`trashWindowDays` / `coldArchiveDays` / `coldCapacityGb` / `auth.persistGrants` / `assets.sessionManifest`，见 `apiarist-core/src/settings.rs`），每项带「默认」、页头带「恢复默认」（W15 #121），W25 把命名统一成「治理设置」（#96）。
  **两处有意差异（不同意请否决）**：① 形态是**一级页**而非原型的模态弹窗（原型 5128-5134）——阈值改动要即时看到状态栏回执与审计，弹窗压在会话上反而打断；页面标题、命令面板条目、rail 入口三处命名已按原型口径对齐。② 数值项是 **−/+ 步进器**而非滑块——`gpui-kit 0.9.0` **不导出 Slider**，为一条 P2 自绘滑块要往渲染层引新组件不值；`(cur + delta).clamp(min, max)` + 即时提交在功能上与滑块等价。**W27 数值控件对标补强**（口径见 `docs/research/agent-ux-benchmarks.md` §3）：−/+ 只能微调、给不了精确值，故数值项改成「**可键入 + 档位预设**」——布局为 `− [可键入框] +` + 常用档位按钮（回收窗 1/3/7/14/30、冷归档 7/30/60/90、容量 1/2/5/10，即 Pega stepper 的「居中可输入框 + 两端 −/+」口径）；输入框回车/失焦提交，非法输入**回退当前值并提示**、越界**夹到边界**，内核回包后按权威值再对齐一次；档位表按设置项语义登记在 `ui/app/settings_numeric.rs::preset_tiers`，**未登记的键不臆造档位**（只留输入框与 −/+）。**滑杆仍不做**（`gpui-kit 0.9.0` 无 Slider，对标结论也不需要）。**W25 核实改判**：清单原判「部分」的实质就是这两处形态差异，字段集与默认值已与内核逐项对齐，本波**未改功能代码**（与 #125 / #127 同类）。
- [x] **#86 关于此原型** — `缺失` `P2` — 已修复：`ModalKind::About`（`ui/app/about_modal.rs`）落地为「关于 apiarist GUI v{CARGO_PKG_VERSION}」，4 小节静态文案（形态 / 设计依据 ADR / 外部借鉴 / 能力边界指向本清单）
- [x] **#87 资产清单弹窗** — `缺失` `P2` — 已修复：`ModalKind::AssetManifest`（`ui/app/asset_manifest.rs`），数据 `asset/list` 按 `sessionId`，入口为归档卡「资产清单」按钮，弹窗内可恢复会话；格式化纯函数在 `ui/asset_format.rs`
- [x] **#89 内核状态浮层** — `已修复（W12 核实更正）` `P2` — 原判「缺『重新检查』」不成立：**原型根本没有「重新检查」按钮**（原型 2399 / 5182 的 kv 口径就是「端点、运行时长、数据目录、停机入口」四项），清单拿一个不存在的控件当缺口。本仓 `kernel_lifecycle.rs` 浮层实有**端点地址 / 运行时长 / 数据目录 / 状态库路径**四项 + 「优雅停机 → 确认停机」二段式确认，是原型口径的**超集**（多出状态库路径）。清单旧行号 `render.rs:93-116` 亦已漂移。与 #97 / #107 / #92 同类，**未改代码**
- [x] **#90 内核停机全屏页** — `已修复（W14）` `P2` — 全屏页本来就有（`connected == false` 时渲染），本波补齐原型 `2203–2205` 的说明与重启态：标题「内核已停机」/重启中「正在启动内核…」，两行说明「视图与内核父子绑定（Job Object）：关闭视图即结束内核。」「数据已落库，重新启动后可无损续接。」，按钮重启期间变「连接中…」且不重复拉起（`overlay.kernel_restarting`，Ready / Reconnected 复位）。**有意差异**：`ensure_kernel()` 是同步阻塞调用，没有原型的旋转动画；不写死 schema 版本号
- [x] **#91 顶部文档 tab** — `已修复（W25）` `P2` — W13 落了**正文侧**：`ui/app/doc_lines.rs::doc_line_rows`（纯函数 + 4 单测）逐行切分，`render_doc_body` 渲染「右对齐行号列 + 正文列」（原型 4625 的 `no`/`lc` 两列），`DOC_BODY_MAX_LINES = 1000` 封顶并在末尾写「…已截断，仅显示前 1000 行（共 N 行）」，容器 `flex_1 + min_h(0) + overflow_y_scroll`；空行以空格占位保住行距。
  **W25 口径更正 + 补齐侧栏**：原判「侧栏文件列表在视图侧没有数据源」是**把侧栏读成了文件列表**——原型 `dv-side`（4623-4626）要的是**这份文档的元信息六张卡**（标签 / 修改信息 / 来源会话 / 变动分析 / 什么时候可以删除 / 引用信号），字段全部现成：前三张取自 `asset/list` 的资产行（`kind` / `state` / `origin` / `size` / `content_hash` / `ref_count` / `created_at` / `updated_at` / `session_id` / `path`），后三张取自 `asset/get` 的 `detail`（`events` / `delete_condition` / `refs` / `restorable`）。落地 `ui/app/doc_side/`（`mod.rs` 常量与装配、`fields.rs` 取值口径、`cards.rs` 六张卡、`pane.rs` tab 状态与渲染、`tests.rs`）；tab 状态从 `ApiaristView` 的两个散字段收进 `ui/types/doc.rs::DocPaneState`（与会话 tab 分开、不持久化）；`asset/get` 详情异步回填并**按 id 比对**防串台；缺字段一律「—」、**`0` 不算缺失**、详情未回写「详情未加载」、资产行都没有时整块不画（宁可不画也不摆一排「—」冒充事实）。

### 命令面板（8 项）

- [x] **#92 内置条目集合** — `已修复（W25）` `P2` — `palette.rs::default_items` 现 **22** 条（W7 检查全部模型、W9 关于/改绑、W10「打开 Skills」与动态会话跳转条目、W25「打开 Spec 实施上下文」）。**W11 口径更正**：原判「缺『新建会话』条目」不成立——`default_items()` 早有该条目。**W25 残留登记**：唯一没落的**主题类条目**本仓无主题切换设施（颜色以 `rgb(常量)` 散布上百文件，没有 token 层），属结构性改造、**本期不做**；贡献命令条目仍依赖内核 `capability/list` 的返回集（来源列三档已在 #103 核实）。
  **W27 改判（原「本期不做」作废）**：不是不做，而是**依赖 token 层，分两步**——① 先建语义颜色 token 表，把散落的 `rgb(常量)` 逐项收进去（同时列为 AGENTS.md §3 编码纪律：新代码禁止再写 `rgb(常量)`）；② token 层齐了再谈 `themes/*.json` 式声明式主题与命令面板条目（对标 Zed，见 `docs/research/agent-ux-benchmarks.md` §4）。**token 层落地前「切换主题 / 配色方案」不进命令面板**——只换一半会让没换到的 `rgb(常量)` 与新主题打架，比不换更糟。
- [x] **#96 治理设置** — `已修复（W25）` `P2` — 入口**命名**与落地页对齐原型：原型 5219 那条命令就叫「治理设置」，本仓此前一级页标题与命令面板条目都写「设置」。W25 把命令面板条目改为「治理设置」（关键字 `settings 治理 设置 阈值 归档`，动作仍是 `Open(View::Settings)`）、一级页标题（`settings_render.rs`）同步改名；rail 入口（`shell/rail.rs:74-79`）保持不变。
- [x] **#97 关于** — `已修复` `P2` — **W10 核实更正：原判「缺失」不成立**。「关于 apiarist」命令面板条目与 `ui/app/about_modal.rs`（W7 #86 落地，静态 4 小节 + `CARGO_PKG_VERSION`）早已在树里，属清单口径错误（同 #107），本波未改代码
- [x] **#98 检查全部模型** — `部分` `P2` — 已修复：命令面板新增「检查全部模型」（`PaletteAction::CheckAllModels` → `model.rs::check_all_models`），切模型页后对每个端点各发一次 `_apiarist/model/check`，结果落到既有 `model_checks` 状态
- [x] **#99 Skills / Spec 直达** — `已修复（W25）` `P2` — W10 落 **Skills 直达**：`PaletteAction::OpenCap(&'static str)` + 条目「打开 Skills」，分派区分「已在能力中心（只 `set_cap_filter`）/ 不在（`set_view` 顺带刷新）」避免连发两次 `capability/list`。
  **W25 补 Spec 直达并推翻上一波的「本期不做」**：原判卡在「内核 `capability/list` 的 kind 只有 `plugin` / `skill`，加 spec 档属内核改动」——但 **Spec 的事实源本来就不在能力中心**，而在知识页的 Spec 页签（`kn_tab == "spec"` + `kn_spec_list`，RPC `knowledge/spec/list`），直达根本不需要动内核。落地：`PaletteAction::OpenSpecContext` + 条目「打开 Spec 实施上下文」（关键字 `spec 需求 实施上下文 知识`），分派 `set_view(Knowledge)` 后**仅当** `kn_tab != "spec"` 才 `select_kn_tab("spec")`——同页签会早退，`set_view` 也只在真换页时刷新，两处都不重复拉列表。
- [x] **#100 会话跳转** — `已修复` `P2` — W10 修复：`PaletteAction::OpenSession(String)` + `PaletteItem::session(title, keywords, dir_tail, session_id)` 构造器（来源列取目录末段，空则退回「会话」），`palette_items()` 按当前会话列表动态追加条目；分派 = 切 `View::Sessions` + `select_session(id)`。配套给面板结果行加 `max_h(px(420.)) + overflow_y_scroll`（`overlay_render.rs`），条目一多不再顶出屏幕。+3 单测
- [x] **#101 Skill / 插件命令执行** — `已修复（W13）` `P2` — `PaletteAction::Hint` → **`FillInput(String)`**：贡献命令选中后把 `/slug `（`/` 前缀在消费端拼）预填进会话输入框、关闭面板，状态栏写「已填入 /xxx，补完参数按 Enter 发送」；**不代发「发送」**——与原型 `pickSlash` 只回填、仅 `/spec` 特判才 `sendCurrent()` 的口径一致。阻塞 W10 的 `&mut Window` 由 `run_palette_action(action, window, cx)` 穿通（G4 `init_events.rs:23` 拦截器第二参、G7 面板条目 `on_click`、`overlay_render.rs` 的 `AppContext::update_entity` 三处同步）
- [x] **#103 贡献命令来源** — `已修复（W12 核实更正）` `P2` — **推翻本仓上一波的「不可做」判定**（上一波记为「内核无 `kind` 字段、视图侧不可达」，**该判定是错的**）：内核 `CommandContribution` 就有 `kind`（`capability/types.rs:44`），装配时 Skill 取 `cap.kind`、插件命令固定 `"plugin"`（`capability/assemble.rs:23`、`capability/plugin.rs:64`），并随 `capability/contributions` 的 `commands` 一起下发（`endpoint/dispatch/capability.rs:206-216`）。视图侧 `ui/app/palette.rs::palette_items()` 早已按 `kind` 写来源列（`Skill · {capability_id}` / `插件 · {capability_id}`），内置条目由 `PaletteItem::builtin()` 固定 `内置`，来源列在 `overlay_render.rs:57` 真实渲染——**内置 / Skill / 插件 三档来源齐备，未改代码**。与 #97 / #107 / #92 同类（清单口径过期）

### 快捷键（5 项）

- [x] **#105 Ctrl/Cmd+N** — `已修复` `P2` — W2 修复：`init_events.rs` 的 `palette_interceptor` 在 Ctrl/Cmd+K 之后新增 Ctrl/Cmd+N 分支 → `open_new_session_modal(cx)` + `stop_propagation`
- [x] **#106 Esc 逐层关闭** — `已修复（W9）` `P2` — `ui/session_keys.rs::esc_layer` 纯判定，三层收进 `init_events.rs` 的同一个拦截器，顺序按原型 5726–5732 摆正为 斜杠 > 面板 > modal；三层皆无关时放行不吞键（原型还有 总览/抽屉/内核浮层 三层，本视图无对应物）
- [x] **#107 斜杠 ↑↓ / Enter** — `已核实一致（W9）` `P2` — 原型 `pickSlash`（5022–5028）本身就是「写回 `cmd+' '` + 关菜单 + 聚焦，仅 `/spec` 特判才发送」，本仓 Enter 口径相同 → **原判「Enter 只补全」为缺失，不成立**；W9 把补全逻辑收进 `pick_slash`，候选为空时 Enter 不再穿透发消息。↑↓ 有意保持循环（与命令面板统一），未逐字照抄原型夹取
- [x] **#108 斜杠 Tab 确认** — `已修复（W9）` `P2` — 斜杠拦截器新增 `tab` 分支，与 Enter 共用 `pick_slash`（原型 5739 同款 `preventDefault` → `stop_propagation`）
- [x] **#110 重命名框 Enter** — `已修复` `P2` — 已在 `init_events.rs` 订阅 `rename_name` 的 `PressEnter`（非 secondary / shift）并调用 `submit_rename_session`（2026-12-04，W1 / J4，本地模型派发）

### 状态机与状态字段（12 项）

- [x] **#117 `S.sessSort`** — `已修复（W9）` `P2` — `ApiaristView::sess_list.sort`（`SessionListState`），落盘键 `sessionSort`；`SessionSort::from_key` 把空串/脏值回落默认档
- [x] **#118 `S.inspTab`** — `已修复` `P2` — 核实更正：`INSPECTOR_TABS` 已是 `assembly/assets/changes/grants/caps`（`inspector_data.rs:13-19`），与原型五页签一致
- [x] **#119 `S.inspOpen`** — `缺失` `P2` — 已修复：`ViewState::inspector_collapsed`（写盘键 `inspectorCollapsed`，缺字段按 `false`）+ `OverlayState::insp_collapsed`（反向存储，默认「显示」）；`persist_view_state` 写入、`refresh_sessions` 首次应用视图态时恢复
- [x] **#121 `S.settings`** — `已修复（W15）` `P2` — 「无原型五键」不成立：内核 `settings.rs::specs()` 恰好登记五项（`assets.trashWindowDays` / `assets.coldArchiveDays` / `assets.coldCapacityGb` / `auth.persistGrants` / `assets.sessionManifest`），`settings/get` 的 `schema` 原样下发且带 `default`；「恢复默认」已补：`settings_default_patch`（J46）把 schema 里的字符串默认值还原成补丁，设置页右上角「恢复默认」一次提交 `settings/update`，成功后以内核回执刷新。**有意差异**：键名/范围由内核 schema 决定，不照抄原型的 `retention/capacity/recycle/persistGrants/manifest` 五个裸键
- [x] **#122 `S.slash`** — `已修复（W13）` `P2` — 候选补第三元（`ApiaristView::slash_candidates: Vec<(String, String, String)>` = 命令名/标题/描述），过滤改走 `ui/app/palette.rs::slash_matches(cmd, label, desc, query)`——对 `cmd + label + desc` 做小写包含，等价原型 `5012`；8 条内置命令的 desc **逐字取内核 `HELP_TEXT`**（`apiarist-core/src/endpoint/command_consts.rs:19`），不自己编说法；贡献命令取 `c["description"]`。菜单行下方补一行灰色 desc（原型 `5017` 的 `<small>`）。**有意差异**：不加原型的 kind 列（`5019`）、不做条目键盘选中态（面板每次按键重建，hover 色即等价 `.item:hover`）
- [x] **#124 `S.runs`** — `已修复` `P2` — **核实更正**：已有 `run_sessions: HashSet<String>` 按 sessionId 登记运行态（`init_state.rs:100`、`session_phase.rs:15-19`），`busy` 降级为「当前选中会话是否运行」的渲染镜像。**W16 补齐流式侧**：新增 `ui/app/bg_stream.rs`（`StreamAccum` + `stash_stream` / `restore_stream`，派发 J47），`session/update` 的增量按 sessionId 分流——当前会话进 `streaming` / `streaming_reasoning`，**切走的会话攒进 `bg_streams`**（不动当前界面的滚动与状态栏），`select_session` 切走前 `stash_active_stream` 收走预览、切入后 `restore_stream` 原样回填；`session/prompt` 回执同样按会话归属取缓冲，**后台轮次只取走缓冲、不往当前会话消息列表塞**（正文内核已落库，切回时 `load_messages` 取到），状态栏另起「后台会话本轮结束 / 出错」文案不冒充当前会话。断开重连与 `session/close` 一并清 map。**登记口径**：后台会话的 `session/tool` 卡仍不实时渲染（`context_tool_status.rs` 维持忽略非当前会话，切回时由内核重载），这是视图侧无实时工具流数据源下的既定做法。
- [x] **#125 `S.project`** — `已修复（W15 核实更正）` `P2` — 本仓 `active_project` 就是原型 `S.project` 的等价物：会话列表由内核按 `projectId` 返回（`session/list` → `list_sessions_in_project`），切换项目走 `project_switch` 后重新拉取。原型额外的 `projByIndustry`（各行业最近项目）只服务**行业页**的「切回上次项目」，不属于会话 Tab 口径，本清单不收
- [x] **#126 `session.state` 每会话独立** — `已修复` `P0` — W10 升为已修复：原降级的唯一理由是两处残留只看当前会话，现头部状态点（#19）与 rail 徽标 `needs_input_count()`（#137，W1）均已同源。主体属实——`phase_for_session` + `run_sessions` + `PermissionItem.session_id` 已落地，内核 `permission/request`（`ask.rs:61-72`）与 `permission/requests`（`permissions_grants_requests.rs:165-177`）均带 `sessionId`，分组 / 徽标 / 筛选同源（`helpers_view.rs:42-65`）
- [x] **#127 `approval.status` / `change.confirmed`** — `已修复（W15 核实更正）` `P2` — 两端都已有等价物：授权卡的已裁定文案完整实现（`message_card_simple.rs:216-221`：已允许一次 / 本会话已允许 / 超时 · 按拒绝处理 / 已拒绝），`permissions` 队列承载 pending；改动侧 `change_dirs.state` 是 `approved/rejected/pending` 三态，比原型的 `confirmed` 布尔更细（已确认/已驳回/待确认都能显示），#84 预览弹窗与检查器改动页都按它渲染。**无缺口，未改代码**
- [x] **#128 `session.specId`** — `已修复（W14 核实更正）` `P2` — 原判「无会话级绑定状态」**已过期**：W7 起 `chain/session_progress` 回执的 `specId` 就落在 `overlay.spec_bound`（`session_lifecycle.rs:107-149`，切会话/绑定后刷新），Spec 选择器用它标「当前绑定」；本波把页头 Spec pill 的高亮判据也切到这个会话级 id（#24），不再靠 `ind_import_status` 文案启发式。**会话列表项仍不带 specId**（原型只在 `cur()` 的页头用），属实现形态差异，不是缺口
- [x] **#129 `session.packRev`** — `已修复（W13）` `P2` — 新 `ui/industry_rev.rs::pack_rev_badge(pinned, project_rev) -> Option<(文案, 是否可升级)>`（+4 单测）：会话未固定修订不显示；`project_rev > pinned` 才算 behind；项目修订未知时只写「固定 rev N」，**不宣称「已是最新」**（拒绝原型 `2981` 的 `|| 1` 兜底）。装配页 `insp-assembly-upgrade` 只在 behind 时出现，按钮文案带目标档「升级到 rev M」（对齐原型 `2985`）；页头升级 pill 换成同一判据（原「有 pinned 就显示」→「behind 才显示」），两处口径自此一致（#31 的刷新条件差异一并消掉）
- [x] **#130 `session.unread`** — `已修复（W24）` `P2` — 原判「视图侧不可达」是 **D1 冻结期**的结论（当时确实零痕迹且不动内核）；D1 于 2026-12-05 全面解除后按原方案补齐三件套：schema **v22** 加 `sessions.last_read_at` 游标 + 新 RPC `session/mark_read`（`endpoint/dispatch/session_lifecycle.rs` → `Store::mark_session_read`）+ `session/list` 出参 `unread_count`。**未读口径**：`role != 'user' AND created_at > last_read_at`（严格大于，同秒落库的回复算已读——宁少一个红点，也不要在用户刚打开的会话上凭空多一个）；游标 `NULL` = 从未打开、全算未读，故 **v22 迁移把旧数据回填成 `updated_at`**，否则老库一升级会话列瞬间全是红点。`mark_session_read` **只写游标不碰 `updated_at`**——否则每点一次会话都把它顶到列表最前。视图侧：`SessionItem.unread_count` → `ui/session_unread.rs::unread_badge`（纯函数，选中会话与 0 一律不显示、99 封顶「99+ 未读」），上报点两处——`select_session`（打开即已读，徽标本地先归零不等列表刷新）与本轮结束（**仅当该会话仍是当前选中**才补标，切走的会话留未读）；上报失败按次要失败 `ignore_with_log` 降级，不打断会话切换。**不用 `message_count` 冒充未读数**（原文这条约束成立，本波也确实没走那条路）。

### 核实新增（4 项，2026-12-04）

- [x] **#136 改绑会话目录的界面入口丢失** — `已修复（W9）` `P1` — 装配页「工作目录」字段下补 `insp-dir-rebind`「改绑目录…」，直接调既有 `open_rebind_dir_modal(cx)`（作用于当前选中会话），不新增 RPC；命令面板入口保留
- [x] **#137 rail「待确认」徽标未按会话归类** — `已修复` `P1` — 抽出纯函数 `pending_session_count()`（去重非空 `session_id`，跨会话统计）+ 3 个单测，`needs_input_count()` 委托之（2026-12-04，W1 / J1，本地模型派发）
- [x] **#138 `ModalKind::SessionProject` 无打开入口（死代码）** — `已修复` `P2` — W2 修复（D2 裁定删除）：整条死代码链已删 —— `types/session.rs` 的变体、`overlay_render.rs` 的分派分支、`menu_render.rs::render_session_project`、`project.rs::switch_session_project`（留着会 dead_code）；全仓已无引用
- [x] **#139 授权僵尸卡片（视图侧已修，内核侧残留）** — `已修复（W23）` `P1` — 视图侧早已修好：`rebuild_permissions()` 先 `permissions.clear()` 再逐条 upsert（`ui/app/settings.rs`），`refresh_pending_permissions()`（调既有 RPC `permission/requests {"state":"pending"}`）挂在两处——`reply_permission` 的 `Err` 分支（**不猜内核中文错误文案**）与 `KernelEvent::Reconnected` → `load_persisted_state`（`init_task.rs`），僵尸卡片在**重连时**被清掉。
  **内核侧残留本波收口**。复核后先更正登记：`permission/resolved` 并非「从未实现」——`permission/ask.rs` 的超时/取消路径一直在发、视图 `init_task.rs` 也一直在消费；真正缺的是**广播**。落地：`Broker` 新增进程内广播总线 `out: broadcast::Sender<String>` 与 `subscribe()`（`permission/notify.rs`，形状照抄编排 outbox），`reply` 成功后与超时/取消收尾都把 `permission/resolved` 推给**每一条**已连 WS（`endpoint/ws.rs` 每连接一个接收端），`reason` 扩为三值 `resolved` / `timeout` / `cancelled`。于是「A 窗口点了允许、B 窗口的卡片永久挂着」当场收敛，不再只能等重连；无订阅者时通知直接丢弃——终态已落库，重连时 `permission/requests` 会重新拉齐。**启动过期（`Broker::with_store`）仍不推帧**：它早于 `open_port()`，那一刻不可能有连接，W18 的这条判断依然成立，靠「首个 `permission/requests` 永不返回脏 pending」收敛。
  测试：`permission/tests_notify.rs`（reply 广播到达每个订阅端 / 未知 id 不广播 / 无订阅端不报错）+端到端 `tests/permission_notify.rs`（两条真实 WS：A 裁定 → B 收到 `permission/resolved`）。运行态复现与证据见 r3 §16.6.6；实施与教训见计划文档 §30

> 已裁定建议（2026-12-04，依据 §16.6.6 实测）：跨会话 pending **不按会话过滤**，改为卡片补会话标识 + 点击跳转；
> 若改为过滤，必须同时修 #137（rail 徽标按会话统计），否则出现「会话显示待确认但面板无卡片」的死锁。
> 服务端 `permission/requests` 的 `sessionId` 参数属可选优化（实测当前传入被忽略）。

### W27 对标新增（1 项，2026-12-05）

- [ ] **#140 跨会话待批收件箱 + 未批计数** — `缺失（本期不做，挂账）` `P2` — 对标 Termdeck 的待批**三入口**（会话流卡 / approval inbox / 推送，见 `docs/research/agent-ux-benchmarks.md` §1.1）：本仓只有会话流卡 + 连接级授权面板，**没有跨会话的聚合入口，也没有未批角标**。数据侧其实齐了——`permission/requests` 返回的就是**跨会话**的库内事实（#139 已核实「不按会话过滤」），`permission_requests` 表有 `state='pending'` 可数。缺的纯是视图装配：一个一级页/浮层把 pending 按会话分组列出 + 点击跳到该会话（复用 #100 的 `OpenSession` 路径）+ rail 未批计数。
  **不在本期做**的理由：① 与 #50① 同属「审批可见性」，倒计时刚落地，先把一条链路跑稳；② 与 #137 有耦合——rail 那个「待确认」徽标已经按会话去重统计，收件箱角标必须与它同一个口径，否则两处数字打架（同 §16.6.6 那条死锁裁定）；③ 推送入口属另一条能力线（外部通知通道本仓没有），不在本条目范围内。
