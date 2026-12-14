# 证据索引与验证方法

日期：2026-11-07（2026-11-08 修订） · 状态：一手事实 `FACT` + 验证方法 `DESIGN`。本文件是 apiarist 结论的来源清单，不是能力证明。标记体系见 [README](../../README.md)。

> **交叉引用（2026-11-09）**：本文中的 `Slint` / `wgpu` / `femtovg` 与相关待实测项是 [ADR 0005](../decisions/0005-ui-framework-gpui-kit.md) 改判前的快照，**不改其既有结论**，也不再作为当前视图选型依据；当前选型与实测门槛以 ADR 0005 为准。
>
> **本机读数复核（2026-11-09）**：第 7 节末条「63.77 GB / `rustc` 不在 PATH」是 2026-11-07/08 的历史快照，与 2026-11-09 实机读数**部分冲突**。两组读数并列保留、互不覆盖；差异原因为 `UNKNOWN`。原始输出见 [G1 / G2 验证证据包](probes/2026-11-09-gpui-kit-spike/INDEX.md) 的 `artifacts/P1-P8-environment-full-2026-11-09.log` 与 `artifacts/P1-P8-environment-2026-11-09.log`。

## 1. 证据纪律

| 等级 | 含义 |
|---|---|
| A | 官方文档或固定版本源码可回读 |
| B | 二手资料，**不作结论** |
| C | 本机用户观察，无采样，不可外推 |
| U | 未找到权威数据 |

`FACT` / `INFERENCE` / `UNKNOWN` 分开标注；代理推断不得写成用户裁定。**文档一致性检查、链接扫描与哈希复核只证明文档，不证明软件能力、性能或安全。**

## 2. ACP 官方（`FACT/A`）—— 继续有效

- `protocol/v1/overview`：JSON-RPC 2.0；Client「manage the environment, handle user interactions, and control access to resources」；Client 侧可选方法含 `fs/read_text_file`、`fs/write_text_file`、`terminal/*`；**所有路径必须是绝对路径**；扩展点为 `_meta`、`_` 前缀自定义方法与初始化能力声明。
- `protocol/v1/file-system`：Agent 调用前 MUST 检查 `clientCapabilities.fs`；会话决定路径范围的 root set；**「Client 自己执行这些操作并负责检查，Agent 的权限请求不能替代 Client 的检查」**；建议 time-of-use 校验，写「控制执行或批准的文件」前询问用户。
- `protocol/v1/security`：Agent 以进程被授予的权限运行，**ACP 本身不做沙箱**；「Permission requests are advisory」；所有 Agent 生成的字符串、URI、路径都不可信（含重放内容）；不应从 Agent 内容运行脚本、自动打开链接或抓取远端 URI；不应把凭据放进 `_meta`；HTTP/WS 中间层可读写每条消息，须记录认证方式。
- `protocol/v1/security`（补充）：`Clients MAY bound or throttle permission requests, elicitations, and output.`；OS sandboxing 明确 out of scope。

> 前两条是「L1 做逻辑 Client、视图不碰真实路径」的依据；第 3、4 条是 [ADR 0003](../decisions/0003-native-gui-and-reference-only.md) D5「启用 OS 级沙箱」与 [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md) 「平台侧强制、不依赖模型自觉」的直接依据：批准弹窗与协议都不是安全边界。

## 3. 视图形态证据（历史背景，**浏览器方案已否决**）

按 ADR 0003 D2/D3，形态裁定为原生 GUI、不做浏览器。以下前三条**不再具有选型效力**，仅保留为「为何不引入浏览器」的旁证，不得再被引用成架构依据：

