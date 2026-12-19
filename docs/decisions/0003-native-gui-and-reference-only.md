# ADR 0003 · 原生 GUI、Windows 单一目标与 goose 参考定位

日期：2026-11-07（晚） · 状态：**已裁定（`USER`）** · 影响：全仓库

> **后续改判提示（2026-11-09）**：D3 中「做原生 GUI」的形态裁定继续有效；其中「Slint 为当前技术选型」已由 [ADR 0005](0005-ui-framework-gpui-kit.md) 改判为 GPUI + GPUI Kit。本 ADR 其余结论按当时状态保留，阅读当前选型须以 ADR 0005 为准。
>
> **口径澄清（2026-12-19）**：D2「不做浏览器视图」约束的是**应用壳与 UI 框架**：窗口、导航、会话和工作区由原生 GPUI 承载，不以浏览器、WebView、Electron / Tauri / Wails 等作为应用外壳或页面托管形态。它**不禁止**原生壳内提供「内置浏览器」内容页（V2.20 第 02 章的网页预览、元素选取与引用到会话）作为受管内容视图，也不构成对原生 GUI 形态的改判。内置浏览器内容页的引擎选型、网页进程与项目数据隔离、网络与下载授权、Agent 可读取或操作的页面范围，按独立工程决策处理（见[开发指南 O22](../requirements/development-guide.md) 与 NFR-S15）；打开网页本身不授予 Agent 操作权限。
取代：[ADR 0002](0002-host-and-protocol.md) 的宿主与视图决策；修订 [ADR 0001](0001-scope-and-archive.md) 第 6 条与「后果」末条。

## 背景

同日早些时候的文档把「形态 0 / 浏览器按需视图」与「Slint 第二原型」「OS 级沙箱」全部留作 `OPEN`，并把宿主路线定为「goose 独立 fork」。用户随后指出：

- 该「独立 fork」在本机并不存在，是其他模型幻想出来的产物；
- 上游 goose 实际使用体验不佳，且与期望的工作台差异明显；
- 应直接采用原生 GUI 与 OS 级沙箱，不以浏览器 / WebView 作为应用壳，目标只锁定当前 Windows 系统。

本 ADR 一次性收敛这些分歧，并清除已扩散的幻觉。

## 决策（`USER`）

| # | 裁定 | 效力 |
|---|---|---|
| D1 | **goose 仅作只读源码参考**，不建立 fork、不整棵复用；内核与视图由 apiarist 自研 | 取代 ADR 0002 的「固定 commit 独立 fork 作为 L1」；`U2`（建立独立 fork）撤销 |
| D2 | **不以浏览器 / WebView 作为应用壳或 UI 框架**（原表述「不做浏览器视图」指形态 0 / L3a 应用壳方案被否决） | 结束此前「形态未裁定」状态；窗口、导航与工作区由原生 GUI 承载，不托管静态页。不排除原生壳内的内置浏览器内容页，见顶部口径澄清 |
| D3 | **做原生 GUI**，Slint 为当前技术选型（`DESIGN`，非产品裁定；**具体选型已由 [ADR 0005](0005-ui-framework-gpui-kit.md) 改判，形态裁定不变**） | L3 由「退出通道 / 第二原型」升为唯一视图 |
| D4 | **目标操作系统仅 Windows**（当前系统），**不考虑 WSL** | 删除 WSL2 专用的 goose 构建脚本与环境说明 |
| D5 | **启用 OS 级沙箱**（B 层爆炸半径落到 OS 级隔离，不停留在进程内约定级） | 结束此前 `OPEN`；具体机制与默认档位仍待裁定 |
| D6 | 清理幻觉内容，防止后续扩散 | 见下节 |

`U1`（自研、现有上游界面不符合要求）继续有效；`U3/U4/U5/U6`（高性能低占用不设数字门槛、仅远端模型、8–16 GB 设备、UI 内存计入整体）不受影响。

## 幻觉清除记录

