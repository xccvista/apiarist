# G1 / G2 前置验证清单 · GPUI + GPUI Kit

日期：2026-11-09 · 状态：**部分执行**。方法部分仍为 `DESIGN`；P1–P8 环境复核、固定 tag 核对、G1-2 构建链、**G1-3 ~ G1-7 的可自动化观测与路径 B 独立工程**（[RECORD.md](RECORD.md) 第 1 / 第 2 组）、**交互桌面窗口像素 / 前台焦点 / 点击 stdout / 中文 IME 自动化探查 / 运行时 GPU LUID → adapter 型号映射**（第 3 组）均已落盘为可回读输出；**G1 整体与全部 G2 正式人工用例仍未闭环，go / no-go 未裁定**。已闭环的只是「可构建、可开窗、可关窗退出、进程级有采样曲线、窗口像素与前台焦点有可回读证据」，不含 10 个正式 G2 用例表现、GPU 显存 / 字体资源释放与真实取消后残留。**自动化按键探查不替代人工用例**。

> 效力边界：本文件落实 [ADR 0005](../../../decisions/0005-ui-framework-gpui-kit.md) 的 G1 / G2 门槛，**不新增 `USER` 裁定、不改动任何既有结论**。所有未实测的结果栏位保持 `UNKNOWN`；实测事实只写能在本目录 `artifacts/` 回读的原始输出，并附文件名。证据等级沿用 [README](../../../../README.md)：`A` 官方/源码或本机可回读输出、`B` 二手不作结论、`C` 无采样观察、`UNKNOWN` 未实测。

## 0. 为什么要做，以及先说清的边界

- U14 把 L3 视图框架改为 GPUI + GPUI Kit；ADR 0005 明确规定 **G1–G6 未闭环前不得把选型写成已落地能力**，其中 **G2（中文 IME）是 go / no-go 项**。
- 本仓库处于规格与决策阶段，**暂无产品代码**。验证工程是探查资产，不是 apiarist 代码：不进源码树、不入库、不构成 L3 实现（[ADR 0003](../../../decisions/0003-native-gui-and-reference-only.md) D1 的引用纪律、[ADR 0004](../../../decisions/0004-session-workspace-and-asset-governance.md) 的 scratch / artifact 纪律同样适用）。
- [evidence.md](../../evidence.md) 第 7 节曾记录本机前提：Win11 10.0.28000、63.77 GB、双 GPU，`rustc/cargo/rustup` 不在 PATH。**2026-11-09 实机复核与其中两项不符**：物理内存为 2×8 GB（`TotalVisibleMemorySize` ≈ 15.2 GiB）、工具链在 PATH 且可用；OS 版本一致。两组读数并列保留、差异原因 `UNKNOWN`，见 `artifacts/P1-P8-environment-full-2026-11-09.log` 与 `artifacts/P1-P8-environment-2026-11-09.log`。无论采用哪组读数，「本机单点功能读数不可外推低占用结论」继续有效；工具链是否可用本身就列为 G1 的第一个记录项。
- 本清单只覆盖 **G1（构建链）与 G2（中文 IME）**；G3–G6 见 [ADR 0005](../../../decisions/0005-ui-framework-gpui-kit.md) 第 5 节，另立验证。

## 1. 一手依据（2026-11-09 回读）

