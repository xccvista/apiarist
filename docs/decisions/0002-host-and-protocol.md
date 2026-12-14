# ADR 0002 · 宿主与协议路线

日期：2026-11-07 · 状态：**部分被取代** —— 协议与 MCP 边界继续有效；宿主与视图决策由 [ADR 0003](0003-native-gui-and-reference-only.md) 取代

> **交叉引用（2026-11-09）**：本文对照表中的「Slint 为技术选型」是 [ADR 0005](0005-ui-framework-gpui-kit.md) 改判前的快照，**不改其既有结论**；当前 L3 视图框架为 GPUI + GPUI Kit，「原生 GUI、否决浏览器」的形态裁定继续有效。

## 现行有效部分（`DESIGN`，经 ADR 0003 复核）

| 项 | 结论 |
|---|---|
| 协议 | **ACP 单一通道**：回环连接，`_` 前缀自定义方法承载领域端点；由 **apiarist 自研实现**，不依赖上游 `goose serve` |
| MCP | 仅作为内核可选的工具接入方式，**不作为产品形态或跨宿主主目标** |
| 逻辑 Client | `fs/read_text_file`、`fs/write_text_file`、`terminal/*` 属 Client 侧职责，由 L1 承担并自行检查 |
| 不采用 | 现成 agent + 进程内扩展钩子作为主执行环境；Electron / 常驻 WebView 桌面壳 |
| 状态权威 | 常驻、唯一有状态方持有权限判定、审计、会话与批准有效性 |

理由仍然成立：MCP 是协议/数据面，只能约束经由它发生的操作；扩展钩子是进程内约定级拦截，不是 OS 级隔离。两者都不足以承载内核职责。ACP 官方明确「Client 自己负责检查，Agent 的权限请求不能替代 Client 的检查」，与「L1 做逻辑 Client、视图不碰真实路径」的分层一致。

## 已被取代部分（**不得再作为依据**）

| 项 | 原结论（历史） | 现行 |
|---|---|---|
| 宿主 | 固定 commit 的 goose 独立 fork（Rust）作为常驻内核 L1 | **自研 Rust 常驻内核**；goose **仅作只读源码参考**，不 fork、不整棵复用（[ADR 0003](0003-native-gui-and-reference-only.md) D1） |
| 视图 | 可替换适配器；浏览器按需视图为建议主形态、尚未采纳；Slint 为退出通道 | **原生 GUI（Slint 为技术选型）是唯一视图，浏览器形态否决**（ADR 0003 D2/D3） |
| 目标环境 | 上游 WSL2 + Hermit 开发环境 | **仅 Windows，不考虑 WSL2**（ADR 0003 D4） |
| 沙箱 | fork 后关闭默认绕过，OS 沙箱档位留 `OPEN` | **启用 OS 级沙箱**（ADR 0003 D5），机制与档位仍待裁定 |

原「理由 3」曾引用上游 `CUSTOM_DISTROS.md` 的「Build a new UI → Integrate with `goose serve` over ACP」支持浏览器视图；形态否决后，该材料只保留「上游允许自建 UI」的背景含义，**不构成任何形态依据**。原「理由 4」（上游 Electron 桌面是内存与复杂度主要来源）仍成立，并已扩大为「不迁入任何上游 UI」。

## 路线演进与幻觉更正

1. 早期源码集成分析建议「不建 fork、只把上游当固定版本只读参照」——这是代理 `INFERENCE`，不是用户裁定。
2. 同日继承材料转述了「用户裁定建立独立 fork 并落地」，并把一份**本机并不存在的仓库**（含伪造的 HEAD、tag、remote 等细节）写成 `FACT/A`。用户于 2026-11-07 晚明确指出该仓库不存在，是其他模型幻想出来的产物。相关路径与细节已全仓库清除，不再复述。
3. 用户同时明确 **goose 只能做参考，与期望的工作台差异明显**（[ADR 0003](0003-native-gui-and-reference-only.md) D1）。因此「不做 fork」在早期是代理推断、**现在是用户裁定**，两者文字相近但效力完全不同，不得混为一谈，也不得把早期推断当作「早有预见」的证据。
4. 本 ADR 的宿主决策、`U2`（建立独立 fork）均随之撤销。

## 许可边界

- 不 fork，因此**没有** upstream remote、定期同步、逐文件改动追踪这类 fork 治理义务；但同时也失去了上游安全更新的自动通道。
- **借鉴思路、协议规范与公开文档无许可义务**。
- **若把上游源码文件复制进 apiarist，则触发 Apache-2.0 §4**：保留 LICENSE 全文、版权声明（`Copyright 2024 Block, Inc.`）、修改声明与来源说明，逐文件记录出处。详见 [upstream.md](../research/upstream.md)。
- 上游商标细则未找到权威文件（`UNKNOWN`）；若对外分发，署名强度需单独确认。
- 参考快照中 `GooseMode::Auto` / `--yolo` 会绕过批准与沙箱（`FACT/A`）：apiarist 自研内核不继承该模式，默认显式批准，见 [security.md](../security.md)。

## 待裁定（`OPEN`）

- OS 级沙箱的具体机制与默认档位；目标 Windows 版本与 edition（见 [ADR 0003](0003-native-gui-and-reference-only.md)）。
- 内核数据契约与唯一写入入口（需单独 ADR）。
- 原生视图与 L1 分进程还是同进程；ACP over loopback WS 是否保留，还是换成更轻的本地 IPC。

## 关联

[architecture.md](../architecture.md) · [security.md](../security.md) · [upstream.md](../research/upstream.md) · [evidence.md](../research/evidence.md) · [ADR 0001](0001-scope-and-archive.md) · [ADR 0003](0003-native-gui-and-reference-only.md)