- 曾被写成 `FACT` 的「本机存在独立 fork，含固定 HEAD / tag / upstream remote / 未跟踪文件等细节」**全部不实**：本机 `D:/codes/` 下不存在对应仓库，也不存在任何带 `.git` 的 goose fork。相关路径与细节已从 `README.md`、`upstream.md`、ADR 0002 中删除，**不再复述其编造内容**，也不得作为任何后续推断的前提。
- `U2`（建立独立 fork）来自已被删除的继承材料转述，缺少用户原始裁定证据，且「已落地」的依据正是上述不存在的仓库，故撤销。
- 目录拼写纠正：原先拼写有误的目录名已统一为 **`reference`**（外部源码参考，正确拼写）。`.gitignore` 中原先并存的另一条无用忽略规则也一并合并为单条 `/reference/`。该目录专用于存放 goose 源码参考，不入库、不是 apiarist 代码、不是 fork。

> 纪律：本仓库只以 apiarist 为主语。**任何本机路径、commit、remote、tag 或「已完成的实现」在被写进文档前，必须能在本机回读验证**；验证不到就写 `UNKNOWN`，不得填充细节。

## 用户一手观察（`C` 级，不作结论）

用户实际安装过上游 goose，在**连接本地模型服务**这一步即无法连通使用，未进入正常会话。这是无复现步骤、无日志、无版本号的单次体验，只作为「不整棵复用上游」的用户依据之一，**不得**外推为「上游整体缺陷率」「某组件有 bug」或任何定量结论。

## 后果

- 内核 L1 改为**自研 Rust 常驻进程**；ACP 仍作为单一通道的设计基线（`DESIGN`），但不再依赖上游 `goose serve` / `#[custom_method]` 作为实现前提。
- 借鉴思路无许可义务；**若复制源码文件进 apiarist，则触发 Apache-2.0 §4 的 LICENSE、版权与修改声明义务**，见 [upstream.md](../research/upstream.md)。
- 浏览器相关的证据、传输约束与渲染防护失效或降级，见 [evidence.md](../research/evidence.md) 与 [security.md](../security.md)。
- `reference/goose` 无 `.git` 历史：无法验证上游 commit、无法 diff 追踪、无法同步上游更新。它内部自带 `AGENTS.md` / `CLAUDE.md` 等**上游贡献者指令**，读入 apiarist 上下文会造成二次污染，引用纪律见 [upstream.md](../research/upstream.md)。
- `scripts/setup-goose-dev.sh`（WSL2 + Hermit + Electron 桌面提示）已删除；`ADR 0001` 第 6 条关于保留该脚本的记录随之修订。
- 删除一个视图后，「内核定型，视图可换」仍成立，但**可换的是原生视图实现**，应用壳不再采用浏览器/WebView 形态（原生壳内的内置浏览器内容页不在此列，见顶部口径澄清）。

## 仍未裁定（`OPEN`）

1. OS 级沙箱的具体机制与默认档位：AppContainer / LPAC / Win32 app isolation / WSL2-VM 等各有硬约束；Job Object 非安全边界。**用途与优先级已由 [ADR 0004](0004-session-workspace-and-asset-governance.md) 重新定位为「兜底 + 给会话目录边界提供 OS 强制力」，机制本身仍未裁定。**
2. 目标 Windows 版本与 edition（影响 24H2 26100+、Hyper-V、AppContainer API 可用性）。
3. 内核数据契约与唯一写入入口（需单独 ADR）：存储格式、事务边界、备份恢复与迁移路径。
4. GPUI + GPUI Kit 的 G1–G6 前置验证（Windows 中文 IME 为 go / no-go 项，见 [ADR 0005](0005-ui-framework-gpui-kit.md)）；原生视图与 L1 是分进程还是同进程、ACP over loopback WS 是否保留还是改更轻的本地 IPC。
5. 是否保留 Ratatui 作为无 GUI 环境的应急入口。

## 关联

[README](../../README.md) · [product.md](../product.md) · [architecture.md](../architecture.md) · [security.md](../security.md) · [upstream.md](../research/upstream.md) · [ADR 0001](0001-scope-and-archive.md) · [ADR 0002](0002-host-and-protocol.md)
