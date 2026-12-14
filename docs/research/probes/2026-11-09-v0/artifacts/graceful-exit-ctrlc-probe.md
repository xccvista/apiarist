# 优雅退出（Ctrl-C）触发实验 · 夹具对照 A/B/C

日期：2026-11-09 · 目的：闭环 `docs/v0-baseline.md` §4.4 的 **I-05 优雅退出**（原 U3）

## 方法

用 Python + Windows `ctypes` 造一个**独立控制台**的子进程（`CREATE_NEW_CONSOLE`），
再由调用方 `FreeConsole()` → `AttachConsole(pid)` → `GenerateConsoleCtrlEvent(CTRL_C_EVENT=0, 0)`，
向该控制台广播 Ctrl-C。

## 输出（原始）

```
python = C:\Users\dev\.workbuddy-ai\binaries\python\versions\3.13.12\python.exe
[A: python 基准(全重定向)] AttachConsole=0 存活=True 退出码=None
[B: python 基准(不重定向)] AttachConsole=1 存活=True 退出码=None
[C: apiarist serve(全重定向)] AttachConsole=1 存活=True 退出码=None
```

## 判定

**结论：本实验无法判定 apiarist 的 Ctrl-C 行为，U3 保持 `UNKNOWN`。**

判定依据是 **B 行基准**：一个普通的 `python -c "time.sleep(60)"` 进程，在完全相同的
Ctrl-C 投递方式下**同样存活**。既然基准进程都杀不掉，就不能把「apiarist 没退出」归因于
apiarist 自己的 `tokio::signal::ctrl_c()` 接线。

> 这正是证据纪律要防的误判：**夹具失效 ≠ 产品有缺陷**。若没有 B 行基准，很容易
> 直接写成「apiarist 的优雅退出在 Windows 上不工作」并据此改代码 —— 那是错误结论。

## 已知的实现事实（源码级，非运行结论）

`crates/apiarist-core/src/server.rs:81-86`：

```rust
let result = axum::serve(listener, router)
    .with_graceful_shutdown(shutdown_signal())
    .await;
let _ = std::fs::remove_file(paths::endpoint_path());
```

`shutdown_signal()`（`server.rs:89-108`）用 `tokio::signal::ctrl_c()` 与
Unix `SIGTERM` 做 `select!`，Windows 分支的 `terminate` 是 `std::future::pending()`。
即：**Windows 上只有 Ctrl-C 一条优雅退出触发路径**，无 SIGTERM 等价物。

## 仍然 UNKNOWN 的部分

| # | 项 |
|---|---|
| U3a | 真实交互式终端里按 Ctrl-C，apiarist 是否能优雅退出并删除 `endpoint.json` |
| U3b | Windows 上无 SIGTERM 等价路径时，托盘 / 服务管理器 / `taskkill` 场景下如何优雅停机 |

## 建议的下一步

在**真实交互式控制台**里手动按一次 Ctrl-C 即可闭环 U3a；
或在 V1 给内核补一个**跨平台的停机端点**（如 `POST /shutdown` 或一条 WS 控制消息），
让停机不依赖控制台信号 —— 这同时解决「托盘退出」「服务管理器停止」两类场景，
比依赖 Ctrl-C 更可靠。
