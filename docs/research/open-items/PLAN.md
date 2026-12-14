# 未收敛项调研计划

日期：2026-11-25 · 状态：执行中（`DESIGN` 计划 + 逐项 `FACT` 记录） · 关联：[ADR 0012](../../decisions/0012-ubuntu-26-platform-pivot.md) · [README](../../../README.md) 待裁定清单

本计划把 README「仍需裁定 / 部分收敛」的条目转成可执行调研，一项一份记录。**调研产出的是选项、实测事实与建议，不是用户裁定**；裁定落回 [product.md](../../product.md) 的 `USER` 表或新 ADR。

## 1. 口径

- 目标环境固定为**本机 Ubuntu 26.04 物理机**（[ADR 0012](../../decisions/0012-ubuntu-26-platform-pivot.md)）；Windows 与 OS 级沙箱本批不投入。
- 每项必须回答：**问题 → 现有事实 → 候选方案 → 判据 → 建议**，并给出可回读证据（命令、读数、文件）。
- 不得把原型里的 `DEMO` 数值（2 GB / 30 天 / 7 天等）写成结论；它们只作为起点假设。
- 关闭条件：要么用户裁定并写入 `product.md` / ADR，要么明确降级为「不实现」并同步 README。

## 2. 总表

| ID | 项 | 类型 | 优先级 | 依赖 | 调研方法 | 产出 |
|---|---|---|---|---|---|---|
| R1 | Ubuntu 26 上 GPUI + GPUI Kit 可运行性 | **已完成（2026-11-25）** | P0 | — | 装依赖 → `cargo check/build -p apiarist-view` → 最小窗口 → Vulkan/IME 实测 | [R1](R1-linux-gpui.md) |
| R2 | Linux 运行时移植（shell / 进程回收 / 路径 / 构建） | **已完成（2026-11-25）** | P0 | — | 读码定位 Windows 假设 → 列 Linux 等价物 → 小实验验证 | [R2](R2-linux-runtime-port.md) |
| R3 | 内核数据契约：表、事务、迁移、备份 | **已完成（v5 + 审计，ADR 0016）** | P1 | — | 现有 schema 盘点 → 目标表清单 → 迁移 / 备份方案对比 | [R3](R3-kernel-data-contract.md) |
| R4 | 共享路径仲裁与配额 / 保留 / 容量数值 | **已采纳（ADR 0013）；数值待实测** | P1 | R3 | 场景推演 + lease 队列原型实验 | [R4](R4-shared-path-arbitration.md) |
| R5 | 授权记忆是否持久化 | **已采纳（ADR 0013 D2）；持久化未实现** | P1 | R3 | 威胁与体验权衡；字段与失效策略 | [R5](R5-permission-memory.md) |
| R6 | 破坏性操作确认粒度与回滚 | **已采纳（ADR 0013 D3）；流程未实现** | P1 | R4 | 回收区 / 软删除实现调研 | [R6](R6-destructive-ops-rollback.md) |
| R7 | 定时触发用「创建时固定」还是「触发时最新」行业包 | **已采纳（ADR 0014）** | P2 | — | 语义推演 + 与 Git 标签 / 发布惯例对照 | [R7](R7-scheduled-industry-revision.md) |
| R8 | 项目删除 / 归档语义 | **已采纳（ADR 0014）；实现未做** | P2 | R3 | 引用完整性 + 冷归档复用 | [R8](R8-project-delete-archive.md) |
| R9 | 会话 / tab 跨重启恢复 | **已实现（视图态）** | P2 | R3 | 草稿不恢复、滚动仅活动会话 | [R9](R9-session-tab-restore.md) |
| R10 | 检查工具沙箱与跨模型比对裁定粒度 | **已采纳（ADR 0014）；实现未做** | P2 | R4 | 需求 OPEN-07 / 08 拆解 | [R10](R10-checker-sandbox-and-cross-model.md) |
| R11 | 需求链路 schema（内核外键与事件模型） | **已采纳（ADR 0014；v5 建表）** | P2 | R3 | 事件溯源最小模型设计 | [R11](R11-requirement-chain-schema.md) |
| R12 | 多窗口 / 多显示器生命周期 | **部分实现**：面板固定 + 几何持久化；多窗口后置 | P2 | R1 / R2 | 进程模型与单实例锁推演 | [R12](R12-multi-window-lifecycle.md) |
| R13 | 插件宿主 P1–P7 | **已采纳（ADR 0015）** | P3 | R3 / R11 | 逐条裁定表 + 最小宿主原型 | [R13](R13-plugin-host-p1-p7.md) |
| R14 | Ratatui 是否保留 | **已采纳（ADR 0015：不保留）** | P3 | — | 无 GUI 应急场景盘点 | [R14](R14-ratatui.md) |
| R15 | 审计导出与容量告警 | **已采纳（ADR 0017 / U21）；待实现** | P1 | R3 / ADR 0016 | 链计算位置、压缩、RPC vs 离线、告警通道 | [R15](R15-audit-export-and-alerts.md) |
| — | OS 级沙箱（Linux 机制） | 后置 | — | R2 | bubblewrap / Landlock / seccomp / cgroup 对比 | 后置 |
| — | Windows 平台 | 后置 | — | — | 用户重新提出时评估 | 后置 |

