# 变更文档索引

本页只做**变更路由**：查某次改判、设计变更或历史演进的依据时从这里进入；现行需求、操作与实现仍以 [文档地图](../README.md) 指向的文档为准。不要把旧版本、研究记录或验收快照直接当成当前约束。

## 1. 决策记录（ADR）

决策变化以 [docs/decisions/](../decisions/) 下的 ADR 为准，编号不复用、原文不重写；失效部分由后续 ADR 解释。

### 产品边界、平台与宿主

- [ADR 0001 范围收敛与归档](../decisions/0001-scope-and-archive.md)
- [ADR 0002 宿主与协议路线](../decisions/0002-host-and-protocol.md)
- [ADR 0003 原生 GUI 与 Windows 单一目标](../decisions/0003-native-gui-and-reference-only.md)
- [ADR 0005 视图框架改用 GPUI + GPUI Kit](../decisions/0005-ui-framework-gpui-kit.md)
- [ADR 0012 目标平台转为 Ubuntu 26.04](../decisions/0012-ubuntu-26-platform-pivot.md)
- [ADR 0023 便携（portal）形态](../decisions/0023-portable-portal-form.md)
- [ADR 0036 内置浏览器内容页：引擎、隔离与授权（O22）](../decisions/0036-embedded-browser-content-page.md)（已接受 2026-12-19；D4 同日修订）
- [ADR 0039 页面标签与 Markdown 分栏编辑契约（O25）](../decisions/0039-page-tabs-and-markdown-editing.md)（已接受 2026-12-19）

### 内核、会话、执行与接入

- [ADR 0004 会话工作区与资产治理](../decisions/0004-session-workspace-and-asset-governance.md)
- [ADR 0006 Agent 工具、目录绑定与授权分级](../decisions/0006-agent-tools-and-permission.md)
- [ADR 0007 视图与内核生命周期绑定](../decisions/0007-view-kernel-lifecycle.md)
- [ADR 0008 工具调用契约档位](../decisions/0008-tool-call-profile-strata.md)
- [ADR 0009 消息复制与选区复制](../decisions/0009-view-copy-and-selection-copy.md)
- [ADR 0010 MCP 作为可选工具来源](../decisions/0010-mcp-client-integration.md)
- [ADR 0014 产品语义与生命周期基线](../decisions/0014-product-semantics-baseline.md)
- [ADR 0016 数据治理、审计、加密与备份](../decisions/0016-data-governance-audit-encryption-backup.md)
- [ADR 0017 审计导出与容量告警](../decisions/0017-audit-export-and-alerts.md)
- [ADR 0019 worktree 多 agent 协作隔离](../decisions/0019-worktree-multi-agent-collaboration.md)
- [ADR 0020 Agent 执行 API 统一](../decisions/0020-agent-execution-api.md)
- [ADR 0022 模型配对策略](../decisions/0022-model-pairing.md)
- [ADR 0032 对外 Agent 服务](../decisions/0032-external-agent-service.md)
- [ADR 0037 需求生命周期、修订轮次与交付检查（O23）](../decisions/0037-requirement-lifecycle-and-delivery.md)（已接受 2026-12-19）
- [ADR 0038 项目角色管理：角色目录、修订冻结与停用（O24）](../decisions/0038-project-role-management.md)（已接受 2026-12-19）
- [ADR 0033 本地双模型委派与单飞闸门](../decisions/0033-local-model-delegation-routing-and-single-flight.md)（D1/D2 有效；D3/D4 由 ADR 0035 修订）
- [ADR 0035 本地模型 fleet 波次并发语义](../decisions/0035-local-model-fleet-wave-concurrency.md)（并发上限与模型互斥的固定实现由 ADR 0040 规则化）
- [ADR 0040 模型目录、显式路由与规则化并发约束](../decisions/0040-model-catalog-and-explicit-routing.md)（已接受 2026-12-21）

### 能力、资产与知识

- [ADR 0011 Skill / Spec / 插件范围](../decisions/0011-skill-spec-plugin-scope.md)
- [ADR 0013 资产治理基线](../decisions/0013-asset-governance-baseline.md)
- [ADR 0015 插件边界与终端入口](../decisions/0015-plugin-boundary-and-terminal.md)
- [ADR 0018 第一方意图识别默认启用](../decisions/0018-first-party-intent-default-on.md)
- [ADR 0021 知识真值裁决 W1](../decisions/0021-knowledge-verdict-w1.md)
- [ADR 0024 知识投影以问题当前答案为主入口](../decisions/0024-knowledge-current-tree.md)
- [ADR 0025 问题身份、出处与采纳](../decisions/0025-knowledge-identity.md)
- [ADR 0026 当前版发布与恢复](../decisions/0026-knowledge-publication.md)
- [ADR 0027 共享读取与模型可见范围](../decisions/0027-knowledge-visibility.md)
- [ADR 0028 多 Spec 引用、拆并与导出](../decisions/0028-knowledge-sharing.md)
- [ADR 0029 未归类需求来源](../decisions/0029-requirement-sources.md)
- [ADR 0030 已有项目只读盘点与采纳](../decisions/0030-project-preview.md)
- [ADR 0031 已有项目资料保留与首次发布](../decisions/0031-project-intake.md)
- [ADR 0034 跨宿主 Agent Skill 目录](../decisions/0034-host-neutral-agent-skills.md)

