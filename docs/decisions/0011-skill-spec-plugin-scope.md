# ADR 0011：Skill / Spec / 插件纳入范围与文本资产可读可改（用户裁定 2026-11-24）

**状态**：`USER` 裁定 2026-11-24。用户原文：

> 我决定是要做的，skill，spec等等本质还是模型的利用的根。特别是小的模型需要严格遵循skill的。插件机制也是需要。的。文本类的应该提供查看和修改的逻辑，帮助用户更好的使用，否则用户看这些都是黑箱的

本 ADR 只记录**范围与边界裁定**，不证明实现。Skill / Spec / 插件当前均为**未实现（`UNKNOWN`）**；`docs/design/apiarist-ui-prototype.html` 中的能力中心、文本查看与编辑均为 `DESIGN` 原型，不得当作能力证据。MCP 已由 [ADR 0010](0010-mcp-client-integration.md) 落地，本 ADR 不改其协议与安全边界。

---

## 1. 范围

把以下四类能力同时纳入产品范围，并明确各自的权威层级：

| 能力 | 定位 | 权威层级 | 当前状态 |
|---|---|---|---|
| **插件** | 声明式扩展点：会话命令、侧栏视图、资产预览、工作流动作 | L0 声明式；不获得写句柄，不默认出网 | `DESIGN` / 未实现 |
| **Skill** | 可复用任务专长：`SKILL.md` + `references/` + `scripts/`，渐进发现、激活、执行 | L0 指令包；小模型严格按步骤执行，脚本执行仍受授权 | `DESIGN` / 未实现 |
| **Spec** | 实施上下文：`requirements.md` / `design.md` / `tasks.md` | L0 文本资产；执行事实仍由内核收据回读 | `DESIGN` / 未实现 |
| **MCP** | 外部工具与数据源接入 | 独立进程；授权只回答「这次要不要问」 | `FACT` / [ADR 0010](0010-mcp-client-integration.md) 已落地 |

**明确保留的边界**：

- 插件、Skill、Spec 都**不是**内核权限层，不获得直接文件句柄、默认网络访问或写入裁决权。
- Spec **不得**变成第二套任务/步骤状态库，也不得充当阶段门；任务完成态以内核执行收据为准。
- 文本编辑**不得**绕过写意图、跨会话禁写与审计；真实保存必须走内核仲裁。
- 脚本与插件代码**不因**文本可读而变成可信代码；执行仍需授权与审计。
- 不把 manifest 里的权限声明当作已授权；声明与批准是两件事。

## 2. 逐条裁定

| # | 裁定（`USER`，2026-11-24） | 落地含义 |
|---|---|---|
| **C1** | **Skill、Spec、插件机制均纳入范围**；MCP 维持 ADR 0010 的已落地边界 | 删除「技能路由 / 任务状态库」作为整体非目标的旧口径；改为按权威层级约束 |
| **C2** | **Skill 是模型能力利用的根**；小模型必须严格遵循 `SKILL.md` | 装配时加载完整 `SKILL.md` 与必要 `references`；执行提示包含分步清单；不得跳步、不得自创未声明工具；缺失信息标 `UNKNOWN` |
| **C3** | **Spec 是实施上下文**，不是第二套任务权威 | `requirements` / `design` / `tasks` 可读可改；进度与完成态由内核执行收据投影，Spec 侧只做展示与编辑 |
| **C4** | **插件机制保留** | 只注册声明式扩展点；`manifest.json` / `README.md` 可读可改；写操作提交写意图，网络只经受控检索代理 |
| **C5** | **文本类资产必须可查看、可修改**，不能是黑箱 | `SKILL.md`、`references/`、`scripts/`、Spec 三件套、插件 `manifest` / `README`、MCP `server.json` 均提供查看与编辑入口 |
| **C6** | **内核仍是唯一权威** | 状态、权限、写裁决、资产生命周期、审计留在内核；四类能力不获得绕过通道 |
| **C7** | **同步文档口径** | 本 ADR + `product.md` + `v0-baseline.md` + `README.md`；实现另立 ADR，不得用本 ADR 宣称已实现 |

## 3. 文本资产与编辑语义（`DESIGN` 定型，非新增用户裁定）

- **读取**：文本资产按文件展示，带路径、来源与修改标记；不得只给摘要而隐藏原文。
- **编辑**：真实保存必须生成写意图，由内核仲裁并写入审计；跨会话目录仍硬拒绝。原型中的「演示保存」只更新内存与预览，不写磁盘。
- **版本**：保存时记录内容哈希与修改者/会话；冲突时展示差异，不静默覆盖。
- **脚本**：允许查看与编辑；脚本内容变更后，既有执行授权不自动延续，需重新确认。
- **Spec 任务**：允许编辑 `tasks.md`；但与内核执行收据冲突时，以收据为准并显式提示，不把文本编辑反向写成执行事实。
- **插件 manifest**：保存前做 schema 校验；扩展点、权限、来源发生变化时进入待审查状态，不自动启用。
- **MCP 配置**：`server.json` 可查看；修改 `command` / `args` / `transport` 视为信任变更，必须重新探测并撤销旧授权（延续 ADR 0010 M4 / M5）。

## 4. 与现有文档的同步

| 文档 | 同步内容 |
|---|---|
| [product.md](../product.md) | §2 增加 U15；§3 增加能力扩展边界；§4 扩为七个能力域；§5 删除整体非目标并改为分层约束；§6 登记实现证据边界 |
| [v0-baseline.md](../v0-baseline.md) | 关联 ADR 0011；V0 不做清单拆分 MCP（已落地）与插件 / Skill / Spec（待排期） |
| [README.md](../../README.md) | 「明确不做」与 ADR 索引同步；登记本 ADR |
| [UI 原型](../design/apiarist-ui-prototype.html) | 能力状态改为「已纳入 · 设计期」；增加文本资产查看 / 编辑与 Skill 严格执行约束 |
| 实现 | 仍为 `UNKNOWN`；不得因文档或原型改写为 `FACT` |

## 5. 验收口径

**文档层**

- 本 ADR 与 `product.md`、`v0-baseline.md`、`README.md` 的链接可达，口径一致，不再把 Skill / Spec 整体列为非目标。
- 所有「已落地」表述只指向 MCP（ADR 0010）；Skill / Spec / 插件保持 `DESIGN` / 未实现。

**原型层**

- 能力中心四类能力均显示「已纳入」状态；插件 / Skill / Spec 为 `DESIGN`，MCP 为 `FACT`。
- 四类能力均可打开文本资产、切换文件、查看原文并编辑保存；Skill 展示严格执行约束。

**实现层（后续另立 ADR）**

- 小模型装配测试：完整 `SKILL.md` 进入上下文，分步清单可见，缺失信息标 `UNKNOWN`。
- Spec 投影测试：`tasks.md` 的完成态与内核执行收据一致；手工编辑不回写为执行事实。
- 插件 manifest 校验：非法 schema 拒绝保存；权限/扩展点变更进入待审查。
- 文本保存测试：生成写意图、跨会话拒绝、审计可回读、冲突不静默覆盖。
- MCP 配置变更测试：重新探测、撤销旧授权、拒绝静默沿用。

## 6. 关联

[ADR 0004](0004-session-workspace-and-asset-governance.md) · [ADR 0006](0006-agent-tools-and-permission.md) · [ADR 0010](0010-mcp-client-integration.md) · [product.md](../product.md) · [v0-baseline.md](../v0-baseline.md) · [architecture.md](../architecture.md) · [security.md](../security.md) · [UI 原型](../design/apiarist-ui-prototype.html) · [README](../../README.md)
