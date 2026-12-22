# apiarist 开发需求指南

> 现行 FR / NFR 基线 · 2026-12-14 校对，2026-12-15 更新知识投影，2026-12-19 按 V2.20 定稿增补需求与交付（REQ）、内容页（SHELL）、角色管理（MODEL）与智能接入（CAP）条目并澄清 NFR-M2。配套[原生 UI 现状](ui-specification.md)、[V2.20 设计定稿](ui-v2.20.md)与 [V2 目标](ui-v2-contract.md)。
>
> 原生功能状态沿用 2026-12-12 的源码盘点，并按后续平台与文档变更校正；不是本轮逐条重测的报告。开发时核对当前提交和环境，不以标记替代验收。

## 0. 元信息与真值层级

本文档回答三个问题：**apiarist 要做什么（需求）、做到哪了（现状）、以谁为准（真值）**。

- 现状：实现、测试和可复现观察。代码和目标不一致时登记差异，不改写目标掩盖缺口。
- 目标：最新用户裁定、有效 ADR、本文和 V2 交互要求。原型示例不是业务事实。
- 历史资料：依[文档地图](../README.md)按需追溯，旧 FR 同号不保证同义。

状态词表（本文与 UI 功能说明通用）：

| 标记 | 含义 |
|---|---|
| 【已实现】 | 既有盘点认定该条行为有实现依据；验收须按当前提交复测并附证据 |
| 【部分实现】 | 主链路已落地，存在已登记的缺口（缺口在 §10 OPEN 清单登记） |
| 【已裁定未实现】 | ADR/用户裁定了方向但代码未落地（缓行、后置或规划中） |
| 【未实现】 | 无实现且无裁定，或明确不做 |
| 【数值 OPEN】 | 机制已裁定，量化参数（配额/阈值/保留期）未定，**不得写成产品承诺** |
| 【已实现（机制）】 | 机制层已落地（内核/协议层可用），但产品级闭环（入口、默认启用、UI）未完成 |
| 【已实现（架构约束）】 | 以架构约束形式落地（结构性/编译期保证），非运行时功能 |
| 【已裁定，能力面已齐】 | 已裁定且能力面已齐备，但产品化入口/包装未完成 |

> NFR 表的状态列为自由文本（设计口径/纪律/UNKNOWN 等），不受本词表约束；如使用词表标记，必须取自上表。

## 1. 引言

### 1.1 目的

本指南是 apiarist 产品的现行需求基线，供三类读者使用：

- **开发者**（含本地模型任务卡派发）：动手前确认「要做什么、以谁为准、门禁是什么」；
- **验收者**：按各域验收标准与 §7 验收基线核对交付；
- **文档维护者**：按 §8 真值指南判断旧文档是否可引用。

### 1.2 范围

覆盖 apiarist 全部十一个功能域（§4）与非功能需求（§5）、治理流程（§6）、验收基线（§7）。UI 层面的逐视图规格不在本文，见配套文档 [ui-specification.md](ui-specification.md)。

### 1.3 参考标准

- ISO/IEC/IEEE 29148（需求规格说明的完整性与可验证性要求：每条需求可编号、可追踪、可验收）；
- 本仓既有方法论：AGENTS.md（门禁与编码纪律）、`docs/design/rust-test-authoring-spec.md`（测试标准）、`docs/design/tech/13-nfr-testing-traceability.md`（NFR 追溯）。

### 1.4 术语

| 术语 | 定义 |
|---|---|
| 内核 / L1 | `apiarist serve` 运行的本地服务，持有 SQLite 业务账本与裁决权 |
| 视图 / L3 | `apiarist-view`，GPUI 单窗口工作台；与原型的「L2 托盘」不同，托盘层从未实现也不再规划 |
| 会话工作区 | `data_dir/workspaces/<session_id>`，自动分配的工作区示意；实际目录可改绑（ADR 0006） |
| scratch / artifact | 两类主要产物：临时产物（配额内、会话结束转冷归档）与用户保留成果（免自动淘汰） |
| 写意图 | `write_intents` 表：目录外写入的登记-仲裁机制（lease + FIFO 排队，ADR 0013 D1） |
| 收件箱 | 破坏性操作的决策队列：申请 → 人工裁定 → 执行（ADR 0013 D3） |
| 编排 | 产品运行时多 agent 协作：scope/task/worker/DAG/定时（ADR 0019/0020/0022） |
| worker | 编排派发的执行体，按 scope 选择隔离方式；文件、完成声明、核对结论需分开检查 |
| 授权记忆 | 按路径前缀/类别的会话级放行记忆，落库、跨重启 opt-in、可撤销（U17、ADR 0013） |
| 档位（contract tier） | 工具调用契约档位 generic/qwen3_strata，按端点隔离（ADR 0008） |
| 需求 / 交付轮次 | 项目内可追踪的目标范围（需求）与围绕该范围的一次交付提交（轮次）；补证增加轮次，改目标或验收条件先确认修订，另起需求获得新编号 |
| 交付检查 | 提交验收前对交付清单、强制规则、证据有效性与豁免的统一复核；与验收决定分开，旧入口不得绕过 |
| 内置浏览器内容页 | 原生 GPUI 壳内的受管网页内容页（网页预览、元素选取、引用到会话）；它不是应用壳，也不授予 Agent 操作权限（ADR 0003 D2 口径澄清、O22） |

## 2. 总体描述

### 2.1 产品定位

apiarist 是**单用户本机 AI 工作台**：一个原生 GUI 挂载本地状态库与模型端点，把「会话—资产—审计—编排」收进同一条可追溯链路。一句话定位与产品边界见 `docs/product.md` §1/§3（真值源，本文不重复）。

非目标：多用户协作平台、团队流程治理、网页宿主、TUI、随应用内置推理引擎。独立的 OpenAI 兼容模型服务可由用户部署在同机、局域网或云端。

### 2.2 架构与部署形态

- 三 crate：`apiarist-core` 提供内核和客户端库；`apiarist-cli` 生成 `apiarist` 二进制，包含 `serve`；`apiarist-view` 是 GPUI 客户端。
- 通信：loopback WebSocket 上的 JSON-RPC 单通道，见[架构 §2](../architecture.md)和[接口目录](../integration/manifest.json)。
- 数据：内核独占业务写入，视图持布局、快照和事件游标；数据根与配置优先级见[运行手册](../operations.md)。
- 生命周期：正常关窗经 `kernel/shutdown` 关闭自拉内核，已存在的外部内核保持运行。异常退出按平台验证。

### 2.3 用户与环境

- Ubuntu 26.04 和 Windows x64 MSVC 各有原生构建入口；macOS 后续。以 ADR 0023 D9 为准，测试证据分平台记录。
- 目标设备内存 8–16 GB；内存曲线未实测（§10 OPEN）。
- 模型端点通过私有配置接入；常规单轮输出预算 32768 token，例外仅按 AGENTS §3 执行。

### 2.4 约束与假设

- 单用户并不代表所有输入可信。客户端自报信息、工具结果和网页内容不授予权限，裁决在内核。
- ACP 批准弹窗是 advisory 不是安全边界；内核自己执行检查（security.md §1）。
- 文档一致性检查不是安全验证；「模型会自己清理」不是治理手段（security.md §9 负需求清单）。

## 3. 需求标记约定

- 功能需求 `FR-域-序号` 与非功能需求 `NFR-类别序号` 在本文定义。旧底稿的同号条目不保证同义（如旧 FR-SHELL-04 为内核浮层，现为状态条）。历史资料按来源与原句追溯，不按编号关联。
- 每条需求给出现状标记 + 真值来源。来源写法：ADR 编号 / 文档路径§节 / 代码路径 / 测试名。
- 「验收标准」一句话可判定；数值 OPEN 的项验收标准只约束机制不约束数值。

## 4. 功能需求（按域）

> §4 描述原生基线；11 个入口、五页签检查器、行业五页签不是 V2 验收条件。迁移要求见 [V2](ui-v2-contract.md) 与 §9。

