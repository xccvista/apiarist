# ADR 0005 · L3 视图框架改判：GPUI + GPUI Kit

日期：2026-11-09 · 状态：**已裁定（`USER`）** · 影响：L3 原生视图实现、依赖与许可证、待实测清单

取代：[architecture.md](../architecture.md) 第 1 / 6 / 9 节与 [ADR 0003](0003-native-gui-and-reference-only.md) D3 中的「Slint 为当前技术选型」。**不取代** D3 的「做原生 GUI」形态裁定；ADR 0003 D1 / D2 / D4 / D5 / D6 全部继续有效。

依据：2026-11-09 用户裁定「用 GPUI + GPUI Kit 做当前 agent 的 ui 框架选项」，承接同日 [Rust GUI 生态调研报告](../rust-gui-nsh-gpui-2026.html)。

> **平台注记（2026-11-25，[ADR 0012](0012-ubuntu-26-platform-pivot.md)）**：目标平台已改为**物理机 Ubuntu 26.04 LTS**，Windows 暂时后置。本 ADR 的框架选型不变，但 G1 / G2 的验收环境改为 **Linux / Wayland**；原有 Windows 实机证据（G1 构建、开窗、IME 探查）降级为历史事实。Linux 可运行性按 [R1](../research/open-items/R1-linux-gpui.md) 重新验证。

## 背景

- 本仓库处于规格与决策阶段，**暂无产品代码**（[README](../../README.md)）。改判发生在编码之前，成本仅为文档与预研路径。
- [ADR 0003](0003-native-gui-and-reference-only.md) 把「原生 GUI、不做浏览器、仅 Windows」定为 `USER` 裁定；D3 中的「Slint 为当前技术选型」明确标注为 `DESIGN`（代理职责内确定，非产品裁定），[architecture.md](../architecture.md) 第 6 节记为 `Slint ~1.18.1`，Iced 0.14.0 为改判备选。
- [architecture.md](../architecture.md) 第 8 节允许「重新评估视图实现」，但限定仍须是原生方案。本次改判在该通道内进行，**不重新引入浏览器 / WebView**。
- 产品边界不变：[product.md](../product.md) 第 3 节的 Windows 单一目标、中文 IME、长历史分页、超大 diff、流式输出、复制/选择/可访问性，以及「不为每个 agent 常开窗口」。

## 决策（`USER`）

| #     | 裁定                                | 效力                                                                                                                      |
| ----- | --------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| U14   | **L3 原生视图框架采用 GPUI + GPUI Kit**   | 取代 Slint 作为当前技术选型；Slint `~1.18.1` 与 Iced 0.14.0 降为**回退备选**，不删除、不作并行实现                                                   |
| U14-a | 生效范围**仅限 L3 视图实现**                | L1 自研常驻内核、L2 托盘、ACP 单通道、领域端点白名单、权限与数据权威、会话资产治理（[ADR 0004](0004-session-workspace-and-asset-governance.md)）、OS 级沙箱裁定一律不变 |
| U14-b | 框架由 `USER` 指定，**落地细节仍为 `DESIGN`** | 具体 crate 版本、feature 组合、`gpui-fast` 是否启用、pin 策略属实现层，见「仍未裁定」                                                              |
| U14-c | **G1–G6 前置验证未闭环前，不得把本选型写成已落地能力**  | 见第 5 节；不得据此宣称 IME / 无障碍 / 性能 / 构建链已验证                                                                                   |

> 状态纪律（[README](../../README.md)）：本 ADR 的**裁定栏**只记录「用户指定了框架」，不新增 `USER` 裁定。后文带 `FACT/A` 的本机读数均为 [G1 / G2 验证证据包](../research/probes/2026-11-09-gpui-kit-spike/INDEX.md) 的**探查证据引用**，只说明「构建链与进程级观测能跑出可回读输出」，不构成 apiarist 的性能、安全或工程有效性结论，也不解除 U14-c。

## 理由

### 已回读的一手事实（`FACT/A-`，2026-11-09）

