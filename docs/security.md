# 安全与隔离基线

日期：2026-11-07（2026-11-08 修订重心；2026-11-25 按 ADR 0006 与需求文档复核状态） · 状态：技术设计定型（`DESIGN`）+ 一手事实（`FACT`）+ 已裁定（`USER`）。标记体系见 [README](../README.md)。本文与 [architecture.md](architecture.md) 配套；ACP 与 Windows 机制的一手依据见 [evidence.md](research/evidence.md)。

## 1. 两层模型与当前优先级

| 层 | 问题 | 实现位置 |
|---|---|---|
| A 授权 | 这个动作**该不该**发生 | L1 内核的领域规则、批准与审计 |
| B 爆炸半径 | 动作出错时**能否不伤及 OS 与其他会话** | 受控进程、工作区、资源配额、**OS 级沙箱** |

两层必须分别声明、互不推断。**ACP 官方明确：协议本身不做沙箱，"Permission requests are advisory"** —— 批准弹窗不是安全边界，内核必须自己执行检查。

会话隔离键 = `(principal, session, root set, capability, data scope)`。

> **优先级（[ADR 0004](decisions/0004-session-workspace-and-asset-governance.md)）**：用户指出最常见的问题是会话资产膨胀、并行写冲突、误删源码且操作不透明；「OS 权限导致系统爆」较少（`C` 级判断）。因此 B 层 OS 沙箱**保留为兜底**（U9 不撤销），但当前主要设计预算给「会话资产与可见性」。不得把「OS 沙箱已裁定」误读为这三项已解决。
>
> B 层具体机制与默认档位仍是 `OPEN`，在完成机制选型与实测前，不得宣称隔离已生效。

## 2. 权限判定（`DESIGN`）

- 会话创建时冻结 root set 与能力集，运行中不提升；扩权须新建会话。
- **默认写面只有当前会话目录**；写会话目录之外需提升写入 + 写意图登记；**任何会话都不得写其他会话目录**（硬边界，见第 3、8 节）。
- 每次动作做 `Can*` 复检（time-of-use），绑定路径、操作、有效期与 token，**默认拒绝**；Windows 符号链接、junction、reparse point、硬链接可越界，须解析最终目标后复检。
- 写「控制执行或批准的文件」（VCS hooks、编辑器/Agent 设置、工具配置）须额外询问。
- 删除、覆盖、批量重命名一律按破坏性操作处理：默认进决策收件箱，确认后执行，**软删除优先**。
- 视图提交的批准只是**输入事件**，不是授权；内核不信任自报的 sessionId、路径或批准结果。
- 参考快照中复核到上游 `GooseMode::Auto` 会经 `--yolo` 绕过批准与沙箱（`FACT/A`）。apiarist 为自研内核，**不继承上游 autonomous 模式**：默认显式批准，不提供 unsandboxed 回退，也不设等价的全局绕过开关。

**已落地（2026-11-10，[ADR 0006](decisions/0006-agent-tools-and-permission.md)）**：上述判定在 `tools::gate_fs` / `permission::Broker` 中成为平台侧强制的路径——工作目录内免确认；写其他会话目录**先于授权硬拒绝（D2）**；其余目录外访问、`run_script`、`get_env` 经 `permission/request` → `permission/reply`；视图提交的裁定只是输入事件。授权按分级记忆（路径前缀 / 类别，本会话有效），盘符根与 UNC 根不记忆；超时 300s 按拒绝、轮次取消按取消并推 `permission/resolved`。

> **必须同时声明的残余风险**：这套判定是**进程内约定级**，不是 B 层 OS 隔离。`run_script` 由 PowerShell 执行（**Linux 上仍固定调用 `powershell`，当前会失败，见 [R2](research/open-items/R2-linux-runtime-port.md)**），获批后可读写工作目录之外、读取环境变量、发起网络连接，从而绕过文件门控；选择「本会话允许」后同类命令不再逐条确认。因此用户批准的是「这次要不要问」，不是「进程能做什么」。OS 级沙箱机制与档位仍 `OPEN` 且已后置，在它落地前不得宣称隔离已生效。

## 3. 会话工作区与资产治理（`USER` 裁定 + `DESIGN`）

依据 [ADR 0004](decisions/0004-session-workspace-and-asset-governance.md)。这一节是当前主要矛盾的落点。

