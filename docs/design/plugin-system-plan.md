# 插件体系立项规划（2026-12-10）

**状态**：立项规划，未动代码。用户确认后按 §4 分期拆解任务卡，走本仓
「预验证 → 卡 → 派发 → 验收 → 合并」流程；每期收口后按 ADR 0011 C7
另立 ADR 登记实现边界（不得用本文件宣称已实现）。

---

## 1. 立项依据与裁定链

| 依据 | 要点 |
|---|---|
| [ADR 0011](../decisions/0011-skill-spec-plugin-scope.md)（USER 2026-11-24） | C1：Skill / Spec / 插件纳入产品范围；C6：内核仍是唯一权威；边界：三类能力都不是权限层、不获得写句柄 / 默认出网 / 写入裁决权；**实现另立 ADR** |
| [ADR 0015](../decisions/0015-plugin-boundary-and-terminal.md)（USER 2026-11-25，采纳 R13/R14） | D1 内核权威不可插拔；D2 抽屉式收敛；D3 L0 纯数据规则、越权拒绝加载+审计；D4 WASM 暂不启动；D5 不允许覆盖内核；D6 横切透镜；D7 定时归编排；D8 不保留不新建 TUI |
| [R13](../research/open-items/R13-plugin-host-p1-p7.md)（P1–P7 已裁定入 0015 D1–D7） | L0 最小宿主边界：只读固定目录 `plugin.toml` / `policy.toml`，schema 不兼容直接拒绝；不做条件表达式 / 循环 / 外部调用；「声明只是意图，生效范围由内核裁剪」 |
| [ADR 0010](../decisions/0010-mcp-client-integration.md) M3 | MCP V1 只做 stdio，http / OAuth / subscriptions 留 P2，`transport=http` 明确报错 |
| [mcode-absorption-spec](mcode-absorption-spec.md) §3 / §7 | 缓行登记：C6 / C7 / C8（波 3）、D4 / D8（波 4）五项全部标注「随插件体系设计吸收」——本立项是这五项的共同解锁前提 |

## 2. 现状盘点（2026-12-10，main @ e670378，以代码为准）

> 文档口径滞后提示：ADR 0011 仍写「Skill / Spec / 插件均为未实现（UNKNOWN）」，
> 但 capability 层已部分落地。本节按代码事实盘点；收口后需同步文档口径（0011 C7）。

### 2.1 已落地（FACT）

- **能力登记与治理**：`state/capabilities.rs::register_capability`——kind 仅
  `plugin|skill`，scope `builtin|project|user`，source `builtin|local|community|import`，
  登记即过 `validate_manifest`，**默认停用**（FR-CAP-13）；RPC 全套
  `capability/list|get|update|register|enable|contributions`
  （`endpoint/dispatch/capability.rs`，get 带 activate 读 SKILL.md + 审计）。
- **manifest 校验**：`capability/manifest.rs::validate_manifest`（登记期整体拒绝）、
  `parse_command_effect`（effect 与 write/workflow 交叉校验）、
  `is_relative_safe_path`（防越权路径）。
- **装配与效果**：`capability/assemble.rs`（只取 valid+enabled；`resolve_command`
  解析 `/slug`；`command_instruction` 注入本轮 system）；
  `endpoint/prompt/commands.rs` 斜杠分流 → `capability/effect.rs::apply_effect`
  （write-intent → `claim_write_intent`+审计；workflow-action → 建编排 Scope/Task）。
  **装配面是斜杠命令 + system 指令，不进工具面**（工具面归 MCP/tools）。
- **Skill 文档加载**：`capability/plugin.rs::read_skill_document`（SKILL.md ≤256KiB +
  `references/`、`scripts/` 一层目录清单 ≤100 条）；`builtin_skill.rs` 内置
  orchestration skill 落盘 `<data_dir>/skills/` + 常驻注入 system。
- **第一方插件**：`worktree/asset.rs::ensure_worktree_capability`（幂等注册、
  首次默认启用、失败不阻断启动）——声明式插件形态已有生产在用样本。
- **视图插槽**：`VIEW_SLOTS` 4 槽（governance-drawer / inspector / session-sidebar /
  asset-preview，`capability/consts.rs`）；UI 消费端
  `apiarist-view/src/ui/app/contributed_views.rs` 已渲染声明（纯文本只读贡献）。
- **MCP**：stdio 传输 + dual-era 握手 + 延迟披露（双阈值）+ 工具定义 pin（v15）+
  能力租约 C1（acquire / release / 代际栅栏，`mcp/registry/lease`）。
- **Spec 目录**：`knowledge/spec` RPC 已在（`endpoint/dispatch/knowledge_catalog.rs`），
  但完成态投影未接（ADR 0011 C3 的「收据投影」未落地）。

### 2.2 未落地（本立项范围或缺口）

| 缺口 | 定性 |
|---|---|
| 插件代码执行运行时 | **有意不做**，非缺口（0011 边界 + 0015 D3/D4：L0 声明式、无 WASM） |
| `policy.toml` L0 规则引擎 | 未落地（R13 最小宿主边界的规则面） |
| Hooks 生命周期（D4，11 事件面） | 缓行，随本立项 |
| 凭据租约代理（C6） | 缓行，随本立项 |
| MCP http/sse 传输 + OAuth 纪律（C7） | 缓行，随本立项（0010 M3 的 P2） |
| 插件契约工程正式化（C8） | `validate_manifest` 已有，但无 schema 版本迁移、无 test-vectors 库 |
| Mini Apps 双表面打包（D8）+ 插件 UI WebView 沙箱 | 缓行，长期登记 |
| Spec 三件套执行上下文投影 | 未落地（列表已有、收据投影未接） |