- **Windows 不是空白平台**：GPUI Kit 官方 README 原文 `Ship one Rust codebase to macOS, Windows, and Linux`；Zed 官方下载页（v1.27.0 stable，2026-11-04）提供 `Zed-x86_64.exe`，release notes 含 Windows 相关修复。注意这是**宿主产品 Zed 的稳定版**，不等于 GPUI crate 本身已稳定（见风险）。
- **许可证面收窄**：GPUI（Zed Industries）与 GPUI Kit 源码均为 Apache-2.0；GPUI Kit 文档散文与插图另以 CC BY 4.0 提供，**仅复制/改编其表达时**触发署名、链源与变更说明义务。相较 Slint 的 GPLv3 / 商业双授权与 `compat-1-2` 署名义务，自研闭源分发路径更清晰。图标来自 Lucide，另有独立许可。
- **组件栈与 apiarist 的端点清单匹配**：GPUI Kit 官方 README 列出 75+ 组件与 primitives、VirtualList、20 万行代码编辑器、Dock、Markdown / HTML、图表、AccessKit 无障碍、headless 窗口下的 UI 集成测试；`gpui-kit` 以单一依赖带出 GPUI + base + component + assets，并 pin 匹配的 GPUI 快照。对应 [architecture.md](../architecture.md) 第 5 节的任务列表、决策收件箱、日志 / diff、批准输入、虚拟列表与流式订阅。
- **版本形态**：`gpui-kit` 0.9.0（2026-11-02）、`gpui-pre` 0.3.12（2026-11-09，每周日一个 Zed 快照）、GPUI Fast 0.1.0（实验性）。这些是**外部快照读数**，不是 apiarist 已锁定依赖。
- **文本输入层有 IME 实现路径**：`gpui-base` 的 [Input 原语文档](https://gpui-kit.com/base/primitives/input.md) 原文 `It owns editing behavior, focus, selection, keyboard input, IME, masking, validation, and events`，并给出可运行示例 `cargo run -p gpui-base-examples -- input`；[组件层 Input 文档](https://gpui-kit.com/component/input.md) 出现 `CompositionActive` / `composing` 与 `"composing with their input method"`。这是**框架层有实现**的证据，不等于中文 IME 在目标 Windows 已验证。
- **固定 tag 源码复核（2026-11-09，`FACT/A`，见 [验证证据包](../research/probes/2026-11-09-gpui-kit-spike/INDEX.md)）**：`gpui-kit` v0.9.0 工作区 `Cargo.toml` 精确 pin `gpui = { package = "gpui-pre", version = "=0.3.11" }`、`gpui_platform = { package = "gpui-pre-platform", version = "=0.3.11", ... }`，注释说明 caret 会让周更快照越过组件适配边界，CI 由 `script/check-gpui-pin.ts` 强制精确 pin；`gpui-fast` 为可选 `0.1.13`。这印证了风险 1「必须精确锁版本」，但**不替 U14-b 决定 apiarist 采用哪个版本**。
- **对上一条示例命令的勘误**：v0.9.0 源码中 `gpui-base-examples` 的 bin target 只有 `components` / `motion` / `scroll_bounce`，**没有 `input`**；官方文档的 `cargo run -p gpui-base-examples -- input` 与该固定 tag 不符，该版本 G2 载体应为 `cargo run -p input`（`examples/input/src/main.rs` 确有 `InputState::new` + `Input::new` + `InputEvent::Change` 订阅）。这**不改变**「框架层有 IME 实现」的判断，只修正可执行命令。
- **外部最小工程实测（2026-11-09，`FACT/A`，见 [验证证据包](../research/probes/2026-11-09-gpui-kit-spike/INDEX.md) 第 3 / 4 节）**：`templates/` 的单一依赖工程（`gpui-kit = "=0.9.0"`）在 TEMP 下 `cargo build` 退出码 0，产物可开窗、关窗并退出；不带上游 `Cargo.lock` 时 Cargo 解析 801 个包，`gpui-pre` 仍被精确锁在 `0.3.11`（index 已提供 `0.3.12`），但同名 crate 的版本集合相对上游工作区锁文件有 192 项不同（`rustls 0.23.43→0.23.46`、`taffy 0.15.0→0.15.1` 等）。**该差异不是同口径对比**（上游锁含全工作区、dev / 可选 feature 与非 Windows 平台依赖），只说明「脱离上游锁文件后传递依赖会漂移」，进一步印证风险 1 的 pin 纪律；**不替 U14-b 决定 apiarist 采用哪个版本或是否启用 `gpui-fast`**。
- **交互桌面探查实测（2026-11-09，`FACT/A` + `C` 级视觉判读，见 [验证证据包](../research/probes/2026-11-09-gpui-kit-spike/INDEX.md) 第 4 / 5 节与 [RECORD.md](../research/probes/2026-11-09-gpui-kit-spike/RECORD.md) 第 3 组）**：开发机上用 Python 标准库 `ctypes` 截取 3 个目标窗口的内缩矩形 PNG（非黑像素 100%，`Zed::Window` 窗口类），确认自绘深色标题栏无标题文字（解释了 Win32 标题为空）、`GetForegroundWindow()` 归属目标 PID、按钮点击回读 `Clicked!` stdout；中文 IME **自动化探查**观察到组字串 `zhong'wen`、候选窗口与 `中文` / `你好` 上屏、Esc 取消组字后重输、中英标点混输、复制粘贴撤销，全程无崩溃；运行期 GPU LUID `0x00000000_0x000122b2` 经 DXGI 枚举映射为 `Intel(R) Iris(R) Xe Graphics`。**这些是开发机功能探查，不是 `G2-1 ~ G2-10` 的人工用例结果**（P5 仍只有微软拼音一款、无输入法版本记录、未覆盖 Emoji / 焦点切换 / 长文本 / 第二款输入法），**不解除 U14-c、不判定 go / no-go**；GPU 显存 / 字体资源释放、真实取消后残留与目标设备同负载曲线仍 `UNKNOWN`。

### 设计判断（`DESIGN`，非事实）

- GPU 自绘 + 保留模式在长历史、超大 diff、流式输出这类持续密集更新场景下，比从零搭建 Slint 视图更契合 U3「高性能、低占用」的定性目标。这是**定性判断**，U3 明确不设数字门槛，须按 [architecture.md](../architecture.md) 第 7 节的固定负载口径实测，不得引用任何厂商 benchmark 作为 apiarist 指标。
- apiarist 是单用户本机工作台、无产品代码、视图按需启停；GPUI「pre-1.0、不建议押注核心商业产品」的判断在此不构成阻塞——本仓库当前没有需要押注的产品，且保留了回退通道与 trait 隔离。

## 代价与风险（不因裁定而减免）

1. **pre-1.0 与破坏性变更**：GPUI 官方 README 明写「仍在随 Zed 开发中」「版本间经常有破坏性变更」。实际下游依赖 `gpui-pre` 每周快照，工程上必须精确锁版本（形如 `=0.3.x`）并整体升级；升级演练是常态成本，不是一次性动作。
2. **单宿主依赖**：[gpui.rs](https://gpui.rs) 原文 `For the near future, GPUI is tied to Zed`，贡献须提交到 Zed 仓库；GPUI Kit / GPUI Fast 则集中于长桥一个团队。Zed 与长桥任一节奏变化都会传导到 apiarist 的 L3。
3. **中文 IME 仍是最硬的未验证项，但性质是「未实测」而非「无实现」**：GPUI Kit 的 README 确实没有 input method / IME / CJK 说明，也没有 Windows 专属构建要求或平台矩阵；但 `gpui-base` 的 [Input 原语文档](https://gpui-kit.com/base/primitives/input.md) 原文写明 `It owns editing behavior, focus, selection, keyboard input, IME, masking, validation, and events`，[组件层 Input 文档](https://gpui-kit.com/component/input.md) 出现 `CompositionActive` / `composing` 与 `"composing with their input method"`，并给出可运行示例 `cargo run -p gpui-base-examples -- input`（2026-11-09 回读；**该命令在 v0.9.0 固定 tag 下不存在，勘误见「理由」末条**，不影响此处判断）。此前 46 框架横评中「无内建文本输入组件、IME 组字删除后重输越界 panic」针对的是**上游 GPUI**，不能直接套到 GPUI Kit；该横评为 `B` 级二手，也不作 apiarist 结论。故准确定位是：**框架层有 IME 实现与组字状态，但在目标 Windows + 中文输入法下的实际表现一律 `UNKNOWN`**，必须按 G2 实测。[product.md](../product.md) 第 3 节的「中文 IME」不因改判降级。
4. **无障碍**：GPUI Kit 声明 `AccessKit roles, names, states, relationships, and actions are built into the interaction layer and covered by tests`；系统屏幕阅读器走通 apiarist 主流程仍是 `UNKNOWN`。
5. **GPU / 字体 / 图像解码攻击面**随自绘而来，[security.md](../security.md) 第 6 节已列为 `UNKNOWN`；Agent 生成内容的纯文本化、限长、禁用自动打开 URI / 路径 / 附件、过滤双向控制符等约束不变。
6. **资源回落**：GPUI 是 GPU 自绘。「关闭原生视图即释放进程、窗口与 GPU / 字体资源」（[architecture.md](../architecture.md) 第 7 节）继续有效，且更需验证结束回落与取消残留；不得由各组件低值相加推总峰值。
7. **厂商自测数字不得引用**：GPUI Fast 的 CPU 降幅、GPUI Kit 的 120 FPS / 20 万行等均为官方自测与能力陈述，无独立第三方复现，不构成 apiarist 的性能承诺。

## 前置验证门槛（G1–G6）

全部在**目标 Windows** 上执行，沿用 [architecture.md](../architecture.md) 第 7 节的固定负载与 Windows 私有提交 / 工作集口径，记录内存曲线、结束回落与取消残留。**G1 / G2 的可执行清单见 [验证证据包](../research/probes/2026-11-09-gpui-kit-spike/INDEX.md)**（含固定负载口径、记录表与官方 example 载体）。2026-11-09 已部分执行并落盘：P1–P8 环境复核、固定 tag 核对、**G1-2 两条官方 example 构建退出码 0**、**G1-3 ~ G1-7 的进程级观测与路径 B 独立工程**（三个 GUI 进程可开窗 / 关窗退出、5 份采样 CSV、`conhost.exe` 子进程识别、单一依赖工程构建与运行、`Cargo.lock` 比对），详见 [RECORD.md](../research/probes/2026-11-09-gpui-kit-spike/RECORD.md) 第 1 / 第 2 组；**第 3 组新增**交互桌面窗口像素、前台焦点归属、按钮点击 `Clicked!` stdout、运行时 GPU LUID → `Intel(R) Iris(R) Xe Graphics` 映射、3 轮强制终止残留代理观察，以及**中文 IME 自动化探查**（组字 / 候选 / 上屏 / 取消重输 / 混输 / 撤销，见同文件第 3 组）。**仍未闭环**：高 DPI / 多显示器 / 长历史渲染完整性、GPU 显存与字体资源释放 / 真实取消后残留 / GPUI 内部 focus 状态机，以及**全部 `G2-1 ~ G2-10` 正式人工用例**（开发机仅一款输入法，P5 不满足；自动化探查不替代）；**go / no-go 未裁定**。U14-c 继续生效：构建链可构建、进程级可观测、像素证据与自动化探查都不等于选型已落地，更不等于 IME 已验证。

| #  | 门槛     | 通过标准（待实测定义，当前 `UNKNOWN`）                                                        |
| -- | ------ | ------------------------------------------------------------------------------- |
| G1 | 构建链    | 目标 Windows + MSVC / Windows SDK 下 `gpui-kit` 可构建、可开窗、可关闭；图形后端 / adapter 选择在本机可用 |
| G2 | 中文 IME | 组字、删除后重输、候选窗口定位、Emoji、复制 / 剪切 / 粘贴菜单、选择行为；[10 个用例与记录表](../research/probes/2026-11-09-gpui-kit-spike/INDEX.md) |
| G3 | 负载表现   | 长历史分页、超大 diff、流式输出下的内存曲线与帧表现；虚拟列表与按需订阅 / 取消                                     |
| G4 | 无障碍    | 至少一款系统屏幕阅读器走通主流程；核对 AccessKit 角色 / 名称 / 状态                                      |
| G5 | 升级演练   | 把 pin 升一个小版本，记录编译与运行时行为，评估后续 TCO                                                |
| G6 | 许可证核对  | 核实所引入版本的具体 LICENSE / NOTICE；文档与 Lucide 图标复制时的署名与变更说明                            |



> 未闭环的项一律写 `UNKNOWN`，不得用「官方声称支持」或二手评测填充。**G2 是 go / no-go 项**：中文输入是工作台的主交互，不能带病进入实现。

## 回退通道与隔离约束

- G1–G6 任一项出现阻塞且短期无解 → 回退 **Slint `~1.18.1`** 或 **Iced 0.14.0**，仍须原生方案；ADR 0003 D2「不做浏览器 / WebView」不变。
- **视图层隔离在 trait 边界后**：领域端点、快照 + 事件游标、无状态视图不得把 GPUI / GPUI Kit 的具体类型耦合进 L1。「内核定型，视图可换」（[architecture.md](../architecture.md) 效力边界）是本改判可执行的前提；即时模式 / 保留模式 / 声明式 DSL 之间切换是替换 L3 实现，不是改协议。
- 不因换框架重新评估形态、不重开「浏览器视图」议题（[architecture.md](../architecture.md) 第 8 节）。

## 仍未裁定（`OPEN`）

- `gpui-kit` 具体版本、feature 组合、是否启用可选 `gpui-fast`（实验性）、`gpui-pre` 精确 pin 与升级策略。
- 目标 Windows 版本与 edition（**产品目标**仍未裁定；本机已回读 Win11 专业工作站版 `10.0.28000`，属开发机事实，不是目标设备裁定）；本机 MSVC `14.44.35207` / SDK `10.0.26100.0` 目录已回读，**开发机上的全流程构建、开窗与关窗、窗口像素与前台焦点已有 `A` 级输出**（[验证证据包](../research/probes/2026-11-09-gpui-kit-spike/INDEX.md) 第 2/4 节、[RECORD.md](../research/probes/2026-11-09-gpui-kit-spike/RECORD.md) 第 3 组）；运行期 GPU LUID 已映射为 `Intel(R) Iris(R) Xe Graphics`（**开发机事实，不是目标设备裁定**），但**目标设备上的同负载表现、GPU 显存 / 字体资源释放、全部中文 IME 正式用例**仍 `UNKNOWN`；G1 整体与 go / no-go 由用户裁定。
- 原生视图与 L1 分进程还是同进程；ACP over loopback WS 是否保留或改更轻的本地 IPC（沿用 ADR 0003 第 4 项）。
- 是否保留 Ratatui 作为无 GUI 环境的应急入口（沿用 ADR 0003 第 5 项）。
- OS 级沙箱具体机制与默认档位（沿用 ADR 0003 第 1 项，用途由 ADR 0004 重新定位）。
- 内核数据契约与唯一写入入口（需单独 ADR）。
- [ADR 0004](0004-session-workspace-and-asset-governance.md) 第 8 节列出的会话资产治理各项。

## 文档影响范围

- **已同步**：[README](../../README.md)、[product.md](../product.md)、[architecture.md](../architecture.md)、[security.md](../security.md)、[ADR 0003](0003-native-gui-and-reference-only.md)、[ADR 0002](0002-host-and-protocol.md)。
- **G1 / G2 可执行验证清单**：[验证证据包 INDEX](../research/probes/2026-11-09-gpui-kit-spike/INDEX.md)（`RECORD.md` 第 1 / 第 2 / 第 3 组 + `templates/` + `artifacts/`；2026-11-09 部分执行，**G2 正式人工用例未执行**，仅有自动化探查）。
- **保留为改判前快照、不改其既有结论**（`evidence.md` / `upstream.md` / `ADR 0002` 开头已加交叉引用警示）：[evidence.md](../research/evidence.md)、[upstream.md](../research/upstream.md)、[agent-standards-closure.md](../research/agent-standards-closure.md)、[goose 实机证据包 INDEX](../research/probes/2026-11-08-goose/INDEX.md)、[ADR 0002](0002-host-and-protocol.md)。这些文档中的 `Slint` / `wgpu` / `femtovg` 字样记录的是**当时**的选型与 UNKNOWN 项，**不再作为当前选型依据**；阅读时以本 ADR 为准。

## 关联

[README](../../README.md) · [product.md](../product.md) · [architecture.md](../architecture.md) · [security.md](../security.md) · [evidence.md](../research/evidence.md) · [upstream.md](../research/upstream.md) · [ADR 0001](0001-scope-and-archive.md) · [ADR 0002](0002-host-and-protocol.md) · [ADR 0003](0003-native-gui-and-reference-only.md) · [ADR 0004](0004-session-workspace-and-asset-governance.md) · [G1 / G2 验证清单](../research/probes/2026-11-09-gpui-kit-spike/INDEX.md) · [Rust GUI 生态调研报告](../rust-gui-nsh-gpui-2026.html)
