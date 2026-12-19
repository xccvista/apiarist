# R12：多窗口 / 多显示器生命周期

日期：2026-11-25 · 状态：**已裁定**（[ADR 0014](../../decisions/0014-product-semantics-baseline.md)，U18）；GPUI 多窗口待实测 · 关联：[PLAN](PLAN.md) · [ADR 0007](../../decisions/0007-view-kernel-lifecycle.md) · [需求文档](../../requirements/apiarist-requirements.md) §5 · OPEN-12

## 1. 问题

ADR 0007 只定义了「单视图进程 ↔ 一个内核子进程」的绑定。多窗口（同进程多窗、或多视图进程）时：谁持有内核、谁负责关闭、授权面板归谁、多显示器下窗口状态怎么存。

## 2. 现有事实（`FACT` / `DESIGN`）

| 项 | 现状 | 位置 |
|---|---|---|
| 进程模型 | 视图是父进程，内核是直接子进程；Windows 用 Job Object `KILL_ON_JOB_CLOSE` | ADR 0007 D1 / D2 |
| 单实例内核 | `endpoint.json` + `probe_port`，已有活内核则拒绝启动 | `server.rs:44-56`（旧稿；[模块入口](../../../crates/apiarist-core/src/server/mod.rs)） |
| 端口 | 绑定 `127.0.0.1:0`，端口随机 | `server.rs:96-100`（旧稿；[模块入口](../../../crates/apiarist-core/src/server/mod.rs)） |
| 复用外部内核 | 视图检测到活内核即借用（borrow），关窗不杀 | ADR 0007 D5 |
| Linux 强杀兜底 | **没有 Job 等价物**；Unix 分支只 `Child::kill()` | ADR 0007 §5.3 |
| Linux 残留 | 视图收到 SIGTERM 后内核残留，已复现 | [R2](R2-linux-runtime-port.md) |
| 视图进程单实例 | **无**；启动第二个视图会走 borrow 路径 | 代码无锁文件 |
| 窗口 | 单一 GPUI 窗口；窗口几何不持久化 | [main.rs:248](/crates/apiarist-view/src/main.rs#L248) |
| 授权面板 | 由接到 `permission/request` 的客户端渲染；多客户端时归属未定义 | `permission.rs:166-178`（旧稿；[模块入口](../../../crates/apiarist-core/src/permission/mod.rs)） |

> 结论：内核侧天然支持多客户端（WS 广播 + `pending` 按 requestId），缺的是**视图侧所有权与关闭语义**，以及 Linux 的进程回收兜底。

## 3. 进程模型候选

| 方案 | 形态 | 优点 | 缺点 |
|---|---|---|---|
| A 单视图进程 + 多窗口（推荐） | 一个 `apiarist-view` 进程内开 N 个 GPUI 窗口，共享一个 WS 连接或共享客户端 | 状态共享；关闭语义清晰（最后一个窗口关 = 退出 = 关内核）；无跨进程授权归属问题 | GPUI 多窗口成熟度需实测（R1 范畴） |
| B 多视图进程共享一个内核 | 第二个 `apiarist-view` 走 borrow 接入 | 可跨屏独立进程 | 谁负责关内核不明确；授权面板可能同时弹在多个窗口；单实例文件指向首个实例 |
| C 每窗口一内核 | 每个窗口 ensure_kernel | 隔离强 | 单实例冲突、状态库多写者、端口与 `endpoint.json` 只能一个；**不可行** |

**建议 A 为唯一支持形态**；B 仅保留为「外部 `apiarist serve` + 多客户端」的调试路径，不承诺生命周期由视图管理。C 否决。

## 4. 生命周期语义（方案 A）

| 事件 | 行为 |
|---|---|
| 打开新窗口 | 同进程创建窗口，复用客户端；窗口 id 递增 |
| 关闭一个窗口（非最后） | 仅销毁该窗口；内核与其余窗口不受影响 |
| 关闭最后一个窗口 | 触发 `kernel/shutdown` 优雅停机；超时后 `Child::kill()` |
| 视图进程崩溃 / 被强杀 | Linux：需 `PR_SET_PDEATHSIG`（`pre_exec`）或进程组兜底，否则内核残留（R2 已复现）；Windows：Job Object 兜底 |
| 内核意外退出 | 所有窗口显示「内核已停止 · 重新启动」，不清空视图内存态 |
| 复用外部内核 | 窗口全关也不杀外部内核（D5 不变），仅断开连接 |

- 授权面板归属：**主窗口**（首个窗口）持有；其他窗口收到 `permission/request` 只显示「请到主窗口处理」；主窗口关闭时转移给下一个窗口。
- 单实例：建议给视图进程加锁文件（`data_dir/view.lock` + pid 探活），默认阻止第二个视图进程；确需多进程时显式参数 `--attach`。

## 5. 多显示器

| 项 | 建议 |
|---|---|
| 窗口几何 | 持久化 `(x, y, width, height, monitor_id, scale)`；沿用 R9 的视图态文件 |
| 显示器移除 | 启动 / 运行中检测，越界窗口夹回主显示器可视区 |
| HiDPI | 每个窗口独立 scale；字体与图标按窗口 scale 渲染（需 R1 的 G2 用例覆盖） |
| 跨屏拖动 | 只更新几何，不重建窗口；不改变内核连接 |
| 全屏 / 最大化 | 视图态记录，不写内核 |

## 6. 判据

1. 任何窗口关闭路径都不会留下孤儿内核（Linux 必须有 `PDEATHSIG` 或等价兜底）。
2. 授权请求只有一个明确归属窗口，不会多窗口重复弹。
3. 外部内核不被视图误杀。
4. 显示器变化后窗口仍可见、可操作。

## 7. 建议

1. **只支持方案 A**：单视图进程多窗口；最后一个窗口关才停内核。
2. Linux 补 `PR_SET_PDEATHSIG`（或包装为进程组 + 父进程退出检测），闭合 R2 的残留问题。
3. 视图进程加单实例锁；多客户端接入走显式 `--attach`，并标注「不管理内核生命周期」。
4. 窗口几何与显示器信息进 R9 的 `view-state.json`，按窗口 id 分片。
5. GPUI 多窗口能力列为 R1 的 G2 追加用例；不通过则本期维持单窗口。

## 8. 待定 / 需裁定

- 是否允许第二个视图进程 attach（建议仅调试，默认禁止）。
- 授权面板归属是否固定主窗口（建议是）。
- 窗口状态文件与 R9 合并还是独立（建议合并）。
- GPUI 多窗口在 Wayland 下的行为需实测。

## 9. 裁定结果（2026-11-25）

用户采纳第 7 节建议，写入 [ADR 0014](../../decisions/0014-product-semantics-baseline.md) D6：单视图进程多窗口、最后一窗关停内核；Linux 补 `PDEATHSIG`；授权面板固定主窗口；第二个视图进程默认禁止，attach 仅调试。GPUI 多窗口在 Wayland 的行为仍需 R1 G2 追加用例实测。
