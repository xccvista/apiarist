# V2.20 开发交接

2026-12-17 · 本轮设计定稿；2026-12-19 需求文档复查修订。[交互稿](../design/apiarist-ui-v2.20.html#start) · [图文说明](ui-v2.20.md) · [开发与验收映射](ui-v2-contract.md) · [原生界面现状](ui-specification.md)

> **2026-12-19 复查修订**：① [ADR 0003 D2](../decisions/0003-native-gui-and-reference-only.md) 口径澄清——「不做浏览器视图」限定的是应用壳与 UI 框架，不排除原生壳内的内置浏览器内容页（引擎、隔离与授权见开发指南 O22、NFR-S15），[product.md](../product.md) 与 NFR-M2 已同步；② 开发指南增补 FR-REQ-01–06（需求与交付）、FR-SHELL-11–13（页面标签/内置浏览器/Markdown 分栏）、FR-MODEL-06（项目角色管理）、FR-CAP-05（智能接入）与 O22–O25；③ 契约补齐章节目录对照、V2→FR 映射、当前接口清单，并修正编号简写与交叉引用。

**[K08 持续整备](../research/knowledge-k08-acceptance.md) 已完成单 Spec 内核回放。[K09 多 Spec](../research/knowledge-k09-acceptance.md) 已按 [O20](../decisions/0028-knowledge-sharing.md) 接入内核和本机 RPC。** 已完成 [K00 基线](../research/knowledge-k00-baseline.md)、[K01 产品裁定](../design/tech/19-knowledge-k01.md)、[K02 出处](../research/knowledge-k02-acceptance.md)、[K03 内核预览](../research/knowledge-k03-acceptance.md)和 [K04 发布与恢复](../research/knowledge-k04-acceptance.md)。[K05 原生回读](../research/knowledge-k05-acceptance.md) 已在真实视图基座读取内核回放响应。[K06 新会话](../research/knowledge-k06-acceptance.md) 已对照同轮原生页面和测试提供方实收请求。 [K07 多轮与编排](../research/knowledge-k07-acceptance.md) 已从空库重放 1–22。

[原生知识工作流](../research/knowledge-native-acceptance.md) 已接入会话提案授权、按 Spec 回读、候选审阅、只读引用、旧链接去向和导出确认。[原生联调](../research/knowledge-live-acceptance.md) 已用真实 GPUI 无头视图、WebSocket 内核及回环测试提供方验证从会话提案到跨 Spec 引用与冲突导出。

[原生拆并](../research/knowledge-reshape-acceptance.md) 已按 O20 接入整理页，复用真实内核验证基线冲突、旧版历史与去向。

## 下一阶段

[未归类候选基线](../research/knowledge-inbox-contract.md) 中的 O21 已按 [ADR 0029](../decisions/0029-requirement-sources.md) 完成[需求来源内核与 RPC 联调](../research/requirement-sources-acceptance.md)。已绑定问题的歧义草稿仍留在知识整理。

[原生需求来源](../research/requirement-sources-native.md)已接入主会话与行业页的需求链路。关联只产生提议，禁止自动回填、自动采纳或用正式需求新增接口暂存提议。

[V2-01、V2-02 原生工作台基线](../research/workbench-v2-baseline.md)已复验两项目往返、会话与来源隔离、窄窗入口及重连。[V2-02 窄窗导航](../research/workbench-v2-navigation.md)已完成原生断点和互补入口的无头验证。[V2-01 已有项目只读盘点基线](../research/project-intake-baseline.md)已复验登记写入、备份冲突和骨架失败。[登记冲突与警告](../research/project-registration.md)已接入。按 [ADR 0030](../decisions/0030-project-preview.md) 已接入[本地文件预览与复核](../research/project-preview.md)。后续接原生预览、历史隔离及发布事务，按 P4–P8 完成端到端验证。继续通过 apiarist 编排脱敏校对。

## K00 复验说明

> 在 apiarist 仓库执行知识投影 K00，按 AGENTS.md、文档地图和协作指南工作。先看 docs/design/tech/18-knowledge-current-tree.md §1、§5 的 K00 开工卡与 §6。检查是否已有本卡实测，复用有效证据并补齐缺口。使用隔离数据目录和合成项目，通过现有业务入口复现 S1 定稿、否定、缺证拒绝和 S2 重新派生。逐步记录实际状态、预期差异和可复验命令，整理 22 步回放的证据准备清单与 O17–O19 待决项，形成一份基线报告。不要直接写业务库、修改产品代码、连接真实模型或使用真实项目数据。只在有具体疑问时查对应的 V2.20 章节，保留已有未提交工作。

## K00 怎么验收

1. 记录提交、工作区相关差异、平台和实际使用的构建。核对[原有观察 §2.2](../research/knowledge-current-tree.md)、[W1 裁决](../decisions/0021-knowledge-verdict-w1.md)与[现有入口](../integration/manifest.json)。旧观察只是对照。任何入口缺失都记明限制。
2. 在隔离项目锁定 S1，添加定稿 A 和草稿 B。先回读，再用有冻结哈希的合规证据否定 A。独立重放缺证路径，检查拒绝前后业务状态是否一致。
3. 派生 S2，分别查 S1、S2 和项目概览。每步列出快照状态、总卡数、定稿数、有效确证数、未决项归属、裁决及证据。特别核对已定稿的 A 被否定后如何计数，B 是否仍可从原快照追溯。
4. 按[合成回放数据](../design/tech/fixtures/knowledge-current-tree.jsonl)列出需要准备的来源、证据与断言，区分实测、尚不支持和未测。K00 交付基线与样例准备情况，完整 22 步回放安排在后续卡片。报告只放脱敏结果，真实配置和运行数据留在仓库外。

## 后续顺序

| 顺序 | 需要解决的问题 | 退出条件 |
|---|---|---|
| K01 | [O17–O19](development-guide.md) 分别明确对象身份与出处、当前版发布恢复、模型可见范围 | 每项有裁定、迁移及失败恢复方案。未决项仅阻挡对应实现 |
| K02–K04 | 在一个项目、一份 Spec 内串起证据、有效结论与当前版 | 失效内容不会因重启、重建或迟到结果重新出现 |
| K05–K06 | 原生知识页与新会话使用同一份当前知识 | 对照第 13、15、17、18 步，页面和实际测试请求依次为跨页、未知、跨页、未知，能回看原依据 |
| K07–K09 | 扩展到续聊、编排、持续整备，再按 O20 处理跨 Spec 共享 | 从初始态验证多轮回放，旧上下文与其他项目资料不会混入当前结果 |

**若另开原生 UI 工作线**，从 V2-01、V2-02 开始，先验证新建、接入、切换项目和恢复工作时的状态隔离，再接需求确认与派发。按[完整路径验收](ui-v2.20.md#review)检查同一消息只建一单、同轮只派发一次、退回另起保留原单。内置浏览器内容页的引擎、隔离与授权（O22）与 Spec 脚本授权（O23）单独决策；O22 已由 [ADR 0036](../decisions/0036-embedded-browser-content-page.md) 裁定（2026-12-19 采纳建议、D4 同日修订：CEF 离屏渲染、默认公网 HTTPS 只读、下载默认拒绝、Agent 打开页面无需授权仅记审计、读取逐次授权、不支持操作、Linux P0 先验收），探针 P1–P6 暂缓（待 Linux 环境），通过前未实现；O23–O25 已由 [ADR 0037](../decisions/0037-requirement-lifecycle-and-delivery.md)、[ADR 0038](../decisions/0038-project-role-management.md)、[ADR 0039](../decisions/0039-page-tabs-and-markdown-editing.md) 裁定（2026-12-19 采纳建议），实现卡开出前未实现。离线回放不能替代这些验证。

需要查某个设计为何改变时，再打开[演进记录](../history/ui-v2/README.md)。
