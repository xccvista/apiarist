# G1 / G2 验证记录表（第 1 组 + 第 2 组 + 第 3 组 · 2026-11-09）

日期：2026-11-09 · 状态：**部分填写，含三组记录**。第 1 组是环境与构建链的**历史快照**（P1–P8、固定 tag、G1-2），第 2 组是同日运行期与路径 B 的实测，第 3 组是同日交互桌面像素、前台焦点、按钮点击、中文 IME 自动化探查与 GPU LUID 映射；前两组行内结果按分组纪律**不覆盖、不回填**，全部附在本文末尾。**G2 的 10 个正式人工用例仍未执行**（第 3 组只有自动化探查，不替代用例）；第 5 节裁定栏由用户填写。配合 [INDEX.md](INDEX.md) 使用。

> **分组索引**：第 1 组 = 下方第 0 ~ 6 节（其中「已知偏差与未执行项」是该组当时的状态快照）；**第 2 组 = 文末第一个同名区块**，记录 G1-3 ~ G1-7 的可自动化观测与路径 B 独立工程；**第 3 组 = 文末第二个同名区块**，记录交互桌面窗口像素、前台焦点、点击 stdout、中文 IME 自动化探查与运行时 GPU LUID → adapter 型号映射。三组环境未变（同一 OS / 工具链 / `v0.9.0` 固定 tag，且处于同一次开机会话 `LastBootUpTime = 2026-11-07 17:25:40`），故第 2 / 第 3 组都不是新的环境组，而是新的观测组。

> 填写纪律：只填能在本目录 `artifacts/` 回读的原始输出，并附日志文件名；无采样的人工观察标 `C` 且单独列出，不与 `A` 混写；环境变更（输入法版本、tag、驱动、工具链）另起一组记录，不覆盖旧行。**未实测的结果栏一律保持 `UNKNOWN`，不得预填结论或数字。**
>
> 分组说明：本表是「**第 1 组：2026-11-09 环境**」。所有路径、tag、版本号均可在本目录原始日志回读；本机 `git rev-parse HEAD` 因 git 智能 HTTP 被阻断未执行，见第 0 节 P6。

## 0. 会话元数据（第 1 组）

