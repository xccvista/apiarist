# mcode 吸收实施技术规格（综合台账）

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 日期：2026-12-09 · 2026-12-10 更新 · 状态：**波次 1–3 + 波次 4 余量（B5/D6/D7）已收口，
> B2 后续项①（B2FU1）②（B2FU2）、D2（工作态账本 MVP）与 D3（/rewind + /fork）已收口
> （全量基线 1000）；波次 4 方向项已全部裁定（2026-12-10 用户裁定）——
> D9 收口（ADR 0022）、D10 方法论登记（§9.4）、D1/D4/D8 缓行登记**
> （逐卡记录见重构台账 §11 与本文各节落地记录；设计期吸收项见 §2/§3）
> 本文是 MiniMax Code（mcode）开源 harness 调研的综合落地文档：把值得借鉴的
> 33 项吸收点汇成实施台账，逐项给「机制精华 → apiarist 落点 → 验收要点 → 状态」，
> 作为任务卡拟定与收益验证的依据。**论证与源码证据不在本文重复**，一律指向
> 调研报告对应章节。

## 1. 定位与三文档分工

| 文档 | 职责 | 管什么 |
| --- | --- | --- |
| [mcode 调研](../research/minimax-mcode-harness-analysis.md) | 证据层 | 为什么借鉴：25 个机制面源码取证（§3）、apiarist 现状对照（§4）、第三方声称与源码差异核验（§7） |
| [edit_file 工具面设计](edit-file-tool-surface-design.md) | 单契约层 | 吸收点 A6/A7 的完整实现契约（§5.1–5.9）+ 落地要点与测试计划（§6），**本文不展开** |
| 本文 | 台账层 | 33 项全景、裁定状态、实施排序与依赖、收益度量、不吸收与风险登记 |

两套编号不可混淆：

- **吸收点编号 A1–D10** 沿用调研报告 §5（波次 1 A1–A8、波次 2 B1–B7、波次 3 C1–C8、波次 4 D1–D10）。
- **裁定编号 A1–A6** 是 [ADR 0006](../decisions/0006-agent-tools-and-permission.md) §5 增补节的编号
  （对应设计文档 §8 的 Q1–Q6），只覆盖 edit_file / 检索工具面。
  引用时必须带限定词：「调研 A6」「ADR 0006 裁定 A3」。

规范层级（冲突时从上到下）：AGENTS.md → ADR → 本文 → 调研报告。
调研报告是证据文档不是规范来源；本文未裁定处以 ADR 与仓规为准。

## 2. 裁定与状态总览

| 状态 | 含义 | 条目 |
| --- | --- | --- |
| 已裁定（待实施） | 设计契约与裁定记录齐备，可直接拟任务卡 | A6、A7（含 A5 的并行缓行裁定） |
| 待实施 | 不触碰既有裁定，无需新裁定 | A1–A4、A8；B2–B7；C1–C3 |
| 需补 ADR / 登记 | 触碰既有 ADR 语义，落地前补 ADR 或修订登记 | B1（[ADR 0010](../decisions/0010-mcp-client-integration.md) MCP 语义）；C4、C5（编排语义） |
| 设计期吸收 | 依附未立项的设计（插件 / 授权 / MCP 传输扩展） | C6、C7、C8 |
| 方向项（暂不实施） | 需产品级 ADR 或立项裁定 | D1–D10 全部 |

> 2026-12-10 更新：波次 1（A1–A8）已全部收口——落地 / 销账 / 不吸收，逐卡记录见
> 重构台账 §11；本表「待实施 / 已裁定」仅指波次 2–4。
>
> 2026-12-10（波次 2–3 收口）：波次 2 除 B5 外全部收口（B1/B2/B3/B4/B6/B7 + D5 提前）；
> 波次 3 的 C1–C5 全部收口（C6–C8 仍为设计期吸收，随插件/授权/MCP 传输扩展立项）。
>
> 2026-12-10（波次 4 余量收口）：B5 收口（apiarist-cli 结构化输出，编排派发）；
> 波次 4 方向项中的 D6（五件技能改编）与 D7（trash 护栏；沙箱仍为远期研究）
> 提前吸收。至此 33 项中除设计期吸收（C6–C8）与待裁定方向项（D1–D4、D8–D10）
> 外全部收口。全量基线 967（AGENTS.md §3）。
>
> 2026-12-10（批次 5 收口）：B2 后续项②（B2FU2，system 布局不变量）与 D2（工作态
> 账本 MVP）收口——worker 一次 verified / 一次零交付按预验证口径人工合并（用户裁定）。
> 全量基线 973 → 984。
>
> 2026-12-10（波次 4 方向项裁定）：D1–D10 全部裁定完毕——D3 立项（/rewind + /fork
> 各一卡，预验证后派发；/btw 缓行）、D9 收口（[ADR 0022](../decisions/0022-model-pairing.md)，
> 零代码）、D10 方法论登记（§9.4）、D1/D4/D8 缓行登记（触发条件见 §7）。
> 至此 33 项吸收点中仅剩设计期吸收（C6–C8）随插件/授权/MCP 传输扩展立项。
>
> 2026-12-10（批次 6 收口）：D3（/rewind + /fork）收口——两卡编排派发，worker 交付
> 与预验证逐字节一致（两任务 verdict 均 failed 但交付树零差异，按 B2FU2 先例验收，
> 偏差录台账 §11），全量基线 984 → 1000。/btw 与 fork 的 worktree 端口登记后续。

裁定记录：edit_file 设计对照 Q1–Q6 已由 `USER` 于 2026-12-09 全部按建议采纳
（设计文档 §8），并同步至 ADR 0006 §5（裁定编号 A1–A6）。要点：

1. edit_file 取唯一字符串替换契约，两级匹配梯 + 保真/膨胀守卫，不做 regex 梯（Q1）。
2. 先读后写取弱校验：会话级 read-set 指纹（内存态不落库），失配不拒绝、回灌最新内容（Q2）。
3. grep/glob 走路线 A：内核独立工具 + regex/globset/ignore 三个纯 Rust 依赖；敏感文件内核强制排除（Q3）。
4. 波次 1 维持串行、只登记只读性元数据；并行化待 `qwen3_strata` 档并行结果归属方案核对后单独立项（Q4）。
5. 批量 edits 整次原子，任一失败零落盘（Q5）。
6. read_file 加 `N→` 行号前缀为配套前置行为变更，落地前先跑全量 UI 场景盘点（Q6）。

## 3. 33 项吸收点全景表

### 波次 1：韧性、信息保全与工具面补齐（改 apiarist-core 局部；除 A7 外无新依赖）

| # | 机制精华 | apiarist 落点 | 新依赖 | 状态 |
| --- | --- | --- | --- | --- |
| A1 | Provider 重试预算 + Retry-After/reset 头 | `provider/client.rs` 请求层重试循环 | 无 | ✅ 收口（2bf9265，+17 例） |
| A2 | 流中断恢复（保留已收内容 + 显式报中断） | `agent/turn.rs` 中断分支 | 无 | ✅ 销账（原生已具备，无需实施） |
| A3 | 工具输出落盘归档替代硬截断 | `tools/outcome.rs` MAX_OUTPUT 分支 | 无 | ✅ 收口（643f1d1，与 A8 同卡） |
| A4 | 循环检测增强（内容级复读窗口） | `agent/liveness.rs` | 无 | 不吸收（裁定记录见重构台账） |
| A5 | 只读工具元数据登记（并行缓行） | 工具定义元数据 + `agent/tools.rs` | 无 | ✅ 收口（登记 cb8baca；strata 归属核实 PROBE-RETEST 后只读段并行 e3ccc21） |
| A6 | edit_file 编辑内核（匹配梯 + 三重护栏 + 原子写） | `tools/fs/` 新工具 | 无 | ✅ 收口（MC3–MC5c：dd21eac → 2e05afd） |
| A7 | grep/glob 检索工具（内核强制过滤 + 分页） | `tools/search/` 新工具 | regex / globset / ignore | ✅ 收口（T2-SEARCH：6e9597f） |
| A8 | 结构化截断恢复协议（continuation_hint） | 与 A3 同设计 | 无 | ✅ 收口（643f1d1，与 A3 同卡） |