### 4.1 工作台外壳（SHELL）

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-SHELL-01 | 标题栏全视图可用；行业·项目胶囊是切项目唯一常驻入口 | 【已实现】 | 任意一级视图显示当前行业·项目；点胶囊出切换模态 | `shell/types.rs` ProjectCapsule；ui-spec §2.1 |
| FR-SHELL-02 | 内核停机遮罩与重启入口；回读已保存会话与资产 | 【已实现】 | 停机遮罩盖住操作面；重启后历史完整 | `ui/render.rs` L146–212；MVP S9 |
| FR-SHELL-03 | 关窗按内核归属处理；断线按事件游标增量续接，批准类事件不重放 | 【已实现】 | 自拉内核正常退出、外部服务仍可查询；游标超前回退全量 | `event_recovery.rs`；ADR 0007 |
| FR-SHELL-04 | 状态条九态分类（Offline/Quota/Conflict/Error/Loading/Pending/Closed/Empty/Info）各配颜色与提示语；断连出「重新连接」、配额不足出「切换模型」 | 【已实现】 | 状态文案与颜色映射唯一 | `ui/render.rs` L12–95 |
| FR-SHELL-05 | 宽窗 rail 三组 10 项 + 底部固定 Settings，≤630px 为底栏四项与更多七项，共 11 视图入口 + 三个琥珀徽标（待确认会话/收件箱待决/编排运行中）；徽标计数按项目不跨项目聚合 | 【已实现】 | 徽标数与当前项目数据一致 | `shell/types.rs` GROUPS；`shell/rail.rs` bottom_rail |
| FR-SHELL-06 | 切项目刷新全部关联视图（会话/资产/知识/编排/收件箱计数） | 【已实现】 | 切项目后各视图数据同源刷新 | `select_project` 各视图 chips；场景 01 · [工作台基线](../research/workbench-v2-baseline.md) |
| FR-SHELL-07 | 命令面板（Ctrl+K）可达全部一级视图与关键动作；命令标注来源（内置/Skill/插件）；副作用命令遵循授权 | 【已实现】 | 22 条内置 + 贡献命令；见 ui-spec §5.1 | `palette/mod.rs`；ui-spec §5.1 |
| FR-SHELL-08 | 视图态落盘恢复：tabs/active/窗口几何/事件游标/两栏折叠/排序档；与内核 session/list 对齐前不写盘 | 【已实现】 | 重启后恢复布局；失效 tab 被修剪 | `view_state/store.rs`；U18 |
| FR-SHELL-09 | 窄屏断点：视口 <1180px 收起检查器，≤880px 收起会话列，≤630px 导航移至底部；手动折叠只记用户意图不覆盖断点判定 | 【已实现】 | 断点行为可预期 | `shell/types.rs` inspector_visible_at · [窄窗验收](../research/workbench-v2-navigation.md) |
| FR-SHELL-10 | 中文 IME：组合期快捷键让路（Enter 不触发发送） | 【已实现】 | IME  marked 期间 Enter 不发送 | `ui/composer_ime.rs`；ADR 0005 G2 |
| FR-SHELL-11 | 页面标签与内容页管理：每个项目固定一个不可关闭的工作台；浏览器页与文件页各有稳定标识、可多开并保留独立状态；切页、关页与切项目不触发保存、执行或发送，也不串用上一项目的标签或引用目标 | 【部分实现】 | view-state v2（按项目 `pages`/`activePage`，v1 兼容）；页面栏固定工作台 + `file:<assetId>` 文件页、重开定位已有页、关闭回退、dirty 关闭确认；切页 / 切项目隔离且无写 RPC；浏览器页暂缓 | `view_state/{types,pages,store}.rs` · `ui/types/pages.rs` · `ui/app/page_{actions,bar_render,file_render}.rs` · 场景 `31-page-tabs-file.json` · [V2-03 卡](../design/v2-03-page-tabs-view-card.md) |
| FR-SHELL-12 | 内置浏览器内容页：作为原生壳内的独立内容页提供地址导航、前进后退、页内筛选与元素选取；选取控件不触发原网页动作，引用先预览再追加到选定会话草稿；网页进程不继承项目数据与授权，打开网页不授予 Agent 读取或操作权限 | 【未实现】 | 同一地址两页互不影响；选取分页或导出按钮不翻页不导出；取消引用不写入草稿；未授权时 Agent 不能读取或操作网页 | V2.20 §2 · [ADR 0003 D2 口径澄清](../decisions/0003-native-gui-and-reference-only.md) · [ADR 0036](../decisions/0036-embedded-browser-content-page.md) · NFR-S15 · O22 |
| FR-SHELL-13 | Markdown 分栏编辑与引用：原文、分栏、预览三视图与滚动联动；选段引用到会话草稿；普通草稿与 Skill/Spec 编辑稿分开保存；文件身份、修订、路径或原文不匹配时禁止静默覆盖并保留两侧内容 | 【部分实现】内核 `asset/read` / `asset/save` 冲突检测已落；视图文件页只读正文改走 `asset/read`（不直接读盘）、只读页 `Ctrl+S` 不发 `asset/save`；三视图与同步编辑稿待后续卡 | 分栏即时预览；未保存关闭需确认；外部写入冲突保留草稿与差异；隐藏页不响应保存快捷键 | V2.20 §2/§9.1 · ui-v2-contract §2「页面标签、浏览器与文件预览」· O25 · `assets/text_io.rs`、`asset/read`、`asset/save`（V2-03/V2-08 卡） |

### 4.2 会话与对话（SESS）

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-SESS-01 | 会话列按项目过滤；搜索匹配名称/模型/目录/id；四档筛选（全部/待确认/进行中/空闲）+ 三档排序（落盘）；阶段判定：有 pending 授权 > 运行中 > 空闲 | 【已实现】 | 会话列严格限定当前项目且分组准确 | `session_render.rs`、`session_phase.rs`；场景 18 |
| FR-SESS-02 | 新建会话绑定当前项目行业，目录冲突校验；无项目也可开聊（自动分配工作目录，产出仍进资产账本） | 【已实现】 | 目录冲突被拒；S10 路径可用 | 历史底稿 §6.3；mvp-baseline S10 |
| FR-SESS-03 | 会话头部：阶段点、重命名、模型 pill、上下文用量、目录/Spec/改动/临时资产四枚 pill；pill 只展示与跳转，不发 RPC | 【已实现】 | 头部状态与内核快照一致 | `session_render.rs` L121–137；场景 18 |
| FR-SESS-04 | 消息卡 7 类（User/Assistant/Plan/Tool/Approval/System/Text）；未知 kind 退化为纯文本不吞消息；skill/spec/dispatch/verify/summary 五类已裁定降级纯文本 | 【已实现】 | 五类退役 kind 不得再有专用卡（有守卫测试） | `message_cards.rs`；§26.1 裁定 |
| FR-SESS-05 | 流式渲染：增量追加不整段重排；生成中气泡带光标；busy 时发送键变「插话」，走单 RPC `interrupt:true`（内核先收活跃轮至多 10s 再执行） | 【已实现】 | 插话不依赖 cancel+重发两次往返 | `composer_draft.rs` L99–131；技术分册 13 的 NFR-08 |
| FR-SESS-06 | 思考块/工具卡折叠展开态挂消息项；工具 ARGS/RESULT 按 2 空格缩进重排，解析失败原样展示 | 【已实现】 | 展示层不猜内容不丢内容 | `message_cards.rs` #47 |
| FR-SESS-07 | 输入区配置条：模型/契约档位、实际生效思考强度（与所选不一致时标注）、温度四档、MCP 统计、安全档、授权档分段 | 【已实现】 | 配置显示实际生效值而非用户原始选择 | `session_render.rs` L94–115；ADR 0008 |
| FR-SESS-08 | 斜杠菜单：`/` 开头触发；内置 10 条（描述以内核 HELP_TEXT 为底本，其中 7 条经改写/截断）+ 能力贡献命令；确认只回填不代发；渲染上限 12 条 | 【已实现】 | 场景 15/16 覆盖 | `palette.rs` L121–165 |
| FR-SESS-09 | 授权三档（allow_once/allow_session/deny）走 `permission/reply`；卡片就地落档终态；失败按 pending 重建无僵尸卡；倒计时以内核 `expiresAt` 为事实，视图只读不回算 | 【已实现】 | 超时 300s 内核判否；客户端超时严格大于 300s | `permission_panel.rs`、`approval_settle.rs`；AGENTS.md §4 |
| FR-SESS-10 | 授权记忆：按路径前缀/类别，随会话落库、跨重启默认不续用（显式 opt-in）、可撤销写审计、会话删除级联清理 | 【已实现】 | 撤销即时生效 | U17、ADR 0013；场景覆盖于收件箱/设置 |
| FR-SESS-11 | 受控文件工具跨会话写入先于授权硬拒绝 | 【已实现】 | 不提供批准旁路；脚本残余风险另见 NFR-S14 | `gate_fs` / `is_other_session` |
| FR-SESS-12 | 检查器五页签（装配/资产/改动/授权/能力）；全部计数来自内核快照，不是第二状态库 | 【已实现】 | 页签计数与内核一致 | `inspector_data.rs`；场景 04 |
| FR-SESS-13 | 结束会话：二次确认 → 全量冷归档 + 资产清单；归档后可从归档视图恢复（不复活过期授权）；归档后拒收新消息 | 【已实现】 | 恢复不复活授权 | 历史底稿 §6.9；场景 11、17 |
| FR-SESS-14 | /rewind 会话回滚、/fork 会话分叉（消息前缀复制、dedup_key 不复制） | 【已实现】 | 回滚快照锚定当前 revision | D3 卡；mcode 台账 D3 |
| FR-SESS-15 | 输入草稿不承诺跨重启恢复 | 【未实现】跨重启恢复 | 恢复布局不代表恢复草稿 | ADR 0014；O4 |
| FR-SESS-16 | 大 diff 虚拟渲染 / 消息虚拟列表 | 【部分实现】 | 万级消息不阻塞未实测 | 技术分册 13 的 NFR-07/09；见 §10 |