- ~~VS Code 官方 `vscode-web`：纯浏览器版「offers a very limited execution environment」，官方解法是 "bring your own compute"。~~ 曾用于论证常驻内核可补浏览器能力，现该路径整体否决。
- ~~Chrome 官方（2025-06-09 / 2025-09-29）：LNA 提示将在 Chrome 142 推出，WebSocket 尚未受限，未来可能扩展到所有本地跨源请求。~~ 曾用于论证同源托管，现无静态页托管。
- ~~MDN：`FileSystemObserver` 为 Experimental + Non-standard；页面关闭后的文件监听必须放内核。~~ 原生 GUI 下由 L1 直接承担文件监听，无需浏览器 API。

**仍然有效**：

- docs.rs：`tray-icon` 支持 Windows / macOS / Linux+BSD（`muda` 菜单），纯原生托盘、**无 WebView 依赖**；`notify 8.2.1` 的 `recommended_watcher()` 自动选平台后端，但网络挂载盘可能不发事件、大目录可能丢事件、Linux inotify 有限制 → 须 debouncer + 全量校验兜底。

## 4. Windows 内存基准（`FACT/A`）—— 支持原生路线

Dawloom 工程基准（2026-10-19）：同一台 Win11 笔记本、同一个小应用、测量应用启动的**全部进程 private bytes**。

| 框架 | 空闲内存 | 采样 |
|---|---|---|
| Tauri 2.12.3 | 142 MB | 5 次中位数 |
| Electron 44.7.2 | 149 MB | 1 次 |
| Wails 2.16.0 | 205–209 MB | 2 次 |
| WPF（无浏览器引擎） | 74 MB | 未注明 |

作者结论：WebView 框架在 Windows 上省的是体积与分发，**不是常驻内存**。→ 与 ADR 0003 的原生 GUI 方向一致，但**不能**据此推断 Slint 的具体内存数字（原生自绘框架的公开、可复现、含口径的内存实测未找到，`U`）。中文博客给出的 25–80 MB 等口径为 `B` 级，彼此矛盾且无测量口径，不采信。

## 5. 性能归因（`FACT/A` + `INFERENCE`）

Alacritty 源码回读：快的主因是**问题域收窄到等宽字符网格 + 手写 OpenGL 短管线**（glutin/GLSL），而非「用了 GPU」，也不是 damage tracking；「不画无用帧」在帧调度层（`dirty` × `has_frame` + 重绘去重）；PTY 独立线程 + 有界持锁、空闲 `ControlFlow::Wait`。

→ 推论：GPU 不是低占用的充分条件；原生自绘路线同样需要按需订阅、虚拟列表与合并刷新，见 [architecture.md](../architecture.md) 第 7 节。

## 6. 默认档位、上下文预算与 Windows 隔离（2026-11-07 晚外部调研）

以下为设计输入，**不是本机实测，也不是产品裁定**；写入时按 `DESIGN` 使用。

| 来源 | 等级 | 可回读结论 |
|---|---|---|
| Codex 官方《Agent approvals and security》（`https://learn.chatgpt.com/docs/agent-approvals-security`） | `FACT/A` | `sandbox_mode` 与 `approval_policy` 是两根**正交**轴；`workspace-write` + `on-request` 是「用强制边界换免打扰自主度」的参考组合 |
| Claude Code 官方《Configure permissions》与 sandboxing 文档 | `FACT/A` | permissions 与 OS sandboxing 是**互补**机制，不是替代关系 |
| Anthropic《Effective context engineering for AI agents》 | `FACT/A` | attention budget 有限；目标是 `smallest set of high-signal tokens`；手段含 JIT 检索、compaction、tool result clearing、sub-agent 摘要、minimal viable set of tools |
| Chroma《Context Rot》 | `B`（研究结论，不作定量承诺） | 18 个模型随输入长度增加普遍退化；focused ~300 tokens 显著优于 full ~113k；**单个 distractor 即伤性能**；thinking mode 与 `temperature=0` 不能消除 |
| Microsoft Learn：AppContainer / Win32 app isolation / Windows 11 安全手册 | `FACT/A` | AppContainer 默认隔离文件、设备、注册表、网络、凭据与其他进程；无 network capability 即不能出网。Win32 app isolation 的 preview / 24H2 26100+ / MSIX 约束**只适用于打包应用方案**；直接以 Win32 API 创建 AppContainer 是稳定能力，不需要 MSIX |