### 波次 2：上下文效率与工程规范（中成本，需测试基线护体）

| # | 机制精华 | apiarist 落点 | 新依赖 | 状态 |
| --- | --- | --- | --- | --- |
| B1 | MCP 延迟披露（双阈值整池延迟 + tool_search/mcp_invoke） | `mcp/registry` + 工具装配层 | 无（BM25 可退化关键词打分） | ✅ 收口（2026-12-10，编排者自做 017703e；ADR 0010 §4A；+16 例） |
| B2 | 前缀布局不变量 + 窗口冻结 | 请求装配层 + 工具列表变更通道 | 无 | ✅ 收口（2026-12-10，编排通道派发，+5 例；后续项① B2FU1 已收口 690ce13，+6 例；后续项② B2FU2 已收口 dbdf843，+2 例） |
| B3 | 显式准入失败语义（压缩后全量重测） | `endpoint/overflow.rs`、`context_guard` | 无 | ✅ 收口（2026-12-10 复核：无静默超限路径；轻量对齐降级耗尽附本地尺寸诊断，+2 例） |
| B4 | 压缩候选阶梯（截断自动降级重试） | `endpoint/command/compact.rs` | 无 | ✅ 收口（2026-12-10，编排通道派发，+7 例） |
| B5 | apiarist-cli 结构化输出（--output-format/schema） | `apiarist-cli` | jsonschema 0.65.0（已登记，见 §5） | ✅ 收口（2026-12-10，编排派发，+9 例） |
| B6 | 工具描述工程规范 + 契约测试 | `tools/defs.rs` 描述审查 | 无 | ✅ 收口（2026-12-10，9a98ab9；+7 例契约测试，顺带修复 update_plan.tasks[].status 缺描述） |
| B7 | 性能门禁（第六条门禁） | `scripts/` | 无 | ✅ 收口（2026-12-10；`scripts/perf_gate.py` + pre-commit 条件触发，mcode 回归预算口径） |

### 波次 3：状态一致性（中成本，加固既有原则）

| # | 机制精华 | apiarist 落点 | 新依赖 | 状态 |
| --- | --- | --- | --- | --- |
| C1 | 能力租约（generation + 引用计数 + 状态机） | `mcp/registry` + 运行时装配层 | 无 | ✅ 收口（2026-12-10；`mcp/registry/lease.rs` + turn.rs RAII 接线；+9 例） |
| C2 | 历史提交版本号 + 统一回读 | `state` messages 写入路径 | 无 | ✅ 收口（2026-12-10；v30 revision + 写后回读 + 增量回读；+5 例） |
| C3 | 轮次围栏扩面（审批回调相位校验） | `permission/ask`、worker cancel 路径 | 无 | ✅ 收口（2026-12-10；`permission/fence.rs` + TurnHandle + session/cancel 关缝；+5 例） |
| C4 | worker 产出消费确认（receipt + 幂等键） | 编排事件表 + `worker/impl_backend.rs` | 无 | ✅ 收口（2026-12-10；settle 幂等键 receipt + task.receipt 事件；+3 例。编排语义登记见 §6 C4 落地记录） |
| C5 | 轮次边界报告合并 + 水位补投 | 编排调度器（500ms tick 层） | 无 | ✅ 收口（2026-12-10；round_report 合并 + delivered_cursor 水位；+3 例。编排语义登记见 §6 C5 落地记录） |
| C6 | 凭据租约代理（短时效 token + generation 栅栏） | 插件/授权体系设计 | 无 | 设计期吸收（立项规划见 [plugin-system-plan](plugin-system-plan.md) 阶段 4） |
| C7 | 远程 MCP OAuth 纪律（PKCE / 注册降级 / 0600） | `mcp/`（扩展 http/sse 传输时） | 无 | 设计期吸收（立项规划见 [plugin-system-plan](plugin-system-plan.md) 阶段 5） |
| C8 | 插件契约工程（Schema + validator + test-vectors） | 插件体系落地 | 无 | 设计期吸收（立项规划见 [plugin-system-plan](plugin-system-plan.md) 阶段 1） |

### 波次 4：方向项（需 ADR 裁定，暂不实施）

| # | 吸收点 | 判断要点 |
| --- | --- | --- |
| D1 | PTC / run_code 程序化调用 | ⏸ 缓行登记（2026-12-10 裁定）：收益大头已由 A5（只读并行 e3ccc21）+ B1（延迟披露 017703e）拿到；内网主力本地小模型写对 JS 门槛高、QuickJS/WASM 依赖面大。接入强模型端点后做成端点级能力开关（TurnPolicy 字段）再评估 |
| D2 | Bunny 式工作态账本 | ✅ 提前收口（2026-12-10，编排派发，cherry-pick c65c6a0，+9 例）：v31 `work_ledger` 表 + Store 四方法（append/list_active/close/supersede，词表与状态机守卫）+ worker 任务卡有界注入（1500 字符预算）+ `orchestration/ledger/*` RPC 直通；见 §7 |
| D3 | /btw /rewind /fork | ✅ 收口（2026-12-10 批次 6，merge d00e5ab / 1be37b7，+16 例）：/rewind（v32 `file_snapshots` 台账 + 按 revision 删后缀 + 覆盖文件还原）与 /fork（消息前缀复制）各一卡，worker 交付与预验证零差异验收；/btw 缓行——须符合 ADR 0020 run_turn 唯一实现。compact 后回滚深度归零的明示与 fork worktree 端口后续登记见 §7 |
| D4 | Hooks 生命周期（11 事件面） | ⏸ 缓行登记（2026-12-10 裁定）：随插件体系（[ADR 0011](../decisions/0011-skill-spec-plugin-scope.md)/[ADR 0015](../decisions/0015-plugin-boundary-and-terminal.md)）设计吸收事件面与 fail-open 组合；与权限门 fail-closed 的语义分工先裁清（立项规划见 [plugin-system-plan](plugin-system-plan.md) 阶段 3） |
| D5 | 效率基准方法学 | ✅ 提前收口（2026-12-10）：最小台账已落地——`scripts/efficiency_ledger.py` + `docs/research/efficiency-ledger.md`（见 §9.1）；质量门未实施已登记 |
| D6 | MCode Stack 技能改编 | ✅ 提前收口（2026-12-10，a5c7bb5）：五件技能改编落 `.trae/skills/`（纯文本，MIT 出处已标注），见 §7 |
| D7 | OS 沙箱与 trash 护栏 | ✅ trash 护栏提前收口（2026-12-10，cc98b4b，+7 例）；沙箱仍仅远期研究 |
| D8 | Mini Apps 双表面打包 | ⏸ 缓行登记（2026-12-10 裁定）：随插件 UI（WebView 沙箱）规划对照；持有成本公式（Eq. 16-17）已登记为插件目录预算裁定依据，supervisor generation 生命周期对照留规划期（立项规划见 [plugin-system-plan](plugin-system-plan.md) 长期登记） |
| D9 | 模型配对策略 | ✅ 收口（2026-12-10，[ADR 0022](../decisions/0022-model-pairing.md)）：强模型 = 协调位、快模型 = worker 位、禁止角色反转；零代码——能力面已齐（default 端点 + roleBindings + tasks[].model） |
| D10 | 双速迭代 + 验证器校准 | ✅ 方法论登记（2026-12-10，§9.4）：双速迭代 / held-out / 冻结验证器补记；实施随 §9.1 任务集扩展（现 11 任务）落地 |

