# R2：Linux 运行时移植调研

日期：2026-11-25 · 状态：已完成（shell / 进程回收 / 启动失败提示均已实现并实测） · 关联：[ADR 0012](../../decisions/0012-ubuntu-26-platform-pivot.md) · [PLAN](PLAN.md)

## 1. 问题

现有代码在 Windows 上验证通过，但含一批 Windows 专属路径。目标环境改为 Ubuntu 26.04 后，哪些代码会直接失败，哪些只是降级，各自的 Linux 等价物是什么。

本记录包含调研与实现记录（§7）；实现以用户裁定后的采纳项为准。

## 2. 现状盘点（`FACT`，2026-11-25 读码）

| 位置 | 现状 | Linux 后果 |
|---|---|---|
| `crates/apiarist-core/src/tools.rs:525` | `run_script` 固定 `Command::new("powershell")`，参数 `-NoProfile -NonInteractive -Command`，并包一层 UTF-8 输出编码 | **必然失败**：Ubuntu 默认无 `powershell` |
| `tools.rs:531-532` | `cfg(windows)` 下加 `CREATE_NO_WINDOW` | Linux 无此调用，无影响 |
| `crates/apiarist-core/src/client.rs:61` | 内核可执行文件名按 `cfg!(windows)` 选 `apiarist.exe` / `apiarist` | **已兼容** |
| `client.rs:71-125` | `job` 模块整段 `#[cfg(windows)]`，用 `CreateJobObjectW` / `AssignProcessToJobObject` / `KILL_ON_JOB_CLOSE` 绑定内核 | Linux 无等价物：**视图被强杀时内核会残留** |
| `client.rs:156-194` | 正常关窗：`kernel/shutdown` 优雅停机，1.5s 后 `child.kill()`；仅 Windows 关闭 Job | Linux 正常关窗可回收**直接子进程**，但孙进程（工具 / MCP server）不在保证内 |
| `client.rs:264-273` | `cfg(windows)` 下 `CREATE_NO_WINDOW` 启动内核 | Linux 无影响；子进程继承终端，`stdin/stdout/stderr` 已置 null |
| `crates/apiarist-view/src/main.rs:2136-2138` | `cfg(windows)` 的 `fatal()` 用 `MessageBoxW` 弹框 | Linux 无弹框；当前非 Windows 分支需确认（见 §3.3） |
| `crates/apiarist-view/Cargo.toml` | `windows-sys` 仅在 `cfg(windows)` 依赖 | Linux 不编译，**不影响构建** |
| `crates/apiarist-core/src/paths.rs` | `LOCALAPPDATA` → `HOME/.apiarist` → `.apiarist` 回退 | **可运行**；默认落在 `~/.apiarist` |
| `scripts/build.bat`、`scripts/shoot-view.py`（`PrintWindow`）、`scripts/drive-view.py` | Windows 构建 / 截图 / 驱动 | Linux 不可用；截图需换 Wayland 工具（如 `grim`）或 X11 工具 |
| 文档与 CLI 示例 | `D:\...`、`.exe`、PowerShell 文案 | 需同步改，但不影响运行 |

## 3. 实机验证（`FACT`，2026-11-25）

| 验证 | 结果 |
|---|---|
| `cargo check -p apiarist-cli` | 通过（`Finished` 1m37s） |
| `cargo build -p apiarist-cli` | 通过；`target/debug/apiarist` 可用 |
| `APIARIST_DATA_DIR=/tmp/... ./apiarist serve` | 正常启动，打印 `ws://127.0.0.1:<port>/ws` 与状态库路径；创建 `apiarist.db` + `logs/` |
| 模型端点 | `apiarist.toml` 中的 `http://localhost:8000/v1` 连接失败（环境不可达，非代码问题）；因此 `chat` / 工具链路未跑 |
| `apiarist-view` 启动 | 视图拉起 `apiarist serve` 子进程，生成 `endpoint.json` 与 `workspaces/` |
| 对视图发 `SIGTERM` | 修复前：**内核子进程继续存活**，需手工 `kill`；修复后由 `PR_SET_PDEATHSIG` 接管（见 §7） |