## 3. 分批执行

| 批次 | 内容 | 状态 |
|---|---|---|
| 批 0 | R1 + R2 事实核查（能否构建 / 能否开窗 / 哪些代码必须改） | **完成**：CLI / 视图构建与启动、窗口像素、中文 IME、Linux 进程回收均已验证 |
| 批 1 | R3 数据契约；R4 / R5 / R6 治理参数与机制 | **已采纳**：机制写入 [ADR 0013](../../decisions/0013-asset-governance-baseline.md)（U17）；数值项待实测 |
| 批 2 | R7–R12 产品语义与生命周期 | **已采纳**：写入 [ADR 0014](../../decisions/0014-product-semantics-baseline.md)（U18）；遗留项见 ADR §3 |
| 批 3 | R13 插件宿主；R14 Ratatui | **已采纳**：写入 [ADR 0015](../../decisions/0015-plugin-boundary-and-terminal.md)（U19） |
| 批 4 | R15 审计导出与容量告警 | **已采纳**：写入 [ADR 0017](../../decisions/0017-audit-export-and-alerts.md)（U21）；实现待排期 |
| 后置 | OS 沙箱、Windows | 不进本批 |

**调研阶段已收敛**：R1–R15 均有结论（完成 / 已采纳 / 部分实现），无 `OPEN` 待调研项；剩余为已裁定的实现与实测（R4 数值、R5 持久化、R6 删除回收、R8 归档、R10 检查沙箱、R12 多窗口、R15 导出告警）。

## 4. 逐项方法与验收

### R1 Ubuntu 26 / GPUI Kit 可运行性（P0）

- **问题**：GPUI Kit 0.9.0 能否在 Ubuntu 26.04 + Wayland + Intel/NVIDIA 双显卡上构建、开窗、输入中文。
- **方法**：
  1. 安装 `clang`、`libfontconfig-dev`、`libwayland-dev`、`libxkbcommon-dev`、`libxkbcommon-x11-dev`、`libwebkit2gtk-4.1-dev`、`libssl-dev`、`libzstd-dev`、`libasound2-dev`、`libx11-xcb-dev`。
  2. `cargo check -p apiarist-view`、`cargo build -p apiarist-view`。
  3. 启动 `apiarist serve` + `apiarist-view`，记录是否开窗、进程树、日志。
  4. 安装 `vulkaninfo` 记录实际 Vulkan 设备；必要时对比 `WGPU_BACKEND` / `LIBGL_ALWAYS_SOFTWARE`。
  5. 中文 IME：fcitx5 / ibus 下输入「你好」，记录候选窗与上屏。
- **验收**：构建退出码、开窗截图、Vulkan 设备读数、IME 结果四项齐全；失败时记录首个错误原文。
- **go / no-go**：三项必须同时成立才可继续 GPUI 路线——能构建、能开窗、中文可输入。否则触发 [ADR 0005](../../decisions/0005-ui-framework-gpui-kit.md) 回退通道（Iced / Slint）。

### R2 Linux 运行时移植（P0）

- **问题**：现有 Windows 专属实现有哪些，Linux 等价物是什么，风险在哪。
- **方法**：逐文件定位 `cfg(windows)`、`powershell`、`apiarist.exe`、`MessageBox`、`LOCALAPPDATA`；对每处给出 Linux 实现与验证方式。
- **验收**：形成「文件 / 行号 / 现状 / Linux 方案 / 验证命令」四列表；至少完成 CLI 冒烟（`serve` + `chat` + 工具调用）。
- **注意**：本项只调研，不改产品代码；实现另立任务。

### R3 内核数据契约（P1）

- **问题**：资产、审计、写意图、知识投影、编排需要哪些表；迁移与备份怎么做。
- **方法**：以 [需求文档](../../requirements/apiarist-requirements.md) §7 / §9 / §10 / §11 为输入，盘点现有 4 张表 → 列目标表与外键 → 对比「单库多表 / 分库」「`user_version` 迁移 / 迁移脚本表」→ 备份用 SQLite Online Backup API + 冷归档。
- **验收**：给出可执行 DDL 草案、迁移顺序、备份 / 恢复演练步骤；不要求本轮建表。