- L1 为每个会话分配唯一 ID 与专属目录；探查脚本、测试代码、查询中间结果等临时产物**强制落在该目录**，不再默认写入源码树。
- 资产分 `scratch`（默认、临时、受配额、会话结束转冷归档）与 `artifact`（用户显式保留或引用信号命中即升级）。
- **会话结束不做删 / 留判定**：`scratch` 只从活跃目录迁入**冷归档**（不可变、压缩索引、可检索恢复、不进源码树 / git / 用户视线），同时生成**资产清单**；**默认全留**。
- 物理清除需「长期零引用 + 超保留期 + 容量触顶」三重条件，按冷归档 → 墓碑（元数据 + 摘要 + hash）→ 清除逐级执行；淘汰前给聚合汇总、可一键延期。
- **「用完不删」由 L1 生命周期负责，不依赖模型记得清理** —— 平台侧强制，见 [ADR 0004](decisions/0004-session-workspace-and-asset-governance.md) D4 与 4.1。
- **已收敛（2026-11-25）**：会话目录物理位置与命名（`data_dir/workspaces/<session_id>`）由 [ADR 0006](decisions/0006-agent-tools-and-permission.md) 固定；`scratch` / `artifact` 状态机与审计字段已在[需求文档](requirements/apiarist-requirements.md) §7 / §11 定型。授权记忆的持久化与失效策略由 [ADR 0013](decisions/0013-asset-governance-baseline.md) 裁定，并已于 2026-11-30（schema v14）落地：随会话落库、跨重启默认不续用（显式 opt-in）、可撤销并写审计。**仍 `OPEN`**：配额 / 保留期 / 容量数值、回收窗口数值；定稿时须同步 `.gitignore` 与 L1 状态库排除规则。

## 4. 并行写入仲裁（`DESIGN` + `OPEN`）

- **目录级隔离是默认手段**：不同会话落不同目录，天然不冲突。
- **共享路径**（源码树等）由 L1 维护**写意图表** `(path, session_id, lease, baseline_hash)`：写前登记、写后释放、崩溃或超时回收；冲突登记 FIFO 排队并拒绝本次写入、上报队列位置，**不允许静默覆盖**；长任务可显式把 lease 升级到 5s–10min（`write-intent/upgrade`）。备选为乐观写集（提交前比对 baseline hash，冲突则重放或上报）。
- 用户提到的「文件级锁」与「不写其他 session 目录」是**互补**关系：前者管共享路径，后者管会话私有路径，二者都要。
- **设计倾向（2026-11-25）**：需求文档与原型按 **lease 队列** 表达（写前登记、写后释放、超时回收）。**已裁定（2026-11-25，[ADR 0013](decisions/0013-asset-governance-baseline.md) D1）**：默认乐观写集（`baseline_hash` 比对）+ 长任务升级 lease；锁以文件级为主，批量短暂目录级，不跨工具调用持锁。**仍 `OPEN`**：lease 时长、批量阈值、`baseline_hash` 的计算口径。

## 5. 改动透明度与误删防护（`DESIGN`）

- 所有写操作记**结构化审计事件**：会话、路径、动作、前后 hash、时间、是否批准；脚本命令只记 sha256 + 长度，环境变量只记名称，MCP 参数只记 sha256（[ADR 0016](decisions/0016-data-governance-audit-encryption-backup.md) D5）。
- 状态库 / WAL / 备份 `0600`、数据目录 `0700`；凭证只存系统 keyring，库内仅引用（ADR 0016 D2）。
- **软删除优先**：删除先进会话级回收区，不直接 unlink，保留可回滚窗口；与第 3 节的资产淘汰共用同一套 L0/L1/L2/L3 生命周期与审计事件，不另建机制。
- GUI 常驻显示「未确认改动数 / 本会话临时资产量 / 改动汇总」，按目录聚合 + diff 预览，**不逐条刷屏** —— 透明度不能变成新的信息爆炸（呼应上下文预算）。
- 会话结束或发生关键改动后主动汇总，不让用户等到踩坑才发现。
- **已部分收敛（2026-11-25）**：分级授权记忆已由 ADR 0006 固定；破坏性操作按项目 / 批次聚合进决策收件箱、批量先给预览。**已裁定（2026-11-25，[ADR 0013](decisions/0013-asset-governance-baseline.md) D3）**：按批次聚合确认 + 超阈值升级目录级；覆盖内容不同按破坏性处理（旧内容入回收区）；删除 / 移动用 `rename` + `trash_items`，覆盖用写前快照。**仍 `OPEN`**：回收窗口天数与批次升级阈值。