| # | 项 | 记录值 | 证据文件 | 状态 |
|---|---|---|---|---|
| P1 | Windows 版本 / edition / build | `Microsoft Windows 11 专业工作站版 / 10.0.28000 / BuildNumber 28000 / 64 位`；PowerShell `5.1.28000.3231` | `P1-P8-environment-full-2026-11-09.log` | `FACT/A` |
| P2 | `rustc -V` / `cargo -V`；是否在 PATH | `rustc 1.99.0 (b940084d7 2026-09-28)`、`cargo 1.99.0 (5f94df478 2026-08-27)`；`rustup toolchain list` 中 `1.99.0-x86_64-pc-windows-msvc (active, default)`；三者位于 `C:\Users\dev\.cargo\bin` 且在 PATH | `P1-P8-environment-2026-11-09.log` | `FACT/A`；**与 `evidence.md` 2026-11-07/08 旧读数「不在 PATH」冲突，两组并列保留，差异原因 `UNKNOWN`** |
| P3 | MSVC / Windows SDK 版本与组件 | MSVC 工具集目录 `14.44.35207`；`KitsRoot10 = C:\Program Files (x86)\Windows Kits\10\`，SDK `10.0.26100.0`；本 shell 无 `LIB` / `INCLUDE` / `VCINSTALLDIR`，`cl.exe` 与 `vswhere` 不在 PATH，但 `rustc` 直接编译并链接 hello world 成功，且 cargo 构建中 `cc` / `find-msvc-tools` / `vswhom` 参与并成功 | `P1-P8-environment-full-2026-11-09.log`、`P1-P8-environment-2026-11-09.log`、`G1-2-build-2026-11-09.log` | `FACT/A` |
| P4 | 图形 adapter / 驱动版本 | 3 个 adapter：`GameViewer Virtual Display Adapter (15.6.5.199)`、`NVIDIA GeForce RTX 3050 Ti Laptop GPU (32.0.15.9595)`、`Intel(R) Iris(R) Xe Graphics (32.0.101.7088)` | `P1-P8-environment-full-2026-11-09.log` | `FACT/A`（清单）；**运行时实际选中的 adapter `UNKNOWN`** |
| P5 | 输入法 A / B 名称与版本 | `Get-WinUserLanguageList` 仅返回 `zh-Hans-CN` 与一条 `InputMethodTips`（`0804:{81D4E9C9-1D3B-41BC-9E6C-4B40BF79E35E}{FA550B04-5AD7-411F-A5AC-CA038EC515D7}`，微软拼音）；**没有第二款中文输入法** | `P1-P8-environment-full-2026-11-09.log` | `FACT/A`；**P5 前置条件不满足，G2-10 不可执行** |
| P6 | 固定 tag + `git rev-parse HEAD` | `v0.9.0` → `refs/tags/v0.9.0` 指向 annotated tag 对象 `04f922bb10e82eb13465ca8585705d6fff1b28ff`（tagger 2026-11-02，`unsigned`）→ commit `7591a35eced761e3613c01e71ff04c10129dae1a`；源码包 `gpui-kit-0.9.0.tar.gz` 8,583,812 字节，sha256 `8f93080312514de14164ed4900b0965c1f5f0bf7529c5f3415b76c65cdd82383`；源码包自带 `Cargo.lock`，构建用 `--locked`；工作区 `Cargo.toml` 精确 pin `gpui-pre =0.3.11`，无 `git =` 依赖 | `P6-tags-2026-11-09.json`、`P6-tag-resolution-2026-11-09.log`、`P6-source-snapshot-2026-11-09.log` | `FACT/A`（API + 源码）；**本机 `git rev-parse HEAD` `UNKNOWN`**（git 智能 HTTP 被代理阻断，见 `P7-checkout-method-2026-11-09.log`），不得以 API 返回的 commit SHA 冒充本机 rev-parse 输出 |
| P7 | 检出目录（确认不在 apiarist 源码树、不入库） | `C:\Users\dev\AppData\Local\Temp\apiarist-gpui-kit-spike\gpui-kit-0.9.0`，位于 `TEMP` 下，不在 `D:/codes/apiarist` 源码树、不入库；构建产物 `target/` 留在该目录 | `P7-checkout-method-2026-11-09.log`、`P6-source-snapshot-2026-11-09.log` | `FACT/A` |
| P8 | PowerShell 版本 / 计数器可用性 | PowerShell `5.1.28000.3231`；`Get-Process` 计数器与 GPU counter 可用性**未实测** | `P1-P8-environment-full-2026-11-09.log` | `FACT/A`（版本）；计数器 `UNKNOWN` |

> G1-1（记录 P1–P8）已闭环，见上表。`evidence.md` 第 7 节「63.77 GB / `rustc` 不在 PATH」与本组 P2 及物理内存读数（2 × `8589934592` 字节、`TotalVisibleMemorySize = 15942100` KB ≈ 15.2 GiB）部分冲突；OS 版本读数一致。两组并列保留，差异原因 `UNKNOWN`。

## 1. G1 · 构建链

| 步 | 记录值 | 证据文件 | 等级 | 状态 |
|---|---|---|---|---|
| G1-2 构建日志 / 首个错误 | `cargo build --locked -p hello_world` **退出码 0**；`Finished dev profile [unoptimized + debuginfo] target(s) in 7m 29s`；日志中 404 行 `Compiling`、474 行 `Downloaded`、0 条 `error`；产物 `target/debug/hello_world.exe` 44,769,280 字节。附加核对：修正后的 G2 载体 `cargo build --locked -p input` **退出码 0**，`Finished ... in 13.28s`，产物 `target/debug/input.exe` 45,181,440 字节 | `G1-2-build-2026-11-09.log`、`G2-carrier-build-2026-11-09.log` | `A` | **构建链可构建（`FACT`）**；两个时长与体积仅为记录，**不设数字验收门槛**；**不等于 G1 整体通过** |
| G1-3 开窗 / 焦点 / 渲染完整性 | 未执行（需交互式桌面观察） | — | — | `UNKNOWN` |
| G1-4 冷启动曲线（CSV 路径） | 未执行（`templates/sample-process.ps1` 未运行，计数器可用性 `UNKNOWN`） | — | — | `UNKNOWN` |
| G1-5 关窗后进程与子进程 | 未执行 | — | — | `UNKNOWN` |
| G1-6 结束回落 / 取消残留 | 未执行 | — | — | `UNKNOWN` |
| G1-7 路径 B 独立构建 / `Cargo.lock` | 未执行（`templates/Cargo.toml` 未在本机解析或构建） | — | — | `UNKNOWN` |

> 重要边界：`cl.exe` 不在 PATH、shell 无 `LIB` / `INCLUDE` 的前提下构建仍成功，说明「不在 PATH」不能推出「构建链不可用」；日志中 `find-msvc-tools` / `vswhom` / `cc` 参与依赖编译。但本轮**只做了命令行构建**，没有启动任何 GUI 进程，故 G1-3 ~ G1-7 一律 `UNKNOWN`。

## 2. G2 · 中文 IME（每款输入法各一份，复制本表）

输入法：**未执行**（当前仅微软拼音一款，P5 不满足）

| # | 用例 | 观察结果 | 证据文件 | 等级 | 状态 |
|---|---|---|---|---|---|
| G2-1 | 组字显示 | | | | `UNKNOWN` |
| G2-2 | 候选窗口定位 | | | | `UNKNOWN` |
| G2-3 | 上屏 | | | | `UNKNOWN` |
| G2-4 | 删除组字后重输 | | | | `UNKNOWN` |
| G2-5 | 中英混输与标点 | | | | `UNKNOWN` |
| G2-6 | Emoji | | | | `UNKNOWN` |
| G2-7 | 复制 / 剪切 / 粘贴 / 撤销 | | | | `UNKNOWN` |
| G2-8 | 焦点切换 | | | | `UNKNOWN` |
| G2-9 | 长文本与选择 | | | | `UNKNOWN` |
| G2-10 | 第二款输入法差异 | | | | `UNKNOWN`（**前置条件不满足，不可执行**） |

> G2 载体已编译通过（`cargo build --locked -p input`，见第 1 节），但**编译通过不等于 IME 表现通过**。是否安装第二款输入法、或由用户裁定只测一款并接受结论局限，属用户决定；代理不代为放宽 G2 清单。

## 3. 固定负载与计量口径（填实际值，不填期望值）

| 维度 | 实际固定值 | 状态 |
|---|---|---|
| OS / 物理内存 / 进程归属 | OS `Win11 专业工作站版 10.0.28000`；物理内存 2 × 8 GB、`TotalVisibleMemorySize = 15942100` KB ≈ 15.2 GiB（`FACT/A`，`P1-P8-environment-full-2026-11-09.log`）；**与 `evidence.md` 旧读数 63.77 GB 冲突，差异原因 `UNKNOWN`**；本轮未运行 GUI，进程归属未采样 | 部分 `FACT/A`；进程归属 `UNKNOWN` |
| 私有提交 / 工作集 / 共享内存 / GPU 的定义 | 未定义（本轮未采样） | `UNKNOWN` |
| 任务数 / 并发数 | 未执行负载场景 | `UNKNOWN` |
| 历史字节 / 消息大小 | 未执行负载场景 | `UNKNOWN` |
| 输出速率 / 运行时长 / 采样周期 | 未执行负载场景 | `UNKNOWN` |
| 图形 adapter / 输入法版本 | adapter 清单见 P4，运行时选中项 `UNKNOWN`；输入法仅微软拼音，版本 `UNKNOWN` | 部分 `UNKNOWN` |
| 内存曲线 / 结束回落 / 取消残留（CSV） | 无 CSV（采样脚本未执行） | `UNKNOWN` |

> 禁止：由各组件低值相加推总峰值；设数字验收门槛；把本机单点读数（内存读数本身存在 63.77 GB / 15.2 GiB 冲突，见 [evidence.md](../../evidence.md) 第 7 节）外推到 8–16 GB 目标设备；把无采样观察写成 `FACT`。依据 [evidence.md](../../evidence.md) 第 8 节。

## 4. 证据文件清单

| 文件 | 内容 | 用例 | 是否已升级为 artifact |
|---|---|---|---|
| `artifacts/P1-P8-environment-2026-11-09.log` | rustc / cargo / rustup / git 版本、磁盘、TEMP | P2 / P3 / P7 | 已落盘 `artifacts/`；用户正式确认 `UNKNOWN` |
| `artifacts/P1-P8-environment-full-2026-11-09.log` | OS、物理内存、GPU、MSVC、SDK、输入法、PowerShell、磁盘 | P1 / P3 / P4 / P5 / P8 | 同上 |
| `artifacts/P6-tags-2026-11-09.json` | GitHub tags API 前 3 个 tag 原始 JSON | P6 | 同上 |
| `artifacts/P6-tag-resolution-2026-11-09.log` | `git/ref/tags`、`git/tags` 原始输出 + git ls-remote 失败记录 | P6 | 同上 |
| `artifacts/P6-source-snapshot-2026-11-09.log` | 源码包大小 / sha256、`Cargo.lock`、无 git 依赖、精确 pin、example 包名、bin target 清单、`input` 源码关键行 | P6 / 第 3 节命令勘误 | 同上 |
| `artifacts/P7-checkout-method-2026-11-09.log` | git 传输失败、codeload / crates.io 可达性、scratch 绝对路径 | P7 / 路径偏差 | 同上 |
| `artifacts/G1-2-build-2026-11-09.log` | `cargo build --locked -p hello_world` 完整日志与退出码 | G1-2 | 同上 |
| `artifacts/G2-carrier-build-2026-11-09.log` | `cargo build --locked -p input` 完整日志与退出码 | G2 载体编译 | 同上 |

> 按 [ADR 0004](../../../decisions/0004-session-workspace-and-asset-governance.md)，探查产物默认属 `scratch`；本轮由会话代理把上述原始输出写入 `artifacts/`，**用户是否正式确认升级为 `artifact` 仍 `UNKNOWN`**。清理只允许针对 `TEMP` 下的 `target/` 与解压源码，不含本目录结论性证据。

## 5. 提交与裁定（**由用户填写，代理不代填**）

| 项 | 内容 |
|---|---|
| G1 事实记录是否完整可回读 | `UNKNOWN` |
| G2 事实记录是否完整可回读 | `UNKNOWN` |
| 用户 go / no-go 裁定 | `UNKNOWN` |
| 若 no-go：是否走 ADR 0005 回退通道 | `UNKNOWN` |
| 裁定日期 | `UNKNOWN` |

> 代理只提示事实状态：截至本组记录，G1 仅 G1-1 / G1-2 有 `A` 级输出，G1-3 ~ G1-7 与全部 G2 用例均为 `UNKNOWN`；因此本轮**不具备提交 go / no-go 的事实基础**。

## 6. 已知偏差与未执行项（供下一组承接）

1. **检出方式偏差**：GitHub 智能 HTTP 被本机代理阻断（`CONNECT tunnel failed, response 502` / schannel 异常），改用同一固定 tag 的 codeload 源码包；因此无 `git rev-parse HEAD` 输出，来源由 API tag 链与包 sha256 固定。
2. **命令勘误**：官方文档的 `cargo run -p gpui-base-examples -- input` 在 v0.9.0 不存在（`gpui-base-examples` 的 bin 只有 `components` / `motion` / `scroll_bounce`）；G2 载体改为 `cargo run -p input`，已编译通过。
3. **环境读数冲突**：`evidence.md` 旧读数与本次实测部分不符，原因 `UNKNOWN`，两组并列保留。
4. **待执行**：G1-3 ~ G1-7（开窗 / 焦点 / 渲染完整性 / 采样 / 关窗 / 回落 / 路径 B）、全部 G2 用例（且需先解决 P5 输入法数量）、GPU 与进程计数器可用性核对。

> **承接说明（第 2 组）**：本节是第 1 组记录时的状态快照，按分组纪律保留不改。G1-3 ~ G1-7 的可自动化部分、P8 计数器可用性与路径 B 已由文末**第 2 组**承接；G2 仍全部未执行。

# G1 / G2 验证记录表（第 2 组 · 2026-11-09 · 运行期与路径 B）

日期：2026-11-09 · 状态：**部分填写**。本组只记录能在本文所在目录 `artifacts/` 回读的原始输出；第 1 组结果行保留不改。环境未变（同为 Win11 专业工作站版 `10.0.28000` / `rustc 1.99.0` / `v0.9.0` 固定 tag），故不另起环境组。

## 0. 前置条件补记（承接第 1 组 P4 / P5 / P8）

| # | 项 | 记录值 | 证据文件 | 状态 |
|---|---|---|---|---|
| P4 | 运行时图形 adapter | `hello_world` 运行期 `Get-Counter '\GPU Engine(*)\Utilization Percentage'` 中该 PID 只出现一个 LUID `0x00000000_0x000122b2`，13 个 engine 实例，采样值均为 0；全部引擎实例 366 | `G1-5-runtime-adapter-2026-11-09.log` | 部分 `FACT/A`；**LUID → 显卡型号未映射，实际选中的 adapter 仍 `UNKNOWN`** |
| P5 | 输入法 | 未安装第二款中文输入法，本组仍未满足；G2-10 不可执行 | 第 1 组 P5、`P1-P8-environment-full-2026-11-09.log` | `FACT/A`（不满足） |
| P8 | 计数器与执行策略 | `Get-Process` 的 `PrivateMemorySize64` / `WorkingSet64` / `CPU` 与 `Get-Counter '\GPU Engine(*)\Utilization Percentage'` **均实测可读**；`Get-ExecutionPolicy -List` 显示有效策略 `Restricted`，`.ps1` 文件不能直接执行，须用 `[scriptblock]::Create((Get-Content $path -Raw))` 载入运行 | `G1-4-template-execution-2026-11-09.log`、`G1-5-child-and-counters-2026-11-09.log` | `FACT/A`；**共享内存 / GPU 显存 / 字体资源的计量仍 `UNKNOWN`** |
| P6 | 本机 `git rev-parse HEAD` | 本组未重试 git 传输，仍无本机输出 | 第 1 组 P6 | `UNKNOWN`（不冒充 API commit SHA） |

## 1. G1 · 运行期与路径 B（本组新增）

| 步 | 记录值 | 证据文件 | 等级 | 状态 |
|---|---|---|---|---|
| G1-3 开窗 | `hello_world` PID 17472 → `MainWindowHandle 657634`、`Responding = True`、6 次采样；`input` PID 4652 → `MainWindowHandle 3474990`、`Responding = True`、4 次采样。两者 `MainWindowTitle` **均为空**。路径 B `apiarist-gpui-kit-spike` PID 1980 前两次采样句柄为 0，第 3 次起为 `5310422`（约 2.4 ~ 3.6 s 之间出现） | `G1-3-6-runtime-2026-11-09.log`、`G1-7-path-b-runtime-2026-11-09.log` | `A` | **部分**：窗口句柄非零 / 响应中 / 进程稳定；**键盘焦点、渲染完整性、标题为空的原因仍 `UNKNOWN`** |
| G1-4 冷启动曲线 | 4 份 CSV：官方 example 各 6 / 4 行，采样模板「有进程」4 行、「无进程」3 行 `process-not-found`，路径 B 4 行（1.2 s 间隔）。列含时间戳 / PID / 私有提交 / 工作集 / CPU / 窗口句柄 / 响应状态；路径 B 第 4 次采样 `PrivateBytes 108916736`、`WorkingSet 107769856`、`CPU 1.71875` | `G1-4-hello_world-memory-2026-11-09.csv`、`G1-4-input-memory-2026-11-09.csv`、`G1-4-template-alive-2026-11-09.csv`、`G1-4-template-absent-2026-11-09.csv`、`G1-7-path-b-runtime-2026-11-09.csv` | `A` | **数值仅记录，不设通过线、不跨设备外推** |
| G1-5 关窗与子进程 | 三个进程 `CloseMainWindow()` 均返回 `True`、`WaitForExit(10000)` 均 `True`，关窗后同名进程与父 PID 计数均为 0。唯一子进程为 `C:\Windows\system32\conhost.exe`（控制台宿主，非渲染子进程），关窗后该 PID 计数亦为 0 | `G1-3-6-runtime-2026-11-09.log`、`G1-5-child-and-counters-2026-11-09.log`、`G1-5-runtime-adapter-2026-11-09.log`、`G1-7-path-b-runtime-2026-11-09.log` | `A` | **进程级退出已闭环** |
| G1-6 结束回落 | 进程退出后私有提交 / 工作集归零（无进程对象）、无残留同名与子进程；运行期曲线见 G1-4 CSV | 同上 | `A` | **部分**：仅进程级；**GPU 显存与字体资源释放、取消后残留仍 `UNKNOWN`** |
| G1-7 路径 B 独立工程 | `templates/{Cargo.toml,main.rs}` 于 14:07 逐字复制到 TEMP 的 `path-b/`（模板头注在 14:09 才更新，差异**仅在注释**，依赖声明与 Rust 代码体逐字一致）；`cargo build`（无 `--locked`）退出码 `0`，`Finished ... in 4m 26s`，`Locking 801 packages to highest compatible versions`，产物 `apiarist-gpui-kit-spike.exe` 53,465,600 字节；独立实跑可开窗、关窗并退出（见 G1-3 ~ G1-5 行） | `G1-7-path-b-build-2026-11-09.log`、`G1-7-path-b-lock-2026-11-09.log`、`G1-7-path-b-Cargo.lock-2026-11-09.lock`、`G1-7-path-b-runtime-2026-11-09.log` | `A` | **单一依赖可独立构建、可运行（`FACT`）**；不等于 apiarist 的依赖策略已裁定 |
| G1-7 `Cargo.lock` 解析 | 独立工程生成 802 条 package（801 外部 + 1 根），锁文件 sha256 `71a216f8b6178bc6fa5d0cbcbf0814ebb8ca0e1dc37d53971230e0c424eb3f52`；上游 v0.9.0 源码包锁文件 1244 条、sha256 `eb531d6c351350245bd26026746de41ad3e607abb0fced85f5adbf633ebb0a3a`。**精确 pin 生效**：两份锁中 `gpui-pre` / `gpui-pre-platform` / `gpui-pre-windows` 均为 `0.3.11`（crates.io index 已提供 `0.3.12`）；`gpui-fast 0.1.13` 只在上游工作区锁（可选 feature，路径 B 未启用）。同名 crate 版本集合不同者 **192 个**（如 `rustls 0.23.43→0.23.46`、`taffy 0.15.0→0.15.1`、`windows` 多出 `0.57.0`）；**该差异非同口径对比**，上游锁覆盖全工作区、dev / 可选 feature 与非 Windows 平台依赖 | `G1-7-path-b-lock-2026-11-09.log`（含完整 192 项清单）、`G1-7-path-b-Cargo.lock-2026-11-09.lock` | `A` | `FACT`：脱离上游锁文件后传递依赖会漂移；**不推算性能、不作 apiarist 版本裁定** |

> 边界：本组全部为**进程级**观测，没有像素 / 焦点 / IME 交互的可回读证据。路径 B 的窗口句柄在 1.2 s 与 2.4 s 采样点仍为 0、3.6 s 才非零，只是记录值，**不是冷启动时间结论**（采样粗、无重复、无定义起点）。

## 2. G2 · 中文 IME（本组）

输入法：**未执行**（本机仍只有微软拼音一款，P5 不满足）。载体 `examples/input` 已编译并成功开窗（第 1 组 G1-2、本组 G1-3），但**G2-1 ~ G2-10 全部仍为 `UNKNOWN`**；每例沿用第 1 组第 2 节表格，不复制、不预填。是否安装第二款输入法、或由用户裁定只测一款并接受结论局限，仍属用户决定。

## 3. 固定负载与计量口径（本组实际值）

| 维度 | 实际固定值 | 状态 |
|---|---|---|
| OS / 物理内存 / 进程归属 | 与第 1 组相同；单个 GUI 进程分别观测，未构造 L1 / L2 / L3 同负载 | 部分 `FACT/A` |
| 计量定义 | 私有提交 = `PrivateMemorySize64`、工作集 = `WorkingSet64`、CPU = `CPU`；**共享内存 / GPU 显存 / 字体资源未定义** | 部分 `UNKNOWN` |
| 采样周期 | 官方 example CSV 约 1 s；采样模板 1 s；路径 B 1.2 s × 4 次 | `FACT/A` |
| 任务数 / 并发数 / 历史字节 / 消息大小 / 输出速率 | 未执行负载场景 | `UNKNOWN` |
| 内存曲线 / 结束回落 / 取消残留 | 5 份 CSV 记录曲线，进程退出后进程级回落为 0；**取消后残留未构造** | 部分 `UNKNOWN` |
| 图形 adapter / 输入法版本 | 运行时 LUID 已读但未映射；输入法版本未回读 | `UNKNOWN` |

> 禁止项与 [evidence.md](../../evidence.md) 第 8 节一致：不由组件低值相加推总峰值、不设数字验收门槛、不把本机单点读数外推 8–16 GB 目标设备、不把无采样观察写成 `FACT`。

## 4. 本组新增证据文件（13 份）

| 文件 | 内容 |
|---|---|
| `artifacts/G1-3-6-runtime-2026-11-09.log` | 两个官方 example 的启动 / 句柄 / 采样 / 关窗 / 残留原始输出 |
| `artifacts/G1-4-hello_world-memory-2026-11-09.csv` | `hello_world` 6 行采样曲线 |
| `artifacts/G1-4-input-memory-2026-11-09.csv` | `input` 4 行采样曲线 |
| `artifacts/G1-4-template-execution-2026-11-09.log` | 执行策略读数、ScriptBlock 调用、alive / absent 两次运行 |
| `artifacts/G1-4-template-alive-2026-11-09.csv` | 采样模板「有进程」4 行 |
| `artifacts/G1-4-template-absent-2026-11-09.csv` | 采样模板「无进程」3 行 `process-not-found` |
| `artifacts/G1-5-child-and-counters-2026-11-09.log` | 子进程识别（`conhost.exe`）与 GPU counter 可用性 |
| `artifacts/G1-5-runtime-adapter-2026-11-09.log` | 运行期 GPU Engine LUID / 实例数 / 关窗后父子进程计数 |
| `artifacts/G1-7-path-b-build-2026-11-09.log` | 路径 B 独立工程完整构建日志与退出码 0 |
| `artifacts/G1-7-path-b-lock-2026-11-09.log` | 两份 `Cargo.lock` 的解析器比对、关键 crate 表、192 项版本漂移全清单 |
| `artifacts/G1-7-path-b-Cargo.lock-2026-11-09.lock` | TEMP 下 `path-b/Cargo.lock` 的逐字快照（208,345 字节） |
| `artifacts/G1-7-path-b-runtime-2026-11-09.log` | 路径 B 可执行程序开窗 / 采样 / 子进程 / 关窗原始输出 |
| `artifacts/G1-7-path-b-runtime-2026-11-09.csv` | 路径 B 4 行采样曲线 |

> 按 [ADR 0004](../../../decisions/0004-session-workspace-and-asset-governance.md)，探查产物默认属 `scratch`；本组仍由会话代理写入 `artifacts/`，**用户是否正式确认升级为 `artifact` 仍 `UNKNOWN`**。`path-b/` 与其 `target/` 在 TEMP 下，不在 apiarist 源码树、不入库；本轮未执行清理。

## 5. 裁定（沿用第 1 组第 5 节，**由用户填写，代理不代填**）

本组新增的事实不改变裁定栏状态：`G1 事实记录是否完整可回读` / `G2 事实记录是否完整可回读` / `go / no-go` / 回退通道 / 裁定日期，仍全部为 `UNKNOWN`。G1 新增了开窗、关窗、采样与路径 B 的 `A` 级输出，但**渲染完整性、键盘焦点、GPU 显存与字体释放、取消后残留**未闭环；**G2 全部用例未执行** → 仍不具备提交 go / no-go 的事实基础。

## 6. 承接下一组

1. 交互式桌面观察：画面渲染完整性、键盘焦点、窗口标题为空的原因、按钮点击与文本输入的实际交互。
2. G2：先解决 P5（安装第二款中文输入法，或由用户裁定只测一款并接受局限），再跑 G2-1 ~ G2-10。
3. 计量补齐：GPU LUID → 显卡型号映射、GPU 显存 / 共享内存 / 字体资源释放、取消后残留场景。
4. 路径 B 若用于 apiarist，仍须按 U14-b 单独裁定版本 / feature / pin 策略；本组不代判。
5. G3–G6 另立验证；用户 go / no-go 裁定。

## 关联

[INDEX.md](INDEX.md) · [ADR 0005](../../../decisions/0005-ui-framework-gpui-kit.md) · [evidence.md](../../evidence.md)


# G1 / G2 验证记录表（第 3 组 · 2026-11-09 · 交互桌面像素与自动化探查）

日期：2026-11-09 · 状态：**部分填写**。本组只记录能在本文所在目录 `artifacts/` 回读的原始输出与像素文件，第 1 / 第 2 组结果行**保留不改**。环境未变（同为 Win11 专业工作站版 `10.0.28000` / `rustc 1.99.0` / `v0.9.0` 固定 tag），且两次观测处于同一开机会话（`LastBootUpTime = 2026-11-07 17:25:40`），故不另起环境组。

> **本组最重要的纪律边界**：本组新增的是**交互式桌面像素证据与自动化按键探查**。像素文件、窗口 / 前台读数、stdout、进程退出状态是 `FACT/A`；对截图内容的**语义判读**（显示了什么文字、有无黑屏、标题栏样式）是 `C` 级视觉观察，单列不与 `A` 混写。**自动化按键注入不是 `G2-1 ~ G2-10` 的人工用例结果**：输入法仍只有微软拼音一款（P5 不满足）、没有输入法版本号、没有人工观察记录、没有覆盖 Emoji / 焦点切换 / 长文本 / 第二款输入法。G2 结果栏一律保持 `UNKNOWN`，**go / no-go 仍由用户裁定，代理不代判**。

## 0. 前置条件补记（承接第 1 / 第 2 组 P4 / P5 / P8）

| # | 项 | 记录值 | 证据文件 | 状态 |
|---|---|---|---|---|
| P4 | 运行时 adapter 型号（LUID 映射） | 用 Python 标准库 `ctypes` 调 DXGI COM vtable（`CreateDXGIFactory1` → `IDXGIFactory1::EnumAdapters1` → `IDXGIAdapter1::GetDesc1`）枚举到 4 个 adapter；第 2 组 GPU Engine 计数器中 PID 15112 的 LUID `0x00000000_0x000122b2` **唯一匹配** `adapter[0]` = `Intel(R) Iris(R) Xe Graphics`（vendor `0x8086` / device `0x46a6`，专用显存 128 MiB，flags `0x0`）。其余 3 个：`0x00000000_0x000126fa` NVIDIA GeForce RTX 3050 Ti Laptop GPU（`0x10de` / `0x25a0`）、`0x00000000_0x0002b527` 第二个同名 Intel Iris Xe、`0x00000000_0x000126c4` Microsoft Basic Render Driver（`0x1414` / `0x008c`，flags `0x2`）。两次观测之间无重启 | `G1-5-luid-adapter-map-2026-11-09.log`（含开机会话溯源 addendum）、`G1-5-runtime-adapter-2026-11-09.log` | **`FACT/A`：LUID → 型号映射已闭环**；但这是开发机运行期读数，**不等于** GPUI 主动选择了该 adapter、不等于目标设备结论，也不覆盖 GPU 显存 / 字体资源释放 |
| P4 | adapter 清单口径差异 | `Win32_VideoController`（第 1 组 P4）列 3 个（含 GameViewer 虚拟显示），DXGI 枚举列 4 个（含 Microsoft Basic Render Driver、两个同名 Intel）。两种枚举机制不同、集合不同 | `P1-P8-environment-full-2026-11-09.log`、`G1-5-luid-adapter-map-2026-11-09.log` | `FACT/A`（两组并列保留）；**差异原因 `UNKNOWN`，不合并、不互相覆盖** |
| P5 | 输入法 | 本组仍未安装第二款中文输入法；G2-10 不可执行 | 第 1 / 第 2 组 P5 | `FACT/A`（不满足） |
| P8 | 截屏 / 交互能力 | PowerShell `Add-Type` / .NET 程序集加载被本机安全策略阻断，`PIL` / `mss` / `pyautogui` / `win32gui` / `numpy` 均未安装；改用 Python 标准库 `ctypes` 调 `user32` / `gdi32`（`EnumWindows` / `GetWindowRect` / `GetForegroundWindow` / `SetForegroundWindow` / `BitBlt` / `GetDIBits`）+ `zlib` / `struct` 自写 32bpp RGBA PNG 编码；只截 `inner_rect()` 内缩 16px 的目标窗口矩形并排除任务栏，**不截全桌面** | `G1-3-window-pixels-2026-11-09.log`（方法头注）、TEMP 下 `win32_probe.py` / `run-shots.py` / `run-interaction.py` / `run-g2-risk.py` | `FACT/A`（方法）；脚本为 TEMP scratch，不入库 |
| P6 | 本机 `git rev-parse HEAD` | 本组未重试 git 传输，仍无本机输出 | 第 1 组 P6 | `UNKNOWN`（不冒充 API commit SHA） |

## 1. G1 · 交互桌面像素、焦点与交互（本组新增）

| 步 | 记录值 | 证据文件 | 等级 | 状态 |
|---|---|---|---|---|
| G1-3 窗口像素与前台焦点 | 3 个进程分别截到内缩矩形 PNG：`hello_world` PID 7808 / hwnd 4589270 / `1520×1008` / distinct BGRA colors 59 / 非黑像素 `1532160/1532160 (100%)`；`input` PID 9880 / `784×607` / distinct 123 / `475888/475888`；路径 B PID 18132 / `1520×1008` / distinct 59 / `1532160/1532160`。窗口类均为 `Zed::Window`，`GetWindowTextW` / `MainWindowTitle` **均为空**；`GetForegroundWindow()` 的 PID 均属于目标进程、`SetForegroundWindow` 返回 `True` 后仍属于目标 PID；三者 `WM_CLOSE posted: True`、exit code `0`、stdout `''`、关窗后窗口不再存在 | `G1-3-window-pixels-2026-11-09.log`、`G1-3-hello_world-window-2026-11-09.png`、`G1-3-input-window-2026-11-09.png`、`G1-3-path-b-window-2026-11-09.png` | `A` | **部分闭环**：窗口矩形有可回读像素、前台窗口归属目标 PID；**渲染完整性 / 键盘焦点的语义判读见下条 `C`** |
| G1-3 渲染完整性（视觉判读） | 读上述 3 张 PNG：`hello_world` / 路径 B 显示白底居中 `Hello, World!` 与 `Let's Go!` 按钮；`input` 显示自定义深色标题栏（左侧图标 + 右侧窗口控制按钮，**无标题文字**）与 `Enter your name` 占位符输入框；三者均**无黑屏、无渲染缺失、无混入其他窗口 / 桌面内容** | 同上 3 张 PNG | `C` | 解释了第 1 / 第 2 组「`MainWindowTitle` 为空」：GPUI Kit 用自绘标题栏，Win32 无标题文本可返回。**这是视觉判读不是 `A`**；高 DPI / 多显示器 / 长历史 / 滚动下的渲染仍 `UNKNOWN` |
| G1-3 键盘焦点与按钮点击 | `hello_world` PID 12276，4 次点击注入（每次先校验前台 PID 属于目标）；stdout 回读 `Clicked!\nClicked!\nClicked!`（3 行），对应官方 `examples/hello_world/src/main.rs` 的 `on_click` `println!("Clicked!")`；`WM_CLOSE posted: True`、exit code `0` | `G2-automation-probe-2026-11-09.log` A 段、`G2-probe-hello-after-click-2026-11-09.png` | `A` | **鼠标点击 → 回调链路有可回读 stdout 信号**；4 次注入只有 3 行 stdout，差异原因 `UNKNOWN`（可能有 1 次未命中按钮区域），不据此判定点击成功率。GPUI 内部 focus 状态机仍 `UNKNOWN` |
| G1-6 强制终止残留（「取消」代理观察） | 3 轮「启动 → 窗口可见 → `p.kill()`」循环，每轮结束后 `windows_of_pid=0`、`process poll=1`；每轮窗口数均为 1 | `G2-automation-probe-2026-11-09.log` C 段 | `A` | **仅进程 / 窗口级**：apiarist 尚无真实任务取消路径，这不等于 apiarist 取消语义；GPU 显存 / 字体资源释放、取消后资源回落仍 `UNKNOWN` |