波次 4 逐项细节见调研报告 §5 波次 4 表与 §3 对应机制面，本文不展开（暂不实施，裁定优先）。

## 4. 波次 1 详细规格（A1–A8）

> 前置纪律：波次 1 各项均不改 RPC 方法名与 JSON 字段；A6/A7 新增工具定义
> （ADR 已裁定的工具面变更），其余为局部行为增强。每卡交付须过门禁五条 +
> `pattern_scan.py --gate` 全绿（2026-12-09 口径：单卡迭代与验收只跑定向检查，
> 门禁五条由 pre-commit 在提交时强制，`cargo test --workspace` 全量回归在每个
> 批次最后一个任务结束后统一跑一次——AGENTS.md §1）。

### A1 Provider 重试预算 + Retry-After/reset 头

- **机制精华**：统一重试预算；honor Retry-After / reset 头（秒 / HTTP-date / ms 三格式）；
  仅重试「无副作用阶段」（首 token 之前），流式输出开始后绝不重试。
- **mcode 证据**：调研 §3.9（`llm-retry*.ts`）。
- **apiarist 落点**：`provider/client.rs` 请求层包重试循环。现状 provider 层无自动重试、
  429 仅翻译文案（`provider/sse.rs:136`）——调研报告判定为「最大差距」。
- **验收要点**：内网端点不回标准头时按默认预算兜底不报错（解析宽容）；首 token 后
  零重试；单测覆盖三格式解析、预算耗尽、不可重试错误码。
- **注意**：内网端点头行为需实测，不得假设标准合规。

### A2 流中断恢复

- **机制精华**：partial stream 中断后 reset 续传/replay；mcode 分两期，本规格只吸收第一期。
- **mcode 证据**：调研 §3.9（`llm-retry.ts:17,60-73`）。
- **apiarist 落点**：`agent/turn.rs:168-190` 中断分支。现状：补悬空结果后退出。
- **验收要点**：中断时保留已收内容；整轮显式报「本轮中断」，不冒充正常终态；
  replay 语义登记为二期后续项。
- **注意**：与 A1 重试循环协同，避免同一中断双重进入（重试在请求层，A2 在轮次层呈现）。

### A3 工具输出落盘归档

- **机制精华**：超限输出落盘为 artifact，上下文替换为可恢复引用；原文可用普通文件工具回读。
  mcode 是双机制（逐结果前置保险丝 + 压缩时 checkpoint toolOutputs 落盘）。
- **mcode 证据**：调研 §3.1。注意第三方声称的 `ToolResultArchiver` 类全仓不存在（调研 §7），
  落点设计以双机制事实为准。
- **apiarist 落点**：`tools/outcome.rs` MAX_OUTPUT（24000 字符硬截断、截断即丢失）分支改落盘；
  上下文替换为「路径 + 首尾预览 + 字节数」；`read_file` 天然可回读（read-set 登记同步生效，见 T0b）。
- **验收要点**：落盘后信息零丢失（回读可还原原文）；会话删除时归档清理策略配套落地；
  测试覆盖「恰好达限 / 超限一字节」边界。
- **耦合**：与 A8 同设计——A3 出落盘句柄、A8 定结果文本协议，应同卡或紧邻落地。

### A4 循环检测增强

- **机制精华**：在「连 3 轮相同 tool_calls」之外增加内容级复读窗口判定（reasoning/text 复读）。
- **mcode 证据**：调研 §3.9（`llm-reply-loop-guard.ts:24-38`）。
- **apiarist 落点**：`agent/liveness.rs`（现状 `LoopWatch` 连 3 轮相同 tool_calls 判停，:56-75）。
- **验收要点**：阈值可先抄 256 窗口 / 16 distinct 再按本地模型调；liveness 单测增
  「复读窗口停轮」用例；**不得误杀合法长生成**——判活看「有没有输出」不看「有没有跑完」
  （120s 硬超时误杀 210s 合法生成是既有教训，AGENTS.md §3）。

### A5 只读工具元数据登记（并行缓行）

- **裁定变化**：调研建议为批内并行；裁定（设计文档 Q4 / ADR 0006 裁定 A5）要求波次 1
  **维持串行**，仅在工具定义登记只读性元数据。
- **落点**：工具定义加只读标记（read/grep/glob/list_dir/get_env = 只读；edit/write/run_script = 写）；
  波次 1 不消费，为后续并行与 PTC 式批处理留接口。
- **验收要点**：元数据登记测试；行为零变化（仍顺序执行，`agent/tools.rs` 不动）。
- **并行化立项前置**：核对 `qwen3_strata` 档对并行工具结果的归属处理
  （[ADR 0008](../decisions/0008-tool-call-profile-strata.md) §1 隐患：模板合并连续 tool 消息、
  只读 content、忽略 tool_call_id）；`generic` 档端点可先行。

### A6 edit_file 编辑内核（已裁定）

- **契约**：[设计文档 §5.1–5.6](edit-file-tool-surface-design.md)，本文不展开。要点：
  唯一字符串替换 schema（`path` + `edits[]` + `replace_all`）；两级匹配梯（精确 → 受控模糊
  + 保真/膨胀守卫，均 fail-closed）；批量 edits 对原始内容匹配、逆序应用、整次原子；
  read-set 弱校验 + 失配回灌；可行动文案矩阵；复用回收区快照 + 前后 sha256，
  补 temp/fsync/rename 原子写；`gate_fs` 零新授权语义。
- **落点**：`tools/fs/edit.rs`（匹配/护栏为纯函数层，可独立于 IO 测试）；
  前置是 §8.1 的 T0a（definitions 拆分）与 T0b（read 行号前缀）。
- **验收要点**：设计文档 §6.3 测试计划九组（唯一性 / 双守卫 / 前缀剥离 / 逆序应用 /
  原子性 / 自计数 / 编码风格保留 / 授权 / read-set）。
- **证据**：调研 §3.15；mcode 实测 93 任务通过率 0.925→0.978（技术报告 §6.3）。

### A7 grep/glob 检索工具（已裁定，路线 A）

- **契约**：设计文档 §5.7。要点：内核独立工具；`grep`（pattern + literal 开关 +
  output_mode 三态 + limit/offset 分页，续读 next_offset **保留全部搜索参数**）与
  `glob`（sort=modified 截断时保最新）；默认排除项目 ignore 规则 + 依赖/构建/缓存目录；
  **敏感文件（.env / 私钥 / ssh 配置）内核强制恒排除，`include_ignored` 也绕不开**；
  越界 offset 返回「此处没有条目」显式文案；描述明令禁止经 run_script 调 grep/rg。
- **依赖**：regex / globset / ignore 三个纯 Rust crate（无 FFI、无平台面），
  交付说明按仓规登记 crate 名、版本、用途、新构建面。
- **验收要点**：设计文档 §5.7 契约条目 + §6.3 grep/glob 测试组。
- **耦合**：分页续读文案与 A8 的 continuation_hint 协议统一，避免两轮工具结果行为变更评估；
  建议 A8 先行或同批。

### A8 结构化截断恢复协议