## 6. 传输与原生渲染安全（`DESIGN`）

形态裁定为原生 GUI 后，浏览器侧的 CSP、`iframe sandbox`、COOP-COEP、Origin 白名单、Referer 泄漏面等不再是本项目的控制面；相应约束改写为：

- 只绑 loopback；token 不进 URL、命令行、日志或 `_meta`，日志与崩溃转储只见占位符。
- 端点白名单 + `clientCapabilities` 声明；会话 ID 与进程解耦；本机客户端同样需要凭据，不因「原生进程」而默认可信。
- Agent 生成内容一律不可信：**原生文本控件不解析 HTML**（当前为 GPUI + GPUI Kit，见 [ADR 0005](decisions/0005-ui-framework-gpui-kit.md)），但仍须强制纯文本化、禁用自动打开 URI / 路径 / 附件、过滤 Unicode 双向控制符与零宽字符、剥离终端转义序列，并对单条消息与大文本设置长度与内存上限。
- 日志、diff、文件内容在视图侧只作展示，不参与求值、不进入模板或命令构造；返回侧按授权域裁剪，防二次注入。
- 原生渲染不等于安全：GPU / 字体 / 图像解码属于本地攻击面，输入仍须限长与限格式（`UNKNOWN`，待实测）。

## 7. 联网检索端点（`DESIGN`）

- 工具执行进程**零网络 capability**；出网唯一收敛到 **L1 受控检索代理**，**不是全局断网**（L1 同时承担模型出站与回环 WS）。
- 调研子代理需要的是「检索能力」而非「网络权限」：只读 + 检索端点、无 shell、无写、独立上下文只回 1–2k token 摘要，权限反而最低。
- 检索端点：域名白名单 allowlist-first、仅 HTTPS GET、重定向重过白名单、超时与限长、剥离 HTML / 脚本 / 隐藏文本、只回结构化 `title/url/snippet`、全部标记 untrusted、会话检索预算、引用 ID 按需展开、结构化审计。
- **检索结果不得自动落盘为 scratch 资产**，除非用户显式保留；token 污染与文件污染两条防线互不打通。
- 例外（任意 URL / 登录态 / 浏览器自动化 / POST / 大文件下载）须新建会话 + 逐域批准，不进默认档。

## 8. OS 级沙箱（Windows，`FACT/A` + `OPEN`）

> **后置（2026-11-25，[ADR 0012](decisions/0012-ubuntu-26-platform-pivot.md)）**：目标平台改为 Ubuntu 26.04，本节 Windows 机制整体后置，**不撤销 U9**。Linux 侧候选（bubblewrap / Landlock / seccomp / cgroup v2）待主流程稳定后另立调研；在此之前仍不得宣称 OS 级隔离已生效。

| 机制 | 结论 |
|---|---|
| Job Object | 管生命周期与资源，**非安全边界**；须逐进程设限并禁 BREAKAWAY |
| AppContainer / LPAC（**直接 Win32 API**） | 稳定 API，可对文件、网络、凭据默认拒绝；可给会话目录 DACL 提供 OS 级强制力。创建路径：`CreateAppContainerProfile` → `DeriveCapabilitySidsFromName` → `SECURITY_CAPABILITIES` → `UpdateProcThreadAttribute(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES)` → `CreateProcess(EXTENDED_STARTUPINFO_PRESENT)`，**不需要 MSIX** |
| Win32 app isolation（**打包应用方案**） | 仍为 preview，需 24H2 26100+ 与 MSIX；**与上一条不是同一条路径**，其约束不适用于直接 Win32 API 创建 AppContainer |
| Windows Sandbox | 独立内核，但 Home 不支持、单实例、默认开网、可写映射持久化到主机 |
| WSL2 / VM | 用户已明确**不考虑 WSL2**；VM 路径未实测，`UNKNOWN` |
| Chromium sandbox 库 | 随浏览器形态否决一并出局 |