> 边界：本组拿到了像素、前台焦点、点击 stdout 与强制终止残留的 `A` 级输出，但**没有** GPU 显存 / 共享内存 / 字体资源计量、**没有**真实 apiarist 取消场景、**没有**构造 L1 / L2 / L3 同负载。G1 整体是否通过仍由用户裁定。

## 2. G2 · 自动化探查（**不是 `G2-1 ~ G2-10` 用例结果**）

载体：`examples/input`（v0.9.0，`cargo run -p input`）。官方 `examples/input/src/main.rs` 订阅 `InputEvent::Change` 并把 `InputState::value()` 渲染成 `Hello, {value}!`，因此截图可回读输入结果。所有注入均以 `gated()` 校验 `GetForegroundWindow()` PID 属于目标进程后才执行；截图只覆盖窗口内缩矩形。

| 探查 | 注入序列 | 记录值 | 证据文件 |
|---|---|---|---|
| ASCII 基线 | `abc` → Ctrl+A → Backspace | 输入框 `abc`、下方 `Hello, abc!`；清空后回到占位符 `Enter your name` | `G2-automation-probe-2026-11-09.log` B 段、`G2-probe-input-ascii-abc-2026-11-09.png`、`G2-probe-input-cleared-2026-11-09.png` |
| IME 英文模式基线 | `nihao` → Space | **未出现中文候选窗口**，输入框为字面 `nihao` / `Hello, nihao!`，Space 后 `Hello, nihao !`；说明首次拼音时 IME 处于英文模式 | `G2-probe-input-pinyin-composition-1-2026-11-09.png`、`G2-probe-input-after-space-1-2026-11-09.png` |
| IME 中文模式组字 / 候选 / 上屏 | Shift 切换 → `zhongwen` → Space | 组字串 `zhong'wen` + 候选窗口（`1 中文` `2 仲文` `3 中温` `4 钟文` `5 中` `6 种` `7 重`）；Space 后输入框 `中文`、下方 `Hello, 中文!`，候选窗口消失 | `G2-probe-input-pinyin-composition-2-2026-11-09.png`、`G2-probe-input-after-space-2-2026-11-09.png` |
| G2-4 风险探查：组字取消后重输 | `nihao` → Esc → 重输 `nihao` → Space | Esc 后回到占位符、无候选窗口、未见残留字符；重输上屏得 `你好` / `Hello, 你好!`；`process alive after G2-4: True` | `G2-risk-probe-2026-11-09.log`、`G2-risk-g2-4-*.png`（4 张） |
| G2-5 风险探查：中英标点混输 | 中文 + `abc` + 半角标点交替 | 输入框 `你好abc,.是`、下方 `Hello, 你好abc,.是!` | `G2-risk-g2-5-mixed-1-2026-11-09.png`、`G2-risk-g2-5-mixed-2-2026-11-09.png` |
| G2-7 风险探查：选择 / 复制 / 粘贴 / 撤销 | Ctrl+A → Ctrl+C → Ctrl+V → Ctrl+Z | 撤销后输入框 `你好abc,.`、下方 `Hello, 你好abc,.!`；`process alive at end: True`、`WM_CLOSE posted: True`、exit code `0`、stdout `''` | `G2-risk-g2-7-*.png`（3 张）、`G2-risk-probe-2026-11-09.log` |

