# ADR 0012：目标平台转为物理机 Ubuntu 26.04，Windows 与 OS 沙箱后置（用户裁定 2026-11-25）

> **后续裁定**：平台 P1 / P2 已被 [ADR 0023 D9](0023-portable-portal-form.md) 更新；其余边界保留，以下为原决策。 见[文档地图](../README.md)。

**状态**：`USER` 裁定 2026-11-25。用户原文：

> 1.沙箱，windows，暂时后置吧。当前环境为物理机器安装的ubuntu 26 先考虑当前环境。

本 ADR 只记录**目标平台与优先级裁定**，不证明 Linux 适配已完成。现有代码与全部实机证据仍来自 Windows（[参考](0005-ui-framework-gpui-kit.md)、[ADR 0006](0006-agent-tools-and-permission.md)、[ADR 0007](0007-view-kernel-lifecycle.md)）；这些证据降级为**历史事实**，不再作为当前环境的验收前提。

---

## 1. 裁定

| # | 裁定（`USER`，2026-11-25） | 落地含义 |
|---|---|---|
| **P1** | **当前唯一目标环境 = 本机物理安装的 Ubuntu 26.04 LTS** | 构建、运行、验收、性能基线都以该机为准；不承诺 Windows / macOS 跨平台 |
| **P2** | **Windows 暂时后置** | 不再产出 Windows 专属产物（`.exe`、`.bat`、Job Object 等）作为当前交付；Windows 证据不当前提 |
| **P3** | **OS 级沙箱暂时后置** | 不撤销 [U9](../product.md) 的启用裁定，但机制选型、档位与实现退出当前批次；完成前仍不得宣称隔离已生效 |
| **P4** | 现有能力按 **Linux 原生实现**收敛 | 脚本执行、进程回收、路径、视图启动方式都要有 Linux 等价物；不得以「在 Windows 上验证过」代替 |
| **P5** | 历史文档与证据不追改 | Windows 相关条目保留原日期与结论，改为「历史 / 非当前环境」，避免抹掉已发生的事实 |

## 2. 已核实的环境事实（`FACT`，2026-11-25 本机回读）

| 项 | 读数 | 等级 |
|---|---|---|
| 发行版 | `Ubuntu 26.04.1 LTS (Resolute Raccoon)` | `A` |
| 内核 | `7.0.0-44-generic` x86_64 | `A` |
| 会话 | `XDG_SESSION_TYPE=wayland`，`XDG_CURRENT_DESKTOP=ubuntu:GNOME` | `A` |
| 显卡 | Intel Skylake-H GT2 + NVIDIA GM107M（GTX 950M）双显卡 | `A` |
| Vulkan | `libvulkan.so.1` 与 Intel / NVIDIA Vulkan ICD 均存在；`vulkaninfo` 未安装 | `A` |
| Rust | `rustc 1.100.0` / `cargo 1.100.0`，位于 `~/.cargo/bin`，未进当前 zsh `PATH` | `A` |
| GUI 构建依赖 | `gcc` / `g++` / `pkg-config` 已装；`clang`、`libfontconfig-dev`、`libwayland-dev`、`libxkbcommon-dev`、`libxkbcommon-x11-dev`、`libwebkit2gtk-4.1-dev`、`libssl-dev`、`libzstd-dev`、`libasound2-dev`、`libx11-xcb-dev` 全部缺失 | `A` |

GPUI Kit 0.9.0 官方声明支持 Linux x86_64，但**「官方支持」不等于本机可运行**；构建与开窗必须实测（见 [R1 调研记录](../research/open-items/R1-linux-gpui.md)）。

## 3. 对现有实现的影响

