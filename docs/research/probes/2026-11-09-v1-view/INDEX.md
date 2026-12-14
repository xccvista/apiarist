# apiarist 原生 GUI 视图实机证据包（2026-11-09）

状态：`FACT/A`（本机可回读）· 产物为截图与脚本 · 不构成 ADR 0005 的 G2 go 裁定

## 1. 本轮范围

用户裁定：「按照当前的，先落地内核，cli，以及gui，弄个简单版本，能跑通的」。

内核与 CLI 已于 V0 轮落地；本轮新增：

- **`crates/apiarist-view/`**：GPUI Kit 0.9.0 原生视图，独立进程。
- **`crates/apiarist-core/src/client.rs`**：共享 WS 客户端层——`Client`（请求/响应式，CLI 用）与 `EventClient`（事件驱动式，后台线程长连接，GUI 用），两种形态共用同一握手（首帧 `initialize` 携带 token）与同一套方法名。
- **`scripts/shoot-view.py`**：GUI 窗口截图取证（PrintWindow，自包含，无第三方依赖）。
- **`scripts/drive-view.py`**：GUI 交互驱动取证（点击会话 → 点输入框 → `KEYEVENTF_UNICODE` 打字 → 回车 → 截图）。

## 2. 证据清单

| # | 文件 | 内容 | 结论 |
|---|---|---|---|
| E1 | `artifacts/view-01-startup.png` | GUI 启动后连接失败状态 | 见 §3 事故二；**渲染本身完全正常**：布局、中文、输入框占位符、按钮、状态栏「会话 0 个 · 视图： GPUI Kit」均正确 |
| E2 | `artifacts/view-02-connected.png` | 内核恢复后再次启动 | 状态栏蓝色「**已连接内核**」；侧栏显示持久化会话「新会话 / radiance · 0 条 · active」 |
| E3 | `artifacts/view-03-chat.png` | 驱动脚本完成一次真实对话 | 用户气泡「请用一句话介绍你自己」；助手流式回复渲染；侧栏会话**自动改名**为「请用一句话介绍你自己 · radiance · 2 条」；状态栏「本轮结束（end_turn，174 字）」 |

## 3. 过程事故（如实登记，两条都是取证夹具层面）

**事故一：截图拍到遮挡窗口。** 首版脚本用屏幕 DC `BitBlt` 截窗口矩形，浏览器窗口盖在目标上就拍到浏览器（得到的 PNG 是 360 新标签页）。修复：改用 `PrintWindow(hwnd, hdc, PW_RENDERFULLCONTENT=2)` 直接渲染目标窗口自身表面，与 z 序无关。教训：**对被遮挡的 GPU 合成窗口，屏幕矩形 BitBlt 不可作为窗口取证手段**。

**事故二：内核进程活着但拒绝连接（os error 10061），CLI 与 GUI 同时失败。** 内核原以「后台任务 + 输出管道」方式启动，判定为**日志写满未读管道后阻塞 tokio 运行时线程，accept 循环饿死**（进程存活、端口无监听）。杀掉后改为输出重定向到日志文件重启，一切恢复。教训：**`apiarist serve` 的 stdout/stderr 不能接无人读取的管道**——托盘化 / 服务化之前必须把日志落文件（已登记为限制 L5）。

## 4. 观察到的事实

| # | 事实 | 依据 |
|---|---|---|
| F1 | GPUI Kit 0.9.0 在本仓库（Rust 2021 workspace）可直接编译，产物 `apiarist-view.exe` | `cargo build` exit 0，窗口类 `Zed::Window` |
| F2 | GUI 与内核走同一 loopback WS + 同一 token 握手；连接状态在标题栏可见（红/蓝两种状态都实际出现过） | E1 / E2 |
| F3 | 会话列表来自状态库实读（跨重启的持久化会话直接显示） | E2（内核重启后 GUI 首启即见旧会话） |
| F4 | GUI 打字 → 回车发送 → 内核 → 模型流式回复 → 气泡渲染 → end_turn 状态栏反馈，全链路一次通过 | E3 |
| F5 | 首条用户消息后**会话自动改名**（取消息前缀），GUI 与 CLI 显示一致 | E3 + CLI `session list` 显示同名、2 条消息 |
| F6 | GUI 与 CLI 共库一致：GUI 发的消息 CLI 立即可见（消息数 0→2） | CLI `session list` 输出 |
| F7 | `WM_CLOSE` 正常退出（exit code 0） | 截图脚本回读 |
| F8 | 复现已知限制 L1：`reasoning_content` 与正文合并在同一气泡中（E3 助手气泡上半段是模型的思考过程文字） | E3 目视 |

