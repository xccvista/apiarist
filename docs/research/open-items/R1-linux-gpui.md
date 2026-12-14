# R1：Ubuntu 26 + GPUI Kit 可运行性调研

日期：2026-11-25 · 状态：已完成（窗口像素与中文 IME 均已取证） · 关联：[PLAN](PLAN.md) · [ADR 0012](../../decisions/0012-ubuntu-26-platform-pivot.md) · [ADR 0005](../../decisions/0005-ui-framework-gpui-kit.md)

## 1. 问题

GPUI Kit 0.9.0（[ADR 0005](../../decisions/0005-ui-framework-gpui-kit.md) 选型）能否在**本机 Ubuntu 26.04 + Wayland + Intel/NVIDIA 双显卡**上构建、开窗并输入中文。任一项失败，都会触发视图框架的回退评估。

## 2. 环境事实（`FACT`，2026-11-25 回读）

| 项 | 读数 | 等级 |
|---|---|---|
| 发行版 | `Ubuntu 26.04.1 LTS (Resolute Raccoon)` | `A` |
| 内核 | `7.0.0-44-generic` x86_64 | `A` |
| 会话 | `XDG_SESSION_TYPE=wayland`，`XDG_CURRENT_DESKTOP=ubuntu:GNOME` | `A` |
| 显卡 | Intel Skylake-H GT2 + NVIDIA GM107M（GTX 950M） | `A` |
| Vulkan | 加载器 1.4.341；3 个设备：Intel HD 530（集显）、NVIDIA GTX 950M（独显，驱动 580.178.04）、llvmpipe（软件回退） | `A` |
| Rust | `rustc 1.100.0` / `cargo 1.100.0`（`~/.cargo/bin`） | `A` |
| GUI 依赖 | 初始回读：`gcc` / `g++` / `pkg-config` 已装，`clang` 与 9 个 `-dev` 包缺失；**同日已全部安装** | `A` |
| crates.io 直连 | TLS 失败（`unexpected eof`）；`static.crates.io` 不可达 | `A` |
| 可用镜像 | `rsproxy.cn` 200；`mirrors.ustc.edu.cn` 200；`github.com` 200 | `A` |

### 2.1 内核 / CLI 已可编译（`FACT`）

```
cargo check -p apiarist-cli   # 通过 rsproxy 稀疏索引
Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 37s
```

- 说明：`apiarist-core` + `apiarist-cli`（含 `rusqlite` bundled、`rmcp`、`keyring`）在 Ubuntu 26 上**编译通过**，不需要 Windows 工具链。
- 复现命令：

```bash
~/.cargo/bin/cargo check -p apiarist-cli \
  --config 'source.crates-io.replace-with="rsproxy-sparse"' \
  --config 'source.rsproxy-sparse.registry="sparse+https://rsproxy.cn/index/"'
```

- **注意**：这是编译事实，不是运行事实；`run_script` 的 `powershell` 仍会在运行时失败（[R2](R2-linux-runtime-port.md)）。

### 2.3 视图 crate 编译通过（`FACT`）

```
cargo check -p apiarist-view   # 同一镜像参数
Finished `dev` profile [unoptimized + debuginfo] target(s) in 2m 56s
```

- GPUI 依赖树在 Linux 上展开为 `gpui-pre-linux` + `gpui-pre-wgpu`（ash / naga / wayland-protocols / xkbcommon / accesskit_unix / zed-xim 等），**编译无错误**。
- 说明：GPUI Kit 0.9.0 的 Linux 分支是真实存在且可编译的，不是仅在 Windows 可用。

### 2.4 Vulkan 设备（`FACT`，`vulkaninfo --summary`）

| 设备 | 类型 | 驱动 | 说明 |
|---|---|---|---|
| Intel HD Graphics 530 (SKL GT2) | 集显 | Intel open-source Mesa 26.0.8 | `GPU0` |
| NVIDIA GeForce GTX 950M | 独显 | NVIDIA 580.178.04 | `GPU1`；Optimus 环境 |
| llvmpipe (LLVM 21.1.8) | 软件 | Mesa 26.0.8 | 兜底，不作为性能基线 |

- 加载器报告两条 warning（ICD 未导出 display plane / display properties），不影响常规 surface 创建。
- **仍需实测**：GPUI 实际选中的设备、是否走 Wayland surface、双显卡切换是否触发额外开销。

## 3. 待完成验证