> 由最后一条纠正 [security.md](../security.md) 第 8 节先前的混写：两条 Windows 隔离路径必须分开声明。
>
> 由前四条形成「三轴 + 新增 D 轴」的默认档位设计基线：授权 / OS 隔离 / 上下文预算 / **会话资产与可见性**，见 [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md) 第 1 节。默认落「工作区档」，不提供 `--yolo` 等价档，扩权须新建会话。**具体机制、档位阈值与配额仍是 `OPEN`。**

## 7. 本机与用户观察（`C`，不作结论）

- 用户报告上游桌面启动约 250 MB、某次多 agent 任务约 40 GB：均无进程树、峰值采样、运行时长与负载记录，不得归因单一组件，也不得与第 4 节基准数字相减。
- 用户报告曾实际安装上游 goose，在**连接本地模型服务**第一步即无法连通使用；并评价上游「bug 一大堆、与期望的工作台差异明显」。无版本、日志与复现步骤，仅作「不整棵复用上游」的依据之一，不得外推为缺陷率或 bug 结论。详见 [upstream.md](upstream.md)。
- 用户关于「会话资产膨胀（测试代码、探查文件用完不删）、并行 agent 读写冲突、误删源码且事后才察觉」的观察：来自多款 agent 的长期使用体验，无采样、无版本与复现步骤。用于确定**问题优先级**（U12 / ADR 0004），**不得**外推为某产品或某模型的缺陷率，也不得写成定量结论。
- 「OS 权限导致系统爆的情况较少」同为 `C` 级**优先级判断**，不是风险评估结论；不得据此写成「OS 沙箱无必要」，也不撤销 U9。
- 当前开发机为 Win11（10.0.28000）、63.77 GB、双 GPU，`rustc/cargo/rustup` 不在 PATH：**不是 8–16 GB 目标设备**，本机读数只能作功能验证，不可外推低占用结论。（**2026-11-07/08 历史读数；下方 2026-11-09 实机复核与其中两项不符，两处并列保留**）
- 2026-11-09 实机复核（`FACT/A`，原始输出见 [G1 / G2 验证证据包](probes/2026-11-09-gpui-kit-spike/INDEX.md)）：`Win32_OperatingSystem` 为 `Microsoft Windows 11 专业工作站版 / 10.0.28000 / BuildNumber 28000 / 64 位`，与上方一致；`Win32_PhysicalMemory` 为 2 × `8589934592` 字节（Samsung 4800），`TotalVisibleMemorySize` = `15942100` KB ≈ 15.2 GiB，**与「63.77 GB」不符**；`rustc 1.99.0` / `cargo 1.99.0` / `rustup` 位于 `C:\Users\dev\.cargo\bin` 且在 PATH，`1.99.0-x86_64-pc-windows-msvc` 为 active/default，**与「不在 PATH」不符**。`Win32_VideoController` 列出 3 个 adapter（GameViewer 虚拟显示、NVIDIA GeForce RTX 3050 Ti Laptop GPU、Intel Iris Xe Graphics）；MSVC 工具集 `14.44.35207`；Windows SDK `10.0.26100.0`；PowerShell `5.1.28000.3231`；本机 shell 无 `LIB` / `INCLUDE` / `VCINSTALLDIR`，`cl.exe` 与 `vswhere` 不在 PATH，但 `rustc` 直接编译并链接 hello world 成功。
  - **差异原因 `UNKNOWN`**：可能是环境变更、采样口径不同或旧读数有误；未回读到旧采样的原始命令与输出前不下结论，两组读数不互相覆盖、也不互相印证。
  - 「63.77 GB → 不是 8–16 GB 目标设备」这一**依据现已不可靠**（实测 16 GB 物理内存落在 U5 区间上沿），但「本机读数只作功能验证、不可外推低占用结论」**继续有效**：G1 / G2 是单点功能验证，无跨设备固定负载对照，该约束与机器内存大小无关。