## 5. 限制与未闭环

| # | 限制 | 影响 | 去向 |
|---|---|---|---|
| L1 | `reasoning_content` 合并进正文（V0 轮已登记） | 截图可见思考文字与回答混排 | V1 拆字段 |
| L5 | `serve` 的 stdout/stderr 接无人读取的管道会**阻塞整个内核**（事故二） | 托盘/服务化场景致命 | V1：内核启动即把日志落到 `log_dir()`，stdout 仅作兜底 |
| — | ADR 0005 的 G2-1~G2-10 正式人工用例仍未执行；本轮自动化驱动**不是**用例结果 | 本轮不构成 G2 go 裁定 | 待用户组织人工用例 |
| — | 高 DPI / 多显示器 / 长历史滚动渲染 / 内存曲线未测 | UNKNOWN | 后续 |
| — | 会话切换仅第一个条目被自动化点击验证过；多点切换、新建会话按钮未逐一驱动 | UNKNOWN | 后续 |

## 6. 内核自动拉起（后续追加，2026-11-09 晚）

用户要求「启动 apiarist-view 以后自动启动 apiarist」。实现于 `apiarist-core::client::ensure_kernel()`：

- 启动时读 `endpoint.json` 并同步探测端口：活着 → 直接连；
- 没有活内核 → 定位 `apiarist.exe`（`APIARIST_KERNEL_EXE` 覆盖 → 与 `apiarist-view.exe` 同目录 → PATH）；
- **分离启动**：Windows `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`，stdout/stderr/stdin 全落 `null`（**规避 §3 事故二的管道阻塞**）；父进程退出不影响内核；
- 轮询端口与 `endpoint.json`，15s 超时；子进程秒退则报错并提示手动 `apiarist serve` 排查。

| # | 事实 | 状态 |
|---|---|---|
| F9 | 无内核（且 `endpoint.json` 为强杀残留）时启动 `apiarist-view`，内核被自动拉起、陈旧文件被新实例覆盖、GUI 显示「已连接内核」与会话列表 | ✅ `view-04-autostart.png` |
| F10 | 视图关闭（脚本退出、宿主 Job 收尾）后内核继续存活，CLI 可连、数据完整 | ✅ `view-05-autostart-survive.png` + CLI `session list` |

**F10 的关键坑（记入 §3 同级教训）**：仅 `CREATE_NEW_PROCESS_GROUP` 防不住 **Job 对象团灭**——子进程默认继承父进程的 Job，宿主（脚本/工具链）收尾关闭 Job 时整棵树被杀。第一版实测内核随视图一起死且 `endpoint.json` 未清理（=被杀而非优雅退出）。修复：`CREATE_BREAKAWAY_FROM_JOB`（Job 不允许脱离时 `PermissionDenied` → 降级为不脱离重试）。

## 7. 生命周期改判（2026-11-10；本节结论已取代 §6）

> **历史证据不改写**：§6 的「分离启动」与 F10「视图关闭后内核继续存活」是 2026-11-09 当时的正确结论，
> 但**已不代表当前行为**，不得再作为现状引用。

用户于 2026-11-10 明确改判：打开 `apiarist-view.exe` 时把 `apiarist.exe` 作为**无控制台子进程**启动，
关闭视图时**同时关闭**内核。实现上：

- 去掉 `CREATE_BREAKAWAY_FROM_JOB`，保留 `CREATE_NO_WINDOW`，保留 `Child` 句柄；
- 内核放进 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 的 Job Object —— 这正是 §6 曾经要「防」的
  机制，现在反过来用作**关窗即关内核**的硬保证；
- 新增 `kernel/shutdown` RPC 走优雅停机（顺带闭环 V0 证据包 `graceful-exit-ctrlc-probe.md` 的 U3b：
  Windows 无 SIGTERM 等价路径），`apiarist-view.exe` 自身改为 GUI 子系统。