### R4 共享路径仲裁与数值（P1）

- **问题**：lease 队列 vs 乐观写集；锁粒度、时长、饥饿处理；配额 / 保留期数值。
- **方法**：用两进程写同一目录的最小实验（脚本级）观察冲突；把候选参数代入需求场景（并行 3 agent、单文件 1 MB、daily 100 次写）推演；对照 git 索引锁、SQLite WAL 等成熟做法。
- **验收**：参数表 + 失败模式表；明确哪些值只能由真实使用数据决定。

### R5 授权记忆持久化（P1）

- **问题**：当前仅内存、重启失效；是否落库、按什么键失效。
- **方法**：列威胁（过期授权被复用到新目录 / 新端点）与体验成本；设计键 = 会话 + 路径前缀 + 类别 + 端点，带 TTL 与撤销。
- **验收**：字段草案 + 默认开关 + 失效规则；需用户裁定默认值。

### R6 破坏性操作确认与回滚（P1）

- **问题**：逐文件 / 批量 / 目录的确认粒度；回收区如何实现。
- **方法**：对照需求 §7 的软删除与回收区；评估「移动到会话回收区 + 元数据表」与「文件系统快照」两种实现的成本；给出误删恢复演练步骤。
- **验收**：状态机 + 最小表结构 + 恢复流程；不要求实现。

### R7 定时行业包修订（P2）

- **问题**：定时任务创建时固定行业包 rev，还是触发时取最新。
- **方法**：推演两种语义对「可重放 / 可审计 / 修订生效」的影响；对照 CI 锁文件与容器镜像 tag 的惯例。
- **验收**：建议 + 反例；需用户裁定。

### R8 项目删除 / 归档（P2）

- **问题**：当前无删除入口；删除是硬删、软删还是归档。
- **方法**：列引用（会话、资产、知识投影、编排、审计、定时）；给出级联规则与「不可删」判据。
- **验收**：状态迁移表 + 审计要求。

### R9 会话 / tab 恢复（P2）

- **问题**：是否跨重启恢复会话、tab 与滚动位置。
- **方法**：区分内核权威态（会话、消息）与视图态（tab、滚动、选中）；评估视图侧持久化位置。
- **验收**：职责表 + 最小持久化字段。

### R10 检查工具沙箱与跨模型比对（P2）

- **问题**：生成 / 检查工具（如代码审查、测试生成）的沙箱、批准界面、多模型差异裁定粒度。
- **方法**：拆解需求 OPEN-07 / OPEN-08；列「只读检查」「可写修复」两类工具的最小权限集。
- **验收**：权限矩阵 + 裁定交互草案。

### R11 需求链路 schema（P2）

- **问题**：需求 → 任务 → 执行 → 验收的外键与事件模型。
- **方法**：在 R3 表设计上补事件溯源最小模型（append-only 事件 + 可重建投影）；避免第二套任务状态库。
- **验收**：事件类型表 + 投影表；与 Spec 的边界写清。

### R12 多窗口 / 多显示器生命周期（P2）

- **问题**：ADR 0007 只覆盖单视图父子进程；多窗口时谁持有内核。
- **方法**：对比「单内核多视图 / 每窗口一内核」；评估单实例锁、端口、授权面板归属、关闭顺序。
- **验收**：进程模型图 + 关闭语义表；需配合 R2 的 Linux 进程回收方案。

### R13 插件宿主 P1–P7（P3）

- **问题**：[插件与能力边界](../../plugin-and-capability-boundary.md) §6 的 7 个待裁定项。
- **方法**：逐条给默认值 + 反例；最小宿主只做声明式扩展点，不引入脚本运行时。
- **验收**：7 条裁定表；需用户逐条确认。

### R14 Ratatui（P3）

- **问题**：是否保留无 GUI 应急入口。
- **方法**：盘点真实场景（SSH、无 Wayland、CI）；对照当前 CLI 已能覆盖的范围。
- **验收**：保留 / 不保留建议 + 维护成本。

## 5. 进度登记