### 4.3 项目资产（ASSET）

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-ASSET-01 | 资产视图三段树（项目仓库/workspaces/archive）+ 列表 + 详情三栏；切项目联动刷新 | 【已实现】 | 归档段节点只读语义 | `asset_render.rs`；场景 06 |
| FR-ASSET-02 | 筛选可叠加：状态五档（含全部）/类型六档（含全部）/排序三档/会话 chips + 检索（显式提交口，不逐字查库）；分页每页 50 条 | 【已实现】 | 空态有引导文案 | 同上 |
| FR-ASSET-03 | 行内动作按状态条件出现：scratch→保留/归档，artifact→归档，archived/deleted→恢复，非墓碑→申请删除（红） | 【已实现】 | 「申请删除」进收件箱流而非直接删 | `asset_action`；ADR 0013 D3 |
| FR-ASSET-04 | 删除一律软删除 + 回收区（可回滚窗口），不得直接 unlink；删除写审计含前后状态 | 【已实现】 | 回收窗口数值【数值 OPEN】 | security.md §5；ADR 0013 |
| FR-ASSET-05 | 详情回答四问（目的/来源/修改记录/可删除条件）；引用信号可追溯；时间线 append-only | 【已实现】 | 未填目的显示「（未填写）」 | `render_assets_detail` |
| FR-ASSET-06 | 文本资产内联编辑：写意图 + 审计；非文本或 >200KB 显示提示不出编辑钮 | 【已实现】 | 视图层不得直接落盘 | `asset_save_text`；ADR 0004 |
| FR-ASSET-07 | 会话产出自动登记 scratch 资产（write_file 成功后，同路径幂等，>16MB 跳过；无 root_dir 时边界退会话工作目录） | 【已实现】 | 账本自动出现产出文件 | mvp-baseline §3 第 4/5 条 |
| FR-ASSET-08 | 状态机：artifact 免自动淘汰；会话结束不弹删/留判定；物理清除需「零引用+超保留期+容量触顶」三重条件，淘汰前聚合汇总可一键延期 | 【已实现（机制）】 | 数值【数值 OPEN】 | ADR 0013、U17；security.md §3 |
| FR-ASSET-09 | 容量触顶产生收件箱 notice；配额数字仅演示口径 | 【数值 OPEN】 | 2GB/30 天等数字不构成承诺 | product.md OPEN；settings 免责声明 |
| FR-ASSET-10 | 资产预览插件插槽 `asset-preview`（只读贡献，不改资产状态） | 【已实现】 | 贡献不获得写句柄 | `render_contributed_views`；ADR 0015 |

### 4.4 行业包与需求链路（IND）

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-IND-01 | 行业视图五页签：基座契约/行业包/项目实例/需求链路/检查工具；面包屑「{行业包} · {项目} · rev N」 | 【已实现】 | 页签态属视图态 | `ind_header.rs`；场景 12 |
| FR-IND-02 | 基座契约页区分「内核提供」与「行业包声明」，接入步骤标注声明 vs 内核校验 | 【已实现】 | 声明 ≠ 授权 | `ind_base.rs`；ADR 0011 |
| FR-IND-03 | 包修订机制：编辑生成草稿、发布 rev+1 写历史、已加载会话固定旧 rev、升级显式触发、放弃草稿不影响正式修订；「自动跟随修订」开关 | 【已实现】 | 发布不热更新运行中会话 | `ind_pack_actions.rs`、`ind-auto-follow`；U18 |
| FR-IND-04 | 导入先 schema 校验、预览→确认两段式；已存在 id 生成草稿不覆盖正式修订；导出剥离草稿且往返一致 | 【已实现】 | 导入拒绝非法 schema | `ind_pack_io.rs`；`ind-import-preview/confirm` |
| FR-IND-05 | 删除为软删除；绑定中的包不得删除（project_count==0 才出删除钮）；「已删除」分区可恢复 | 【已实现】 | 历史会话装配仍可解析 | `ind_pack_actions.rs` L142–148（删除钮门控判定）；`ind_pack_list.rs` L142–165（ind-pack-list 容器与页头文案） |
| FR-IND-06 | 项目实例：项目目录全局唯一；不能创建无行业项目（空库自动绑内置「通用底座」包）；项目「归档申请」走收件箱审批流 | 【已实现】 | `ind-proj-archive-{id}` 进收件箱 | `ind_project_card.rs` L176–192；mvp-baseline §3 |
| FR-IND-07 | 需求链路八段（意图→计划→执行→证据→授权→改动→资产→追溯）；映射由内核外键提供，视图不自建；段卡可跳转对应视图；EVIDENCE 段区分「证据通过/待补证据」 | 【已实现】 | 完成状态需退出码背书，不采信 Agent 自述。O21 关联提议不推进正式链路 | `ind_chain.rs`、`chain_view.rs`；LoopForge 融合裁定 |
| FR-IND-08 | 检查工具（toolgen）：生成只进草稿；逐工具预检、试跑、提交；试跑通过并获用户批准才生效，不代表 OS 级沙箱已启用 | 【部分实现】 | 试跑结果落库为前置（设计问题未闭环） | `ind_toolgen.rs`；mvp-baseline §4 |
| FR-IND-09 | 阶段推进规则（verified 裁决数 → 阶段序号）为内核自定策略 | 【数值 OPEN】 | 需产品确认 | mvp-baseline §4 |

### 4.5 知识投影（KN）

