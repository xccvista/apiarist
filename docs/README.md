# 文档地图与证据规则

**先确定问题，再读取材料。** 本页负责分流，不重复定义需求。用户从 [README](../README.md) 开始，贡献者读[协作指南](../CONTRIBUTING.md)，模型先读 [AGENTS](../AGENTS.md)。不要把整个 docs 目录、历史卡片或评审报告默认塞进上下文。

| 要回答的问题 | 主入口 | 适用范围 |
|---|---|---|
| 如何安装、配置、运行？ | [运行手册](operations.md) | 当前构建入口、数据与排障，不发布私有设置 |
| 做什么、不做什么？ | [产品边界](product.md) → [决策记录](decisions/) | 用户裁定与有效 ADR；U 编号是可追溯原话，须看后续改判 |
| 已有哪些需求和实现依据？ | [需求与开发指南](requirements/development-guide.md) | 现行 FR、NFR、开放问题、开发落点与验证；唯一编号定义处 |
| 当前桌面怎么操作？ | [原生界面基线](requirements/ui-specification.md) | GPUI 控件、稳定键、原生测试入口；不是新布局要求 |
| V2 应该怎样做？ | [V2 产品与开发明细](requirements/ui-v2-contract.md) → [交互稿](design/apiarist-ui-v2.html) | 目标、迁移、交互反例、视觉验收；演示值不得成为默认值 |
| 代码边界与接口是什么？ | [架构](architecture.md) · [安全](security.md) · [技术分册](design/tech/README.md) · [集成](integration/README.md) | 查对应域、有效决策和实际实现；机器目录见 [manifest](integration/manifest.json) |
| 如何拆卡和验收？ | [协作与编排](../CONTRIBUTING.md) · [Rust 测试规范](design/rust-test-authoring-spec.md) | 先列用例，后实施；测试证据与设计验收分开 |

## 冲突怎么裁决

- **现状 FACT**：以指定提交、平台、配置下的实现与可重复观察为依据。报告记录版本、前置、动作、实际结果和限制。命令存在不等于链路通过，历史实测只对当时有效。无法复核写 UNKNOWN。
- **目标 DESIGN**：最新明确用户裁定和有效 ADR 约束应做什么；按现行 FR/NFR 和 V2 ID 拆任务。原型补交互细节，不授予权限。原生和目标不同先登记差异，不能拿一方覆盖另一方。
- **未决 OPEN / 示例 DEMO**：不补造接口、阈值、模型名、测试数或上线日期。冲突未决时写出可选行为、影响与待决定者，不直接改代码。
- **变更顺序**：决策变化 → 补 ADR 与受影响的产品边界；需求变化 → 更新指南与 V2 对应条目；实现变化 → 更新现状、验证、运行或集成说明。编号不复用，取消项注明替代关系。验收报告与失败记录留在对应批次，不追加到入口。

常见冲突：平台按 [0023 D9](decisions/0023-portable-portal-form.md) 更新 [0012](decisions/0012-ubuntu-26-platform-pivot.md)；关窗看 [0007](decisions/0007-view-kernel-lifecycle.md) 的内核归属；知识裁决看 [0021](decisions/0021-knowledge-verdict-w1.md)，不从 W1 推出 W2；角色分派看 [0022](decisions/0022-model-pairing.md)，不从截图挑模型。

## 历史资料：仅按需追溯

- [早期需求](requirements/apiarist-requirements.md) 的 FR 与现行 FR **同号可能不同义**。旧资料只按文件、章节、原句引用，不能以编号自动合并。旧交互稿 `design/apiarist-ui-prototype.html` 与 `rust-gui-nsh-gpui-2026.html` 不作 V2 输入。
- `blueprint.md`、`v0-baseline.md` 是历史范围；[MVP 基线](mvp-baseline.md) 只复用场景，不沿用结果和待办优先级。`design/session-tab-*`、拆分清单、缺口表、吸收计划、任务台账、`design/proposals/` 记录过程，不是待执行指令。需要查门禁豁免依据时按条目定位，不加载整部台账。
- `research/`（含 probes、open-items、上游分析）仅作有日期的证据和研究；行业包样例、脚本夹具、旧卡片不是产品默认值。ADR 保留原文和编号，失效部分按后续裁定解释。