- 2026-11-09 交互桌面探查（`FACT/A`，原始输出见 [G1 / G2 验证证据包](probes/2026-11-09-gpui-kit-spike/INDEX.md) 第 4 / 9 节与 [RECORD.md](probes/2026-11-09-gpui-kit-spike/RECORD.md) 第 3 组）：用 Python 标准库 `ctypes` 调 Win32 / GDI 截取 3 个目标窗口的内缩矩形 PNG，用 DXGI COM vtable 把运行期 GPU LUID `0x00000000_0x000122b2` 映射为 `Intel(R) Iris(R) Xe Graphics`，并取得按钮点击 `Clicked!` stdout、ASCII / 中文 IME 自动化探查与 3 轮强制终止残留输出。**这些是开发机功能探查与 `C` 级截图判读，不是目标设备同负载实测，也不是 G2 的 10 个正式人工用例**；go / no-go 仍由用户裁定。

## 8. 低占用验证方法（`DESIGN`）

固定 OS（目标 Windows）、物理内存、进程归属、私有提交/工作集/共享内存/GPU，以及负载维度（任务数、并发、历史字节、消息大小、输出速率、运行时长、采样周期、进程归属）。

记录内存曲线、结束回落、取消后残留；先做零模型 / 模拟 worker 对照，再跑真实远端模型任务；零模型与同负载对照比较成功率、返工、缺陷逃逸、人工介入、成本与延迟。**总峰值不得由各组件低值相加得出**；不设数字验收门槛，由用户按同负载实测曲线裁定。

## 9. UNKNOWN 汇总

| 主题 | 未核实内容 |
|---|---|
| 沙箱 | OS 级沙箱机制与档位、目标 Windows 版本 / 24H2 26100+、Job / AppContainer / LPAC 的 `windows-rs` 封装与 ACL 成本、真实隔离效果与性能开销 |
| 会话资产 | 会话目录位置与命名、`scratch` / `artifact` 表示、配额与保留期 / 容量阈值、引用信号集合与权重、L1/L2/L3 降级条件、片段级成果提取、跨会话共享提升规则、资产清单展示粒度 |
| 写入仲裁 | lease 锁 / 乐观写集选型、锁粒度、lease 时长、饥饿与死锁处理、破坏性操作确认粒度与回滚实现 |
| 检索 | 白名单初始集合、条数 / 字节 / token 阈值、会话检索预算 |
| 视图 | Slint 1.18.1 中文 IME、wgpu 多 GPU adapter、长历史与超大 diff 下的内存与帧表现 |
| 协议 | 逻辑 Client 的 `clientCapabilities` 范围、`agent-client-protocol-http` 自定义方法上限、本机客户端认证模型 |
| 性能 | 目标 8–16 GB 设备内存曲线；原生自绘框架含口径的公开实测 |
| 环境 | Windows 上 MSVC / Windows SDK / Rust toolchain 的实际构建链（2026-11-09 已回读版本号，`cargo build --locked` 与路径 B 独立工程均退出码 0，`Get-Process` / GPU Engine 计数器实测可读，见 [G1 / G2 验证证据包](probes/2026-11-09-gpui-kit-spike/INDEX.md)）；63.77 GB 与 15.2 GiB 两组内存读数差异的原因；运行期 GPU LUID `0x00000000_0x000122b2` **已由 DXGI 映射为 `Intel(R) Iris(R) Xe Graphics`**（`G1-5-luid-adapter-map-2026-11-09.log`），但 `Win32_VideoController`（3 个）与 DXGI（4 个）adapter 清单口径差异的原因、GPU 显存 / 字体资源释放、目标设备实际选中的型号仍 `UNKNOWN` |
| 许可 | 上游商标细则、对外分发时的署名强度、复制第三方资产的附带义务 |

## 10. 关联