01–06 对应已有能力及其缺口。07–15 已在旧底稿使用，保留空号。16–21 为 [ADR 0024](../decisions/0024-knowledge-current-tree.md) 的开发目标，按[技术分册 18](../design/tech/18-knowledge-current-tree.md)逐项验收。[K01](../design/tech/19-knowledge-k01.md) 已记录 O17–O19 产品裁定与验收约束。实现进度仍以逐项验证为准。

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-KN-01 | 知识投影按项目隔离；概览四摘要卡（源文档/生效快照/待裁定/已撤销）+ Spec chips + 知识卡三栏 | 【已实现】 | 指标可解释、点击可看明细 | `kn_overview.rs`；场景 13/26 |
| FR-KN-02 | 快照只读；同一需求最多一个生效快照；撤销≠删除，历史全保留；派生写审计；锁定不改源文档 | 【已实现】 | 快照行显示 hash 前 12 位与 claim 计数 | `kn_snapshot.rs`；ADR 0021 |
| FR-KN-03 | 派生动作三态互斥（锁定/重新派生/撤销锁定），一律先经确认弹窗再发 RPC | 【已实现】 | 场景 27/28 覆盖动作态与确认弹窗 | `render_kn_snapshot_buttons` L160–253 |
| FR-KN-04 | 源文档编辑走写意图与审计；保存标 dirty 不自动派生 | 【已实现】 | dirty>0 摘要卡 WARN | `kn_source.rs` |
| FR-KN-05 | 内容定稿与 W1 真值分开。知识页与需求链路共用未定稿口径 | 【已实现（机制）】 | 已定稿可被否定。`confirmed_count` 仍计定稿，不能当作有效确证数。无裁决行视为未验证 | ADR 0021、`state/selects_runtime.rs`、`knowledge/verdict.rs` |
| FR-KN-06 | 逐条追溯出处，校验来源变化。[K02](../research/knowledge-k02-acceptance.md) 已接通结构化建卡与裁决读时核验，原生逐句追溯待实现 | 【部分实现】 | 从结论回到对应版本的证据片段。缺失时明确提示，依赖活源的结论随源变化失效 | ADR 0021 U-9、O17、`state/knowledge_provenance.rs` |
| FR-KN-16 | 按项目、需求和问题展示当前树，跨会话保持问题身份。[K03](../research/knowledge-k03-acceptance.md) 已验证内核稳定节点、改名与移动。[K05](../research/knowledge-k05-acceptance.md) 已按项目回读单 Spec 当前版，[K09](../research/knowledge-k09-acceptance.md) 已支持按 Spec 独立发布与同项目只读引用，[原生页](../research/knowledge-native-acceptance.md) 已接 Spec 切换和引用管理，支持[非根叶节点拆并](../research/knowledge-reshape-acceptance.md) | 【部分实现】 | 打开项目只看各节点现状。改名不丢链接，同名跨项目不串读，未改节点保留有效依据 | U22、分册 18 §2 |
| FR-KN-17 | 分列目标、实测能力、适用条件、缺口及当前文档、代码和资料。[K03](../research/knowledge-k03-acceptance.md) 已验证内核逐句判定、争议与父摘要，[K04](../research/knowledge-k04-acceptance.md) 已验撤证即时屏蔽 | 【部分实现】 | 目标改为跨页而仅验证单页时，同时呈现目标与限制。过期、冲突或证据缺失时收窄父子结论 | ADR 0021、分册 18 §2 |
| FR-KN-18 | 持续整理会话、调研与交付变化，按问题审阅和采纳差异。[K03](../research/knowledge-k03-acceptance.md) 已验证内核手动提案与逐项采纳，K05 已接原生整理和单项决定，[K08](../research/knowledge-k08-acceptance.md) 已接明确授权的会话原话、材料和执行卡，按规则生成待审提案。原生页已接会话提案授权和忽略恢复，仍需指定节点。无节点的手动需求来源另见 O21 | 【部分实现】 | 质疑保留原话，模型建议不自动确证。可仅采纳一项，重复或晚到提案不覆盖新决定 | U22、分册 18 §3 |
| FR-KN-19 | 派生当前目录和节点正文，按一致版本读取并可恢复。[K04](../research/knowledge-k04-acceptance.md) 已验证内核显式发布、可核验派生目录与重建。原生页已接版本快照预览、确认导出与冲突阻断 | 【部分实现】 | 同源改判也更新，未变内容可复用。写盘失败无半版，撤销后失效断言不会经缓存复活 | 分册 18 §3、O18 |
| FR-KN-20 | 知识页、主会话与编排任务从同一当前结果按需取用。[K06](../research/knowledge-k06-acceptance.md) 已对照新会话出站请求，[K07](../research/knowledge-k07-acceptance.md) 已核对续聊和编排请求，编排授权现走 RPC | 【部分实现】 | 新会话和 worker 读到纠正后的结论及限制。检查最终请求，默认不带过期正文，权限不足不泄露 | ADR 0020、分册 18 §4、O19 |
| FR-KN-21 | 逐句查看依据、改判原因和前序版本，可返回当前问题。[K04](../research/knowledge-k04-acceptance.md) 已验证内核指定版本回读、今日有效性与当前原文核验，K05 已接历史返回和逐句原文。原生页已列出拆并后的旧链接去向，真实内核联调验证旧版保留与旧裁决失效 | 【部分实现】 | 历史保留当时判断，另标今天的失效情况。追溯后继续问现状，旧路径不作为依据 | U22、分册 18 §4 |

### 4.6 任务编排（ORCH）

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-ORCH-01 | 编排按项目隔离；无会话项目也可发起；scope 卡（状态/终态计数/并发/join 语义/mode）+ 参数坞实时生效不改终态 | 【已实现】 | 跨项目不可见任务内容 | `orchestration_render.rs`；场景 10/23 |
| FR-ORCH-02 | 租约与进度预算双时钟；等授权时预算挂起不误杀；终态停止计时；重试新 epoch | 【已实现】 | 剩余预算显示，无则 ∞ | 历史底稿 §10.4；`budget_remaining_ms` |
| FR-ORCH-03 | worker 上下文与父会话隔离；worker 免逐条确认但**全程审计**（2026-12-06 用户裁定）；无证据 claim 不进 verified；失败保留产物 | 【已实现】 | final_output 携证据才批准 | 编排台账 2026-12-06 裁定；ADR 0020 |
| FR-ORCH-04 | 「跑一轮 agent」唯一实现 `agent/turn.rs::run_turn`；主会话与 worker 都是适配层，差异走 TurnPolicy/TurnRequest 字段 | 【已实现（架构约束）】 | 循环体内不得出现 `if worker` | ADR 0020；AGENTS.md §3 |
| FR-ORCH-05 | 人工接管：scope 级暂停/恢复/直接接管/交还自动（human 模式徽标）；task 级答题面板（同一时刻至多一个展开） | 【已实现】 | 答题含退出进收件箱路径 | `scope-takeover-*`、`task-answer-*`；场景 21 |
| FR-ORCH-06 | DAG 编排（mode/DAG/双时钟/joinSemantics）与角色路由（2026-12-06 裁定） | 【已实现】 | 场景 24 覆盖 DAG 创建 | `docs/integration/README.md`；编排台账 |
| FR-ORCH-07 | 模型配对：强模型=协调位、快模型=worker 位、禁止角色反转；能力面 = default 端点 + roleBindings + tasks[].model | 【已裁定，能力面已齐】 | 零代码裁定 | ADR 0022 |
| FR-ORCH-08 | 定时作业：归属项目、创建时固定行业包修订（U18）、cron 5 段校验（非法内核拒绝）、暂停不触发、启用中可立即运行 | 【已实现】 | 定时卡显示包修订与下次触发 | `schedule-*`；U18；场景 10 |
| FR-ORCH-09 | 事件日志 append-only、分类筛选（all/terminal/control/suspect/fence/scheduler）、按项目导出、不记敏感值；单次渲染上限 40 条 | 【已实现】 | 导出与界面一致 | `orch_event-*`；历史底稿 §10.7 |
| FR-ORCH-10 | 终态吸收迟到事件；合并窗口一次核对 | 【已实现】 | 旧代次的晚到结果不改新终态 | 编排事件与核对记录 |
| FR-ORCH-11 | 选用 worktree 隔离时，worker 落 `<data_dir>/worktrees/<projectId>/`，合并走审批收件箱人工批准 | 【已实现】 | worktree 不是安全沙箱 | ADR 0019；worktree-collab-spec |
| FR-ORCH-12 | 工作态账本（work_ledger）：append/list/close/supersede 状态机；worker 任务卡有界注入（1500 字符预算） | 【已实现】 | 追加后可回读；替代后旧项不再作为活动事实注入 | 工作态账本与编排 RPC |
| FR-ORCH-13 | 混沌注入（只作用当前项目、每种注入有可观察事件） | 【部分实现】 | 真实故障注入 2/11 种未做 | mvp-baseline §4 |
| FR-ORCH-14 | 消费确认 receipt（幂等键）与轮次边界报告合并、水位补投 | 【已实现】 | 同代际重复收敛幂等 | C4/C5 卡；mcode 台账 |

### 4.7 治理：收件箱 / 归档 / 审计（GOV）

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-GOV-01 | 收件箱：破坏性操作申请进收件箱（全部/需确认/已拦截/提醒/已延期）；批量批准；notice 可延期 30 天；blocked 仅在 action 为 `orchestration.ask` 且有 taskId 时提供「去作答」；拦截不等于可审批 | 【已实现】 | 待决数与 rail 徽标一致 | `inbox_render.rs`；场景 07 |
| FR-GOV-02 | 跨会话写入直接 blocked 不进批准流程 | 【已实现】 | 副题文案明示 | 副题 + `gate_fs` |
| FR-GOV-03 | 归档视图：已结束/已归档会话列表 + 资产清单弹窗 + 恢复（回会话列表） | 【已实现】 | 恢复不复活过期授权 | `archive_view.rs`；场景 11、17 |
| FR-GOV-04 | 审计：只追加；八类动作筛选；导出保留原始字段（`apiarist audit export`）；验证 hash 链（「链完整/链断裂 · 首个坏事件 #N」） | 【已实现】 | 导出可验证 hash 链 | `audit_render.rs`；U20/U21；ADR 0016/0017；场景 08 |
| FR-GOV-05 | 审计脱敏：脚本命令只记 sha256+长度、环境变量只记名称、MCP 参数只记 sha256；密钥不进 UI/日志/审计明文 | 【已实现】 | 连接文件受平台权限保护 | ADR 0016 D5；技术分册 13 的 NFR-15（redact 测试） |
| FR-GOV-06 | 审计告警拆两条：(a) 链完整性告警——`audit/verify {alert:true}` 检出链断裂时向收件箱投递 notice（`alert_broken_chain`）；(b) 容量告警 256MB 预警 / 1GB 强制导出。CLI 子命令为 `audit list/export/verify`（无 `status`） | (a)【已实现】；(b)【已裁定未实现】 | (a) 链断裂必产生收件箱 notice；(b) 阈值可调【数值 OPEN 复核】 | (a) `audit/chain.rs`；(b) U21；ADR 0017 |
| FR-GOV-07 | 回收区按项目/会话查看回滚；L0–L3 生命周期（L3 不可逆必须明示） | 【已实现（机制）】 | 降级条件数值【数值 OPEN】 | ADR 0013；security.md §3 |