| 日期 | 项 | 结果 | 记录 |
|---|---|---|---|
| 2026-11-25 | R1 | 依赖安装、构建通过；视图启动并拉起内核；**窗口像素 P-1～P-4、中文 IME I-1～I-4 全部通过**（IBus + libpinyin，Wayland text-input） | [R1](R1-linux-gpui.md) · [证据](../probes/2026-11-25-r1-ime-pixel/README.md) |
| 2026-11-25 | R2 | CLI 构建 + `serve` 运行通过；`run_script` 改为 Linux `bash -lc` / Windows PowerShell（`APIARIST_SHELL` 可覆盖）；**Linux 进程回收已闭合**：内核以 `PDEATHSIG(SIGTERM)` + 独立进程组启动，`kill -9` 视图后 2s 内内核退出并清理 `endpoint.json`；**模型端点联调通过**：`localhost:8000`（`radiance`）基础对话、工具循环、覆盖快照、`run_script` 均正常；**流式中断/超时已验证并修复**（缺 `[DONE]` 明确报截断、超时文案区分原因；空闲超时后置）；**启动失败已落盘** `logs/view-startup.log` | [R2](R2-linux-runtime-port.md) · [联调](../probes/2026-11-25-endpoint-integration/README.md) · [中断/超时](../probes/2026-11-25-stream-cancel-timeout/README.md) |
| 2026-11-25 | R3 | 现状盘点与方案对比完成；schema v4 已落地迁移台账 + 迁移前备份 + 治理表 | [R3](R3-kernel-data-contract.md) |
| 2026-11-25 | R4 | 建议默认乐观写集 + 长任务升级 lease；锁以文件级为主；数值走观测不继承演示值 | [R4](R4-shared-path-arbitration.md) |
| 2026-11-25 | R5 | 现状纯内存且无会话清理；建议落库随会话 + 跨重启 opt-in；先补 `revoke_session` | [R5](R5-permission-memory.md) |
| 2026-11-25 | R6 | 建议按批次确认 + 升级条件；删除用 rename+表、覆盖用写前快照；优先落地覆盖保护 | [R6](R6-destructive-ops-rollback.md) |
| 2026-11-25 | R7 | 建议创建时固定修订 + 显式升级；自动跟随为 opt-in；包删除/解绑时定时暂停并进收件箱 | [R7](R7-scheduled-industry-revision.md) |
| 2026-11-25 | R8 | 建议先归档（可逆，不动用户源码目录）；删除仅清元数据并保留审计 | [R8](R8-project-delete-archive.md) |
| 2026-11-25 | R9 | 建议恢复 tab 列表 + 激活项 + 窗口几何；滚动仅活动会话；草稿不恢复 | [R9](R9-session-tab-restore.md) |
| 2026-11-25 | R10 | 建议新增 `checker` 受限执行类别；跨模型 hunk 展示、claim 裁定、仅冲突进收件箱 | [R10](R10-checker-sandbox-and-cross-model.md) |
| 2026-11-25 | R11 | 建议 Spec 修订 + 引用表 + append-only 事件投影；不建第二套任务状态 | [R11](R11-requirement-chain-schema.md) |
| 2026-11-25 | R12 | 建议单视图进程多窗口；Linux 补 `PDEATHSIG`；授权面板固定主窗口 | [R12](R12-multi-window-lifecycle.md) |
| 2026-11-25 | R13 | 建议采纳 P1 总边界、P2 抽屉收敛、P3 先做 L0；P4/P5/P6 按表；P7 定时归编排、不复用 goose → 已采纳（ADR 0015） | [R13](R13-plugin-host-p1-p7.md) |
| 2026-11-25 | R14 | 建议不保留 / 不新建 Ratatui，改为增强 CLI → 已采纳（ADR 0015） | [R14](R14-ratatui.md) |
| 2026-11-25 | R3 待办 | 审计实测 ~410 B/行（50 万行 185 MB，查询 <20 ms）→ 建议不设保留期、容量告警 + 导出；不引入应用层加密，改 0700/0600；WAL 保持默认；备份保留 2 份；v5 = `settings` + Spec 链路，先接审计写入 → **已采纳（ADR 0016 / U20）** | [R3](R3-kernel-data-contract.md) §8 |
| 2026-11-25 | R9 | **已实现**：`view-state.json` 恢复 tab / 激活项 / 窗口几何，草稿不恢复，原子写；失效会话过滤 | [R9](R9-session-tab-restore.md) |
| 2026-11-25 | R12 | **部分实现**：授权面板固定主窗口、窗口几何与 R9 共用；多窗口后置 | [R12](R12-multi-window-lifecycle.md) |
| 2026-11-25 | 重构 | `tools.rs` 拆为 6 个模块（27 项测试不变）；视图权限面板独立（13 项测试）；新增工具只加模块 + 一行分发 | — |
| 2026-11-25 | R15 | 审计导出与告警调研：建议导出时算 hash 链、flate2 流式 gzip、内核只读连接 RPC、manifest sidecar、`audit/alert` 状态栏通知、CLI `status/export/verify` → **已采纳（ADR 0017 / U21）** | [R15](R15-audit-export-and-alerts.md) |