| 面 | 当前 Windows 实现 | Linux 所需 | 状态 |
|---|---|---|---|
| 数据目录 | `%LOCALAPPDATA%\apiarist`，回退 `~/.apiarist` | `APIARIST_DATA_DIR` 覆盖；默认建议 `$XDG_DATA_HOME/apiarist`（回退 `~/.local/share/apiarist`），避免把状态塞进 dotfile 根 | `OPEN`（实现前定） |
| 脚本工具 | `run_script` 固定启动 `powershell` | `/bin/sh -c` 或 `bash -lc`；命令描述与授权文案同步 | 待实现 |
| 视图 ↔ 内核 | `apiarist.exe` 兄弟进程 + Windows Job Object（`KILL_ON_JOB_CLOSE`） | 同目录 `apiarist` 二进制；进程组 + `prctl(PR_SET_PDEATHSIG)` + `kill(-pgid)` 兜底；优雅停机仍走 `kernel/shutdown` | 待实现（[R2](../research/open-items/R2-linux-runtime-port.md)） |
| GUI 启动失败提示 | Win32 `MessageBox` | stderr / 日志 + 视图内错误态；无控制台弹框 | 待实现 |
| 构建脚本 | `scripts/build.bat` / `build.sh`（`dist/` + `.exe`） | 以 `build.sh` 为唯一入口，产物 `dist/apiarist`、`dist/apiarist-view` | 待实现 |
| GUI 依赖 | MSVC / Windows SDK | 上表 9 个 `-dev` 包 + Vulkan 驱动 | 安装中 |
| 证据 | 全部 Windows 实机证据 | 需在 Ubuntu 26 重跑 V0 / GUI / 工具 / MCP / 复制 / 生命周期 | 待重跑 |

**不因平台转向而改变的**：原生 GUI 形态（[ADR 0003](0003-native-gui-and-reference-only.md)）、GPUI + GPUI Kit 选型（[ADR 0005](0005-ui-framework-gpui-kit.md)）、ACP 单通道与分进程 + loopback WS（[ADR 0007](0007-view-kernel-lifecycle.md)）、内核唯一权威与写面规则（[ADR 0004](0004-session-workspace-and-asset-governance.md) / [0006](0006-agent-tools-and-permission.md)）。

## 4. 后置项与回归条件

| 后置项 | 回归条件 |
|---|---|
| Windows 构建与运行 | 用户明确要求支持 Windows；届时以 `cfg(windows)` 分支恢复，不把 Linux 实现改成抽象跨平台层 |
| OS 级沙箱 | Ubuntu 上主流程稳定后，按 Linux 机制重新选型（候选：bubblewrap、Landlock、seccomp、cgroup v2、systemd 作用域）；仍以「爆炸半径」为目标，不继承 Windows AppContainer 结论 |
| GPUI 的 Windows 专属验证（G2-1 ~ G2-10 中的 IME / DPI 项） | 改为 **Linux / Wayland 对应项**（中文 IME、HiDPI、多显示器、长历史）；原用例保留为历史 |

## 5. 风险与 `UNKNOWN`

- **GPUI Kit 在 Ubuntu 26 + Wayland 的可运行性未验证**：依赖安装、链接、开窗、Vulkan 设备选择都需实测。
- **双显卡 / Optimus**：Wayland 下实际使用的 GPU 与 GL/Vulkan 后端未知，可能导致黑屏或软件回退。
- **中文 IME**：GPUI 在 Wayland 下对 fcitx5 / ibus 的支持程度未知；这是产品级 go / no-go 项。
- **X11 回退**：若 Wayland 原生失败，是否允许 XWayland 运行未定。
- **Linux 进程回收**：`PR_SET_PDEATHSIG` 只保证父进程死亡时收到信号，不保证小进程树全部回收；需补进程组与 cgroup 方案对比。
- **本机单点读数不可外推**：该机是开发机，不是目标设备档位样本。

## 6. 关联

[product.md](../product.md) · [README](../../README.md) · [ADR 0003](0003-native-gui-and-reference-only.md) · [ADR 0004](0004-session-workspace-and-asset-governance.md) · [ADR 0005](0005-ui-framework-gpui-kit.md) · [ADR 0007](0007-view-kernel-lifecycle.md) · [未收敛项调研计划](../research/open-items/PLAN.md)
