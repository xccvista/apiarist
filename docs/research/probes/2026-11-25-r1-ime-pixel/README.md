# R1 窗口像素与中文 IME 验证（G-L4 / G-L6）

> 公开版已将内网端点替换为 `model.invalid`；以下仅记录当时环境，不是现行配置。

日期：2026-11-25 · 会话：GNOME Wayland（eDP-1 1920×1080，scale 1.0）· 关联：[R1 计划 §5](../../open-items/R1-linux-gpui.md#5-验证计划窗口像素与中文-imeg-l4--g-l6)

## 窗口像素结论（A0–A4）

| # | 断言 | 实测 | 判定 |
|---|---|---|---|
| P-1 | 窗口 bbox 1000×640 ～ 1300×860 | 1156×728（(408,192)–(1564,920)） | **通过** |
| P-2 | 颜色数 ≥ 200、变化占比 ≥ 30% | 7304 色、96.9% | **通过** |
| P-3 | 中心水平偏差 ≤ 5% 屏宽 | 26 px（1.35%） | **通过** |
| P-4 | 3 s 后 bbox 边界差 ≤ 4 px | 0/0/0/0 | **通过** |

窗口内容经人工目检（`crop-window.png`（历史文件，未随附））：标题栏「apiarist」与模型校验提示、左侧「新建会话 / 新会话」侧栏、空态文案、底部模型/思考/温度与输入框、「发送」按钮均正常绘制，无空白、花屏或黑块。

期望逻辑尺寸 1180×760（[main.rs:2188](/crates/apiarist-view/src/main.rs#L2188)）与 bbox 的 1156×728 差异来自圆角/阴影与变化阈值（>8），属预期。

## 中文 IME 结论（B1–B5）

环境：GNOME Wayland，IBus 引擎 `libpinyin`，视图走 Wayland 后端（`gpui-pre-linux` 的 text-input 路径），数据目录 `/tmp/r1-ime/data`。

| # | 断言 | 实测 | 判定 |
|---|---|---|---|
| I-1 | 预编辑/候选可见 | 输入 `nihao` 后输入框出现预编辑，候选窗列出「你好 / 你好吗 / 你 / 尼 / 呢 / 妮 / 拟 / 逆 / 倪」 | **通过** |
| I-2 | 中文上屏 | 空格选词后候选窗关闭，输入框为「你好」，无残留拼音 | **通过** |
| I-3 | 中文落库 | 发送后 `messages` 新增 `user` 消息「你好」（id=2） | **通过** |
| I-4 | ASCII 对照 | 切到英文输入源后 `hello` 直接上屏并落库（id=3），无候选依赖 | **通过** |

- 预编辑由 GPUI 在输入框内渲染，候选窗为 IBus 的独立弹窗，二者同时出现（见 `10-preedit.png`（历史文件，未随附）），说明 Wayland text-input 通路完整。
- 首次发送时界面出现 `连接失败: error sending request for url (http://model.invalid/v1/chat/completions)`：属模型端点不可达，与 IME 无关；`user` 消息已正常落库。
- 输入法与会话数据均按 `APIARIST_DATA_DIR=/tmp/r1-ime/data` 隔离；测试结束后已 `kill` 视图与内核（内核再次需要手工回收，印证 R2）。

## 关键发现：GNOME Shell 截图接口被拒，改走 portal

- `org.gnome.Shell.Screenshot.Screenshot` → `org.freedesktop.DBus.Error.AccessDenied: Screenshot is not allowed`。
- 改用 `org.freedesktop.portal.Desktop` 的 `org.freedesktop.portal.Screenshot.Screenshot`（`interactive=false`）成功，非交互、无弹窗；结果 URI 落在 `~/图片/Screenshot[-N].png`。
- 注意：portal 以固定名写 `~/图片/Screenshot.png`，初始那一次可能覆盖用户同名文件；取证后立即复制到 `/tmp`。
- 环境无 `grim` / `gnome-screenshot` / ImageMagick；像素分析用 Python + Pillow 12.1.1。

## 复现

```bash
# 截图（先订阅 Response 再调用，见 shot.py）
python3 shot.py /tmp/r1-pixel/00-desktop.png
# 启动视图（隔离数据目录）
setsid env APIARIST_DATA_DIR=/tmp/r1-pixel/data ./target/debug/apiarist-view \
  >/tmp/r1-pixel/view.stdout.log 2>/tmp/r1-pixel/view.stderr.log </dev/null &
sleep 8
python3 shot.py /tmp/r1-pixel/01-window.png
sleep 3
python3 shot.py /tmp/r1-pixel/02-window-again.png
# 分析（最大连通变化区域 = 窗口）
python3 analyze.py
```

- `shot.py` 用 Gio 调 portal 并等待 `Response`；`analyze.py` 忽略顶部 48 px（时钟/输入法指示器），对 1/4 降采样掩码做最大连通域，再映射回原坐标。
- 两个脚本内路径写死 `/tmp/r1-pixel/`，按需改。

IME 轮（B1–B5）在 `/tmp/r1-ime/` 下进行，逐段采集：

```bash
ibus engine libpinyin            # 或 Super+Space 切到拼音
setsid env APIARIST_DATA_DIR=/tmp/r1-ime/data ./target/debug/apiarist-view &
python3 shot.py /tmp/r1-ime/03-launched.png    # 窗口就绪
# 人工：点会话 → 点输入框 → 输入 nihao（不选词）
python3 shot.py /tmp/r1-ime/10-preedit.png     # 预编辑 + 候选
# 人工：空格选词
python3 shot.py /tmp/r1-ime/11-committed.png
# 人工：回车发送
python3 shot.py /tmp/r1-ime/12-sent.png
# 人工：Super+Space 切英文 → 输入 hello → 发送
python3 shot.py /tmp/r1-ime/13-ascii.png
python3 -c "import sqlite3;print(list(sqlite3.connect('/tmp/r1-ime/data/apiarist.db').execute('SELECT id, role, content FROM messages')))"
```

## 环境快照

- 会话：`XDG_SESSION_TYPE=wayland`，`WAYLAND_DISPLAY=wayland-0`，`DISPLAY=:0`（XWayland 可回退）。
- 输入法：`ibus engine` → `libpinyin`；输入源含 `('ibus','libpinyin')`；ASCII 对照时切到 `xkb:us::eng`。
- 视图：`target/debug/apiarist-view` 859 MB（2026-11-25 14:28 构建），`view.stderr.log` / `view.stdout.log` 均为 0 字节。
- Vulkan：Intel HD 530（Mesa）、NVIDIA GTX 950M、llvmpipe（LLVM 21.1.8）。
- 采集期间视图与 `apiarist serve` 进程均存活；结束后 `kill` 视图并手工清理内核（Linux 进程回收缺口见 R2）。

## 文件

| 文件 | 说明 |
|---|---|
| `crop-window.png` | 像素轮的窗口裁剪图 |
| `03-launched.png` | IME 轮启动后的窗口 |
| `10-preedit.png` | `nihao` 预编辑 + 候选窗 |
| `11-committed.png` | 选词后输入框为「你好」 |
| `12-sent.png` | 「你好」发送后的消息气泡与清空输入框 |
| `13-ascii.png` | ASCII 对照 `hello` 已发送 |
| `analysis.json` | bbox / 颜色数 / 变化占比 / 中心偏差 / 两次 bbox |
| `db-query.txt` | `messages` 表三条用户消息（你好 ×2、hello） |
| `shot.py` / `analyze.py` | portal 截图与像素分析脚本 |
| `view.stderr.log` / `view.stdout.log` | 启动日志（均为空） |

所有截图均为窗口区域裁剪（IME 轮为 `(380,150)–(1720,1000)`），含桌面的全屏原图只留在 `/tmp/r1-pixel` 与 `/tmp/r1-ime`。

## 未覆盖

- 窗口装饰/阴影、字体抗锯齿不在 bbox 判定内；HiDPI（scale ≠ 1）未测（当前环境单屏 1.0）。
- 候选窗内翻页、多候选选择、光标跟随位置（Wayland 下由合成器决定）未单独断言。
- 模型回复链路未验证（端点 `model.invalid` 不可达，属配置问题）。