### 4.8 能力中心（CAP）

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-CAP-01 | 能力账本：插件/Skill 登记、启用/停用（用户新登记能力默认停用，内置例外按 ADR 0018/0019）、详情（manifest 预览、激活才读完整文本）、编辑 manifest 走写意图 + 重发 register + 审计 | 【已实现】 | 「声明 ≠ 授权 · 授权 ≠ 隔离」常驻文案 | `capability_render.rs`、`cap_detail.rs`；场景 09 |
| FR-CAP-02 | MCP 仅作可选工具来源（client 侧）：延迟披露（tool_search/mcp_invoke）、能力租约（generation + 引用计数）、MCP 卡片标高风险且调用经门控审计 | 【已实现】 | MCP 不获得绕过审计的写句柄 | ADR 0010；B1/C1 卡；技术分册 13 的 NFR-16 |
| FR-CAP-03 | 贡献点体系：命令（FillInput 不代发）、稳定视图插槽（asset-preview/session-sidebar/inspector/governance-drawer）；effect 只映射既有接口且路径限定会话目录 | 【已实现】 | 插件无写句柄 | `contributed_views.rs`；ADR 0015；plugin-and-capability-boundary |
| FR-CAP-04 | 插件体系工程化（Schema + validator + test-vectors、Hooks、凭据租约、远程 MCP OAuth） | 【已裁定未实现】 | 立项规划 plugin-system-plan 阶段 1–5 | ADR 0011/0015；mcode 台账 C6/C7/C8/D4 |
| FR-CAP-05 | 智能接入：从描述目标、导入材料、分析项目、会话提炼提取并查重已有能力，按「需要决定 / 可复用 / 建议新增 / 无法接入」分组审阅；缺正文、标识冲突、未核实服务不得随全选写入；默认保存为项目约定，全局登记另行确认且默认停用 | 【未实现】 | 未确认项不落库；基线过期要求重新比较且不覆盖草稿；保存前无登记按钮；全局登记后默认停用 | V2.20 §8.2 · ui-v2-contract §2「智能接入」· O15/O16 |

### 4.9 模型服务（MODEL）

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-MODEL-01 | 模型视图：端点行（默认标记/base_url/模型清单/在线状态/延迟）+ 单端点探活 + 「检查全部模型」 | 【已实现】 | 探活期间按钮禁用 | `model_render.rs`；场景 14；palette #22 |
| FR-MODEL-02 | 会话级切模型：只影响后续回合；配额不足时状态条给出切换入口 | 【已实现】 | 切换后旧消息不变，另一会话不受影响 | `model_switch.rs`；`cycle_model` |
| FR-MODEL-03 | 工具调用契约档位：generic 档请求体与引入前完全一致；档位按端点隔离（apiarist.toml 显式优先，探测回落 generic）；`session/profile` 显示实际生效档位 | 【已实现】 | 显式档位不被探测覆盖；另一端点保持自身档位 | ADR 0008 |
| FR-MODEL-04 | Provider 统一重试预算（Retry-After/reset 头解析） | 【已实现】 | 可重试错误遵守同一预算，耗尽后停止并呈现失败 | A1 卡 |
| FR-MODEL-05 | 超限处置：大结果落盘归档 + continuation_hint 结构化续读；压缩候选阶梯；前缀布局不变量（窗口冻结） | 【已实现】 | 按续读提示取回余下结果，压缩失败保留可恢复输入 | A3/A8/B2/B3/B4 卡 |
| FR-MODEL-06 | 项目角色管理：按项目维护角色目录（名称、模型绑定、提示词、启用状态、修订），支持新建、复制、停用；任务可显式覆盖模型；派发时冻结有效模型、选择依据与角色修订，停用后旧记录保留、新计划须重选 | 【部分实现】内核角色目录与 RPC 已落；冻结字段、视图与旧绑定迁移待后续卡 | 空名称、重名或空指令不可保存；改角色不影响已创建任务；项目间不串角色；停用角色不出现在新计划选择中 | V2.20 §8.3 · [ADR 0022](../decisions/0022-model-pairing.md) · O24 · `state/project_roles.rs`、`project_roles/`、`orchestration/roles/*`（V2-14 卡） |

### 4.10 治理设置（SET）

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-SET-01 | schema 驱动设置行：bool 开关、数值「−/＋ + 键入框 + 档位预设」（不引滑杆）、单项重置、OPEN 徽标；变更即时生效写审计 | 【已实现】 | 非法输入回退当前值；边界按钮变灰 | `settings_render.rs`；W27f；场景 05 |
| FR-SET-02 | 授权区块：授权列表（kind/scope/server/tool/created）+ 撤销（写审计） | 【已实现】 | 撤销即时生效 | `settings-permissions`；U17 |
| FR-SET-03 | 免责声明常驻：容量与保留期为演示口径，不构成产品承诺 | 【已实现】 | 调节设置前后均能辨认示例与承诺的区别 | 设置视图 |
| FR-SET-04 | 多键事务：`settings_set_many` 单事务落库 | 【已实现】 | 多键中途失败时回读全部为原值 | `settings_set_many` |

### 4.11 需求与交付（REQ）

V2.20 第 06、10 章的目标：需求是项目内的第一等对象，生命周期、修订与交付轮次、交付检查、豁免与脚本授权分别留痕。内核现状已具备需求对象、项目内编号、修订轮次与生命周期决定接口（`chain/requirement/*`，v44 迁移），以及旧需求新增与需求来源提议接口（`chain/requirement/add`、`chain/source/*`，ADR 0029）；交付检查、豁免、脚本授权与视图联动见后续卡（O23）。

