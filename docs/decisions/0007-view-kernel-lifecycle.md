# ADR 0007 · 视图与内核的生命周期绑定（改判）

日期：2026-11-10 · 状态：`USER` 裁定 + 实机验证通过 · 取代 [GUI 证据包 §6 / F10](../research/probes/2026-11-09-v1-view/INDEX.md) 的「分离启动」结论

## 1. 背景

2026-11-09 的第一版自动拉起（`apiarist-core::client::ensure_kernel`）按当时的需求做成**分离进程**：

- Windows `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB`，
  内核脱离父进程 Job，父进程退出不影响内核；
- 证据包 F10 明确记录「视图关闭后内核继续存活，CLI 可连、数据完整」；
- 视图关窗时只对**自己拉起的**内核调 `stop_kernel(pid)`（`taskkill /F`）。

该形态的问题是：内核生命周期与视图脱钩，用户关闭 GUI 后 `apiarist.exe` 仍占着状态库、
单实例端口与 exe 文件句柄，重编译后新 exe 无法覆盖；且 `app.run()` 若被 GPUI 内部
`process::exit` 跳过，连 `stop_kernel` 都不会执行。

## 2. 用户裁定（2026-11-10）

> 使用 apiarist-view.exe 时，绑定 apiarist.exe 的启动和关闭。打开 apiarist-view.exe 时，打开
> apiarist.exe 不要出现控制台，而是当作子进程启动；关闭 apiarist-view 时，也同时关闭 apiarist.exe。

即：把「分离启动、关窗后内核存活」**反转为父子绑定、关窗即关内核**。

## 3. 决策

| # | 决策 | 实现 |
|---|---|---|
| D1 | 内核是视图的**直接子进程** | 去掉 `CREATE_BREAKAWAY_FROM_JOB` 与 `CREATE_NEW_PROCESS_GROUP`，保留 `CREATE_NO_WINDOW`；stdout/stderr/stdin 全落 `null`（避免无人读取的管道写满阻塞内核）；保留 `std::process::Child` 句柄，不再用 `taskkill /PID` 按 pid 强杀 |
| D2 | 生命周期**硬绑定**，不依赖收尾代码有机会执行 | Windows Job Object 设 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`，把内核 assign 进去；GUI 正常关窗、panic、`process::exit`、任务管理器强杀时，OS 关闭最后一个 Job 句柄都会终止内核及其全部子孙进程（含 `run_script` 拉起的 PowerShell）。Job **不是安全边界**，只管生命周期 |
| D3 | 正常关窗走**优雅停机** | 新增 `kernel/shutdown` RPC（loopback + 握手 token 后可达）→ `watch` 信号 → 所有 WS 连接主动收线（否则 hyper graceful shutdown 会等长连接）→ axum 完成收尾并删除 `endpoint.json` → 超时 1.5s 才 `Child::kill()`。Windows 上不再只有 Ctrl-C 一条优雅停机路径 |
| D4 | GUI 自身也不弹控制台 | `apiarist-view` 改为 `windows_subsystem = "windows"`（PE Subsystem=2）；stdout/stderr 不可见后，启动失败改用 `MessageBoxW` 提示，避免「双击没反应」 |
| D5 | 复用外部内核时**不接管** | 已有活内核 → `KernelGuard` 为借用态，`stop()` 不动作；用户手动 `apiarist serve` 的实例（可能有 CLI 在用）不会被 GUI 误杀 |
| D6 | 强杀残留可自恢复 | 强杀 GUI 会留下 `endpoint.json`（内核来不及删）；下次启动先探测端口，确认旧实例已死再拉起新内核并覆写该文件 |

`KernelGuard` 由 `ensure_kernel()` 返回，视图必须持有到 `app.run()` 结束。它同时实现
`Drop` 收尾；但真正的硬保证来自 D2 —— `Drop` 没机会跑也仍然生效。

## 4. 实机证据

`scripts/verify-view-kernel-lifecycle.mjs`，独立数据目录 + 真实二进制 + 真实协议：
**37/37 断言通过**，见 [RESULT.md](../research/probes/2026-11-10-view-kernel-lifecycle/RESULT.md)。

关键事实：

- `apiarist.exe` 的 `ParentProcessId == apiarist-view.exe` 的 pid（直接子进程）；
- `apiarist-view.exe` PE Subsystem=2；运行时 `ConsoleWindowClass` 窗口均不属于这两个 pid；
- 正常关窗（WM_CLOSE）→ 内核退出、`endpoint.json` 删除、端口关闭；
- 强杀视图（Drop 不执行）→ 内核仍被 Job 带走、端口关闭；
- 强杀残留后直接重开 → 新内核覆写陈旧运行信息、协议可用、再次正常关窗清理干净；
- 复用外部 `apiarist serve` → 视图不重复拉起、关窗后外部内核仍存活；`kernel/shutdown` 可优雅收尾。

## 5. 边界与未决

1. `AssignProcessToJobObject` 在父进程已处于宿主 Job 且不允许嵌套时会失败；降级为
   「保留 `Child` 句柄 + 显式 kill」，宿主 Job 收尾同样会带走内核。降级路径未在本次实测中触发。
2. `kernel/shutdown` 无二次确认：任何持有本地 token 的进程都能请求停机。信任边界与
   现有 RPC 一致（token 本就在本机用户可读文件里），但**不是**权限提升后的防护。
3. Unix 分支只做 `Child::kill()`，没有 Job 等价的强杀兜底；本产品当前仅面向 Windows。
4. 复用外部内核时**不会**随视图关闭（D5）。若要求「总是关闭」，需另行裁定是否允许
   GUI 杀掉别人启动的 `serve`，本 ADR 未授权该行为。
5. 强杀视图后 `endpoint.json` 在磁盘上残留到下次启动；这是 OS 直接终止进程的必然结果，
   D6 已保证不影响再次使用。