- **机制精华**：截断不是丢失而是协议——continuation_hint（tool / preserve_args /
  instruction / next_offset / offset_unit）引导续读；大输出 head_tail（首 45% 尾 55%）
  保两头；切分 UTF-8 安全；文案警示「勿盲目重跑副作用命令」。
- **mcode 证据**：调研 §3.16（`desktop/output-limit.ts`）；实测检索准确率 0.706→0.754（技术报告 §6.3）。
- **apiarist 落点**：与 A3 同设计；A3 的落盘句柄即 continuation_hint 的 path/next_offset 载体。
- **验收要点**：预览切分不截断多字节字符；续读保留参数；首尾边界与越界 offset 测试；
  现有「已截断」文案升级为协议文案——属工具结果文本行为变更，按 §8.4 纪律执行。

## 5. 波次 2 详细规格（B1–B7）

### B1 MCP 延迟披露（Tool Search）

- **机制精华**：核心工具（文件/搜索/shell）恒内联；MCP/扩展工具超双阈值
  （估算 schema 总体积 ≤27.5k tokens 且 ≤64 个）即**整池延迟**：候选转入检索索引 +
  延迟调用注册表，模型经 `tool_search` 发现 schema、经 `mcp_invoke` 执行（走同一套
  校验/hooks/权限门）；每请求恒载 ≤2k tokens 的 server 分组目录（部分列表绝不暗示工具缺失）。
  mcode 实测：每会话输入 tokens −46%、通过率 88.5%→93.0%、未缓存输入 −95.9%。
- **apiarist 落点**：`mcp/registry` + 工具装配层。现状全量 schema 注入，仅「工具数 > 20」
  提示不截断（`mcp/registry/query.rs:27-49`）——调研报告判定「明显差距」。
- **本地模型适配**：内网小模型检索能力弱——目录需含名称+描述；BM25 可先退化为关键词
  打分避免新依赖；延迟参数做无损类型修复后再过 schema 校验（mcode 实测调用错误 3.15%→0.46%）。
- **ADR**：触碰 [ADR 0010](../decisions/0010-mcp-client-integration.md) MCP 语义，落地前补登记；
  窗口冻结与 B2 联动（B1 落地须同时建立 B2 的变更通道）。
- **落地记录（2026-12-10）**：ADR 0010 §4A 增补裁定 L1–L5 先行登记；实现 =
  `mcp/registry/deferred.rs`（双阈值判定 + server 分组目录 + 关键词打分检索，
  保底集纪律：分组头与全部名字绝不因预算丢弃，描述是增项）+
  `tools/mcp_proxy.rs`（`tool_search` / `mcp_invoke` 代理工具定义与执行；
  invoke 复用 `mcp_call` 同一套授权门 / 校验 / 审计 / 超时取消，零旁路）+
  `turn.rs` 装配分支（延迟形态 = 内建 + 代理工具 + 目录系统注记，形态随
  B2 窗口起点定格、窗口内不翻转）。真 mock MCP server 端到端不在自动化范围
  （与既有口径一致），收益验证走 D5 台账（§9）。

### B2 前缀布局不变量 + 窗口冻结

- **机制精华**：布局不变量「会话可变字段永不在不可变前缀块之前」；窗口内工具声明
  字节级不变，会话中途 MCP 增删改以「下一条用户消息后的尾部通知」呈现；被移除工具返回
  显式 unavailable；窗口终点是下一次压缩（历史反正要重写），下轮重新规划工具集。
- **apiarist 落点**：请求装配层 + 工具列表变更通道。工具 schema 已走 API tools 字段、
  system prompt 短（`context.rs:96-105`），基础好，缺冻结/布局约定——低成本可立 invariant。
- **价值**：内网 vLLM 部署（automatic prefix caching）同样受益，缓存命中前缀字节级不变。
- **落地记录（2026-12-10，MVP）**：新增 `agent/window.rs`（`ToolWindow`，内存态不落库）
  ——工具集窗口起点快照、窗口内字节级不变；MCP 增删改以尾部系统注记呈现（同一变更
  只通知一次）；窗口终点 = 压缩成功（`run_compact` Accept 分支清除快照）。
  **未覆盖（登记为后续项）**：① 被移除工具的「unavailable 专属文案」——✅ 已收口
  （B2FU1，merge 690ce13：`ToolWindow` 移除集 + `unavailable_outcome` 三重条件替换，
  +6 例，台账 §11 详录）；② system 内可变段的整段重排（布局不变量的另一半）——
  ✅ 已收口（B2FU2，merge dbdf843，+2 例）：`compose_turn_system` 段序改为
  编排摘要 → 行业包摘要 → 意图机制段 → 命令贡献点（每消息可变段恒在末位），
  稳定前缀跨轮字节级不变，vLLM automatic prefix caching 可命中；tests/common.rs
  两个基线 helper 按新序复算（关闭态逐字节等值契约的新基准），台账 §11 详录。

### B3 显式准入失败语义

- **机制精华**：替换后连同系统提示与工具定义**全量重测**；仍超限则显式抛错并附无内容
  尺寸诊断（mcode `POST_ADMISSION_FAILED`），**不做静默丢弃**。
- **apiarist 落点**：`endpoint/overflow.rs`、`context_guard/mod.rs:179`。
  **先复核**「压缩失败不阻断本轮」是否存在静默超限发送路径；如有，对齐为显式失败。
- **复核结论与落地记录（2026-12-10）**：**无静默路径**——`guard_turn` 压缩失败只
  记日志并按原历史发起（一期裁定：宁可撞服务端超长报错也不丢用户输入），超窗后
  overflow 两段降级耗尽即把服务端错误显式上抛并落系统注记，规格的对齐条件不成立。
  轻量对齐已做：降级耗尽的超窗错误附**本地尺寸诊断**（`admission_diagnostic`：
  占用/窗口/百分比/来源如实标注 + 恢复动作建议），对齐 mcode「显式报错 + 尺寸
  诊断」语义。**未对齐（登记）**：mcode 的「压缩后主动全量重测拒绝发送」——apiarist
  以服务端拒绝为最后防线，主动重测需分词器/精确度量，收益待台账数据说话。
- **常数纪律**：压缩触发公式以源码为准（`provider-budget.ts:50-54`：
  `outputReserve = min(O, floor(C/4))`，触发 = `floor((C − outputReserve) × 0.95)` 再与 L 取小），
  **不得**采用第三方拆解文公式（调研 §7 第 1 条）。

### B4 压缩候选阶梯

- **机制精华**：压缩模型输出被 max_tokens 截断时自动降级到更小候选重试，
  而非交付半份摘要。
- **apiarist 落点**：`endpoint/command/compact.rs`。
- **落地记录（2026-12-10）**：`COMPACT_LADDER` 三档指令（约束单调递增，输出预算
  恒 512 不动）+ `collect_summary` 以 `FinishReason("length")` 判截断 + 纯函数
  `ladder_action`（降级 / 耗尽）；三档耗尽显式失败，绝不把半份摘要写进历史。
  端到端（真模型截断复现）不在自动化范围，如实登记。

### B5 apiarist-cli 结构化输出

- **机制精华**：stdout（结构化结果）/ stderr（日志）严格分离 + stream-json NDJSON
  （schemaVersion/sequence）+ `--output-schema` 校验（显式 `STRUCTURED_OUTPUT_INVALID`
  类错误）+ 退出码表。
- **apiarist 落点**：`apiarist-cli`（stdout/stderr 分流已有基础，`main.rs:40-42`；rpc 现裸透传，
  `args/command.rs:110`）。增 `--output-format json|stream-json` 与 `--output-schema`。