| 编号 | 需求 | 现状 | 验收标准 | 真值来源 |
|---|---|---|---|---|
| FR-REQ-01 | 需求对象、来源与建单去重：项目内需求有稳定编号；来源包括直接发起、会话确认卡（用户原话或获准读取的新消息候选）、需求来源条款与变更提议；候选、手动标记与计划引用同一来源身份，确认范围只创建或返回已有需求；另建保留原关联与上游编号；模型不得按置信度直接建单 | 【部分实现】内核需求对象、编号与来源入口已落；视图建单去重待后续卡 | 同一来源从任意入口确认只得到一个编号；只确认范围不派发任务；相同标题或其他消息不自动合并；已另行关联或锁定时回读并提示 | V2.20 §6.1 · ui-v2-contract §2「确认来源并建单」· ADR 0029 · `chain/requirement/add`、`chain/requirement/{create,list,get}`、`chain/source/*`（V2-10 卡） |
| FR-REQ-02 | 需求生命周期与验收决定：已发起 → 进行中 → 待验收 → 已终结 → 已归档；状态只由用户确认、提交、退回、终结与归档改变，查看阶段不改变状态；验收逐项核对，未核对必需项或过期、撤权证据阻断通过；归档只读，后续需求重新核对范围与权限 | 【部分实现】内核生命周期决定与修订轮次已落；交付验收视图与交付检查待后续卡 | 切换阶段不改状态；缺少必需项无法通过；归档回看为只读且旧轮次证据可查；普通聊天回复不代替结构化决定 | V2.20 §6.2/§6.3 · ui-v2-contract §2「验收与归档」· O23 · `chain/requirement/decide`、`state/requirements.rs`（V2-10 卡） |
| FR-REQ-03 | 需求修订与交付轮次：范围不变的补证只增加交付轮次；目标或验收条件变化须先核对差异并确认修订；另起需求获得独立编号并保留原单状态、计划与报告；核对标志、豁免、通过状态与临时授权不跨轮继承；任务重试次数与修订、轮次分别计数 | 【部分实现】内核生命周期决定与修订轮次已落；交付验收视图与交付检查待后续卡 | 补证保留编号与上轮报告；改范围先显示差异；另起不继承验收与授权；旧轮次不可被迟到结果改写 | V2.20 §1.2/§6.2 · ui-v2-contract §2「退回与另起」· O23 · `chain/requirement/revise`（V2-10 卡） |
| FR-REQ-04 | 规范分层与交付检查：规则按全局基础、行业、项目、需求分层，上级强制项不得被下级静默降级；交付检查分列文件齐备度与强制项满足度；证据绑定需求修订、Spec、构建、规则修订与交付物摘要；提交时由内核独立复核，旧入口不得绕过；豁免单列理由、批准人、时间、规则修订、构建与轮次，不跨轮继承 | 【未实现】 | 缺文件、未检查、证据过期、授权缺失或强制项失败时不可提交；换构建或退回后重新核对；仅提醒项单列不阻断 | V2.20 §10.1–§10.4 · ui-v2-contract §2「Spec 强制约束与交付检查」· FR-IND-08 · O10/O23 |
| FR-REQ-05 | 检查脚本与执行授权：脚本生成、样例试跑、提交修订与允许执行各自独立；授权绑定项目、规则修订、脚本、输入与触发范围；样例通过只证明样例行为；撤权后不得沿用旧许可，待验收时撤权只影响后续执行并保留提交时证据 | 【未实现】 | 保存、生成、试跑、发布不自动授予执行权限；撤权后复检须重新授权；提交快照保留当时权限依据；待验收材料只读 | V2.20 §10.2/§10.4 · ui-v2-contract §2「审阅与授权」· NFR-S14 · O23 |
| FR-REQ-06 | Hook 与事件触发：项目 Spec 的 Hook 绑定事件、规则、关联文件与启用状态；暂停停止自动触发但保留强制规则；多会话、编排或重试重复上报按事件标识、规则修订、输入摘要与执行范围去重；检查结果写回不得递归触发同一轮；事件定义与失败处理按插件规划阶段 3 的前置裁定 | 【未实现】 | 暂停后不触发；重复上报只执行一次；结果写回不递归触发；未识别事件或无效文件不生效；草稿不改变当前交付 | V2.20 §10.2 · ui-v2-contract §2「项目 Spec 的 Hook 与检查脚本」· FR-CAP-04 · O10/O23 |

## 5. 非功能需求（NFR）

### 5.1 安全（真值源：security.md + ADR 0013/0016）

| 编号 | 需求 | 现状 |
|---|---|---|
| NFR-S1 | 两层安全模型分别声明：A 授权层（领域规则/批准/审计）与 B 爆炸半径层（受控进程/沙箱）互不推断；ACP 批准是 advisory | 已裁定；B 层机制 OPEN |
| NFR-S2 | 会话创建冻结 root set 与能力集，运行中不提升；扩权须新建会话 | 设计定型 |
| NFR-S3 | 默认写面只有会话目录；目录外需写意图登记；跨会话硬拒绝先于授权 | 【已实现】（gate_fs，T1 测试） |
| NFR-S4 | time-of-use 复检：每次动作 Can* 复检，默认拒绝；链接解析最终目标 | 【已实现】 |
| NFR-S5 | 破坏性操作需按类型防护：资产删除申请进收件箱，覆盖要保存旧内容并记录前后 hash | 按具体入口验证，不推断所有写入都走异步审批 |
| NFR-S6 | 不信任视图自报：视图提交只是输入事件，内核自己判定 | 【已实现】 |
| NFR-S7 | 无全局绕过开关：不继承 autonomous/--yolo，默认显式批准 | 已裁定不提供 |
| NFR-S8 | 审批超时 300s 判否；所有客户端覆盖审批的超时必须严格大于 300s | 【已实现】（AGENTS.md §4 红线） |
| NFR-S9 | 密钥使用私有配置环境引用与系统凭据存储，不进业务库明文字段；令牌不进 URL、命令行或日志 | Unix 数据目录 0700、敏感文件 0600 为权限要求；Windows 核对 ACL，逐平台验证 |
| NFR-S10 | 不可信内容渲染防护：纯文本化、禁自动打开 URI、过滤双向控制符/零宽字符、剥终端转义；限长限格式待实测 | 部分实现 |
| NFR-S11 | 目标：工具进程零网络（出网收敛到 L1 受控检索代理，不是全局断网）；检索端点 allowlist-first、仅 HTTPS GET、结果标 untrusted、不自动落盘 | 设计目标；白名单集合 OPEN，当前不可据此承诺断网，见 NFR-S14 |
| NFR-S12 | OS 级沙箱兜底（bubblewrap/Landlock/seccomp/cgroup v2 候选）；落地前不得宣称隔离已生效；`sandbox/status` 只做预检 | 【已裁定未实现】（后置） |
| NFR-S13 | trash 护栏：受保护目录祖先写侧硬拒绝（系统目录 + home 敏感目录，词法折叠防绕道，授权/worker 模式均不豁免） | 【已实现】（受保护目录测试） |
| NFR-S14 | 脚本与外部进程可读写工作目录外、访问环境变量或联网；必须明示残余风险 | OS 级隔离未启用，见 O2 |
| NFR-S15 | 内容页隔离：内置浏览器与文件页是原生壳内的受管内容页，网页进程不继承项目数据与授权；网络、下载、Agent 读取或操作网页范围单独授权并审计；打开网页本身不授予 Agent 操作权限 | 设计目标；边界已裁定（[ADR 0036](../decisions/0036-embedded-browser-content-page.md)、O22；Agent 打开页面无需授权、仅记审计），探针 P1–P6 暂缓（待 Linux 环境） |

### 5.2 性能（真值源：architecture.md §7 + tech/13 §2.2）

| 编号 | 需求 | 现状 |
|---|---|---|
| NFR-P1 | 低占用手段：业务状态留内核，视图只持投影和界面状态、分页/流式/背压、按需订阅大输出、流式合并刷新、快照+游标重连 | 部分实现 |
| NFR-P2 | 计量口径固定（负载/采样/进程归属/RSS 口径），不得低值相加推总峰值；无固定负载基准不得判达标 | 口径已定，实测未闭环（缺口 T7） |
| NFR-P3 | 单轮输出预算一律 32768 token（含思考链）；例外：显式 low effort 小 JSON 调用、压缩摘要（compact 512）、意图识别 | 【部分实现】（AGENTS.md §3 红线；靠默认值＋worker 常量＋strata 下限＋红线纪律，配置可被调低且无夹紧） |
| NFR-P4 | 编排睡眠期零推理成本；合并窗口每项目一次核对 | 部分实现（有测试，无成本基线读数） |
| NFR-P5 | 性能门禁：`scripts/perf_gate.py` 第六条门禁，根 Cargo.toml、Cargo.lock 或内核 src 改动时 pre-commit 触发 | 【已实现】（B7 卡） |

### 5.3 可靠性

| 编号 | 需求 | 现状 |
|---|---|---|
| NFR-R1 | 内核唯一权威状态方；视图/工具进程不得建平行状态 | 【已实现】（架构约束） |
| NFR-R2 | 快照 + 事件游标重连；批准事件 replayable=0 不重放；领域变化/收据/outbox 同事务提交后才启动执行器 | 【已实现】 |
| NFR-R3 | 长任务 spawn 独立 task，收帧循环不被自锁 | 【已实现】 |
| NFR-R4 | 正常关窗区分内核归属；外部服务不受影响，强杀后按平台单测回收 | 见 FR-SHELL-03、O3 |
| NFR-R5 | worker 判活看「有没有输出」不看「有没有跑完」；停摆由 provider 空闲超时兜、空转由 liveness 判定拦；禁止整轮硬超时 | 【已实现】（AGENTS.md §3 裁定） |
| NFR-R6 | 存储迁移前备份，事务执行，失败后验证原有数据可恢复 | 参照 ADR 0016 和实际迁移链 |

### 5.4 可维护性

