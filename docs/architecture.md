# 架构基线

日期：2026-11-07（2026-11-08 修订；2026-11-09 按 ADR 0005 改判视图选型；2026-11-25 按 ADR 0006 / 0007 与需求文档复核状态） · 状态：技术设计定型（`DESIGN`）+ 已裁定形态与写入面（`USER`）。标记体系见 [README](../README.md)。

> **效力边界**：视图形态**已裁定**——原生 GUI，不做浏览器（[ADR 0003](decisions/0003-native-gui-and-reference-only.md)）；写入面**已裁定**——默认收敛到当前会话目录、跨会话目录禁写（[ADR 0004](decisions/0004-session-workspace-and-asset-governance.md)）。内核 L1 为**自研 Rust 进程**，goose 仅作只读源码参考，不 fork、不整棵复用。定型的核心论点是「**内核定型，视图可换**」：L1 的 Rust 实现、ACP 单通道、领域端点白名单、权限与数据权威不变，可替换的只是**原生视图实现**。L3 视图框架已由用户指定为 **GPUI + GPUI Kit**（[ADR 0005](decisions/0005-ui-framework-gpui-kit.md)，`USER`）；落地细节为 `DESIGN`，G1–G6 验证未闭环前不得写成已落地能力。Slint / Iced 降为回退备选。

## 1. 分层

| 层 | 语言 / 组件 | 进程 | 状态 | 职责 | 禁止 |
|---|---|---|---|---|---|
| L1 常驻内核 daemon | **自研 Rust** / tokio / axum；参考上游 ACP 与 provider 层实现经验 | 单进程常驻 | **唯一有状态方** | agent 调度、会话、权限判定、审计、ACP 逻辑 Client（`fs/*`、`terminal/*`）、领域端点、回环 WS、模型出站与受控检索代理、**会话工作区分配与回收、写意图仲裁、写操作审计与软删除回收区**、文件监听与事件推送 | 不渲染 UI；不信视图或模型自报；不把状态复制给视图；不让工具进程自行出网或跨会话写入 |
| L2 极轻托盘宿主 | Rust / `tray-icon` + `muda` + `notify`，无 WebView | 常驻，极轻 | 仅窗口句柄与单实例锁 | 自启、托盘菜单、系统通知、单实例与端口管理、唤醒视图、优雅退出 | 不承载业务逻辑；不持有会话状态 |
| L3 原生 GUI 视图（**唯一视图**） | Rust + GPUI / GPUI Kit（[ADR 0005](decisions/0005-ui-framework-gpui-kit.md)） | 按需独立进程，不常驻 | 无状态，快照 + 事件游标 | 任务列表、决策收件箱、资源面板、日志与 diff、批准输入、**改动汇总与资产清单** | 不常驻；不自建状态；不碰真实绝对路径；不持凭据；不执行工具 |

> **实现补记（2026-11-10，[ADR 0007](decisions/0007-view-kernel-lifecycle.md)）**：L3 视图与 L1 内核的进程生命周期已绑定 —— 视图把内核作为**无控制台直接子进程**拉起并纳入 Windows Job Object（`KILL_ON_JOB_CLOSE`），视图退出（含被强杀）时内核一并结束；正常关窗经 `kernel/shutdown` RPC 优雅停机。因此上表「L1 单进程常驻」应读作**视图会话期内常驻**，不是开机自启的独立 daemon；复用外部手动 `apiarist serve` 时视图不接管。`apiarist-view.exe` 自身为 GUI 子系统，不带控制台。此结论取代 [GUI 证据包 §6](research/probes/2026-11-09-v1-view/INDEX.md) 的「分离启动、关窗后内核存活」。
>
> **平台差异（2026-11-25，[ADR 0012](decisions/0012-ubuntu-26-platform-pivot.md)）**：上述 Job Object 绑定只在 Windows 成立。Linux 当前只有「正常关窗优雅停机 + 直接子进程 `kill`」，**视图被强杀时内核可能残留**；进程组 / `PR_SET_PDEATHSIG` / cgroup 方案见 [R2](research/open-items/R2-linux-runtime-port.md)，尚未实现。

不再有 L3a 浏览器视图。L3 与 L1 共用同一套接口契约，不得各自演化协议。

## 2. 通信与协议