| 来源 | 可回读内容 | 用途 |
|---|---|---|
| [gpui-base Input 原语](https://gpui-kit.com/base/primitives/input.md) | 原文 `It owns editing behavior, focus, selection, keyboard input, IME, masking, validation, and events`；`use gpui_kit::base::input::{Input, InputEvent, InputState}`；`let input = cx.new(\|cx\| InputState::new(window, cx).placeholder("Account name"))`；可运行示例 `cargo run -p gpui-base-examples -- input` | **修正判断**：框架层有 IME 实现，不是「没有实现」；G2 的官方载体 |
| [gpui-component Input](https://gpui-kit.com/component/input.md) | `use gpui_kit::component::input::{Input, InputState}`；`Input::new(&input)`；出现 `CompositionActive`、`composing`、`"composing with their input method"` | 组字状态在组件层有对应概念 |
| [GPUI Kit README（中文）](https://github.com/longbridge/gpui-kit/blob/main/README.zh-CN.md) | 逐字 HelloWorld 示例；`gpui-kit = "0.7"`；`cargo run -p hello_world`、`cargo run -p example-editor`、`cargo run`（story 画廊）；`macOS、Windows 和 Linux`；源码 Apache-2.0 / 文档 CC BY 4.0 | G1 的官方载体与依赖形态 |
| [官方 llms.txt](https://gpui-kit.com/llms.txt) | 有 `Input` / `Textarea` / `Editor` 的 base 与 component 两套文档；**没有 IME 专页、没有 InputState 专页** | 说明「有组件文档、无 IME 专项说明」的准确口径 |

> **对 ADR 0005 的修正（已同步）**：此前把 2026 年 46 框架横评中「无内建文本输入组件 / IME 删除后重输越界 panic」直接套到本次选型，是不准确的——该横评针对**上游 GPUI**，而本次选的是 **GPUI Kit**（提供 Input / Textarea / Editor）。横评为 `B` 级二手，不作 apiarist 结论；其提到的场景仍保留为 G2 的一个**用例**，不作为预期结果。
>
> **许可注记（对应 G6）**：上述文档散文与插图为 CC BY 4.0（复制/改编需署名 GPUI Kit、链源并注明修改），代码示例与软件源码为 Apache-2.0。本清单仅作事实引用与链接，未复制其受保护表达；`templates/main.rs` 取自 README 的 Apache-2.0 示例并加了说明注释（已在文件头注明改动）。

## 2. 前置条件（先记录，再开跑）

| # | 项 | 记录要求 | 当前（2026-11-09 复核） |
|---|---|---|---|
| P1 | 目标 Windows 版本 / edition / build | `winver` 与系统信息原始输出 | `FACT/A`：`Microsoft Windows 11 专业工作站版 / 10.0.28000 / BuildNumber 28000 / 64 位`（`P1-P8-environment-full-2026-11-09.log`） |
| P2 | Rust 工具链 | `rustc -V`、`cargo -V`；若不在 PATH，记录安装/启用方式与版本 | `FACT/A`：`rustc 1.99.0`、`cargo 1.99.0`、`rustup` 位于 `C:\Users\dev\.cargo\bin` 且在 PATH，`1.99.0-x86_64-pc-windows-msvc` 为 active/default（`P1-P8-environment-2026-11-09.log`）；**与 evidence.md 旧读数「不在 PATH」冲突，见第 0 节** |
| P3 | MSVC / Windows SDK | 版本号与安装组件清单 | `FACT/A`：MSVC 工具集目录 `14.44.35207`、`KitsRoot10` 下 SDK `10.0.26100.0`；shell 无 `LIB`/`INCLUDE`/`VCINSTALLDIR`，`cl.exe`、`vswhere` 不在 PATH，但 `rustc` 编译并链接 hello world 成功（`P1-P8-environment-full-2026-11-09.log`） |
| P4 | 图形后端 / adapter | 实际选中的 adapter、驱动版本 | `FACT/A`：`Win32_VideoController` 列 3 个 adapter（GameViewer 虚拟显示 / NVIDIA RTX 3050 Ti Laptop GPU / Intel Iris Xe Graphics）；`hello_world` 运行期 `Get-Counter '\GPU Engine(*)\Utilization Percentage'` 中该 PID 只出现**一个 LUID `0x00000000_0x000122b2`**（13 个 engine 实例，采样值均为 0）。**第 3 组已用 DXGI `EnumAdapters1` 完成 LUID → 型号映射**：该 LUID 唯一匹配 `Intel(R) Iris(R) Xe Graphics`（vendor `0x8086` / device `0x46a6` / 128 MiB 专用显存），见 `G1-5-luid-adapter-map-2026-11-09.log`；两次观测同属一次开机会话（`LastBootUpTime = 2026-11-07 17:25:40`，之间无重启）。**边界**：DXGI 枚举出 4 个 adapter，与 `Win32_VideoController` 的 3 个清单口径不同、集合不同，**差异原因 `UNKNOWN`，两组并列保留不合并**；这只说明该 PID 的 GPU Engine 实例挂在 Intel 核显 LUID 下，**不等于** GPUI 主动选择了它、不等于目标设备结论；GPU 显存 / 字体资源释放仍 `UNKNOWN` |
| P5 | 输入法 | 至少两款：微软拼音 + 一款第三方；记录版本 | `FACT/A`：`Get-WinUserLanguageList` 仅返回 `zh-Hans-CN` 与一条 InputMethodTip（微软拼音）；**P5 不满足，G2-10 无法执行**，见「已知阻塞」 |
| P6 | 固定源码版本 | **不得用浮动 `main`**；检出固定 tag 并记 `git rev-parse HEAD` | `FACT/A`：`v0.9.0` → annotated tag 对象 `04f922bb10e82eb13465ca8585705d6fff1b28ff` → commit `7591a35eced761e3613c01e71ff04c10129dae1a`（`P6-tags-2026-11-09.json`、`P6-tag-resolution-2026-11-09.log`）；**`git rev-parse HEAD` 因本环境 git 传输被阻断未能执行**，见第 3 节 |
| P7 | 检出位置 | 会话临时目录绝对路径；确认不在 `D:/codes/apiarist` 源码树内、不入库 | `FACT/A`：`C:\Users\dev\AppData\Local\Temp\apiarist-gpui-kit-spike\`，在 `TEMP` 下、不在 apiarist 源码树、不入库；构建产物留在该目录 |
| P8 | 采样工具 | PowerShell 版本、计数器可用性 | `FACT/A`：PowerShell `5.1.28000.3231`；`Get-Process` 的 `PrivateMemorySize64` / `WorkingSet64` / `CPU` 与 `Get-Counter '\GPU Engine(*)\Utilization Percentage'` **均实测可读**（`G1-4-template-execution-2026-11-09.log`、`G1-5-child-and-counters-2026-11-09.log`）；有效执行策略 `Restricted`，`.ps1` 文件**不能直接运行**，须用 ScriptBlock 或 `-ExecutionPolicy Bypass`。**第 3 组补记**：`Add-Type` / .NET 程序集加载被本机安全策略阻断、`PIL` / `mss` / `pyautogui` / `win32gui` / `numpy` 均未安装，窗口截屏与键鼠注入改用 Python 标准库 `ctypes` 调 `user32` / `gdi32` + `zlib` / `struct` 自写 32bpp RGBA PNG 编码，只截目标窗口内缩矩形、不截全桌面（`G1-3-window-pixels-2026-11-09.log` 头注）。共享内存、GPU 显存与字体资源释放的计数器**未覆盖，仍 `UNKNOWN`** |

> 纪律：任何本机路径、commit、tag、版本号写进结论前必须能在本目录回读；验证不到就写 `UNKNOWN`，**不得填充细节**（[README](../../../../README.md) 第 3 条边界）。

## 3. 两条验证路径

**路径 A（主，推荐先跑）**：检出官方固定版本，直接跑自带 examples。零自编 API 风险，全部一手可回读。

```sh
# 在 P7 记录的会话临时目录内执行；固定 tag 已核实为 v0.9.0
git clone --depth 1 --branch v0.9.0 https://github.com/longbridge/gpui-kit.git
cd gpui-kit
git rev-parse HEAD                    # 记入 RECORD.md
cargo build --locked -p hello_world   # G1：构建链
cargo run -p hello_world              # G1：开窗 + 关闭
cargo run -p input                    # G2：examples/input，含真实 InputState
```

> **本环境的路径偏差（2026-11-09，如实记录）**：`git ls-remote` / `git clone` 的 GitHub 智能 HTTP 被本机代理稳定以 `CONNECT tunnel failed, response 502` / `schannel: server closed abruptly` 阻断（换 `http.sslBackend=openssl`、显式代理、HTTP/1.1 均失败）；而 `api.github.com`、`codeload.github.com`、`index.crates.io`、`static.crates.io` 均可达。因此改用**同一固定 tag** 的官方源码包 `https://codeload.github.com/longbridge/gpui-kit/tar.gz/refs/tags/v0.9.0`：`8,583,812` 字节，sha256 `8f93080312514de14164ed4900b0965c1f5f0bf7529c5f3415b76c65cdd82383`。tarball 不含 `.git`，**无法执行 `git rev-parse HEAD`**；来源改由 Git Data API 的 `refs/tags/v0.9.0` → annotated tag 对象 → commit 链，加上包哈希固定（`P6-*` 两份日志）。源码包自带 `Cargo.lock`，故构建使用 `--locked`。这一偏差使 P6 的「本机 `git rev-parse HEAD`」保持 `UNKNOWN`，不得用 API 返回的 commit SHA 冒充本机 rev-parse 输出。
>
> **命令勘误（对第 1 节官方文档）**：v0.9.0 源码中 `gpui-base-examples` 的 bin target 只有 `components` / `motion` / `scroll_bounce`，**没有 `input`**；官方 Input 文档给出的 `cargo run -p gpui-base-examples -- input` 与该固定 tag 不符。该版本可用的 G2 载体是 `cargo run -p input`——`examples/input/src/main.rs` 内确有 `InputState::new` + `Input::new` + `InputEvent::Change` 订阅。以固定 tag 源码为准，不改文档迁就命令。
>
> **上游 pin 策略的一手读数（对 [ADR 0005](../../../decisions/0005-ui-framework-gpui-kit.md) 的输入，非 apiarist 裁定）**：v0.9.0 工作区 `Cargo.toml` 写 `gpui = { package = "gpui-pre", version = "=0.3.11" }`、`gpui_platform = { package = "gpui-pre-platform", version = "=0.3.11", features = [..."runtime_shaders"] }`，注释明确「caret 会让周更快照把应用拖到 `gpui-component` 未编译通过的版本」，并由 `script/check-gpui-pin.ts` 在 CI 强制精确 pin；`gpui-fast` 为可选 `0.1.13`。这是上游 `FACT/A`；apiarist 自身采用哪个版本、是否启用 `gpui-fast` 仍按 U14-b 属 `DESIGN` / `OPEN`，**不由此自动裁定**。工作区清单中未检出 `git =` 依赖，故 cargo 解析不依赖被阻断的 GitHub git 传输。

**路径 B（辅，2026-11-09 已执行）**：`templates/` 下的外部最小工程，验证「`gpui-kit` 作为单一依赖 + apiarist 的按需开关窗进程模型」。模板在 14:07 逐字复制到 TEMP 的 `path-b/`（模板头注在 14:09 才更新，**差异仅在注释**，依赖声明与 Rust 代码体逐字一致，见 `G1-7-path-b-lock-2026-11-09.log`）；`cargo build` 退出码 `0`，产物 `apiarist-gpui-kit-spike.exe` 53,465,600 字节，并已独立实跑开窗 / 关窗 / 退出。
>
> **依赖解析读数（`FACT/A`）**：无上游 `Cargo.lock` 时 Cargo `Locking 801 packages to highest compatible versions`；`gpui-pre` / `gpui-pre-platform` / `gpui-pre-windows` 仍被精确锁在 `0.3.11`（index 已提供 `0.3.12`），印证上游 pin 生效。但两份锁文件**同名 crate 版本集合有 192 项不同**（`rustls 0.23.43→0.23.46`、`taffy 0.15.0→0.15.1`、`windows` 多出 `0.57.0` 等）。**该差异不是同口径对比**——上游锁含全工作区成员、dev / 可选 feature 与非 Windows 平台依赖（1244 条 package），路径 B 为 802 条；结论只限「脱离上游锁文件后传递依赖会漂移」，不推算性能、不替 U14-b 决定 apiarist 的版本策略。完整清单与锁文件快照见 `G1-7-path-b-lock-2026-11-09.log`、`G1-7-path-b-Cargo.lock-2026-11-09.lock`。
>
> 若与固定 tag 不符，仍以固定 tag 源码为准而不是改文档迁就模板；路径 B 通过**不等于**路径 A 结论，也不等于 apiarist 已采用该依赖形态。

两条路径的结论分开记录，不得混为一谈；路径 A 通过不等于路径 B 通过。

## 4. G1 · 构建链验证（功能判定，不设数字门槛）

| 步 | 操作 | 必须记录的原始输出 | 结果 |
|---|---|---|---|
| G1-1 | 记录 P1–P8 | 版本/环境原始输出 | `FACT/A`：见第 2 节与 `RECORD.md` 第 0 节 |
| G1-2 | `cargo build` 官方 example | 完整构建日志、首个错误（若有）、依赖解析结果 | `FACT/A`：`cargo build --locked -p hello_world` 退出码 `0`，`Finished ... in 7m 29s`，0 条 error，产物 `hello_world.exe`；`cargo build --locked -p input` 退出码 `0`。日志见 `artifacts/G1-2-build-2026-11-09.log`、`G2-carrier-build-2026-11-09.log` |
| G1-3 | 开窗 | 窗口是否出现、标题、是否拿到键盘焦点、渲染是否完整 | **部分 `FACT/A` + `C`（像素判读）**：第 2 组已记进程级（`MainWindowHandle` 非零、`Responding = True`、`MainWindowTitle` 为空）。**第 3 组新增**：三个窗口均截到内缩矩形 PNG（`G1-3-*-window-2026-11-09.png`，非黑像素 100%），窗口类 `Zed::Window`；`GetForegroundWindow()` 的 PID 属于目标进程、`SetForegroundWindow` 返回 `True` 后仍属于目标 PID → **前台焦点有可回读证据**；点击 stdout `Clicked!` × 3；`WM_CLOSE` 后 exit code 0、窗口不再存在。像素判读（`C`）：`hello_world` / 路径 B 显示居中 `Hello, World!` 与 `Let's Go!` 按钮，`input` 显示**自绘深色标题栏（只有图标与窗口控制按钮、无标题文字）**与 `Enter your name` 占位符，三张均**无黑屏、无渲染缺失、无混入桌面 / 其他窗口内容** → 解释了 `GetWindowTextW` / `MainWindowTitle` 为空的原因。**仍 `UNKNOWN`**：高 DPI / 多显示器 / 长历史 / 滚动下的渲染完整性、GPUI 内部 focus 状态机。日志 `G1-3-6-runtime-2026-11-09.log`、`G1-3-window-pixels-2026-11-09.log`、`G2-automation-probe-2026-11-09.log` |
| G1-4 | 冷启动 | 按第 6 节固定口径采样，记录曲线而非单点 | `FACT/A`：两份 CSV（`G1-4-hello_world-memory-2026-11-09.csv` 6 行、`G1-4-input-memory-2026-11-09.csv` 4 行），含时间戳 / PID / 私有提交 / 工作集 / CPU / 窗口句柄 / 响应状态；`templates/sample-process.ps1` 内容以 ScriptBlock 执行，有进程 4 行、无进程 3 行 `process-not-found`（`G1-4-template-execution-2026-11-09.log`）。**数值仅记录，不作通过线，不跨设备外推** |
| G1-5 | 关闭窗口 | 进程是否退出、是否有残留子进程 | `FACT/A`：两者 `CloseMainWindow()` 均返回 `True`，`WaitForExit(10000)` 均 `True`，关窗后 `Get-Process -Id` 与同名进程计数均为 0。唯一子进程为 `C:\Windows\system32\conhost.exe`（控制台宿主，非渲染子进程），关窗后该 PID 计数亦为 0（`G1-5-child-and-counters-2026-11-09.log`、`G1-5-runtime-adapter-2026-11-09.log`） |
| G1-6 | 结束回落 | 私有提交 / 工作集 / GPU / 字体资源回落曲线与残留 | **部分 `FACT/A`**：进程级回落已观测——进程退出后私有提交 / 工作集归零（无进程对象）、无残留同名与子进程；运行期曲线见 G1-4 CSV。**第 3 组新增「强制终止残留」代理观察**：3 轮「启动 → 窗口可见 → `p.kill()`」循环，每轮 `windows_of_pid=0`、`process poll=1`，无残留窗口 / 进程（`G2-automation-probe-2026-11-09.log` C 段）。**GPU 显存与字体资源释放仍 `UNKNOWN`**；apiarist 尚无真实任务取消路径，该代理观察**不等于**取消语义验证 |
| G1-7 | 路径 B 复现 | 单一依赖能否独立构建；`Cargo.lock` 是否固定 | `FACT/A`：`gpui-kit = "=0.9.0"` 单一依赖在 TEMP 下 `cargo build` 退出码 `0`（4m 26s），并实跑开窗 / 关窗 / 退出；自建 `Cargo.lock` 802 条 package、sha256 `71a216f8...`，逐字快照已落盘。精确 pin 保持 `gpui-pre 0.3.11`，但传递依赖相对上游锁有 192 项同名版本集合差异（详见第 3 节）。日志 `G1-7-path-b-build-2026-11-09.log`、`G1-7-path-b-lock-2026-11-09.log`、`G1-7-path-b-runtime-2026-11-09.log`。**apiarist 自身版本 / feature / pin 策略仍 `OPEN`（U14-b）** |

**G1 通过的含义**（功能性，非阈值）：在目标 Windows 上可构建、可开窗、可关闭且进程退出，全过程有可回读日志与资源曲线。**数值只作记录，不作通过线**——`U3` 不设数字门槛，由用户按同负载曲线裁定（[evidence.md](../../evidence.md) 第 8 节）。

> **2026-11-09 实测补充（第一组：构建）**：`cl.exe` 不在 PATH、shell 无 `LIB` / `INCLUDE` 的前提下 `cargo build --locked` 仍成功，日志中 `find-msvc-tools` / `vswhom` / `cc` 参与依赖编译——「不在 PATH」不能推出「构建链不可用」。构建耗时与产物体积仅是记录值。
>
> **2026-11-09 实测补充（第二组：运行期）**：已实跑两个 GUI 进程并完成进程级观测（见上表 G1-3 ~ G1-6），但仍**无法自动验证**：画面渲染是否完整、窗口是否拿到键盘焦点、窗口标题为何为空、GPU 显存与字体资源是否释放、取消后的残留。**G1 整体仍不得写成已通过**——它由用户按可回读事实裁定，代理不代判；且 G2 未执行，[ADR 0005](../../../decisions/0005-ui-framework-gpui-kit.md) U14-c 继续生效。
>
> **2026-11-09 实测补充（第三组：路径 B）**：外部最小工程也独立构建成功并实跑（PID 1980，`MainWindowHandle` 由 0 变为 `5310422`，`Responding = True`，关窗后父子进程计数均 0），另有 4 行采样 CSV。三次采样内句柄为 0 / 非零的变化**只作记录**，采样粗、无重复、无起点定义，不写成冷启动时间结论。路径 B 与路径 A 的结论分开记，二者都**不覆盖** G1 里仍为 `UNKNOWN` 的交互与资源项。
>
> **2026-11-09 实测补充（第四组：交互桌面像素与自动化探查；对应 [RECORD.md](RECORD.md) 第 3 组、INDEX 自身「实测补充」编号第 4 组，两套编号不合并）**：受 PowerShell `Add-Type` / .NET 程序集加载被本机安全策略阻断、且无第三方图像 / Win32 Python 库的限制，改用 Python 标准库 `ctypes` 直接调 `user32` / `gdi32`（`EnumWindows` / `GetWindowRect` / `GetForegroundWindow` / `SetForegroundWindow` / `BitBlt` / `GetDIBits`），并用 `zlib` / `struct` 自写 32bpp RGBA PNG 编码；**只截 `inner_rect()` 内缩 16px 的目标窗口矩形并排除任务栏，不截全桌面**。产出 20 张 PNG（3 张窗口 + 8 张 `G2-probe-*` 交互探查 + 9 张 `G2-risk-*` 风险探查）与 4 份原始日志，合计 24 份（[RECORD.md](RECORD.md) 第 3 组第 4 节逐份列出）。按钮点击有 `Clicked!\nClicked!\nClicked!` stdout 信号；中文 IME 自动化探查观察到候选窗口与 `中文` / `你好` 上屏、Esc 取消组字后重输、中英标点混输、Ctrl+A/C/V/Z；另用 `ctypes` 调 DXGI COM vtable 完成 GPU LUID → 型号映射（见 P4）。**PNG / stdout / 进程状态是 `FACT/A`，截图内容语义是 `C` 级视觉判读；自动化按键注入不是 `G2-1 ~ G2-10` 的人工用例结果**，G2 go / no-go 仍由用户裁定。

## 5. G2 · 中文 IME 验证（go / no-go）

载体：**v0.9.0 固定 tag 下应为 `cargo run -p input`**（`examples/input`，见第 3 节命令勘误），或多个输入框的 story 页。该载体已编译并成功开窗（G1-3 观测）；**但 G2 的 10 个正式人工用例全部未执行**——预编辑文本、候选窗口、上屏、组字删除后重输等均需人工在桌面输入，无法由进程级采样替代。每款输入法各跑一遍下表；每例都要注明输入法名称与版本。
>
> **2026-11-09 自动化探查（不替代上表任何一格）**：第 3 组用脚本注入按键，在该载体上观察到 ASCII 回显 `Hello, abc!`、英文模式拼音 `nihao`、Shift 切换中文模式后的组字串 `zhong'wen` 与候选窗口（`1 中文` `2 仲文` `3 中温` …）、空格上屏 `中文`、Esc 取消组字后重输 `nihao` → `你好`、中英标点混输 `你好abc,.是`、Ctrl+A/C/V/Z 后文本变化，全程 `process alive = True`、`WM_CLOSE posted: True`、exit code 0、无崩溃（[RECORD.md](RECORD.md) 第 3 组、`G2-automation-probe-2026-11-09.log`、`G2-risk-probe-2026-11-09.log` 与对应 PNG）。**截图语义判读属 `C` 级**；脚本按键注入 ≠ 人工桌面输入，未记录输入法版本，且未覆盖 G2-2 候选定位 / G2-6 Emoji / G2-8 焦点切换 / G2-9 长文本 / G2-10 第二款输入法，**不能据此把上表任何一格从 `UNKNOWN` 改为通过，也不构成 go / no-go 依据**。46 框架横评（`B` 级二手）提到的风险场景在探查中未复现，但不写成用例通过。

| # | 用例 | 操作 | 观察点 | 结果 |
|---|---|---|---|---|
| G2-1 | 组字显示 | 输入拼音不上屏 | 预编辑文本是否显示、是否有组字下划线/反显、光标位置 | `UNKNOWN` |
| G2-2 | 候选窗口 | 翻页、长短候选、窗口靠屏幕边缘 | 候选框是否跟随光标、是否遮挡输入框、是否越界 | `UNKNOWN` |
| G2-3 | 上屏 | 选字 / 空格上屏 | 字符是否正确、有无重复或丢字、光标是否前移正确位数 | `UNKNOWN` |
| G2-4 | **删除组字后重输** | 组字中 Esc/Backspace 取消，再重新输入同一串 | 是否崩溃、文本是否残留、状态能否恢复 | `UNKNOWN` |
| G2-5 | 中英混输与标点 | 中文、英文、全角/半角标点交替 | 切换是否顺畅、字符是否正确 | `UNKNOWN` |
| G2-6 | Emoji | `Win + .` 面板插入 | 是否正确插入、光标与选择是否错乱 | `UNKNOWN` |
| G2-7 | 复制 / 剪切 / 粘贴 / 撤销 | 选中中文后操作 | 剪贴板、右键菜单、撤销栈 | `UNKNOWN` |
| G2-8 | 焦点切换 | 切到其他窗口再回来、输入框之间切换 | IME 状态、组字是否残留、焦点指示 | `UNKNOWN` |
| G2-9 | 长文本与选择 | 粘贴长段中文，移动光标、拖选、滚动 | 是否有截断、错位、卡顿（记录曲线） | `UNKNOWN` |
| G2-10 | 第二款输入法 | 重复 G2-1 ~ G2-4 | 与微软拼音的差异 | `UNKNOWN` |

> G2-4 是 46 框架横评（`B` 级二手）提到的风险场景，此处**只作为用例**，不预设会出现问题，也不把二手说法写成 apiarist 事实。
> **G2 通过的含义**：全部用例可完成、无崩溃、无错字/光标错位，且每例有可回读日志或录屏说明。同样**不设数字阈值**；结果提交用户裁定，代理不代为判定 go / no-go。

## 6. 固定负载口径

严格沿用 [evidence.md](../../evidence.md) 第 8 节与 [architecture.md](../../../architecture.md) 第 7 节，不另立口径。

**必须固定**：目标 Windows 与物理内存配置 · 进程归属（L1 / L2 / L3 各自计数）· 私有提交 / 工作集 / 共享内存 / GPU 的计量定义 · 任务数 · 并发数 · 历史字节 · 消息大小 · 输出速率 · 运行时长 · 采样周期 · 图形 adapter · 输入法与版本。

**必须记录**：内存曲线（不是单点峰值）· 结束回落 · 取消后残留 · 冷启动 · 关窗后进程与 GPU / 字体资源释放 · 零模型 / 模拟 worker 对照（若本轮跑到负载场景）。

**禁止**：
1. 由各组件低值相加推总峰值；
2. 设数字验收门槛，或把任何厂商 benchmark / 本机单点读数写成通过线；
3. 把本机单点读数外推到 8–16 GB 目标设备（U5）；本机内存读数本身存在冲突（2026-11-07/08 记 63.77 GB，2026-11-09 实测 2×8 GB / 15.2 GiB），见 [evidence.md](../../evidence.md) 第 7 节；
4. 无采样、无版本、无复现步骤的观察写成 `FACT`（只能标 `C`）。

采样脚本模板 [`templates/sample-process.ps1`](templates/sample-process.ps1) **已于 2026-11-09 以 ScriptBlock 方式实跑**：本机有效执行策略为 `Restricted`，`.ps1` 文件不能直接执行；模板内容以 `[scriptblock]::Create()` 载入后运行，有进程 4 行、无进程 3 行 `process-not-found`，`PrivateMemorySize64` / `WorkingSet64` / `CPU` 均正常采集（`G1-4-template-execution-2026-11-09.log` 与两份 CSV）。另用 `Get-Counter '\GPU Engine(*)\Utilization Percentage'` 实测 GPU Engine 计数器可读。但模板**不覆盖共享内存、GPU 显存与字体资源**，这些仍 `UNKNOWN`；路径 B 另有独立观测脚本产出 `G1-7-path-b-runtime-2026-11-09.csv`（4 行、1.2 s 间隔）与同名 `.log`，同样以 ScriptBlock 方式运行。模板的 `-ProcessName` / `-OutCsv` 仍需按实机替换；所有 CSV 只记录曲线，不设通过线。第 3 组的窗口截图是**事件驱动**（每次注入后 1 张），不是定时曲线，也不替代上述 CSV；截图方法见第 2 节 P8 与 [RECORD.md](RECORD.md) 第 3 组第 0 节。

## 7. 记录表

使用 [`RECORD.md`](RECORD.md)。所有结果栏初始为 `UNKNOWN`；填写时：

- 只填可回读的原始输出，附本目录 `artifacts/` 下的日志文件名；
- 无采样的人工观察标 `C`，单独列出，不与 `A` 混写；
- 每改一次环境（输入法版本、tag、驱动、工具链）另起一组记录，不得覆盖旧行。

## 8. go / no-go、已知阻塞与回退

- **已知阻塞（P5 / G2-10）**：本环境 `Get-WinUserLanguageList` 只返回 `zh-Hans-CN` 与一条 InputMethodTip（微软拼音），**没有第二款中文输入法**。G2 要求「至少两款」，故 **G2-10 当前不可执行**；G2-1 ~ G2-9 也**尚未执行**。是否安装第二款输入法、或由用户裁定只测一款并接受结论局限，属用户决定，**代理不代为放宽清单**。
- **已完成与未执行**：G1-1 / G1-2（构建链）、G1-4（5 份采样 CSV）、G1-5（关窗与子进程）、G1-7（路径 B 构建 + 运行 + 锁文件比对）已有 `A` 级输出；**第 3 组新增** G1-3 的窗口像素 / 前台焦点 / 点击 stdout / 自绘标题栏判读、运行时 adapter 型号映射、3 轮强制终止残留代理观察；G1-6 仍仅完成**进程级**回落。**仍未闭环**：高 DPI / 多显示器 / 长历史 / 滚动渲染完整性、GPUI 内部 focus 状态机、GPU 显存 / 共享内存 / 字体资源释放、真实 apiarist 取消后残留、目标设备同负载曲线，以及**全部 `G2-1 ~ G2-10` 正式人工用例**（自动化探查不替代）。命令行构建成功、进程级观测、像素证据与自动化探查**都不等于 G1 整体通过，更不等于 G2 通过**。
- **判定权在用户**：本清单只产出事实记录与曲线，不代为裁定（evidence.md 第 8 节「不设数字验收门槛，由用户按同负载实测曲线裁定」）。
- G2 出现阻塞且短期无解 → 走 [ADR 0005](../../../decisions/0005-ui-framework-gpui-kit.md) 的回退通道（Slint `~1.18.1` / Iced 0.14.0），仍须原生方案；**不重开浏览器 / WebView 议题**（ADR 0003 D2）。
- G1 / G2 通过后，G3（长历史 / 超大 diff / 流式）、G4（屏幕阅读器）、G5（升级演练）、G6（许可证核对）另立验证；本清单不预先宣布它们通过。

## 9. 证据落盘与升级

- 原始输出放本目录 `artifacts/`，命名 `<G1|G2>-<用例号>-<输入法或场景>-<日期>.log`，结构化结果用 `.json` / `.csv`。
- 按 [ADR 0004](../../../decisions/0004-session-workspace-and-asset-governance.md)，探查产物默认属 `scratch`；**结论必须显式升级为 `artifact` 才不会随清理丢失**，且现有规则没有规定「谁触发升级」。本轮由**会话代理**把原始输出写入本目录 `artifacts/`，**用户是否正式确认升级为 `artifact` 仍 `UNKNOWN`**，见下表，不由代理代填。
- 不把构建产物、临时日志默认写进源码树再靠事后清理兜底。

| 项 | 内容 | 当前 |
|---|---|---|
| 检出目录 | `C:\Users\dev\AppData\Local\Temp\apiarist-gpui-kit-spike\gpui-kit-0.9.0`（TEMP 下，不在源码树、不入库） | `FACT/A` |
| 固定 commit | API 链给出 `7591a35eced761e3613c01e71ff04c10129dae1a` + 包 sha256；本机 `git rev-parse HEAD` 因 git 传输阻断**未执行** | `UNKNOWN`（本机 rev-parse 输出） |
| 第 2 组原始输出 | 新增 13 份：`G1-3-6-runtime-2026-11-09.log`、4 份 `G1-4-*.csv`、`G1-4-template-execution-2026-11-09.log`、`G1-5-child-and-counters-2026-11-09.log`、`G1-5-runtime-adapter-2026-11-09.log`、`G1-7-path-b-build-2026-11-09.log`、`G1-7-path-b-lock-2026-11-09.log`、`G1-7-path-b-Cargo.lock-2026-11-09.lock`、`G1-7-path-b-runtime-2026-11-09.log` / `.csv`。其中 `.lock` 是 TEMP 下 `path-b/Cargo.lock` 的逐字快照（208,345 字节），使「锁文件是否固定」本身可回读 | `FACT/A`（已落盘） |
| 第 3 组原始输出 | 新增 24 份（4 log + 20 PNG）：`G1-3-window-pixels-2026-11-09.log`、`G1-5-luid-adapter-map-2026-11-09.log`、`G2-automation-probe-2026-11-09.log`、`G2-risk-probe-2026-11-09.log`，以及 3 张 `G1-3-*-window-*.png`、8 张 `G2-probe-*.png`、9 张 `G2-risk-*.png`。PNG 均为窗口内缩矩形、32bpp RGBA，由 Python 标准库 `zlib` / `struct` 编码，可回读字节与像素统计；截图 / 交互 / DXGI 脚本在 TEMP scratch 目录，不入库 | `FACT/A`（已落盘） |
| 升级执行人 / 时间 | 2026-11-09 本会话代理把 P1–P8 / P6 / G1-2 ~ G1-7 / G2 载体 / 第 2 组运行期 / **第 3 组交互桌面探查**的原始输出写入本目录 `artifacts/`；**用户是否正式确认升级为 `artifact`** | `UNKNOWN`（待用户确认） |
| 清理对象 | 仅 TEMP 下的 `target/` 与解压源码，不含 `artifacts/` 结论性证据 | `FACT/A`（本轮未执行清理） |

## 10. UNKNOWN 汇总（本轮执行后）

**已闭环（有可回读输出）**：P1 / P2 / P3 / P4（adapter 清单 + 运行时单个 GPU LUID + **DXGI LUID → `Intel(R) Iris(R) Xe Graphics` 映射**）/ P5（输入法数量，结论为不满足）/ P6（tag 链与包哈希，但不含本机 rev-parse）/ P7 / P8（PowerShell 版本 + `Get-Process` / GPU counter 可读 + 有效执行策略 `Restricted` + `ctypes` 截屏 / 注入方法）；`rustc` 链接 hello world 成功；**G1-2 两条官方 example 构建退出码 0**；**G1-3 ~ G1-7 的进程级部分**：三个 GUI 进程的窗口句柄 / 响应状态 / 5 份采样 CSV / 关窗退出 / `conhost.exe` 子进程识别 / 路径 B 独立构建与运行 / 两份 `Cargo.lock` 比对（`gpui-pre 0.3.11` 精确 pin 生效、192 项同名版本集合差异）；**第 3 组**：3 个窗口的 PNG 像素证据（非黑像素 100%、自绘标题栏无标题文字）、前台窗口归属目标 PID、`Clicked!` stdout、ASCII 与中文 IME 组字 / 候选 / 上屏 / 取消重输 / 混输 / 撤销的自动化探查、3 轮强制终止无残留；上游 v0.9.0 的示例包名与 G2 载体命令勘误。

**仍为 `UNKNOWN`**：本机 `git rev-parse HEAD` · **G1 的完整资源与扩展渲染面**：GPU 显存 / 共享内存 / 字体资源释放、真实 apiarist 任务取消后残留、高 DPI / 多显示器 / 长历史 / 滚动 / 深浅主题下的渲染完整性、GPUI 内部 focus 状态机 · **全部 `G2-1 ~ G2-10` 正式人工用例**（且 P5 输入法数量不足；第 3 组自动化探查不替代）· 两处环境读数差异的原因、以及 `Win32_VideoController`（3 个）与 DXGI（4 个）adapter 清单口径差异的原因 · 目标设备（8–16 GB）上的同负载曲线 · apiarist 自身版本 / feature / pin 策略（U14-b）· G3–G6 · **用户 go / no-go 裁定** · 证据升级为 `artifact` 的用户正式确认。

**未拿到本机可回读输出前，以上一律不得写成能力或结论**；[ADR 0005](../../../decisions/0005-ui-framework-gpui-kit.md) U14-c 仍生效——**G1–G6 未闭环前不得把选型写成已落地能力**。四条实机路径（官方 example 构建、进程级运行、外部最小工程、交互桌面像素与自动化探查）都有可回读输出，也**不等于 G1 整体通过，更不等于 G2 通过**；截图语义判读是 `C` 级，自动化按键注入不替代人工 G2 用例。

## 关联

[ADR 0005](../../../decisions/0005-ui-framework-gpui-kit.md) · [ADR 0003](../../../decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](../../../decisions/0004-session-workspace-and-asset-governance.md) · [README](../../../../README.md) · [product.md](../../../product.md) · [architecture.md](../../../architecture.md) · [evidence.md](../../evidence.md) · [Rust GUI 生态调研报告](../../../rust-gui-nsh-gpui-2026.html) · [RECORD.md](RECORD.md)