决策见 [ADR 0007](../../../decisions/0007-view-kernel-lifecycle.md)，实机验证 **37/37 断言通过**
见 [RESULT.md](../2026-11-10-view-kernel-lifecycle/RESULT.md)。


## 8. 四项交互升级（2026-11-09 晚，用户反馈驱动）

用户反馈四条，全部落地并实测：

| # | 反馈 | 处理 | 证据 |
|---|---|---|---|
| 1 | 打开视图后输入文字要很久才能「发送」 | 根因：`session/new` 的预检含 **3s 在线校验**，阻塞了 GUI 自动建/选会话。改为**建会话零网络调用**（缓存清单秒回），在线校验移到后台完成后以 `session/checks` 通知推送 | GUI 打开即自动选中最近会话，输入立即可发 |
| 2 | 发送栏左侧应展示模型提供商/模型/思考强度/温度 | 底部配置栏：`模型 ▸ x`（点击循环端点清单内模型）、`思考 ▸ 默认/低/中/高`、`温度 ▸ 默认/0.3/0.7/1.0`，写入内核会话级参数覆盖（内存态，V1 入库）；请求体按需携带 `temperature` / `reasoning_effort` | view-07 / view-09 截图 |
| 3 | /new /compact 等应是内置命令 | 内核侧命令拦截（CLI/GUI 通用，命令本身不落库）：`/new /compact /clear /model /temperature /effort /help`。**/compact 真实现**：调当前模型总结历史 → 原子替换为一条摘要消息 | `/help` 落库 191 字、`/compact`「原 6 条 → 1 条摘要（212 字）」+ 摘要后续聊正常 |
| 4 | 思考内容与正式回答分离，思考可折叠 | schema v2：messages 加 `reasoning` 列（含迁移）；解析层修掉「reasoning_content 拼回 content」的遗留合并 + 新增 `<think>` 标签状态机（兼容 qwen3 类把思考放 content 的服务端）；GUI 折叠块点击展开 | 落库 content 与 reasoning 分列；GUI「▶ 思考过程（53 字，已折叠）」 |

**过程发现**：
- Git Bash 会把 `/xxx` 参数改写成本机路径（MSYS 路径转换），CLI 测命令必须 `MSYS_NO_PATHCONV=1`——不是内核 bug。
- 长历史把输入区推出窗口：flex 滚动容器缺 `min_h(0)` 约束（taffy 默认 min-size:auto 撑开父容器），消息区/会话列表补齐约束后恢复。
- 新增自动滚底（`ScrollHandle::track_scroll` + `scroll_to_bottom`）。
- 57:8080 服务后端中途宕了（`/models` 通、chat 502），思考分流改用 58:8000/radiance 验证。

| # | 事实 | 状态 |
|---|---|---|
| F11 | 建会话零网络调用，GUI 打开即处于「可发送」状态 | ✅ view-07 |
| F12 | 底部配置栏三枚循环芯片可用，参数写入会话覆盖并随 prompt 携带 | ✅ view-07/09 |
| F13 | 内置命令 7 条生效（CLI 与 GUI 同源），/compact 原子压缩 + 摘要续聊 | ✅ CLI 实测 |
| F14 | 思考/正文分列落库，GUI 折叠展示，状态栏显示「N 字 + 思考 M 字」 | ✅ view-09 |


## 7. 复现方式

```bash
cargo build
APIARIST_DATA_DIR=/tmp/apiarist-data ./target/debug/apiarist.exe serve > kernel.log 2>&1 &   # 日志必须落文件
APIARIST_DATA_DIR=/tmp/apiarist-data ./target/debug/apiarist.exe model add lan "内网" http://<base-url>/v1 --model <model> --default
python scripts/shoot-view.py --exe target/debug/apiarist-view.exe --out shot.png --env APIARIST_DATA_DIR=/tmp/apiarist-data --wait 7
python scripts/drive-view.py --exe target/debug/apiarist-view.exe --out chat.png --env APIARIST_DATA_DIR=/tmp/apiarist-data --session-click --text "你好" --reply-wait 18
```