- **依赖**：JSON Schema crate，交付说明按仓规登记。价值：apiarist-cli 可进 CI 与脚本。
- **落地记录（2026-12-10）**：`apiarist-cli/src/output.rs`——`--output-format json|stream-json`
  （json 单包信封 / stream-json NDJSON 逐事件行）+ `--output-schema`（校验失败以
  `STRUCTURED_OUTPUT_INVALID` 前缀显式报错）+ 退出码表（0 成功 / 1 运行错误 /
  2 参数错误 / 3 schema 校验失败）；`rpc` 子命令接线，stdout 只出结构化结果、
  日志全走 stderr。**依赖登记**：`jsonschema 0.65.0`（`default-features = false`，
  规避默认的 URI/idna 等重特性面）；连带 16 个传递依赖，全部纯 Rust、无 FFI、
  无平台面。用例 +9（output.rs 内嵌）。编排派发：scope 14a0c86a → 任务 922ce2cc
  **verified**（一次通过），交付与编排者预验证**零差异**，`--no-ff` 合并 358c188。

### B6 工具描述工程规范

- **机制精华**：参数名内嵌单位（`timeout_ms`）；未知键拒绝而非静默默认；反模式引导；
  截断续读协议预声明；契约测试强制描述一致（mcode 用契约测试强制云/端描述一致）。
- **apiarist 落点**：`tools/defs.rs`（T0a 拆分后）描述集中审查 + 描述契约测试。
- **排序**：在 T1/T2 新工具落地后做一次全量描述审查，避免审两遍。
- **落地记录（2026-12-10）**：`tools/defs_description_tests.rs` 七条契约——
  描述实质性（≥10 字符）、授权边界工具必须声明授权语义、免授权工具显式声明、
  参数级 description 全覆盖（递归含 items/oneOf）、edit_file 反模式引导
  （唯一性 + 逐字匹配）、检索工具分页续读协议预声明、grep 禁止经 run_script
  绕道。契约测试当场抓到一个真实缺口：`update_plan.tasks[].status` 无参数
  描述，已修复。规范以测试固化，不再另写文档。

### B7 性能门禁

- **机制精华**：照抄 mcode performance-ci 回归预算：时长 >25% 且 >1s、
  CPU >20% 且 >0.5 core-秒、峰值 RSS >20% 且 >32MiB；5 对中 ≥4 对超预算判 REGRESSION；
  噪声限极差 > 中位数 30%。
- **apiarist 落点**：`scripts/` 第六条门禁，与五条正确性门禁并列；纯工具活、无产品语义，
  可独立落地。
- **落地记录（2026-12-10）**：`scripts/perf_gate.py`——mcode 回归预算原样吸收
  （时长 >25% 且 >1s、CPU >20% 且 >0.5 core-秒、RSS >20% 且 >32MiB；5 对中
  ≥4 对超预算判 REGRESSION；噪声限极差 > 中位数 30% 的对剔除）。默认度量
  `cargo build --workspace`（最稳定可复现基准）；`/usr/bin/time -v` 缺失时
  降级为只测时长并如实标注。pre-commit 条件触发（Cargo.toml/lock 或
  apiarist-core 源码变化时），纯文档提交不烧全量构建。AGENTS.md §1 已登记为
  第六条门禁。

## 6. 波次 3 详细规格（C1–C8）

波次 3 是对既有原则（「内核唯一权威」「审批是核心通道」「写意图单写者」）的加固，
C1–C3 落地不改既有裁定；C4/C5 触碰编排语义需登记。

### C1 能力租约

- **机制精华**：注册表状态机 `new→initializing→ready→failed`；轮次装配在**同步临界区**
  拍快照（mcode 源码注释「No await below this point」）、`finally` 释放；热更新只改注册表，
  in-flight Turn 持旧快照（只对下一 Turn 生效）；generation registry 按 leaseCount 延迟回收退役运行时。
- **apiarist 落点**：`mcp/registry`（现状手动 reload 刷新，`mcp/registry/lifecycle.rs:33`）+
  运行时装配层（现状每轮从内存快照 clone，`turn.rs:88-90`——快照已有，缺租约计数/状态机/竞态防护）。
- **验收要点**：「本轮所见即本轮所用」——轮中 reload 不影响 in-flight 轮；重连不杀在用连接。
- **落地记录（2026-12-10）**：`mcp/registry/lease.rs`——`LeaseRegistry`
  （generation 计数 + 按代际在租计数 + 退役代际回收）+ `ServerPhase` 状态机
  （pending/initializing/ready/changed/unavailable/disabled 合法迁移表）+
  `LeaseGuard` RAII 句柄（drop 即归还，`?` 提前错误路径同样覆盖）。接线：
  `turn.rs` 装配点 `LeaseGuard::new`；`discovery::apply_tools` / `lifecycle`
  停用与降级分支推进代际。B2 窗口冻结仍是「窗口内字节级不变」的第一防线，
  租约是第二防线（代际语义）；两者叠加后「轮中 reload 不影响 in-flight 轮」
  有机制保证。apiarist 现状快照即 clone、无退役运行时对象，leaseCount 保留为
  诊断面（`active_leases`），回收挂钩留待未来多运行时形态。

### C2 历史提交版本号 + 统一回读

- **机制精华**：所有历史写入经单一写入器五步（快照校验 → 串行化写入 → **回读校验** →
  取单调 revision → 投影门 → Ack）；写后回读保证「落库即可信」，revision 给下游增量同步锚点。
- **apiarist 落点**：`state` messages 写入路径——把分散的「写入后读不回」自检
  （`state/projects_crud.rs:23,39` 等）收敛为公共 helper；messages 增 per-session 单调
  revision；视图按 revision 增量同步。
- **价值**：强化「内核唯一权威、视图仅投影」；亦是 D3（rewind/fork 已提交边界语义）的地基。
- **落地记录（2026-12-10）**：v30 迁移给 messages 加 per-session 单调 `revision`
  （存量行按 id 顺序回填，幂等护栏同 v29 口径）；写入统一走 `add_message_typed`
  （拆出 `sessions_messages_revision.rs` 兄弟 `impl Store` 块）：插入即
  `COALESCE(MAX(revision),0)+1` + 同连接写后回读校验（读不回显式失败，不静默）；
  `replace_with_summary` 旁路补 `revision=1`（压缩即新会话段，锚点重新计数）；
  新增 `list_messages_after(session, watermark)` 增量回读锚点
  （`idx_messages_session_revision` 索引）。幂等命中（dedup_key）不占新 revision。
  视图侧按 revision 增量同步的接线属视图层消费，随 C5 水位补投一并评估。

### C3 轮次围栏扩面

- **机制精华**：审批回调到达时校验轮次相位与租约同一性（mcode `openToolResultTail` 语义），
  失效轮次直接 block（「Tool-result delivery seam is closed」）。
- **落地记录（2026-12-10）**：`permission/fence.rs`——`TurnHandle`（进程级代际 +
  `ActiveFlag` 活跃标记，drop 即置失效）+ `deliver_or_block`（reply 统一入口：
  先验相位再投递，失效轮次拒绝并清残留 pending）+ `close_session_turn`
  （按会话关缝）。接线：`ask` 发起时捕获句柄；`session/cancel` 置位取消后
  同步关缝；`orch_cancel` 工具经 `cancel_task_with_fence` 取消 worker 时
  经注册表反查会话键关缝（`TASK_SESSIONS` 映射）。此前缺口：pending 在轮次
  取消/超时后可能残留（oneshot sender 未消费），迟到裁定会「成功」投进没人
  听的缝——现在显式拒绝。worker 现状 audit_only 无 pending，围栏是前瞻保险。