| # | 验证 | 方法 | 状态 |
|---|---|---|---|
| G-L1 | 安装 GUI 构建依赖 | `apt-get install clang libfontconfig-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libwebkit2gtk-4.1-dev libssl-dev libzstd-dev libasound2-dev libx11-xcb-dev` | **已完成**（约 263 MB） |
| G-L2 | `cargo check -p apiarist-view` | 同上镜像参数 | **已完成**：`Finished` 2m56s，无编译错误 |
| G-L3 | `cargo build -p apiarist-view` | 同上 | **已完成**：`Finished` 3m56s；产物 `target/debug/apiarist-view`（859 MB，debug） |
| G-L4 | 开窗 | `apiarist serve` + `apiarist-view`，记录日志与进程树 | **已完成**：视图存活 18s 无崩溃、无 stderr；自动拉起 `apiarist serve` 并生成 `endpoint.json` / `workspaces/`。窗口像素断言 P-1～P-4 全通过（bbox 1156×728、7304 色、3 s 稳定），证据见 [probe](../probes/2026-11-25-r1-ime-pixel/README.md) |
| G-L5 | Vulkan 设备 | 安装 `vulkan-tools`，记录实际设备；必要时对比软件回退 | **已完成**：3 设备，见 §2.4 |
| G-L6 | 中文 IME | fcitx5 / ibus 下输入「你好」，记录候选与上屏 | **已完成**：IBus + libpinyin，`nihao` 出现预编辑与候选窗，选词后上屏「你好」并作为 `user` 消息落库；ASCII `hello` 对照通过。证据见 [probe](../probes/2026-11-25-r1-ime-pixel/README.md) |

## 4. 风险

| 风险 | 影响 | 缓解 |
|---|---|---|
| Wayland 原生窗口 / 输入法协议不完整 | 无法输入中文或窗口异常 | 先测 fcitx5；必要时评估 XWayland |
| Intel / NVIDIA 双显卡选择错误 | 黑屏、软件渲染或崩溃 | `vulkaninfo` 确认设备；必要时用环境变量指定后端 |
| `libwebkit2gtk-4.1-dev` 体积大、依赖多 | 安装慢 / 冲突 | 已在装；若失败，先确认 GPUI Kit 是否真的需要该依赖 |
| 无 `vulkaninfo` | 无法确认设备 | 安装 `vulkan-tools` |
| 镜像不可用 | 依赖拉取失败 | 已确认 `rsproxy.cn` 可用；不把镜像写进仓库配置，避免污染他人环境 |

## 5. 验证计划：窗口像素与中文 IME（G-L4 / G-L6）

> 目标：把「视图能启动」升级为「确实绘制出窗口」与「中文能上屏并落库」两项可回读证据。本计划只做验证，不改产品代码；失败再按 §5.6 决定是否触发 ADR 0005 回退评估。

### 5.1 判定断言（先定阈值，避免事后解释）

| # | 断言 | 通过阈值 | 证据 |
|---|---|---|---|
| P-1 | 窗口出现在截图里 | 变化区域 bbox 宽 ≥ 1000 px、高 ≥ 640 px，且 ≤ 1300×860 px（缩放 1.0 下） | `crop-window.png` + `analysis.json` |
| P-2 | 窗口不是空白/纯色 | bbox 内不同颜色数 ≥ 200；变化像素占 bbox ≥ 30% | `analysis.json` |
| P-3 | 窗口位置合理 | bbox 中心与屏幕中心水平偏差 ≤ 5% 屏宽 | `analysis.json` |
| P-4 | 画面稳定 | 3 s 后二次截图，bbox 边界变化 ≤ 4 px | 两张截图 diff |
| I-1 | 有预编辑/候选 | 输入 `nihao` 后截图可见预编辑串或候选窗 | `10-preedit.png` |
| I-2 | 中文上屏 | 选词后输入框显示「你好」 | `11-committed.png` |
| I-3 | 中文落库 | `messages` 最新一条内容含「你好」 | `db-query.txt` |
| I-4 | ASCII 对照 | 输入 `hello` 直接上屏、无候选依赖 | `13-ascii.png` |

### 5.2 环境前置（`FACT`，2026-11-25 回读）