> 上表中 PNG 文件 / 字节数 / distinct colors / stdout / 进程状态为 `FACT/A`；对截图内容「显示了什么文字」的语义判读为 `C` 级视觉观察，二者**不混写为同一等级**。
>
> **正式用例状态不变**：第 1 组第 2 节的 `G2-1 ~ G2-10` 表格**全部仍为 `UNKNOWN`**，本表任何一行都**不回填**到该表。理由：① 本机只有微软拼音一款输入法（P5 不满足、G2-10 不可执行）；② 自动化按键注入 ≠ 人工桌面输入，未记录输入法名称与版本；③ 未覆盖 G2-2 候选窗口定位 / 越界、G2-6 Emoji、G2-8 焦点切换、G2-9 长文本与选择、G2-10 第二款输入法；④ 截图语义为 `C` 级视觉判读。**46 框架横评（`B` 级二手）提到的「IME 组字删除后重输越界 panic」在本探查中未复现，但这不构成对该用例通过的判定**，也不预设它会出问题。是否安装第二款输入法、或由用户裁定只测一款并接受结论局限，仍属用户决定。

## 3. 固定负载与计量口径（本组实际值）

| 维度 | 实际固定值 | 状态 |
|---|---|---|
| OS / 物理内存 / 进程归属 | 与第 1 组相同；单个 GUI 进程分别观测，未构造 L1 / L2 / L3 同负载 | 部分 `FACT/A` |
| 计量定义 | 私有提交 = `PrivateMemorySize64`、工作集 = `WorkingSet64`、CPU = `CPU`（沿用第 2 组）；本组新增像素维度（PNG 尺寸 / distinct BGRA colors / 非黑像素占比）；**共享内存 / GPU 显存 / 字体资源仍未定义** | 部分 `UNKNOWN` |
| 采样周期 | 本组为**事件驱动截图**（每次注入后 1 张），非定时曲线；无新增 CSV | `FACT/A` |
| 任务数 / 并发数 / 历史字节 / 消息大小 / 输出速率 | 未执行负载场景 | `UNKNOWN` |
| 内存曲线 / 结束回落 / 取消残留 | 未新采曲线；强制终止 3 轮 `windows_of_pid=0` 仅进程 / 窗口级 | 部分 `UNKNOWN` |
| 图形 adapter / 输入法版本 | 运行期 LUID 已映射 `Intel(R) Iris(R) Xe Graphics`；输入法版本未回读 | 部分 `UNKNOWN` |