- **apiarist 落点**：`permission/ask`（现状等效防护已有：300s 超时、按 requestId remove 防迟到、
  超时不冒充拒绝）、worker cancel 路径。
- **方式**：作为 checklist 复查现有回调路径；apiarist 缺 context-reset 围栏，复核发现缺口再补。
- **红线**：本项改动不得缩短任何覆盖审批等待的超时（须严格大于
  `APPROVAL_TIMEOUT_SECS=300`，AGENTS.md §4）。

### C4 worker 产出消费确认

- **机制精华**：完成事件带 idempotencyKey，主会话侧 receipt 绑定才算已消费；未消费指数
  退避重投；事件落库带 dedupe key，崩溃后分页重放。
- **apiarist 落点**：编排事件表 + `worker/impl_backend.rs`（现状 TaskResult + 落盘证据，
  **无消费确认**——「worker 结果没人看过」歧义存在）。
- **ADR**：编排语义，落地前修订登记。
- **落地记录（2026-12-10，编排语义登记）**：幂等键 = `receipt-{task_id}-{epoch}`，
  由 `settle_execution` 在收敛入口统一判定（`task_event_exists`）：同代际重复收敛
  直接跳过产物 / receipt / claimed 三段落库。新增 `task.receipt` 事件类型
  （category=control，dedupe_key 同幂等键）——receipt 是受理凭证、claimed 是进入
  核对的流转，分开记。既有 `task_events.dedupe_key` 部分唯一索引与
  `submit_claim` 的状态机门槛（非 running/awaiting/verifying 拒绝）天然幂等，
  本卡不改 schema、不改 RPC 方法名与 JSON 字段。

### C5 轮次边界报告合并 + 水位补投

- **机制精华**：轮中到达的 worker 完成合并到轮末一次投递；投递水位落盘，重启补投一次、
  中断轮报一次失败不静默重跑。
- **apiarist 落点**：编排调度器（500ms tick 层；租约阶梯/进度预算/事务性事件追加/outbox/epoch
  重试底座已有，补合并与水位语义）。
- **ADR**：同 C4，编排语义登记。
- **落地记录（2026-12-10，编排语义登记）**：① **轮次边界报告合并**——
  `merge_round_boundaries` 以通知游标为起点聚合「真终态任务」（按事件 task_id
  回查任务行状态，非终态不计入），每 scope 每轮发一条 `scheduler.round_report`
  事件（dedupe 键 = 游标时刻），无新终态零成本。② **水位补投**——outbox 投递
  游标 `delivered_cursor` 只进不退：建库时以最大 `created_at` 为基线
  （历史不重放，重连补投走 `event/list`，与父会话通知首跑基线同口径），
  `pending_outbox_after` 只投水位之后的新事件。既有事务性 outbox +
  epoch 重试 + late_artifact 语义不变；不改 RPC 方法名与 JSON 字段。

### C6 凭据租约代理（设计对照）

- **机制精华**：短时效 token + generation 栅栏；长效凭据只留 host；capability 文件 0600 +
  unix socket；unauthorized 即失效。
- **apiarist 落点**：插件「不得直接获得写句柄」原则的具体机制承载——可直接用于
  write-intent / 授权记忆的撤销语义。插件/授权体系设计期吸收。

### C7 远程 MCP OAuth 纪律

- **机制精华**：PKCE S256 强制；客户端注册三级降级（预注册→CIMD→DCR）；环回回调；
  token 0600 存储；--no-browser paste-back（SSH 场景）。
- **apiarist 落点**：`mcp/` 扩展 http/sse 传输时吸收；当前传输面不动，暂无需实施。

### C8 插件契约工程纪律

- **机制精华**：公开 JSON Schema + 确定性 validator + test-vectors 契约回归数据；
  外部作者与内置插件同一校验路径；发布审计纪律（机器可读清单 + 逐文件内容扫描 +
  发布授权记录）为未来开源预留。
- **apiarist 落点**：插件体系落地（[ADR 0011](../decisions/0011-skill-spec-plugin-scope.md) /
  [ADR 0015](../decisions/0015-plugin-boundary-and-terminal.md) 范畴）时吸收。
  注意：mcode README「Plugin-defined subagents」超出其 V1 schema 实现，以 V1 为准（调研 §7）。

## 7. 波次 4 方向项的裁定入口（D1–D10）

**2026-12-10 用户裁定：D1–D10 全部裁定完毕**（D2 先前收口；D3 立项后批次 6 收口；
D5/D6/D7 先前收口；D9 立 ADR 0022；D10 方法论登记 §9.4；D1/D4/D8 缓行登记）。逐项判断已在
§3 全景表给出，此处只列**裁定入口与耦合**：

| 项 | 裁定入口 | 耦合与前置 |
| --- | --- | --- |
| D1 PTC | ⏸ 缓行（2026-12-10 裁定）：接入强模型端点后做端点级能力开关（`TurnPolicy` 字段）再评估 | 依赖强模型端点接入；QuickJS/WASM 运行时依赖面大（Rust 侧 quick-js/deno_core）；收益大头已由 A5/B1 拿到 |
| D2 工作态账本 | 随下一次编排波次立项 | ✅ 已收口（2026-12-10，批次 5 派发，cherry-pick c65c6a0，+9 例）：v31 `work_ledger` 表（四 kind / 三 status 词表写入侧校验 + CHECK 兜底）+ 只追加显式关账语义 + worker 注入（LEDGER_BUDGET=1500 字符，读失败降级空串不阻断派发）+ `orchestration/ledger/append|list|close|supersede` RPC（守卫全在 Store 层）。MVP 未含失效条件/取代链接细化——supersede 仅状态位，字段级链接登记为后续增强 |
| D3 rewind/fork/btw | ✅ 收口（2026-12-10 批次 6 编排派发，merge d00e5ab / 1be37b7，+16 例）：/rewind = v32 `file_snapshots` 台账（覆盖快照锚定 per-session revision）+ 按 revision 删后缀（同事务清台账）+ 覆盖文件从新到旧还原 + `/rewind` 命令与 `session/rewind` RPC；/fork = 消息前缀复制（保留 revision/created_at，dedup_key 不复制防跨会话撞 v20 幂等索引）+ `/fork` 与 `session/fork`；compact / 删会话同事务清快照防锚点错位；斜杠菜单渲染上限 8→12。worker 交付与预验证逐字节一致（verdict 假阴性，台账 §11 详录） | **明示**：compact 硬删历史（`replace_with_summary`）→ 回滚深度 compact 后归零（MVP 如实，台账同事务清防错位）。/btw 缓行——须符合 ADR 0020（旁路不得抄第二份 run_turn 循环）。fork 的 worktree 端口（复用 `worktree/create.rs::add_worktree`，与 [ADR 0019](../decisions/0019-worktree-multi-agent-collaboration.md) 同向）未做，登记后续；「冲突文件自动跳过」无取证不可照抄（§10.1 条 4）。缺口盘点与派发过程详录见台账 §11 批次 6 记录 |
| D4 Hooks | ⏸ 缓行（2026-12-10 裁定）：随插件体系设计吸收事件面 | 「fail-open + 并发上限 + 事件预算」组合；与权限门 fail-closed 的语义分工要先裁清 |
| D5 效率台账 | **建议提前**，独立于波次 4 | 纯工具活，无需产品语义 ADR；是 §9 全部收益度量的基础 |
| D6 Stack 技能 | 无需 ADR（纯文本资产） | ✅ 已收口（2026-12-10，a5c7bb5）：五件（`context-tax-audit`、`subagent-split-check`、`long-session-check`、`independent-review`、`evidence-first-review`）改编落 `.trae/skills/`，MIT 出处与 apiarist 落点逐件标注 |
| D7 沙箱/trash | trash 护栏可低成本吸收 | ✅ trash 护栏已收口（2026-12-10，cc98b4b）：`tools/fs/gate.rs` 受保护目录祖先写侧硬拒绝（系统目录 + 根 + home 下 `.ssh`/`.gnupg`/`.password-store`，词法折叠 `..` 防绕道，授权/worker 模式均不豁免）+ `run_script` 描述删除引导；沙箱仍仅远期研究（开源版 Linux 后端未注册、默认全关） |
| D8 Mini Apps | ⏸ 缓行（2026-12-10 裁定）：随插件 UI（WebView 沙箱）规划对照 | 一个能力包 = 人机双表面 + 技能 + MCP 工具 + hostConnectorPolicy；持有成本公式（Eq. 16-17）已登记为插件目录预算裁定依据；supervisor generation 生命周期（cold/quarantined/cutover）对照留规划期 |
| D9 模型配对 | ✅ 收口（2026-12-10，[ADR 0022](../decisions/0022-model-pairing.md)，零代码） | 强模型协调位 + 快模型 worker 位 + 禁止角色反转固化为裁定；能力面已齐——default 端点（协调位）+ `orch.roleBindings` / `tasks[].model`（worker 位，`worker/backend.rs::resolve_for` 解析链）；不建按难度自动选模型机制；推荐口径：default 端点指强模型、roleBindings 统一绑快模型 |
| D10 双速迭代 | ✅ 方法论登记（2026-12-10，§9.4）；实施随 §9.1 任务集扩展 | 内环轻量 + 人工评审诊断切片；promote 到全量 + held-out + 冻结验证器；验证器更新重放归档轨迹、旧判定永不覆盖 |