- 只绑定 `127.0.0.1` / `::1`；**不再托管静态页**，浏览器侧的 Origin / CORS / Host-DNS-rebinding 约束随形态否决一并取消。
- 一条 WebSocket 承载 ACP 与 `_` 前缀自定义方法，领域端点由 **L1 自研分发**，不依赖上游 `#[custom_method]` 宏；**不另起 REST 服务、不引入第二套 token 与状态机**。
- ACP 要求所有路径为绝对路径，但 `fs/*` 属 Client 侧职责：由 L1 实现逻辑 Client 并声明 `clientCapabilities.fs`；真实绝对路径只在 L1 按会话 root set 拼接，视图只提交相对名。
- 远端模型仅由 L1 调用，视图层无直连；token 在内核出站侧注入。**工具执行进程零网络 capability，出网唯一收敛到 L1 受控检索代理**（见第 5 节与 [security.md](security.md) 第 7 节）。
- **已收敛（2026-11-25）**：原生视图与 L1 **分进程 + loopback WS**，ACP 单通道保留；由 [ADR 0007](decisions/0007-view-kernel-lifecycle.md) 与 `crates/apiarist-view` 固定，不再是 `OPEN`。更轻的本地 IPC 仅作为未来备选，不在当前范围。
- **已落地（2026-11-10，[ADR 0006](decisions/0006-agent-tools-and-permission.md)）**：同一条 WS 上新增 `permission/request`（内核推通知）、`permission/reply`（客户端回普通请求，避免与反向 RPC 的 id 空间冲突）、`permission/resolved`（轮次取消 / 超时）、`tool/update`（工具开始与结果预览）、`_apiarist/session/workspace`（改绑）。长任务 `session/prompt` 被 spawn 到独立 task，收帧循环仍可处理授权回复，不会自锁。
- **已落地（2026-11-10，[ADR 0008](decisions/0008-tool-call-profile-strata.md)）**：新增 `session/profile`（返回当前端点的**工具调用契约档位**与**实际生效**的思考强度 / `max_tokens`）。视图与 CLI 据此显示实际状态，而不是用户的原始选择 —— 档位可能把「默认」注入为 `low`、把非法取值归一化，界面显示原始值等于说谎。

## 2.1 模型侧契约层（`OpenAI-compatible` 之外）

- **前提**：`OpenAI-compatible` 只统一请求/响应的**外壳**；服务端 chat template 对消息序列另有硬约束（思考强度取值白名单、思考内容回灌、工具结果呈现、消息顺序）。同一份请求体在不同部署上行为不同。
- **已落地**：引入**工具调用契约档位**（`crates/apiarist-core/src/tool_profile.rs`），**按端点隔离**：显式配置（`apiarist.toml` 的 `tool_profile`）优先，否则探测 `GET {root}/props` 并缓存，探测失败安静回落 `generic`。
- **`generic` 档必须保持与引入前完全一致的请求体**；所有特殊行为只在对应档位分支生效。

## 3. 数据契约（待 ADR 细化）

- **L1 内核持有单一本地状态库，是唯一写入入口**；会话能力表、任务、批准、审计、写意图表与会话资产索引归属同一权威。
- 不复用任何外部工作流的数据目录、CLI 或任务/步骤状态库；视图、托盘、工具进程都不得建立平行状态。
- 重连走「快照 + 事件游标」，批准事件不重放导致重复执行；内核已有 `client_events` / `client_cursors` 与 `events/since`（schema v14），批准事件 `replayable=0`；视图已实现自动重连与按 `eventCursor` 增量刷新（P2-6），首次连接才加载全量快照。领域变化、请求收据与 outbox 在同一事务提交后才启动执行器。
- 具体存储格式、事务边界、备份恢复与迁移路径：`OPEN`，需单独 ADR。

## 4. 会话工作区与写入仲裁（`USER` 裁定 + `DESIGN`）

依据 [ADR 0004](decisions/0004-session-workspace-and-asset-governance.md)。这是当前主要矛盾的落点：**文件污染与 token 污染是两回事**，此前的上下文预算设计只覆盖了后者。