> **勘误**：此前本表把「Win32 app isolation preview / MSIX / 24H2 26100+」与「直接 Win32 API 创建 AppContainer」混写在同一结论里，现按 [evidence.md](research/evidence.md) 拆开。preview 约束只适用于打包方案。
>
> **落地区别（2026-11-10，[ADR 0007](decisions/0007-view-kernel-lifecycle.md)）**：Job Object 目前已用于**视图 ↔ 内核的生命周期绑定**（`KILL_ON_JOB_CLOSE`，关窗或强杀视图时回收内核，[实机证据](research/probes/2026-11-10-view-kernel-lifecycle/RESULT.md) 37/37），用途是**进程回收，不是隔离边界**；本表讨论的「工具进程 OS 级隔离 / 逐进程设限」仍 `OPEN`。内核子进程不再 `BREAKAWAY_FROM_JOB`（旧版为防宿主 Job 团灭而脱离，现因生命周期绑定需求反转）。

参考快照 `reference/goose/crates/` 复核**未见** agent 工具的 OS 沙箱实现 → B 层需 apiarist **自研**，P0 先关闭任何默认绕过。`worktree` 只是受控工作区/COW 的一种实现，**不是安全沙箱**；受控进程、COW、白名单、配额、OS 沙箱须分别声明，不得相互替代。

> 与第 3 节的关系：OS 沙箱恰好可以给「跨会话禁写」提供强制力（会话目录 DACL 只授予本会话 SID），但**共享路径的文件级仲裁是 L1 逻辑层职责**，OS DACL 无法表达「同一目录内按文件排队」，二者不得互相替代。

## 9. 明确不做

- 不把 ACP 权限请求、工具注释、模型正文里的角色或命令黑名单当作安全边界。
- 不因视图已批准就放行；不默认继承上游 autonomous 模式或任何等价绕过开关。
- 不把浏览器时代的 CSP / iframe 隔离条目抄进原生 GUI 方案充当已落实的防护。
- 不宣称隔离已生效：进程内约定级约束与 OS 级隔离必须在文档与 UI 中区分标注。
- 不把文档一致性检查、链接扫描或哈希复核当作安全验证。
- **不把「模型会自己清理临时文件」「模型会主动汇报改动」当作治理手段**；不把临时产物默认写进源码树再靠事后清理兜底。
- **不在会话结束那一刻判定「删 / 留」**；不用「用完即删」换工作区干净，避免误删成果。
- **不把 OS 级沙箱当成会话资产膨胀 / 并行冲突 / 误删不透明的答案**；不把「工具执行进程零网络」写成全局断网。

## 10. UNKNOWN（实现前必须闭环）

- OS 级沙箱的**具体机制、档位与默认值**（产品裁定 `OPEN`，见 [ADR 0003](decisions/0003-native-gui-and-reference-only.md)；用途由 [ADR 0004](decisions/0004-session-workspace-and-asset-governance.md) 重新定位）；真实隔离效果与性能开销均未实测。
- 目标 Windows 版本与 edition、24H2 26100+ 可用性；`windows-rs` 对 Job / AppContainer / LPAC / restricted token 的封装成本与 ACL 成本。
- 会话目录位置与命名、`scratch` / `artifact` 表示、配额 / 保留期 / 容量阈值、引用信号集合与权重、L1/L2/L3 降级条件、回收窗口、资产清单展示粒度。
- 共享路径仲裁的数值与边界：lease 时长、冲突排队策略、`baseline_hash` 提交比对口径。**机制已落地**（ADR 0013 D1）：`write_file` 对工作目录外路径登记文件级 `write_intents`，其他会话持有时拒绝并审计，lease / 空闲超时回收已实现；**授权确认粒度已裁定**（分级记忆，ADR 0006）。覆盖保护已落地（[ADR 0013](decisions/0013-asset-governance-baseline.md) D3）：内容不同时旧内容先入会话回收区并记前后 hash；回收区恢复、收件箱批量确认与资产删除批准流已实现；**删除 / 移动工具仍未对模型暴露，批量确认阈值仍 `OPEN`**。
- 检索端点白名单初始集合、条数 / 字节 / token 阈值、会话检索预算。
- 逻辑 Client 的 `clientCapabilities` 声明范围、`agent-client-protocol-http` 自定义方法上限。
- 原视图下不可信文本的渲染边界、限长与内存上限；GPU / 字体 / 图像解码攻击面。
- 本机客户端与 L1 之间的认证方式（若改为更轻的本地 IPC，认证模型需重新设计）。