## 8. 实施排序与依赖

### 8.1 已裁定工单（调研 A5–A7，可直接拟任务卡）

排序按依赖，不按波次编号。每卡一段式产出，卡间可并行度见「依赖」列：

| 卡 | 内容 | 依赖 | 关键纪律 |
| --- | --- | --- | --- |
| T0a | `tools/mod.rs` 的 `definitions()` 拆到 `defs.rs` | 无 | **纯搬移**：`git show HEAD:` 逐行比对「丢失 0 / 变化 0」；回滚目标是跑前快照不是 HEAD（仓常年脏）；现 260 行，不拆则加工具必破 300 行红线 |
| T0b | `read_file` 输出加 `N→` 行号前缀 + read-set 登记 | 无（与 T0a 可并行，不同文件） | 行为变更（Q6 已裁）：先跑全量 UI 场景盘点，历史重放断言与 `tests/ui/scenarios/` 同步更新；前缀只进工具结果文本，不进存储/审计字段 |
| T1 | `edit_file`（匹配梯 + 三重护栏 + 逆序应用 + 原子写 + 快照 + 审计 + 文案矩阵） | T0a、T0b | 整次原子（任一失败零落盘）；匹配/护栏为纯函数层；`gate_fs` 零新授权语义；测试计划见设计文档 §6.3 |
| T2 | `grep` / `glob`（路线 A，三依赖） | T0a；建议与 A8 同批或其后 | 依赖按仓规登记；敏感文件排除内核强制；两条路线不得混做 |
| T3 | 只读性元数据登记（read/grep/glob/list_dir/get_env） | T1、T2 之后 | 只登记不消费（Q4 已裁）；为并行立项留接口 |

**T0a/T0b 是硬前置**：T0a 不破 300 行红线，T0b 是「模型能逐字复现文件内容」的前提
（没有行号前缀，`old_string` 的复现率会显著下降，编辑内核的匹配梯形同虚设）。

### 8.2 跨波次依赖

```text
T0a ─┬─> T1(edit_file) ──> T3(元数据登记)
T0b ─┘                        ▲
A3(落盘归档) ──> A8(截断协议) ─┴──> T2(grep/glob 分页文案统一)
A1(重试) ──协同──> A2(中断呈现)          A7 与 T2 同一件事
B2(布局不变量+冻结通道) ──> B1(延迟披露)
C2(revision) ──> D3(rewind/fork)
D5(效率台账，建议提前) ──> 波次 1/2 全部吸收项的收益验证
```

两处联动值得指明：

- **A8 与 T2 的文案统一**：检索分页的 `next_offset` 与通用截断协议若是两套文案，
  模型要学两种续读姿势。建议 A8 的 `continuation_hint` 字段集作为 T2 分页输出的载体。
- **B2 先于 B1**：延迟披露会改变工具列表，若没有冻结通道，每次 MCP 增删都击穿前缀缓存，
  B1 的 −46% 收益会被缓存失效吃掉一半。

### 8.3 排序原则

1. **信息保全优先于效率优化**：A3/A8（截断即丢失）是数据丢失类缺陷，B1/B2 是成本优化类，
   前者先做。
2. **工具面优先于治理面**：调研 §8 结论——差距最大的不是上下文治理而是工具面本身，
   A6/A7 是波次 1 第一优先级（且已裁定，无裁定阻塞）。
3. **韧性可独立并行**：A1/A2/A4 与工具面零耦合，可与 T0/T1 并行派发（worktree 隔离，见仓规）。
4. **收益度量先行**：D5 台账建议在波次 1 开工前就位，否则 A1–A8 的收益无法证伪。

## 9. 收益度量

调研 §8 结论：以 D5/D10 的效率台账作为后续所有吸收项的收益度量基础——**没有台账，
每一项「吸收后更省了」都是声称不是事实**。mcode 方法论的可借鉴处正在于此：每个机制
带常数、带阈值、带对照实验、带非劣性门，对自己不利的数据也如实登记。

### 9.1 最小 harness（D5 提前落地形态）

| 件 | 内容 | mcode 对应 |
| --- | --- | --- |
| 固定任务集 | 从 apiarist 真实派发任务中抽 10–20 个，覆盖「改代码 / 检索 / 长会话 / 编排」四类 | 230 任务对照集 |
| 台账字段 | 每任务：输入/输出 tokens、请求数、轮数、工具调用数与错误数、墙钟时长 | Table 3/4 指标列 |
| 质量门 | 非劣性判定：预注册 margin + 配对 bootstrap CI；不报未测量的量 | Eq. 13、§2.4 规则 |
| 运行制式 | 同一模型 checkpoint 跑「吸收前/后」两臂；跨模型验证收益是否持续 | 报告 §6.4 Table 14 |

落地形态建议为 `scripts/` 下的回归脚本 + 台账 JSON（复用 B5 的 stream-json 输出面），
不引入新依赖。「上下文税」盘点法可直接借用 mcode-stack 的 `context-tax-audit` 技能（D6）。

> **2026-12-10 落地状态（MVP）**：`scripts/efficiency_ledger.py`（标准库、只读连接
> `mode=ro`）从内核库聚合编排任务的 tokens / 请求数 / 工具调用与错误 / 墙钟，
> 台账产物 [efficiency-ledger.md](../research/efficiency-ledger.md)（固定任务集 =
> 当前 11 个真实派发任务，重跑脚本即刷新）。偏差登记：工具错误数**可测**
> （`tool_json.ok=false`，无需按未测量处理）；轮数无独立字段、登记为未测量；
> 输出用 markdown 而非 JSON（B5 未落地前不预设输出面）；**质量门（非劣性判定）
> 未实施**——待任务集扩到 10–20 个且覆盖四类后再落地。