- L1 为每个会话分配唯一 ID 与专属目录。探查脚本、测试代码、查询中间结果、下载片段等临时产物**强制落在该目录**，源码树不再是默认临时落点。
- 资产分 `scratch`（默认、临时、可回收、受配额）与 `artifact`（**仅用户显式「保留」**才升级）。写会话目录之外需提升写入 + 写意图登记；**任何会话都不得写其他会话目录**。
- 共享路径（源码树等）由 L1 维护**写意图表** `(path, session_id, lease, baseline_hash)`：写前登记、写后释放、崩溃或超时回收；冲突排队、拒绝并上报，**不允许静默覆盖**。备选为乐观写集（提交前比对 baseline hash）。
- 生命周期由 L1 负责：配额、**会话结束把 `scratch` 迁入冷归档（默认全留、可逆无损）**、生成资产清单、引用信号自动升级 `artifact`、仅「零引用 + 超期 + 容量触顶」三重条件满足才逐级淘汰。**「用完不删」不依赖模型记得清理，也不在会话结束时判定删 / 留。**
- 所有写操作记结构化审计；删除**先入会话级回收区**而非直接 unlink；破坏性操作进决策收件箱；GUI 按目录聚合展示改动与资产量，不逐条刷屏。
- **已收敛（2026-11-25）**：会话目录物理位置与命名（`data_dir/workspaces/<session_id>`）、授权确认粒度（分级记忆）已由 [ADR 0006](decisions/0006-agent-tools-and-permission.md) 固定；`scratch` / `artifact` 状态机与引用信号集合已在[需求文档](requirements/apiarist-requirements.md) §7 定型（物理表示倾向「单目录 + 状态标记」）；审计存储与保留策略已由 [ADR 0016](decisions/0016-data-governance-audit-encryption-backup.md) 固定（只追加、不设保留期、容量告警导出）。**仍 `OPEN`**：共享路径锁粒度与 lease 时长、配额 / 保留期 / 容量数值、回收窗口数值。位置定稿时须同步 `.gitignore` 与 L1 状态库排除规则。

> OS 级沙箱可用于给「跨会话禁写」提供强制力（会话目录 DACL 只授予本会话 SID），但**共享路径的文件级仲裁是 L1 逻辑层职责**，两者不得互相替代，见 [security.md](security.md) 第 8 节。

### 4.1 已落地：会话工作目录绑定 + Agent 工具循环（`FACT` / 实机 C 级）

依据 [ADR 0006](decisions/0006-agent-tools-and-permission.md)。这一节记录**已实现的事实**，与上文仍在 `OPEN` 的资产治理目标区分开。

- **绑定**：`session/new` 自动分配 `data_dir/workspaces/<session_id>`；新建时可指定已存在的绝对目录，运行中可用 `_apiarist/session/workspace` 或 `/workspace` 改绑。改绑校验绝对路径、与其他会话目录不重叠、不绑定内核数据目录或其上级。遗留会话在首次 prompt 时懒分配。
- **门控顺序**：目录内读写免确认 → 写其他会话目录**硬拒绝（D2，不进授权流程）** → 其余目录外访问 / `run_script` / `get_env` 查会话级记忆 → 未命中则推 `permission/request`；`list_env` 只给名称、免授权。
- **分级记忆**：目录外访问按路径前缀（盘符根 / UNC 根不记忆）、脚本执行与环境变量按类别，只在**本会话**且只在**内核进程内存**中有效；`allow_once` 不写入记忆。
- **工具循环**：`run_prompt` 流式累积 `tool_calls` → 落库 assistant（`tool_json.toolCalls`）→ 逐个执行（最多 8 回合）→ 落库 tool 结果（`tool_json.toolCallId`）→ 重新装配上下文再请求模型；`context::build_messages` 按「assistant + 其 tool 结果」不可分割块裁剪，保证配对不悬空。
- **视图**：CLI 终端 1/2/3 选择（默认拒绝），GUI 授权面板三档裁定 + 工具进度卡片 + 工作目录展示。视图提交的只是输入事件。