| 编号 | 需求 | 现状 |
|---|---|---|
| NFR-M1 | 内核定型视图可换：ACP 单通道、领域端点白名单、权限与数据权威不变 | 已裁定 |
| NFR-M2 | 自研内核不 fork（goose 仅只读参考）；**应用壳不以浏览器 / WebView 承载**（原「不做浏览器/WebView」限定的是 UI 框架，不排除原生壳内的内置浏览器内容页，见 [ADR 0003 D2 口径澄清](../decisions/0003-native-gui-and-reference-only.md)）；改判应用壳仅在原生无法承载硬性系统能力时 | 已裁定 |
| NFR-M3 | 单文件 <300 行；「跑一轮 agent」唯一实现；错误统一 anyhow；锁毒化策略集中在 sync_ext | 【已实现】（门禁 + AGENTS.md §3） |
| NFR-M4 | Rust 提交五项固定门禁：test / fmt / clippy -D warnings / 行数 / unwrap 扫描，另按改动触发性能预算；提交即验证，不得 --no-verify 绕过 | 【已实现】（.githooks） |
| NFR-M5 | 测试唯一要求是准确可靠覆盖功能；零断言、名不副实用例必须修正或删除 | 纪律（AGENTS.md §3） |

### 5.5 可观测性

| 编号 | 需求 | 现状 |
|---|---|---|
| NFR-O1 | 所有写/授权/拒绝/归档/删除/发布/导入记结构化审计（会话/路径/动作/前后 hash/时间/是否批准） | 【已实现】 |
| NFR-O2 | 改动透明度：GUI 常驻「未确认改动数/临时资产量/改动汇总」，按目录聚合 + diff 预览，不逐条刷屏 | 【已实现】（chat-changes-pill + changes 页签） |
| NFR-O3 | 工具进度可见：tool/update 推送开始与结果预览；session/profile 返回生效档位 | 【已实现】 |
| NFR-O4 | 编排事件日志分类可筛、append-only | 【已实现】 |

### 5.6 平台与移植

| 编号 | 需求 | 现状 |
|---|---|---|
| NFR-PL1 | Ubuntu 26.04 与 Windows x64 MSVC 原生构建，分平台验收；macOS 后续 | ADR 0023 D9 更新 ADR 0012 平台矩阵 |
| NFR-PL2 | 视图框架 GPUI + GPUI Kit（pin 匹配快照）；Rust edition 2021 | 【已实现】 |
| NFR-PL3 | 只绑 loopback，不托管静态页 | 【已实现】 |
| NFR-PL4 | Linux 默认 `bash -lc`；Windows PowerShell。分别验证平台路径、参数与命令执行 | 强杀回收另见 O3 |
| NFR-PL5 | 低内存设备（8–16GB）内存曲线未实测；本机单点读数不得外推 | UNKNOWN |

## 6. 治理流程

### 6.1 授权与审批流

即时授权（会话内）：工具策略要求确认时，按请求 ID 查看 `permission/requests` 并经 `permission/reply` 裁定（allow_once / allow_session / deny），300s 超时由内核判否。目录内文件访问策略不能推广到脚本或 MCP；跨会话文件写入先硬拒绝。决策收件箱（异步）：破坏性操作申请 → 人工批准 → 执行；批量按项目/批次聚合，超阈值升级目录级（阈值数值 OPEN）。两条通道共用审计。

### 6.2 审计流

只追加、不设保留期；hash 链导出时计算；链断裂告警已实现（`audit/verify {alert:true}` → 收件箱 notice，`alert_broken_chain`）；容量告警 256MB 预警 / 1GB 强制导出为 U21、ADR 0017 裁定，尚未实现；CLI `audit list/export/verify`；GUI 审计视图可验证链完整性。

### 6.3 资产生命周期

scratch（会话目录内临时）→ 会话结束转冷归档（不可变、可检索恢复、不进用户视线）→ 长期零引用+超保留期+容量触顶三重条件才物理清除；删除先进回收区（软删除）；L3 不可逆必须明示。数值全部 OPEN（§10）。

### 6.4 写意图仲裁

目录级隔离为默认手段；目录外写入登记 `(path, session, lease, baseline_hash)`；冲突 FIFO 排队拒绝本次并上报队列位置；lease 可按任务需要升级；崩溃/超时回收。默认乐观写集 + 长任务升级 lease（ADR 0013 D1）。

### 6.5 worktree 合并审批

启用 `isolation=worktree` 时，worker 在 `<data_dir>/worktrees/<projectId>/` 隔离执行；合并是显式事件，必须进收件箱人工批准；worktree 不是安全沙箱（ADR 0019、security.md §8）。开发工作流层的 worktree（派卡给人/本地模型）是另一层，口径见 `docs/design/git-worktree-isolation-spec.md`，两层互不替代。

### 6.6 定时作业

归属项目；创建时固定行业包修订（U18，OPEN-05 已收敛）；cron 5 段校验；暂停不触发；触发走编排 scope。

### 6.7 知识持续整备（目标）

绑定问题 → 对照当前结论提取变化 → 人审目标与证据 → 按受影响范围生成新版本 → 人和模型回读。保存来源只标待派生，锁定只冻结输入。撤回、证据失效及权限变化要立即影响当前读取，无须等待下一次发布。已有快照也须能独立回看。异常分支和回放输入见[分册 18](../design/tech/18-knowledge-current-tree.md)。

### 6.8 需求与交付（目标）