> `run_script` 未实测：需要模型触发工具调用，而当前端点不可达。按读码结论，Linux 上 `powershell` 必然失败。

## 4. 方案

### 3.1 脚本执行

- **候选 A：`/bin/sh -c <command>`**。最小、可移植、POSIX；但无 `pipefail`、数组、`[[ ]]`，对模型生成的复杂命令不友好。
- **候选 B：`bash -lc <command>`**。登录 shell 会加载用户 profile，行为更接近用户终端，但引入 profile 副作用与更慢启动。
- **建议**：默认 `bash -lc`，并在工具描述里写明「Linux / bash」；保留 `APIARIST_SHELL` 覆盖（实现时定）。授权文案与 `get_env` / `list_env` 的说明同步改。
- 需要一并处理的细节：退出码透传、stdout/stderr 合并或分流的现状、超时、输出截断、非 UTF-8 输出处理（Windows 版本用 UTF-8 包装，Linux 默认 UTF-8 但需容错）。

### 3.2 视图 ↔ 内核生命周期

| 候选 | 机制 | 优点 | 风险 |
|---|---|---|---|
| A | `pre_exec` 里 `prctl(PR_SET_PDEATHSIG, SIGKILL)` | 改动最小，直接子进程随父线程退出 | 只保证直接子进程；多线程父进程需在 fork 线程设置；孙进程不覆盖 |
| B | 子进程自成进程组（`setsid` / `setpgid`），父侧 `kill(-pgid)` | 可覆盖内核拉起的工具 / MCP 子孙 | 需避免误杀同组其他进程；父被 `SIGKILL` 时无机会执行 kill |
| C | `systemd-run --user --scope` 或 cgroup v2，父死亡后由 systemd 回收 scope | 覆盖整棵进程树，最接近 Job Object | 依赖 systemd 用户会话；环境差异需实测 |
| D | 内核侧 watchdog：检测父 PID 消失后自行退出 | 与父实现解耦，可覆盖异常退出 | 轮询延迟；父 PID 复用风险 |

- **建议**：A + B 组合作为 P0（直接子进程硬保证 + 子孙进程组清理），C 作为工具进程隔离阶段的候选（与后置的 OS 沙箱一起评估）。D 可作为兜底，但不得替代 A/B。
- **验收**：`kill -9` 视图进程后，`apiarist serve` 与它拉起的 `run_script` / MCP 子进程在 2s 内消失；正常关窗仍走 `kernel/shutdown`。

### 3.3 GUI 启动失败提示

- Linux 从终端启动时 `stderr` 可见；从桌面启动时不可见。
- **已实现**：`view::fatal` 统一先追加写 `logs/view-startup.log`（本地时间 + 完整错误），再按平台提示（Windows 弹框 / Linux stderr），写日志失败静默降级。错误态窗口未单独做：`fatal` 发生在 GPUI `app.run` 之前，需重构启动流程，留待 UI 阶段。
- 不引入 GTK / zenity 依赖。

### 3.4 路径与数据目录

- 当前 `~/.apiarist` 可用，但不符合 XDG 习惯。
- 建议：默认 `$XDG_DATA_HOME/apiarist`（回退 `~/.local/share/apiarist`），保留 `APIARIST_DATA_DIR`。迁移需考虑已有 `~/.apiarist` 数据的检测与提示，但当前 Linux 尚无正式用户数据，可后置。
- **判据**：不与 `~/.gitignore` 式的 dotfile 根混放；日志、状态库、工作区同根。

## 5. 待实测

1. ~~`cargo check -p apiarist-cli` / `cargo build -p apiarist-cli`~~ —— 已完成，见 §3。
2. ~~用可用的模型端点（本机 mock 或内网服务）跑 `serve` + `chat` + 工具循环，确认除 `run_script` 外的链路可用~~ —— 已完成：`localhost:8000`（`radiance`，qwen3_strata 档位）下基础对话、`list_dir`/`write_file` 工具循环、覆盖快照、`run_script`（bash）均通过，见 [联调记录](../probes/2026-11-25-endpoint-integration/README.md)。
3. ~~`PR_SET_PDEATHSIG` 与进程组清理的最小实验（父进程 `kill -9` 后检查子进程）~~ —— 已完成，见 §7。
4. ~~Wayland 下截图 / 驱动脚本替代方案~~ —— 已用 XDG portal 实现，见 [R1 probe](../probes/2026-11-25-r1-ime-pixel/README.md)。
5. ~~桌面启动失败无可见提示~~ —— 已完成：失败落 `logs/view-startup.log`，见 §7。

