# apiarist-view ↔ apiarist.exe 生命周期绑定 · 实机验证

日期：2026-11-10T07:30:03.302Z
命令：`node scripts/verify-view-kernel-lifecycle.mjs`
二进制：`D:\codes\apiarist\target\debug\apiarist-view.exe` / `D:\codes\apiarist\target\debug\apiarist.exe`
数据目录：`D:\codes\apiarist\tmp\verify-lifecycle-2026-11-10T07-29-14-311Z\data`（独立于用户默认目录）

**结果：37/37 条断言通过**

## 机制

- `apiarist-view.exe`：`windows_subsystem = "windows"`，双击/启动均不带控制台；找不到内核时
  以 `CREATE_NO_WINDOW` 把 `apiarist.exe serve` 作为**直接子进程**拉起（stdout/stderr 落 null）。
- 子进程被放进 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 的 Windows Job Object：视图无论
  正常关窗、panic、`process::exit` 还是被强杀，OS 关闭最后一个 Job 句柄时都会终止内核
  及其子孙进程（含 `run_script` 拉起的 PowerShell）。
- 正常关窗走 `kernel/shutdown` RPC → WS 连接主动收线 → axum graceful shutdown →
  删除 `endpoint.json`；退不掉才 `Child::kill()`。
- 强杀视图时 OS 直接终止内核，收尾代码来不及删 `endpoint.json`；下次启动先探测端口，
  确认旧实例已死再拉起新内核并覆写该文件（E 场景实测自恢复）。
- 复用外部手动 `apiarist serve` 时 guard 为借用态，视图关闭不干涉其生命周期。

## 断言

| # | 断言 | 结果 | 细节 |
|---|---|---|---|
| 1 | 二进制齐备 | PASS | D:\codes\apiarist\target\debug\apiarist-view.exe / D:\codes\apiarist\target\debug\apiarist.exe |
| 2 | 独立数据目录且初始无运行信息 | PASS | D:\codes\apiarist\tmp\verify-lifecycle-2026-11-10T07-29-14-311Z\data |
| 3 | apiarist-view.exe 是 GUI 子系统（自身不弹控制台） | PASS | PE Subsystem=2（2=GUI） |
| 4 | apiarist.exe 仍是控制台程序（靠 CREATE_NO_WINDOW 抑制） | PASS | PE Subsystem=3（3=CUI） |
| 5 | 打开视图后内核被自动拉起 | PASS | port=58951 pid=14704 |
| 6 | 视图进程仍在运行 | PASS |  |
| 7 | 内核进程存在 | PASS |  |
| 8 | 内核是视图的直接子进程（非分离进程） | PASS | ParentProcessId=21356, view=21356 |
| 9 | GUI 窗口已显示 | PASS | 90834774\|V\|Zed::Window ; 1771832\|-\|Zed::PlatformWindow |
| 10 | 视图与内核都没有控制台窗口 | PASS | 当前系统控制台窗口 2 个，均不属于本组进程 |
| 11 | 内核协议可用（session/list） | PASS | sessions=1 |
| 12 | 向视图主窗口投递 WM_CLOSE | PASS |  |
| 13 | 视图已退出 | PASS |  |
| 14 | 关闭视图后内核随之退出 | PASS |  |
| 15 | 优雅停机清理了 endpoint.json | PASS | 已删除 |
| 16 | 端口已关闭 | PASS | port=58951 |
| 17 | C 场景：视图再次拉起内核 | PASS | port=54712 pid=5548 |
| 18 | C 场景：内核仍为视图直接子进程 | PASS | ParentProcessId=8360 |
| 19 | C 场景：视图已被强杀（Drop 不会执行） | PASS |  |
| 20 | 强杀视图后内核也被带走（Job 兜底） | PASS |  |
| 21 | C 场景：端口已关闭 | PASS | port=54712 |
| 22 | E 场景：残留运行信息不妨碍再次拉起内核 | PASS | port=49677 pid=13260 |
| 23 | E 场景：新内核覆写了陈旧运行信息 | PASS | endpoint.pid=13260, 新内核 pid=13260 |
| 24 | E 场景：新内核协议可用 | PASS |  |
| 25 | E 场景：正常关窗投递 WM_CLOSE | PASS |  |
| 26 | E 场景：内核随视图退出 | PASS |  |
| 27 | E 场景：endpoint.json 已清理 | PASS |  |
| 28 | D 场景：外部 apiarist serve 已就绪 | PASS | pid=4564（预期 4564） |
| 29 | D 场景：视图复用已有内核，没有重复拉起 | PASS | endpoint.pid=4564, external=4564, 全机 apiarist.exe=[4564] |
| 30 | D 场景：视图自身仍在运行 | PASS |  |
| 31 | 关闭视图后外部内核仍然存活（不误杀） | PASS | pid=4564 |
| 32 | 外部内核端口仍在服务 | PASS | port=62390 |
| 33 | 外部内核协议仍可用 | PASS |  |
| 34 | kernel/shutdown 返回 ok | PASS | {"ok":true} |
| 35 | kernel/shutdown 让内核退出 | PASS |  |
| 36 | 优雅停机删除了 endpoint.json | PASS |  |
| 37 | 停机后端口关闭 | PASS |  |

## 观察到的事实

- 视图 pid：21356
- 视图顶层窗口（含隐藏）：90834774|V|Zed::Window ; 1771832|-|Zed::PlatformWindow ; 12519294|-|MSCTFIME UI ; 25168046|-|IME
- 本组进程顶层窗口（含隐藏）：21356|V|Zed::Window| ; 21356|-|Zed::PlatformWindow| ; 21356|-|MSCTFIME UI|MSCTFIME UI ; 21356|-|IME|Default IME
- B 场景 endpoint.json 残留：否
- C 场景 endpoint.json 残留：是（强杀父进程，收尾代码未执行）
- E 场景：强杀后保留残留 endpoint.json：是（保留用于验证）
- D 场景视图关闭方式：WM_CLOSE（正常关窗）

## 边界

- 本验证在宿主 Job（自动化 shell）内运行；Job 嵌套是否生效以「强杀视图后内核是否退出」的行为断言为准。
- 「无控制台」由 PE Subsystem 静态检查 + 运行时 `ConsoleWindowClass` 窗口归属 pid 检查共同证明；
  不排除终端复用（Windows Terminal / conhost 共享）等环境差异。
- `kernel/shutdown` 只在 loopback + 握手 token 之后可达，信任边界与现有 RPC 一致；
  本地任意持有 token 的进程可请求停机，未做二次确认。
- 复用外部内核时**不会**随视图关闭；如需「总是关闭」，请勿预先手动启动 `apiarist serve`。