需求是项目内的第一等对象：确认来源只建一单，确认计划才派发；补证增轮次，改范围先确认修订，另起需求保留原单。交付检查在提交验收前由内核独立复核强制项、证据有效期与豁免；豁免与脚本执行授权各自留痕、不跨轮继承。规则、Hook、检查器与验收人职责分开，内核契约见已裁定的 [ADR 0037](../decisions/0037-requirement-lifecycle-and-delivery.md)。流程见 [V2.20 §6](ui-v2.20.md#requirements) 与 [§10](ui-v2.20.md#delivery)。

## 7. 验收基线

1. **纵向场景**：按影响选取 [MVP 场景](../mvp-baseline.md) 和 `bash scripts/mvp-smoke.sh`。先核查平台及副作用，在隔离数据根运行。历史验收结果不自动继承。
2. **回归结果**：记录提交、平台、命令和实际通过、失败、忽略数；不能以源码匹配数量或上轮数值作为准入条件。
3. **门禁**（AGENTS.md §1）：test / fmt --check / clippy -D warnings / `check_rs_lines.sh` / `unwrap_scan.py --gate` /（条件触发）`perf_gate.py --gate`，pre-commit 全绿才可提交。
4. **UI 验收**：无头场景、selector 契约、`bash scripts/ui_test_inventory.sh --gate` 与真机走查分别记录。参照原生 UI §8 与 V2 §3。
5. **全量回归节奏**（2026-12-09 裁定）：迭代与单卡验收只跑定向检查；编排批次末统一跑一次全量。

## 8. 文档真值指南

按[文档地图](../README.md)分流；旧底稿、评审、研究记录和演示只用于复原上下文。已归档台账中的结论需回到有效 ADR、现行要求与实现验证，不从“已关闭”推断当前覆盖。变更流程和本地模型反审见[协作指南](../../CONTRIBUTING.md)。

## 9. 追溯矩阵与开发落点

由 V2 条目回查 §4 对应域，再按下表定位。视图路径相对 `crates/apiarist-view/src/`，内核相对 `crates/apiarist-core/src/`。编号指[原生回归场景](../../crates/apiarist-view/tests/ui/scenarios/)，最后一列是**需补验的目标**，不是声称已有覆盖。

| 域 / V2 | 视图 | 内核 | 场景 | 补验反例 |
|---|---|---|---|---|
| SHELL / 01、02、15 | `shell/`、`ui/render.rs`、`view_state/` | `client/`、`endpoint/` | 01 | 切项目时旧请求晚到；菜单补集；缩放后可操作 |
| SESS / 03、04 | `ui/app/session_render.rs`、`ui/app/inspector_render.rs`、`ui/app/archive_view.rs` | `agent/`、`permission/`、`state/` | 02–04、11、15–18 | 仅看清单不恢复；重连不重复批准 |
| ASSET / 08 | `ui/app/asset_render.rs` | `assets/`、`tools/fs/` | 06 | 冲突不得覆盖；恢复后内容可读 |
| IND / 10 | `ui/app/industry_render/` | `industry/`、`chain/` | 12 | 预览不切项目，改绑不热换旧会话 |
| KN / 09、12 | `ui/app/knowledge_render/` | `knowledge/`、`state/`、`agent/turn.rs`、`context.rs`、`worker/ledger.rs` | 13、26–28 | 既有场景仅回归旧入口。另按分册 18 验证改判、失效、跨会话、历史隔离与恢复 |
| ORCH / 05、06 | `ui/app/orchestration_*.rs` | `orchestrator/`、`worker/`、`schedule/`、`worktree/` | 10、19–25 | 图表同选；重试不接收旧代次；定时不漂移修订 |
| GOV / 07、13 | `ui/app/inbox_render.rs`、`ui/app/audit_render.rs` | `approval/`、`audit/` | 03、07、08、21 | 两入口一次裁定；批准后执行失败仍可追踪 |
| CAP / 11、12 | `ui/app/capability_render/` | `capability/`、`mcp/` | 09、16 | 项目停用不改全局；试用不发送 |
| MODEL / 14 | `ui/app/model*.rs` | `provider/`、`settings_roles/` | 14 | 探活不代表工具调用成功；会话间不串模型 |
| SET / 14、15 | `ui/app/settings_render.rs` | `settings/`、`config/` | 05 | 无效设置不部分落库，演示值不是承诺 |
| REQ / 10、12、13 | `ui/chain_view.rs`、`ui/app/event_requirement.rs`、`ui/app/inbox_render.rs` | `chain/`、`endpoint/`、`approval/`、`state/` | 12 | 既有场景仅回归行业包选择；会话确认卡与需求来源同源只建一单、退回另起保留原单、过期或撤权证据阻断、豁免不跨轮继承、脚本撤权后重新授权，均需新增原生场景 |

执行顺序：确认目标、旧入口与数据所有者 → 对照 [RPC 目录](../integration/manifest.json) 核实输入、输出、授权和失败 → 先列正反例 → 实施与定向验证 → 记录未测项 → 批次验收。接口缺失先开决策卡。

## 10. 开放问题与已关闭编号（按域）

| # | 问题 | 域 | 现状 |
|---|---|---|---|
| O1 | 资产配额、保留期、回收窗口、升级阈值、引用信号权重 | 资产/治理 | 数值待定。审计容量告警按 FR-GOV-06 区分裁定和实现 |
| O2 | OS 级沙箱（Linux 候选 bubblewrap/Landlock/seccomp/cgroup v2） | 安全 | 已裁定后置（U9/S12） |
| O3 | 异常退出后子进程与任务回收 | 平台 | Linux 与 Windows 分别验证强杀、孤儿进程与外部内核复用，不以正常退出替代 |
| O4 | 输入草稿跨重启恢复 | 会话 | ADR 0014 不要求恢复；变更需重新裁定 |
| O5 | 主题/配色切换 | 外壳 | 已裁定冻结：语义 token 表落地前不进命令面板（AGENTS.md §3） |
| O6 | 多窗口 | 外壳 | 未实现（permission_panel 主窗口独占为预留注释；ADR 0014 R12 相关） |
| O7 | 消息虚拟列表 / 万级资产虚拟化实测 | 性能 | 技术分册 13 的 NFR-07/09 未闭环 |
| O8 | 固定负载性能基准（缺口 T7）与低内存设备内存曲线 | 性能/平台 | UNKNOWN |
| O9 | 检索端点白名单初始集合与阈值；clientCapabilities 声明范围 | 安全 | 设计定型待落地 |
| O10 | 阶段推进、故障注入、检查工具试跑落库 | 行业/编排 | 见 FR-IND-08、FR-IND-09、FR-ORCH-13 |
| O11 | 项目删除语义 | 治理 | OPEN-01，未裁定 |
| O12 | 授权卡片当前不显示会话标识（r3 §16.6 F2 已知缺口） | 会话 UI | 待修 |
| O13 | `chain-`、`grant-` selector 前缀是否仍需预留 | 测试契约 | 核对 `insp-grant-`、`insp-revoke-` 实际使用后再决定 |
| O14 | Ratatui 取舍 | 文档 | 已关闭：U19 / ADR 0015，使用增强 CLI |
| O15 | CAP-SCOPE 项目覆盖的存储和冲突优先级 | 能力 | 待决，V2-11；未定前不写全局模拟 |
| O16 | SPEC-TEMPLATE 模板来源、版本、复制与删除 | 知识 | 待决，V2-12；不另建执行状态库 |
| O17 | 问题身份、旧卡映射、无快照候选、出处核验与采纳权限 | 知识 | 已裁定，见 [ADR 0025](../decisions/0025-knowledge-identity.md)。K02–K03 验证出处与采纳 |
| O18 | 当前版清单、接口、目录位置、资产保留和崩溃恢复 | 知识 | 已裁定，见 [ADR 0026](../decisions/0026-knowledge-publication.md)。K04 验证切换与恢复 |
| O19 | 模型读取范围、旧上下文替换、追溯和端点可见性 | 知识/会话 | 已裁定，见 [ADR 0027](../decisions/0027-knowledge-visibility.md)。K06–K07 验证接收端实际请求 |
| O20 | 跨 Spec 共享归属、拆并和外部导出 | 知识 | 已裁定，见 [ADR 0028](../decisions/0028-knowledge-sharing.md) 和 [K09](../research/knowledge-k09-acceptance.md) |
| O21 | 未归类需求来源的采集授权、归类和失效可见性 | 行业/知识 | 已确认 [ADR 0029](../decisions/0029-requirement-sources.md)，[内核验收](../research/requirement-sources-acceptance.md)覆盖手动标记和关联提议，[原生验收](../research/requirement-sources-native.md)覆盖按项目回读与失效保护 |
| O22 | 内置浏览器内容页的引擎选型、网页进程与项目数据隔离、网络与下载授权、Agent 读取或操作范围 | 外壳/安全 | **已裁定（[ADR 0036](../decisions/0036-embedded-browser-content-page.md)，2026-12-19；D4 同日修订）**：引擎 CEF 离屏渲染（OSR）；默认公网 HTTPS 只读、拒绝回环 / 内网 / 本地文件；下载默认拒绝、逐次审批；Agent 打开页面无需授权、仅记审计，读取当前页逐次授权、不支持操作页面；Linux P0 先验收；允许随包引入 CEF。探针 P1–P6 暂缓（待检测到 Linux 环境），通过前不实现 FR-SHELL-12，见 FR-SHELL-12、NFR-S15 |
| O23 | 需求生命周期、修订与轮次、交付检查、豁免与脚本授权的内核数据模型、状态机与 RPC | 需求/治理 | **已裁定（[ADR 0037](../decisions/0037-requirement-lifecycle-and-delivery.md)，2026-12-19）**：独立需求聚合（不复用 `spec_requirements`）；五态 + 结构化决定 append-only + 乐观并发；补证轮次 +1、改范围修订 +1 且轮次 +1、核对/豁免/授权不跨轮；交付检查首期含文件齐备 + 强制项 + 豁免，脚本授权与 Hook 后置；RPC 沿用 `chain/` 前缀。实现卡开出前不改 RPC、表或权限默认值；首批实现卡见 [V2-10 需求生命周期实现卡](../design/v2-10-requirement-lifecycle-card.md)（已执行，2026-12-20） |
| O24 | 项目角色管理的存储、RPC 与生效范围（角色目录、提示词、复制、停用、修订） | 模型/编排 | **已裁定（[ADR 0038](../decisions/0038-project-role-management.md)，2026-12-19）**：项目级 `project_roles` 表，内置四角色按项目 seed 副本，只停用不物理删，任务冻结 `role_id` / `role_revision` / `effective_model` / `model_source`，扩展 `orchestration/roles/*`；旧 `orch.roleBindings` 保留兼容只读并迁移。实现卡开出前不改 RPC、表或权限默认值；首批实现卡见 [V2-14 角色管理实现卡](../design/v2-14-project-roles-card.md)（已执行，2026-12-20）；视图卡见 [V2-14 角色管理视图卡](../design/v2-14-roles-view-card.md)（待执行）；见 FR-MODEL-06 |
| O25 | 页面标签与分栏编辑的页面状态、文件身份与外部写入冲突契约 | 外壳/会话 | **已裁定（[ADR 0039](../decisions/0039-page-tabs-and-markdown-editing.md)，2026-12-19）**：视图持页面状态（`view-state.json` 升 v2）+ 内核持文件与冲突契约；资产 id 作稳定文件标识；新增 `asset/read`（带摘要）与 `asset/save`（带 `expectedHash`）；首期不跨重启；「同步到编辑稿」不自动发布。实现卡开出前不改 RPC、表或权限默认值；首批实现卡见 [V2-03/V2-08 文件读写契约实现卡](../design/v2-03-file-editing-contract-card.md)（已执行，2026-12-20）；视图卡见 [V2-03/V2-08 页面标签与文件页视图卡](../design/v2-03-page-tabs-view-card.md)（已执行，2026-12-22）；见 FR-SHELL-11、FR-SHELL-13 |

---

[原生控件与场景](ui-specification.md) · [V2 目标与验收](ui-v2-contract.md) · [协作指南](../../CONTRIBUTING.md)