## 6. 结论（阶段性）

- **CLI / 内核已实测可移植**：`cargo build` 与 `serve` 均通过；唯一硬阻塞是 `run_script` 的 `powershell`（已改 `bash -lc`）。
- **视图进程回收缺口已闭合**：Linux 内核子进程以 `PR_SET_PDEATHSIG(SIGTERM)` + 独立进程组启动；`kill -9` 视图后内核在 2s 内退出并清理 `endpoint.json`，视图主动收尾时 `kill(-pid)` 覆盖内核拉起的子孙。
- **证据脚本已重做**：截图改走 XDG Desktop Portal（GNOME Shell D-Bus 接口拒绝直连）。

## 7. 实现记录（2026-11-25）

- `run_script` 改为按平台选择 shell：Linux `bash -lc <command>`，Windows 维持 PowerShell + UTF-8 包装；`APIARIST_SHELL` 可覆盖 Linux 可执行文件。工具描述与授权文案同步改为 shell 中立表述。
- 单测覆盖 Linux 参数形态（`-lc` + 原始命令）。
- `client.rs::ensure_kernel` 在 Linux 上通过 `pre_exec` 设置 `setpgid(0, 0)` 与 `prctl(PR_SET_PDEATHSIG, SIGTERM)`（`libc` 依赖仅 Linux 目标）；`KernelGuard::stop_with` 在内核 `wait` 后执行 `kill(-pid, SIGKILL)` 清理组内子孙。
- **实测**（`APIARIST_DATA_DIR=/tmp/r2-test/data`）：视图 pid 662031、内核 pid 662033（PGID=662033 自成组）；`kill -9` 视图后 2s 内核消失，`endpoint.json` 已由内核优雅停机清理。
- **模型端点联调**（`localhost:8000`，`radiance`）：基础对话、并行工具调用、覆盖写快照（`sha256 旧 → 新`）、`run_script`（`bash -lc`，授权面板正常）全部通过；状态库升级至 v4 且四张治理表就位。证据见 [联调记录](../probes/2026-11-25-endpoint-integration/README.md)。
- **流式中断 / 超时**：`session/cancel` 保留部分正文与 reasoning（`cancelled`）；上游 500 与 120s 停滞均以错误收尾且内核健康；无活跃轮 cancel 幂等。验证中发现的两处缺口已修复：缺 `[DONE]`/`finish_reason` 的断流改为明确报「可能被截断」，超时错误单独标注「上游超时（120s）」；仅剩「无空闲超时（只有 120s 总时限）」待后置。证据见 [验证记录](../probes/2026-11-25-stream-cancel-timeout/README.md)。
- 说明：PDEATHSIG 绑定创建线程，故 `ensure_kernel` 必须从常驻线程（视图 main）调用；手动 `apiarist serve` 不设进程组，不受影响。
- **启动失败提示**：`apiarist-view` 的 `fatal` 抽取 `log_startup_failure`，追加写 `data_dir/logs/view-startup.log`（本地时间）；Windows 仍弹 `MessageBoxW`，Linux 保留 stderr。实测（临时移走 `apiarist` 内核）：退出码 1，日志内容为
  `2026-11-25T16:58:26+08:00 apiarist-view 启动失败：无法启动或连接内核 —— 已尝试自动启动内核（apiarist）但失败: No such file or directory`；正常启动不产生该文件。
- **未做**：内核被强杀（SIGKILL）时仍在跑的 `run_script` 孙进程无强保证（正常 SIGTERM 走优雅停机）；XDG 数据目录迁移按 §3.4 后置；GPUI 错误态窗口与空闲超时按 §3.3 / 流式记录后置。