| 项 | 读数 / 命令 | 结论 |
|---|---|---|
| 会话 | `XDG_SESSION_TYPE=wayland`，`WAYLAND_DISPLAY=wayland-0`，`DISPLAY=:0` | GPUI 优先选 Wayland；XWayland 可作为回退 |
| 输入法 | `ibus engine` → `libpinyin`；`gsettings get org.gnome.desktop.input-sources sources` → `[('xkb','cn'), ('ibus','libpinyin')]` | 中文引擎已就绪，无需安装 fcitx5 |
| Wayland IME 路径 | `gpui-pre-linux` 的 `wayland/window.rs` 实现 `ImeInput`（text-input 协议）；X11 路径走 XIM | 验证重点是 `zwp_text_input_v3` 是否被启用 |
| 截图 | **Shell 直连 `org.gnome.Shell.Screenshot.Screenshot` 返回 `AccessDenied`**；`org.freedesktop.portal.Desktop` 的 `Screenshot`（`interactive=false`）可用，结果落 `~/图片/Screenshot[-N].png`；`grim` / `gnome-screenshot` / ImageMagick 均未安装 | 用 portal 截图（脚本 `probes/2026-11-25-r1-ime-pixel/shot.py`） |
| 像素分析 | `python3` 3.x + Pillow 12.1.1 可用 | 用 PIL 做 diff / bbox / 颜色统计 |
| 显示器 | `org.gnome.Mutter.DisplayConfig.GetCurrentState`：eDP-1 1920×1080，scale 1.0，单屏 | 期望窗口 1180×760（[main.rs:2188](/crates/apiarist-view/src/main.rs#L2188)），居中 |
| 数据库 | `sqlite3` CLI 未安装，但 `python3 -c 'import sqlite3'` 可用 | 用标准库查询 `apiarist.db` |

### 5.3 步骤 A：窗口像素（可自动执行）

```bash
# A0 清理残留（R2 已知 Linux 生命周期缺口，先手工清）
pkill -f 'target/debug/apiarist-view' || true
pkill -f 'target/debug/apiarist serve' || true

# A1 基线截图（无窗口桌面；portal 截图，Shell D-Bus 已实测 AccessDenied）
mkdir -p /tmp/r1-pixel
python3 docs/research/probes/2026-11-25-r1-ime-pixel/shot.py /tmp/r1-pixel/00-desktop.png
ls -l /tmp/r1-pixel/00-desktop.png

# A2 启动视图（隔离数据目录；stderr 全量留存）
APIARIST_DATA_DIR=/tmp/r1-pixel/data ./target/debug/apiarist-view \
  >/tmp/r1-pixel/view.stdout.log 2>/tmp/r1-pixel/view.stderr.log &
sleep 8
pgrep -af 'apiarist-view|apiarist serve'

# A3 窗口截图
python3 docs/research/probes/2026-11-25-r1-ime-pixel/shot.py /tmp/r1-pixel/01-window.png

# A4 3 秒后二次截图（稳定性）
sleep 3
python3 docs/research/probes/2026-11-25-r1-ime-pixel/shot.py /tmp/r1-pixel/02-window-again.png
```

像素分析（PIL；输出 `analysis.json` 与窗口裁剪图）：

```bash
python3 docs/research/probes/2026-11-25-r1-ime-pixel/analyze.py
```

`analyze.py` 忽略顶部 48 px（时钟/输入法指示器），对 1/4 降采样掩码取**最大连通变化区域**作为窗口，避免顶栏/通知把 bbox 拉满全屏；随后按原坐标算尺寸、颜色数、变化占比与中心偏差，并用 `02` 复算 bbox 做稳定性判定（边界差 ≤ 4 px 记 P-4 通过）。

同时留存：`ps --forest -o pid,ppid,comm,args -g $(pgrep -f apiarist-view | head -1)`（进程树）、`vulkaninfo --summary`（设备）、`view.stderr.log`。

### 5.4 步骤 B：中文 IME（人工输入 + 自动取证）

Wayland 下无法可靠注入按键（无 ydotool / wtype），输入与选词必须由用户在场完成；其余步骤由 agent 执行。

| # | 操作 | 采集 | 判定 |
|---|---|---|---|
| B0 | `ibus engine` 确认 `libpinyin`；不是则 `ibus engine libpinyin`（或 `Super+Space` 切到「拼音」） | 命令输出 | 引擎为 libpinyin |
| B1 | 按 A2 启动视图；用户点击输入框使其获得焦点 | `03-focused.png` | 光标在输入框内 |
| B2 | 用户输入 `nihao`（**不按空格**） | `10-preedit.png` | 出现下划线预编辑或候选窗（I-1） |
| B3 | 用户按空格 / 数字 1 选词 | `11-committed.png` | 输入框显示「你好」（I-2） |
| B4 | 用户按 Enter 或点击发送 | `12-sent.png` + DB 查询 | 最新消息含「你好」（I-3） |
| B5 | 用户输入 `hello` 并发送 | `13-ascii.png` + DB 查询 | 直接上屏，无候选（I-4） |

B4 落库查询（不依赖 sqlite3 CLI）：

```bash
APIARIST_DATA_DIR=/tmp/r1-pixel/data python3 - <<'PY' | tee /tmp/r1-pixel/db-query.txt
import os, sqlite3
db = os.path.join(os.environ['APIARIST_DATA_DIR'], 'apiarist.db')
con = sqlite3.connect(db)
for row in con.execute("SELECT id, role, substr(content,1,80) FROM messages ORDER BY id DESC LIMIT 5"):
    print(row)
PY
```

补充证据（可选，失败时必取）：以 `WAYLAND_DEBUG=1` 重启视图，过滤 `zwp_text_input_v3` 的 `enable` / `commit_string` 事件；有 `commit_string` 即证明走 Wayland text-input，而非 XWayland/XIM。

**执行结果（2026-11-25）**：I-1～I-4 全部通过。IBus + libpinyin 下 `nihao` 同时出现输入框内预编辑与候选窗（首项「你好」）；空格选词后候选窗关闭、输入框为「你好」；回车发送后 `messages` 新增 `user` 消息「你好」；切到 `xkb:us::eng` 后 `hello` 直接上屏并落库。首条发送时出现模型端点 `localhost:8000` 连接失败，与 IME 无关。证据：[probe](../probes/2026-11-25-r1-ime-pixel/README.md)。

### 5.5 证据落盘

`docs/research/probes/2026-11-25-r1-ime-pixel/`：

- `README.md`：断言表（§5.1）+ 实际读数 + 失败项首错原文；
- `crop-window.png`、`03-launched.png`、`10-preedit.png`、`11-committed.png`、`12-sent.png`、`13-ascii.png`；
- `analysis.json`、`db-query.txt`、`view.stderr.log`（截断到关键段）；
- 全屏原图含桌面隐私，只留在 `/tmp/r1-pixel/`，**不进仓库**；仓库只放窗口裁剪图。

### 5.6 失败路径与回退

| 现象 | 先查 | 处置 |
|---|---|---|
| Shell `Screenshot` 报 `AccessDenied`（已实测） | portal 是否可用 | 已改用 `xdg-desktop-portal` 的 `Screenshot`（`shot.py`，非交互）；若 portal 也失败，再人工截图并记录 |
| 截图无变化 / bbox 为空 | `WAYLAND_DISPLAY`、视图日志、`pgrep` | 确认进程存活；换 `env -u WAYLAND_DISPLAY DISPLAY=:0` 走 X11 后端重试（此时 IME 为 XIM 路径） |
| 窗口出现但纯色 / 花屏 | `vulkaninfo --summary`、视图日志中的 GPU 选择 | 依次试 `WGPU_BACKEND=vulkan`、指定独显/集显、软件回退；记录设备与画面 |
| 无预编辑也无候选 | `WAYLAND_DEBUG=1` 是否出现 `zwp_text_input_v3` | 未出现 = GPUI Linux IME 缺口；若 ASCII 正常而中文不可用，按 ADR 0005 回退通道评估 Iced / Slint |
| 候选窗不显示但能上屏 | 截图 + `commit_string` | 记为「功能可用、视觉降级」，不判框架失败 |
| 中文上屏但未落库 | `db-query.txt`、`view.stderr.log` | 属消息链路问题，转 R9/CLI 排查，不归 IME |

### 5.7 分工与顺序

1. Agent：§5.2 前置复核 → §5.3 A0–A4（含分析）→ 生成 `README.md` 骨架。
2. 用户：§5.4 B1–B5 的焦点、输入与选词（必须人工）。
3. Agent：每次人工操作后截图与查库 → 回填断言表 → 给出通过 / 不通过结论。
4. 结束后 `pkill -f 'target/debug/apiarist-view'`，并用 `pgrep -af 'apiarist serve'` 确认内核已回收（预期仍残留，归 R2）。

## 6. 结论（阶段性）

- **编译与链接已验证**：CLI / 内核 / 视图（含完整 GPUI Linux 依赖树）在 Ubuntu 26 上均构建通过。
- **进程启动已验证**：视图可运行、无崩溃、能拉起内核并建立数据目录。
- **窗口绘制已验证（2026-11-25）**：截图 diff 的窗口 bbox 为 1156×728、7304 色、变化占比 96.9%、水平偏差 1.35%，3 s 后 bbox 完全一致；目检侧栏/空态/输入区/发送按钮均正常。证据见 [probe](../probes/2026-11-25-r1-ime-pixel/README.md)。
- **中文 IME 已验证（2026-11-25）**：Wayland text-input 通路可用——`nihao` 出现预编辑与候选窗，选词上屏「你好」并落库；ASCII 对照正常。证据见 [probe](../probes/2026-11-25-r1-ime-pixel/README.md)。
- **副作用（`FACT`）**：对视图发 `SIGTERM` 后，`apiarist serve` 子进程**继续存活**，需要手工 `kill` —— 印证 [R2](R2-linux-runtime-port.md) 的生命周期缺口。
- 若 G-L6 或窗口像素验证失败，按 [ADR 0005](../../decisions/0005-ui-framework-gpui-kit.md) 的回退通道评估 Iced / Slint，不引入 WebView。