**残余风险**：这是**进程内约定级**门控，不是 OS 沙箱；`run_script` 获批后由系统 shell 执行，可绕过文件门控并触达工作目录之外。资产治理（冷归档 / 写意图仲裁 / 软删除 / 回收区）**已落地代码**（schema v14），配额与 lease 数值仍 `OPEN`；结构化审计已落地（[ADR 0016](decisions/0016-data-governance-audit-encryption-backup.md)），交互与字段见需求 §7 / §11；OS 级隔离机制仍 `OPEN`。证据见 [实机 RESULT.md](research/probes/2026-11-10-agent-tools/RESULT.md) 与 [v5 验证](research/open-items/R3-kernel-data-contract.md#71-v5-与审计写入2026-11-25)。

## 5. 领域端点（设计清单，非已完成能力）

任务列表 · 决策收件箱 · 资源面板 · 目录浏览 · 文件流式读写 · 批准输入 · 日志/diff 按需订阅 · **会话资产清单 · 写意图登记 · 资产升级 · 归档检索与恢复 · 淘汰汇总 · 改动汇总订阅 · 回收区恢复 · 受控检索 `_apiarist.search` / 引用展开**。

每个端点必须实现：root set 校验、时间点的权限复检、写前批准、审计记录、大结果流式分块 + 背压 + 分页。检索端点额外要求：域名白名单、限长与超时、剥离 HTML / 脚本 / 隐藏文本、只回结构化 `title/url/snippet`、untrusted 标记、会话检索预算；**检索结果不得自动落盘为 scratch 资产**。

## 6. 依赖与版本（`DESIGN`，待实现时复核）

| 项 | 值 |
|---|---|
| Rust | 自研工程，edition 2021；**Linux GNU 工具链**（本机 `rustc 1.100.0` 已编译通过 CLI / 内核）；Windows MSVC 按 [ADR 0012](decisions/0012-ubuntu-26-platform-pivot.md) 后置 |
| 协议 | ACP 2.2.0 / `agent-client-protocol-http` 2.2.0 为**参考版本**，不是已锁定依赖 |
| 运行时 | tokio、axum（ws）；是否保留 tower-http 视是否仍需静态托管而定 |
| 托盘与文件监听 | `tray-icon` + `muda`；`notify 8.2.1`（debouncer + 全量校验兜底） |
| 视图 | **GPUI + GPUI Kit**（源码 Apache-2.0；`gpui-kit` 单一依赖并 pin 匹配 GPUI 快照）；具体版本、feature 组合、`gpui-pre` 锁版本策略均为 `OPEN`，见 [ADR 0005](decisions/0005-ui-framework-gpui-kit.md)。Slint `~1.18.1`、Iced 0.14.0 为回退备选 |

> 版本勘误与归属（此段为 ADR 0005 改判前的选型记录，保留作版本纪律示例；当前选型见 [ADR 0005](decisions/0005-ui-framework-gpui-kit.md)）：早期文档写「Slint 1.20」属误写，稳定版为 **1.18.1**（1.19.0 未发布）。`rust-version 1.94.1` / `rust-toolchain.toml` 1.99.0 / workspace 1.58.0 是 **`reference/goose` 上游快照的读数**，不是 apiarist 的工具链约定，不得直接抄作本项目版本。

## 7. 低占用的工程手段

状态与缓存留内核、视图无状态；虚拟列表、分页、流式与背压；打开详情才订阅大输出，关闭即取消；流式文本合并刷新而非每 token 全量刷新；**关闭原生视图即释放进程、窗口与 GPU/字体资源**；快照 + 游标重连。改动与资产按目录聚合展示，避免把透明度做成新的信息爆炸。

计量须固定负载（任务数、并发、历史长度、消息大小、输出速率、时长、采样周期、进程归属、Linux RSS / cgroup 口径），记录内存曲线、结束回落与取消残留；**不得**由各组件低值相加推总峰值。目标平台为**物理机 Ubuntu 26.04**（[ADR 0012](decisions/0012-ubuntu-26-platform-pivot.md)），基准与实测一律以该环境为准；既有 Windows 读数只作历史参考。

## 8. 改判条件与退出通道

形态已裁定，不再因「文件操作变多」「长历史/大 diff 不好做」等理由重新引入浏览器或 WebView；这类需求按第 5 节增加领域端点、或优化原生视图的虚拟列表与流式渲染解决。

仅在出现**原生 GUI 无法承载的硬性系统级能力需求**时才重新评估视图实现（仍须是原生方案，如换 Iced 或自绘）；Ratatui 作为无 GUI 环境的应急入口，是否保留为 `OPEN`。2026-11-09 已按 [ADR 0005](decisions/0005-ui-framework-gpui-kit.md) 完成一次框架改判；若 G1–G6 门槛出现阻塞，按该 ADR 的回退通道处理。

## 9. UNKNOWN

- 目标 Windows 版本与 edition（**产品目标**仍未裁定；开发机已回读 Win11 专业工作站版 `10.0.28000`）；本机 MSVC `14.44.35207` / SDK `10.0.26100.0` 目录已回读，图形 adapter 清单已回读；**运行期 GPU LUID 已由 DXGI 枚举映射为 `Intel(R) Iris(R) Xe Graphics`**（开发机事实，见 [验证证据包](research/probes/2026-11-09-gpui-kit-spike/INDEX.md) 第 2 节 P4 与 `G1-5-luid-adapter-map-2026-11-09.log`），但 `Win32_VideoController`（3 个）与 DXGI（4 个）清单口径差异原因、以及目标设备实际选中哪一个仍 `UNKNOWN`。
- GPUI + GPUI Kit 在**目标** Windows 的构建链与中文 IME 表现（G1 / G2）、AccessKit 屏幕阅读器主流程（G4），以及长历史、超大 diff、流式输出下的内存与帧表现（G3）；升级演练与许可证核对见 [ADR 0005](decisions/0005-ui-framework-gpui-kit.md)。**2026-11-09 开发机已部分实测**：`cargo build --locked -p hello_world` 与 `-p input` 退出码 0；三个 GUI 进程的开窗 / 关窗退出 / 进程级采样曲线、路径 B 单一依赖独立工程构建与运行、`Cargo.lock` 比对均已落盘（第 2 组）；**第 3 组新增**交互桌面窗口 PNG 像素证据（自绘标题栏、非黑像素 100%）、前台 PID 归属、按钮点击 `Clicked!` stdout、中文 IME 组字 / 候选 / 上屏与风险用例的**自动化探查**、运行期 adapter 型号映射（[RECORD.md](research/probes/2026-11-09-gpui-kit-spike/RECORD.md) 第 3 组），使渲染完整性 / 前台焦点 / 标题为空原因 / adapter 型号从 `UNKNOWN` 变为有可回读证据。**仍未闭环**：高 DPI / 多显示器 / 长历史 / 滚动渲染完整性、GPU 显存与字体资源释放 / 真实取消后残留 / GPUI 内部 focus 状态机，以及**全部 `G2-1 ~ G2-10` 正式人工用例**（自动化探查不替代）；本机单点读数不可外推目标设备。
- `agent-client-protocol-http` 对自定义方法的支持上限；逻辑 Client 的完整实现范围。
- OS 级沙箱具体机制在 Windows 上的 API 成本与隔离效果（见 [security.md](security.md)）。
- **已收敛（2026-11-10 / 11-25）**：会话目录物理位置与命名、授权确认粒度（分级记忆）——见 [ADR 0006](decisions/0006-agent-tools-and-permission.md)；`scratch` / `artifact` 状态机、引用信号集合、结构化审计字段已在[需求文档](requirements/apiarist-requirements.md) §7 / §11 定型。**仍 `UNKNOWN`**：写意图仲裁的 lease 时长与冲突排队策略、配额 / 保留期 / 容量数值、回收窗口数值、审计存储格式（见 [ADR 0004](decisions/0004-session-workspace-and-asset-governance.md) 第 8 节）；OS 级沙箱机制仍 `OPEN`。
- 检索端点白名单初始集合、条数 / 字节 / token 阈值、会话检索预算。
- 目标 8–16 GB 设备上的内存曲线（本机内存读数存在冲突：2026-11-07/08 记 63.77 GB，2026-11-09 实测 2×8 GB / 15.2 GiB；差异原因 `UNKNOWN`，两组并列保留，见 [evidence.md](research/evidence.md) 第 7 节；本机单点功能读数一律不可外推低占用结论）。

## 10. 关联

[product.md](product.md) · [security.md](security.md) · [upstream.md](research/upstream.md) · [evidence.md](research/evidence.md) · [ADR 0003](decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](decisions/0004-session-workspace-and-asset-governance.md) · [ADR 0005](decisions/0005-ui-framework-gpui-kit.md) · [ADR 0006](decisions/0006-agent-tools-and-permission.md) · [ADR 0007](decisions/0007-view-kernel-lifecycle.md) · [ADR 0008](decisions/0008-tool-call-profile-strata.md)