> 禁止项与 [evidence.md](../../evidence.md) 第 8 节一致：不由组件低值相加推总峰值、不设数字验收门槛、不把本机单点读数外推 8–16 GB 目标设备、不把 `C` 级判读写成 `FACT`。

## 4. 本组新增证据文件（24 份）

| 文件 | 内容 |
|---|---|
| `artifacts/G1-3-window-pixels-2026-11-09.log` | 三窗口的 hwnd / rect / class / title / 前台 PID / `SetForegroundWindow` / PNG 尺寸与像素统计 / `WM_CLOSE` / exit code / stdout |
| `artifacts/G1-3-hello_world-window-2026-11-09.png` | `hello_world` 窗口内缩矩形像素证据（1520×1008） |
| `artifacts/G1-3-input-window-2026-11-09.png` | `input` 窗口内缩矩形像素证据（784×607） |
| `artifacts/G1-3-path-b-window-2026-11-09.png` | 路径 B 窗口内缩矩形像素证据（1520×1008） |
| `artifacts/G1-5-luid-adapter-map-2026-11-09.log` | DXGI `EnumAdapters1` 4 个 adapter 的 LUID / vendor / device / 专用显存 / flags / 名称，目标 LUID 唯一匹配，附开机会话溯源 addendum |
| `artifacts/G2-automation-probe-2026-11-09.log` | A 段点击 stdout、B 段 ASCII / IME 探查、C 段强制终止残留 |
| `artifacts/G2-probe-*.png`（8 张） | `hello-after-click`、`input-before`、`input-ascii-abc`、`input-cleared`、`input-pinyin-composition-1`、`input-after-space-1`、`input-pinyin-composition-2`、`input-after-space-2` |
| `artifacts/G2-risk-probe-2026-11-09.log` | G2-4 / G2-5 / G2-7 风险探查原始输出、进程存活、`WM_CLOSE`、exit code |
| `artifacts/G2-risk-*.png`（9 张） | `g2-4-composition`、`g2-4-after-esc`、`g2-4-retype`、`g2-4-after-commit`、`g2-5-mixed-1`、`g2-5-mixed-2`、`g2-7-after-select-copy`、`g2-7-after-paste`、`g2-7-after-undo` |