## 3. 立项范围与非目标

**范围**：§4 阶段 1–5。

**非目标**（继承裁定，本规划不重开）：

- 插件代码执行 / WASM（0015 D4；L1 触发条件是 0015 未关闭项④，启动须另行裁定）；
- 插件获得写句柄、默认出网、写入裁决权（0011 边界）；
- 插件开放内核权威面：会话状态、权限判定、写意图仲裁、审计、资产执行、
  ACP 单通道（0015 D1）；
- 插件新增一级导航（0015 D2，只注册稳定插槽）；
- TUI（0015 D8 / R14 裁定：不保留不新建，CLI 兜底）。

## 4. 分期拆解与任务卡草案

### 阶段 1：插件契约工程（解锁 C8）

schema 字段集定型是**所有后续阶段的前置**（0015 未关闭项①）。

- 卡草案 P1-C1：`plugin.toml` schema 字段集定型 + `version` 字段与迁移策略
  （不兼容 schema 直接拒绝，R13）；
- 卡草案 P1-C2：validator 强化——越权规则（写句柄 / 出网 / 内核权威面声明）
  检测，拒绝加载 + 审计（R13 / 0015 D3）；
- 卡草案 P1-C3：test-vectors 库——合法 / 非法样例集与回归向量（C8 原文口径）。

### 阶段 2：L0 规则引擎（policy.toml）

- 卡草案 P2-C1：`policy.toml` 只读固定目录加载与解析（纯数据规则：无条件
  表达式 / 循环 / 外部调用）；
- 卡草案 P2-C2：内核裁剪接线——「声明只是意图，生效范围由内核裁剪」（R13）；
- 卡草案 P2-C3：越权规则拒绝加载 + 审计回读用例。

### 阶段 3：Hooks 生命周期（解锁 D4）

- 卡草案 P3-C0（**前置用户裁定**）：fail-open 组合与权限门 fail-closed 的语义
  分工先裁清（缓行登记原文的前置条件）；
- 卡草案 P3-C1：11 事件面清单定型 + hook 声明进 manifest schema（依赖阶段 1）；
- 卡草案 P3-C2：事件面接线 + fail-open 策略实现与测试。

### 阶段 4：凭据租约代理（解锁 C6）

- 卡草案 P4-C1：短时效 token 生命周期 + generation 栅栏（复用 C1 能力租约机制）；
- 卡草案 P4-C2：撤销语义——write-intent / 授权记忆随租约撤销（mcode 详规 §6
  「插件不得直接获得写句柄」的机制承载）。

### 阶段 5：MCP 远程传输（解锁 C7；可与阶段 1–4 并行）

- 卡草案 P5-C1：http/sse 传输实现（rmcp 能力盘点先行；`transport` 校验放开，
  0010 M3 的 P2 兑现）；
- 卡草案 P5-C2：OAuth 纪律——PKCE / 注册降级 / 凭据 0600 存储；
- 卡草案 P5-C3：配置面——`server.json` 修改 `command`/`args`/`transport` 视为
  信任变更，重新探测并撤销旧授权（0011 §3 MCP 配置编辑语义）。

### 长期登记（不排期）

- D8 Mini Apps 双表面打包：WebView 沙箱规划对照；持有成本公式（Eq. 16-17）
  已登记为插件目录预算裁定依据；
- L1 WASM 触发条件（0015 未关闭项④）；
- Spec 三件套收据投影（ADR 0011 C3）；
- 抽屉交互细化（0015 未关闭项②，待 R1 G2）；
- CLI 增强排期（0015 未关闭项③，R14 裁定；独立于插件主线）。

## 5. 解锁关系

| 缓行项 | 解锁阶段 | 缓行登记位置 |
|---|---|---|
| C8 插件契约工程 | 阶段 1 | mcode-absorption-spec §3 波 3 |
| C7 远程 MCP OAuth | 阶段 5 | 同上 |
| C6 凭据租约代理 | 阶段 4 | 同上 |
| D4 Hooks 生命周期 | 阶段 3 | 同上 §3 波 4 |
| D8 Mini Apps | 长期登记 | 同上 |

## 6. 风险与开放问题

1. **L0 schema 字段集与版本迁移**（0015 未关闭项①）：阶段 1 定型，定晚了
   后续所有卡返工；
2. **Hooks fail-open vs 权限门 fail-closed 分工**：阶段 3 前置裁定，未裁清
   不得动工（语义分工不明会制造「hook 失败但权限已放行」的缝）；
3. **抽屉交互待 R1 G2**（0015 未关闭项②）：影响插件视图槽 UX，不阻塞契约阶段；
4. **L1 WASM 触发条件**（0015 未关闭项④）：本规划不启动，触发条件出现时另立 ADR；
5. **文档口径同步**：ADR 0011 的「未实现 UNKNOWN」表述已滞后于 §2.1 的代码事实，
   阶段 1 收口时一并同步（0011 C7 的文档同步义务）。

## 7. 验收口径（继承 ADR 0011 §5 实现层 + R13）

- 小模型装配测试：完整 SKILL.md 进入上下文、分步清单可见、缺失信息标 UNKNOWN；
- manifest 校验：非法 schema 拒绝保存；权限 / 扩展点变更进入待审查、不自动启用；
- 越权规则：拒绝加载 + 审计可回读（R13）；
- 文本保存：生成写意图、跨会话拒绝、审计可回读、冲突不静默覆盖；
- MCP 配置变更：重新探测、撤销旧授权、拒绝静默沿用；
- 工程纪律：每期五门禁全绿、测试只增不减（AGENTS §1/§3）。