### 9.2 吸收点 → 成本项映射

mcode Eq. 5 把上下文账单逐项分解，每个机制打其中一项。apiarist 侧映射（用于台账归因）：

| 税项 | 打此项的吸收点 | 预期方向 |
| --- | --- | --- |
| 每请求重复计费的工具声明 | B1（46.2k→~2k/请求量级）、B2（缓存命中） | 输入 tokens 大降 |
| 截断丢失引发的重读/重跑 | A3、A8（mcode 实测检索准确率 0.706→0.754） | 请求数降 |
| 整文件重写 | A6（mcode 93 任务通过率 0.925→0.978） | 输出 tokens 降、失败轮降 |
| shell 检索吃满上下文 | A7 | 输入 tokens 降 |
| 失败即终态的整轮作废 | A1、A2、B3、B4 | 有效产出率升 |
| 空转/复读轮 | A4 | 轮数降 |
| 状态撕裂返工 | C1–C5 | 难以直接计量，以故障 case 数记 |

### 9.3 性能维度（B7）

效率台账管 tokens，性能门禁管资源：时长/CPU/RSS 回归预算 + 4/5 对判定 + 噪声限极差。
两者并列构成 apiarist 门禁的第六条与其数据面延伸。

### 9.4 双速迭代与验证器校准（D10 方法论登记，2026-12-10）

mcode §3.24 / Figure 25 的方法论，登记为 apiarist 后续演进的执行口径；实施部分随
§9.1 任务集扩展（现 11 任务）落地，本轮零代码：

- **内环轻量**：轻量构建 + 小规模人工评审的高价值诊断切片（暴露通用
  prompt / 工具契约 / 上下文 / 运行时缺陷，而非基准特异怪癖），快速迭代。
- **收敛晋升**：机制收敛后才 promote 到完整基准与**不相交 held-out 集**，
  配冻结验证器。
- **验证器校准**：验证器更新时**重放归档轨迹**检查判定变化；新版本发布到
  任务库，**旧结果永不覆盖**。
- apiarist 直接可用面：worker 交付的 LLM 语义核对（如交付声明与证据的核对）
  应视为「冻结验证器」——核对规则版本化，规则变更后按本条重放历史任务核对
  判定；台账扩任务集时保留归档轨迹（会话 messages 不删）供重放。
- PTC 开启时验证器检查 `run_code` 内实际执行的工具操作而非顶层工具名——
  apiarist 暂无 PTC（D1 缓行），预留登记。

## 10. 不吸收项与风险登记

### 10.1 不吸收项（调研 §6，8 条）

1. **云端智能审批**（consult cloud gateway）：与本地优先/内网原则冲突；只参考本地
   三模式（Ask/Auto/Full）的语义划分。
2. **QuickJS PTC 本体**：见 D1，短期不引入 WASM 运行时依赖。
3. **store/load 持久性文案**：mcode 文案称「last until the app restarts」而实现不跨重启
   （`store.ts:26-34`）——若未来吸收，以源码语义为准，apiarist 侧文案写实。
4. **「冲突文件自动跳过」**：/rewind 的该判定不在开源仓，无取证实现，不可照抄。
5. **沙箱成熟度**：开源 Linux 沙箱未注册后端、默认全关，不能当作已落地参考。
6. **computer-use 驱动与 Chrome 扩展本体**：不在开源仓（开源侧为空壳 + fail-closed 门禁）；
   浏览器相关吸收仅限传输抽象、controlled-tab 租约、ref 重绑纪律与紧凑观测预算。
7. **市场服务端**：校验/发布脚本不在开源仓，只参考客户端边界与 manifest 契约。
8. **SDK 交互式审批回调**：mcode SDK 权限仅策略枚举（smart/full/off）；apiarist 审批交互是
   核心通道（300s 排序约束），将来做 apiarist SDK 不可照抄此点，应参考其 ACP 的
   `session/requestPermission` 回调形态。

### 10.2 实施风险登记

| 风险 | 涉及项 | 防线 |
| --- | --- | --- |
| 第三方口径污染实现 | B3/B4、A3、C8、D8 | 常数与机制一律以调研报告的源码路径为准，不以拆解文为据（差异全表见调研 §7，10 条） |
| 小模型能力错配 | B1（检索弱）、A6（批量失败率）、D1（写 JS 编排） | B1 目录含名称+描述、BM25 可退化；A6 整次原子 + 可行动文案；D1 暂不做 |
| 并行归属歧义 | A5 | Q4 已裁串行；`qwen3_strata` 档核对前不并行 |
| 审批超时排序被破坏 | C3 及一切新增超时 | 覆盖审批等待的超时必须严格大于 300s（AGENTS.md §4） |
| 行为变更未盘场景 | T0b、A8、A6 文案 | 落地前跑 `scripts/ui_test_inventory.sh --gate`，selector 登记 `test_selectors.rs` |
| 依赖回潮 | T2、B5 | 只引纯 Rust 无 FFI crate；thiserror/env_logger/tracing 禁止回潮（`pattern_scan.py` E3） |
| 未核实项凭印象实现 | A6 阈值 | 膨胀守卫阈值标「照 mcode 数值」（opencode 原始出处未溯源）；read 2000 行上限与 apiarist `DEFAULT_READ_LINES=2000` 是数值巧合，不构成互证 |

### 10.3 与既有裁定的关系声明

本文全部吸收项与 apiarist 既有裁定（run_turn 统一执行环 / 内核唯一权威 / 审批 300s 排序 /
worktree 隔离 / 回收区快照 / 授权三态）同向，无方向性冲突；吸收的实质是
「补细节、加显式失败语义、把分散自检收敛为统一机制」（调研 §8）。
触碰既有 ADR 语义的仅 B1（0010）与 C4/C5（编排），落地前登记。

## 11. 证据索引

- **mcode 源码**（基线 commit `8928e54`，2026-12-08 浅克隆）：逐机制路径见
  [调研报告 §3](../research/minimax-mcode-harness-analysis.md)（25 个机制面）与
  [设计文档 §9](edit-file-tool-surface-design.md)（编辑内核）；本文只引编号不重复路径。
- **技术报告**：《MiniMax Code: Harness Engineering for Agent Efficiency》
  （Eq. 5 上下文账单、Eq. 13 质量门、Eq. 16-17 持有成本、Table 3/4/14/16、§6.3/§6.4）。
- **mcode-stack**：`MiniMax-AI/mcode-stack`（MIT，2026-10-28），D6 五件技能出处。
- **apiarist 代码事实**：调研报告 §4 对照表（逐行号）；设计文档 §4。
- **既有裁定**：[ADR 0006](../decisions/0006-agent-tools-and-permission.md)（U2–U4 + §5 增补）、
  [ADR 0008](../decisions/0008-tool-call-profile-strata.md)、
  [ADR 0010](../decisions/0010-mcp-client-integration.md)、
  [ADR 0013](../decisions/0013-asset-governance-baseline.md) D3、
  [ADR 0019](../decisions/0019-worktree-multi-agent-collaboration.md)、
  [ADR 0020](../decisions/0020-agent-execution-api.md)。
- **前置调研**：[文件工具调研](../research/agent-file-tool-context-injection.md)（2026-12-06，
  A6/A7 的前身条目 A4/B10/B11 与结论 1–4）、
  [agent-ux-benchmarks](../research/agent-ux-benchmarks.md)（审批超时排序 §1.2/§5）。
- **仓规**：[AGENTS.md](../../AGENTS.md)（门禁五条、300 行红线、依赖登记、纯搬移纪律）。