> 计数：3 张窗口 PNG + 8 张探查 PNG + 9 张风险 PNG = 20 张 PNG，加 4 份 log = 24 份。按 [ADR 0004](../../../decisions/0004-session-workspace-and-asset-governance.md)，探查产物默认属 `scratch`；本组仍由会话代理写入 `artifacts/`，**用户是否正式确认升级为 `artifact` 仍 `UNKNOWN`**。截图 / 交互 / DXGI 脚本在 TEMP 的 `apiarist-gpui-kit-spike/`，不在 apiarist 源码树、不入库；本轮删除了初版临时 BMP，未执行其他清理。

## 5. 裁定（沿用第 1 组第 5 节，**由用户填写，代理不代填**）

本组新增事实不改变裁定栏状态：`G1 事实记录是否完整可回读` / `G2 事实记录是否完整可回读` / `go / no-go` / 回退通道 / 裁定日期，仍全部为 `UNKNOWN`。G1 新增窗口像素、前台焦点、点击 stdout、运行时 adapter 型号映射与强制终止残留的 `A` 级输出；但**多显示器 / 高 DPI / 长历史渲染完整性、GPU 显存与字体资源释放、真实取消后残留**未闭环；**G2 的 10 个正式人工用例全部未执行**（本组仅自动化探查）→ 仍不具备提交 go / no-go 的事实基础。[ADR 0005](../../../decisions/0005-ui-framework-gpui-kit.md) U14-c 继续生效。

## 6. 承接下一组

1. **先裁定 P5**：安装第二款中文输入法，或由用户裁定只测一款并接受结论局限；再人工执行 `G2-1 ~ G2-10`，每例记录输入法名称与版本、人工观察与可回读证据。
2. 计量补齐：GPU 显存 / 共享内存 / 字体资源释放、真实 apiarist 任务取消后的资源回落、目标 8–16 GB 设备同负载曲线。
3. 渲染扩展：高 DPI / 多显示器 / 长历史 / 滚动 / 深浅主题下的像素证据。
4. 路径 B 若用于 apiarist，仍须按 U14-b 单独裁定版本 / feature / pin 策略；本组不代判。
5. G3–G6 另立验证；用户 go / no-go 裁定；证据升级为 `artifact` 的用户正式确认；ADR 0005 编号是否让给「内核数据契约 ADR」。

## 关联

[INDEX.md](INDEX.md) · [ADR 0005](../../../decisions/0005-ui-framework-gpui-kit.md) · [evidence.md](../../evidence.md)