### 常见改判直达

- 平台目标：[ADR 0023 D9](../decisions/0023-portable-portal-form.md) 修订 [ADR 0012](../decisions/0012-ubuntu-26-platform-pivot.md)。
- 关窗与内核生命周期：[ADR 0007](../decisions/0007-view-kernel-lifecycle.md)。
- 知识裁决：[ADR 0021](../decisions/0021-knowledge-verdict-w1.md)（W1，不据此推出 W2）。
- 角色分派：[ADR 0022](../decisions/0022-model-pairing.md)。
- 本地模型委派落地（角色绑定优先 / 内置角色 prompt）：[ADR 0033](../decisions/0033-local-model-delegation-routing-and-single-flight.md)；D3/D4 并发语义由 [ADR 0035](../decisions/0035-local-model-fleet-wave-concurrency.md) 修订（radiance fleet：每波次/DAG 同级只用一个模型，波次内并发最多 8，不同模型互斥分波）。
- 跨宿主 skill 目录（`.agents/skills/` 唯一真相源 + 宿主适配）：[ADR 0034](../decisions/0034-host-neutral-agent-skills.md)。
- 内置浏览器内容页与原生应用壳的边界：[ADR 0003 D2 口径澄清（2026-12-19）](../decisions/0003-native-gui-and-reference-only.md)。D2 限制的是应用壳与 UI 框架不以浏览器 / WebView 承载，不排除原生壳内的内置浏览器内容页；内容页引擎、隔离与授权见[开发指南 O22](../requirements/development-guide.md)。
- 内置浏览器内容页的引擎与授权：[ADR 0036](../decisions/0036-embedded-browser-content-page.md)（已接受 2026-12-19；D4 同日修订）——CEF 离屏渲染（OSR）；默认公网 HTTPS 只读，拒绝回环 / 内网 / 本地文件；下载默认拒绝、逐次审批；Agent 打开页面无需授权、仅记审计，读取当前页逐次授权、不支持操作；Linux P0 先验收；探针 P1–P6 暂缓（待 Linux 环境），通过前不实现 FR-SHELL-12。
- 需求生命周期与交付检查：[ADR 0037](../decisions/0037-requirement-lifecycle-and-delivery.md)（已接受 2026-12-19）——独立需求聚合；五态 + 结构化决定；补证轮次 +1、改范围修订 +1 且轮次 +1、不跨轮继承；交付检查首期含文件齐备 + 强制项 + 豁免，脚本授权与 Hook 后置；RPC 沿用 `chain/` 前缀。
- 项目角色管理：[ADR 0038](../decisions/0038-project-role-management.md)（已接受 2026-12-19）——项目级 `project_roles` 表，内置角色按项目 seed 副本；任务冻结 `role_id` / `role_revision` / `effective_model` / `model_source`；扩展 `orchestration/roles/*`；旧 `orch.roleBindings` 兼容只读并迁移。
- 页面标签与 Markdown 编辑：[ADR 0039](../decisions/0039-page-tabs-and-markdown-editing.md)（已接受 2026-12-19）——视图持页面状态（`view-state.json` v2）+ 内核持文件与冲突契约；资产 id 作文件标识；新增 `asset/read`（带摘要）与 `asset/save`（带 `expected_hash`）；首期不跨重启。

## 2. 历史演进与过程记录

- [UI 演进记录](../history/ui-v2/README.md)：V2 至 V2.20 迭代、审查快照与修复对照；仅在比较或追溯时读取。
- [旧版需求](../requirements/apiarist-requirements.md)：与现行 FR 可能同号不同义，只能按文件、章节、原句引用。
- [产品边界与裁定档案](../product.md)、[blueprint.md](../blueprint.md)、[v0-baseline.md](../v0-baseline.md)、[mvp-baseline.md](../mvp-baseline.md)：保留历史表述与旧范围，不继承结果或待办优先级。
- 设计与过程台账（`docs/design/` 下 `*plan*`、`*gap*`、`*tasks*`、`*absorption*` 等）与 `docs/research/` 的调研、probes、验收快照：记录过程证据，不是待执行指令；按条目取依据，不整部加载。
- 最近实现批次的验收与交接：[对外 Agent 服务验收](../design/agent-service-acceptance.md)、[Agent 服务交接包](../handoff/agent-service/README.md)、[知识验收记录目录](../research/)。

## 3. 维护约定

1. 发生裁定变化：新增或修订 ADR，并更新受影响的需求、产品边界与现行文档。
2. 本索引只补 ADR 链接与必要的直达路由，不在 [README](../../README.md) 或[文档地图](../README.md) 展开单次变更细节。
3. 历史快照保留原文；被取代的结论由后续 ADR 指向，不静默改写旧文件。
4. 验收报告与失败记录留在对应批次目录，入口页只保留可追溯链接。