[architecture.md](../architecture.md) · [security.md](../security.md) · [upstream.md](upstream.md) · [ADR 0002](../decisions/0002-host-and-protocol.md) · [ADR 0003](../decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md)

## 11. MCP 接入证据（2026-11-10 追加）

- **一手来源 S63–S73**（MCP `2026-07-28` 官方规范各章、crates.io `rmcp 3.9.0` 元数据、官方 SDK README、本机 `rustc 1.99.0`）逐条索引见 [MCP 接入研究](mcp-integration.md) 第 8 节。
- **实机证据**：[P1 端到端验证](probes/2026-11-10-mcp/RESULT.md)，**28/28 断言通过**。覆盖 dual-era（modern `2026-07-28` / legacy `2025-11-25` 两端实跑）、白名单 / `$ref` 与组合关键字排除 / 同名硬排除、授权三态与「只按单工具记忆」、`isError` / `structuredContent` / 超时收尾、工具定义变化撤授权、`enable` 与 `/mcp`、停机后 4 个子进程残留 0、无 MCP 配置时请求体仍为 6 个内建工具。复用 [档位回归 25/25](probes/2026-11-10-strata-function-calling/VERIFY.md)。
- **编译与单测**：`cargo check -p apiarist-core`、`cargo build -p apiarist-cli`、`cargo check --workspace`（含 `apiarist-view` / GPUI Kit 依赖树）均零警告通过；`cargo test -p apiarist-core` **7/7**（含新增 3 条 `mcp::schema` 用例）。
- **边界（不得误读）**：以上验证的是**协议与内核行为，不是隔离强度**。MCP server 是独立进程，获批后可绕过 `gate_fs` / 会话工作目录门控；[ADR 0006](../decisions/0006-agent-tools-and-permission.md) 纪律偏离条款与 [security.md](../security.md) §8「Job Object 非安全边界」原样适用。真实第三方 MCP server、真实模型 function calling、Windows 中文路径 UTF-8 stdio、Job Object 继承行为仍 `UNKNOWN`。

关联：[ADR 0010](../decisions/0010-mcp-client-integration.md) · [MCP 接入研究](mcp-integration.md) · [收敛闭合 F4](agent-standards-closure.md)

## 12. 知识真值裁决 W1 预检结论（2026-12-09 追加，`FACT/A`）

来源：[17 号文](../design/tech/17-knowledge-verdict-w1-impl-plan.md) §0.1（2026-12-06 逐文件回读，代码锚点可回读；16 号文 §15 的 `S` 级即本文件的 `A` 级——「固定版本源码可回读」）。U-8 据此关闭，裁定收拢见 [ADR 0021](../decisions/0021-knowledge-verdict-w1.md)。

- **U-4**：`knowledge/card/decide`、`knowledge/snapshot/lock` 均直写 + 事后审计，无 `permission::ask`；knowledge 域仅 `save_source` 用写意图（仲裁并发编辑）。W1 裁决沿用同级处理：不走审批、不用写意图。锚点：`endpoint/dispatch/knowledge_card.rs`、`endpoint/dispatch/knowledge_catalog.rs`、`knowledge/sources.rs`。
- **U-6**：`assets.content_hash` 唯一 INSERT 源头 `create_asset`（恒 `hash_file` 后传 `Some`）、唯一 UPDATE `update_asset_content` 强制传 hash；「artifact 态资产必然有 hash」在生产路径层面成立。但列可空 → 「hash 为空即拒」防御保留，不得当不变量删。锚点：`state/assets_lifecycle.rs`、`assets/register.rs`。
- **U-7**：`kn_cards` 全仓唯一 DELETE 路径 = `purge_project_rows`（项目删除级联）；无单卡删除 RPC；快照 revoke 是 UPDATE 不删行。联动点：purge 须为 `kn_verdicts` / `kn_provenance` 两张新表补显式 DELETE（T2 步骤）。锚点：`state/row_mappers_schema.rs`。
