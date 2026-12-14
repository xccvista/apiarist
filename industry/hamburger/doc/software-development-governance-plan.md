---
doc: manual
kind: plan
topic: 文档治理/全流程治理计划
direction: 把 24 个软件开发模板与 L1-L8 粒度阶梯绑定为可执行治理：判级、判据、门禁、编排、看板五件套闭环。
session: governance-plan-20261110
turn: 0
model: handwrite
created: 2026-11-10
status: draft
---

# 软件开发全流程文档治理计划

## TL;DR

- 24 个模板按 L1-L8 粒度阶梯全量判级：8 级承载 16 个正文类模板，8 个横切管理类模板映射为 MX 跨级文档，映射见 §7.1。
- 治理执行沿用既有三层结构（源层 Markdown 原文 → 台账层 SQLite 权威账本 → 投影层可重建视图），状态机 draft→confirmed→revoked 与 {ok, data|error, meta} 封套不变。
- 新增 frontmatter `grade` 键与 W-GRADE 粒度越界门禁（两期实施），看板新增 L 级筛选维度，阶段编排按立项→需求→设计→实现→测试→验收→部署→总结串行、横切文档并行。

## 上下游契约

| 项 | 内容 |
|---|---|
| 上游输入 | governance-doc.template.md（粒度阶梯唯一权威、三锚点、§11.0 键表）、templates/ 下 24 模板、src/gov/engine.mjs 既有门禁（W-FM/W-CLASS/W-UNKNOWN/E-UNKNOWN/W-RTM）、看板六维筛选 |
| 产出承诺 | 24 模板×L 级映射表、每级必须判据与越界禁止的机器可查清单、阶段编排图、W-GRADE 门禁设计、实施路线与验证方案 |
| 下游消费 | 看板（grade 维度筛选）、门禁脚本（W-GRADE 扫描器）、写作执行者（判级自检）、裁定人（例外升级） |
| Unknown 影响 | 3 篇模板判级待裁定（U-1/U-2/U-3），W-GRADE 一期检查范围待拍板（D-1）；不影响映射表与编排先行落地 |

## 0. 目标（Goal）

把分散在 24 个模板中的写作要求收敛为一条可机器执行的治理链：任何一份软件文档进入源层时即完成判级（grade），判级决定其必须判据与越界禁止，门禁扫描拦截越界内容，台账记录状态流转，看板按 L 级与既有六维联合筛选。成功判据：全库文档 100% 有判级；越界内容在入账时被 W-GRADE 拦截；每阶段产物满足该级判据才可确认（confirmed）。

**范围与非范围**：

| 范围 | 在本文内 | 不在本文内 |
|---|---|---|
| 文档 | 24 个模板的全部产出文档 | 模板正文自身的重写 |
| 机制 | 判级、门禁、编排、看板集成 | 台账存储结构变更、状态机变更 |
| 人员 | 写作者、评审者、裁定人 | 组织架构与角色授权体系 |

## 1. 决策（Decision）

- D-DEC-01：粒度分级唯一权威为 governance-doc.template.md 固化的 L1 能力级→L8 记录级阶梯，本文不另立判据，只做映射与机器化。
- D-DEC-02：24 个模板全量映射：16 个正文类模板按阶梯落级；8 个横切管理类模板（RTM、QA 计划、CM 计划、开发计划、部署计划、用户手册、ADR、任务书）映射为 MX 跨级文档，判据按其服务对象所在级别继承。
- D-DEC-03：治理基础设施不变：源层 append-only、状态变更仅在台账层、投影层可丢弃重建；非法迁移 E-STATE-001、Unknown 五元组门禁、RTM 键链路门禁全部保留。
- D-DEC-04：frontmatter 白名单新增 `grade` 键（取值 L1-L8 或 MX），缺省回落规则 = 按模板映射表推断，回落时产生 W-GRADE-000 提示而非错误。
- D-DEC-05：W-GRADE 越界检查两期实施：一期做确定性正则可查项（禁接口字段、禁伪代码、禁"详见代码"、用例步骤结构、阈值默认值、编号+读数），二期做跨文档一致性（判据引用键是否存在于键表）。

## 2. 结论（Conclusion）

| 编号 | 结论 | 证据/依据 | 置信度 |
|---|---|---|---|
| C-01 | 24 个模板可无遗漏映射到 L1-L8+MX，16 正文类覆盖 8 级全部层级，8 横切类继承服务对象判据 | templates/ 目录盘点 + §7.1 映射表 | FACT |
| C-02 | 阶梯判据已具备机器化条件：8 级判据均可拆解为确定性正则/结构检查项，一期可覆盖约 70% 检查点 | governance-doc.template.md L1-L8 判据行逐条拆解（§7.3） | FACT |
| C-03 | 既有门禁引擎（scanSource 多源、SQLite 台账、33 项测试基线）可直接承载 W-GRADE 与 grade 维度，无需存储结构变更 | engine.mjs 门禁注册点、tests/ 33/33 通过 | FACT |
| C-04 | 当前缺口为三项：frontmatter 无 grade 键、无粒度越界扫描器、阶段编排未机器化 | §4 探查 | FACT |
| C-05 | 3 篇模板判级存在合理歧义（验收报告、任务书、用户手册），按 MX 或升级裁定处理，不阻塞一期实施 | §11 U-1/U-2/U-3 | INFERENCE |

## 3. 需求分析与需求澄清

**功能性要求**：

- FR-G1 模板判级：每份按模板产出的文档在 frontmatter 声明 grade，缺省按 §7.1 映射回落。
- FR-G2 越界拦截：入账扫描时按判级执行越界禁止检查，命中输出 W-GRADE-0xx，阻断 confirmed。
- FR-G3 判据自检：每级"必须判据"转为自查清单，写作者提交前逐条勾验。
- FR-G4 阶段编排：按 §6 流程串行推进，上游产出承诺未确认前，下游模板产出不得 confirmed。
- FR-G5 看板集成：看板新增 L 级筛选维度，与主题/专题/业务域/业务对象/逻辑实体/属性六维联动。
- FR-G6 例外裁定：判级歧义文档走 Unknown 五元组升级，裁定结果回写 frontmatter 并记 ADR。

**非功能性要求**：

- NFR-G1 性能：全量 rebuild（116+ 文件、含 W-GRADE 扫描）≤ 5s（当前实测基线约 1-2s）。
- NFR-G2 可扩展：新增模板只需登记映射表条目，不改引擎核心。
- NFR-G3 封套一致：W-GRADE 错误码走统一 {ok, data|error, meta} 封套与 E- 前缀硬门禁语义。

**需求澄清记录**：

- Q-G1：验收报告是"判据级"还是"记录级"？→ 评审意见：验收报告以读数+归因为主体应归 L8，但其含验收阈值判定故可 argued L7；转 U-1 裁定。
- Q-G2：开发任务书含任务拆分与键引用，判 L5 还是 MX？→ 转 U-2。
- Q-G3：用户手册无判据属性，是否纳入阶梯？→ 评审意见：MX 处理；转 U-3 备案。

## 4. 环境情况与情况探查

**既有资产**：

- 模板：templates/ 下 24 个 .md（含基准模板 governance-doc.template.md），按 GJB 438C/GB/T 8567、ISO/IEC/IEEE 29148/829/730/1063、Nygard ADR、立项可研大纲定制正文，统一 frontmatter 10 键、三锚点、Claims/Unknown/来源节、上下游契约节、§11.0 键表。
- 粒度阶梯：基准模板固化 L1→L8，每级含"必须判据"与"越界禁止"两列，另固化覆盖率基线（单元 80%/70%、需求全量覆盖 ≥95%）。
- 引擎：scanSource 支持多源目录（plans,research 已上线）；门禁含 W-FM-001/002、W-CLASS-001、Unknown 五元组（W-UNKNOWN-001~004、E-UNKNOWN-001/002/003）、RTM 键链路（W-RTM-001/002/003）；台账 SQLite WAL，事件带全局水位；看板 7391 端口，六维筛选+点击详情+拖拽裁定。
- 测试基线：33/33 通过（状态机、幂等收据、G-D4 护栏、Unknown、RTM、MCP stdio）。

**缺口**：

- G1：frontmatter 白名单无 grade 键，判级信息无处落。
- G2：无粒度越界扫描器，L 级"越界禁止"列停留在人工约定。
- G3：阶段编排（上游确认→下游放行）未机器化，目前仅靠人守。

## 5. 实现目标（功能 / 性能要求与意图）

- 一期（判级落地）：grade 键入白名单并迁移存量文档；看板加 L 级维度；W-GRADE-000 缺省回落提示上线。
- 二期（越界门禁）：W-GRADE-001~006 六类确定性检查上线，confirmed 前置校验。
- 三期（编排机器化）：阶段放行规则入台账（E-GATE 事件），下游 confirmed 被上游未确认阻断时返回 E-GATE-001。
- 意图：写作要求从"模板里的说明文字"升级为"账本里的可执行判据"，判据违例不再依赖人工发现。

## 6. 过程与流程

**单文档治理流**：

```mermaid
flowchart LR
  A[写作者按模板产出] --> B[frontmatter 声明 grade]
  B --> C{W-GRADE 越界扫描}
  C -- 命中 --> D[整改后重扫]
  C -- 通过 --> E[入台账 draft]
  E --> F[评审裁定]
  F --> G[confirmed]
  F -- 驳回 --> A
  G --> H[投影重建+看板可见]
```

**阶段编排（串行主线 + 并行横切）**：

```mermaid
flowchart TD
  P1[L1 立项：项目建议书+可研] --> P2[L2 需求：SRS+产品规格]
  P2 --> P3[L3 概要设计]
  P3 --> P4[L4 契约：接口设计+库表设计]
  P4 --> P5[L5 详细设计]
  P5 --> P6[L6 测试规格：用例]
  P6 --> P7[L7 判据：测试计划+单测]
  P7 --> P8[L8 记录：测试报告+验收报告+变更记录+总结报告]
  MX[MX 横切：RTM/QA/CM/开发计划/部署计划/ADR/任务书/用户手册] -.全程并行.-> P1 & P2 & P3 & P4 & P5 & P6 & P7 & P8
```

各阶段契约：上游产出的键（FR/IF/TBL/TC 等）经 §11.0 键表被下游消费，RTM 全程维护断链清单；每阶段放行条件 = 上游阶段至少一篇核心模板 confirmed 且 W-RTM 无新增 W-RTM-001。

## 7. 详细说明（概念与规则）

### 7.1 24 模板 × 粒度阶梯映射总表

| 级别 | 模板 | 必须判据（继承基准模板） | 越界禁止 |
|---|---|---|---|
| L1 能力级 | project-proposal、feasibility-analysis | 每功能一句话+关键指标 | 接口、字段、模块划分 |
| L2 行为级 | software-requirements-spec、software-product-spec | 一条需求=一个可独立验证行为+验证方法 | 实现方案、伪代码 |
| L3 模块级 | overview-design | 模块职责≤3 句，接口到签名级 | 函数体、字段级实现 |
| L4 契约级 | interface-design、database-design | 字段名+类型+校验规则+错误码 | 省略约束、省略异常分支 |
| L5 单元级 | detail-design | 单元唯一 ID+参数表+处理流程+异常边界 | "详见代码"式留白 |
| L6 操作级 | test-specification | 每步=一个操作+一个可观察预期 | "验证功能正常"式笼统预期 |
| L7 判据级 | test-plan、coding-unit-test | 阈值量化（覆盖率/缺陷密度/恢复时间给默认基线） | 无默认值的"由填写者自定" |
| L8 记录级 | test-report、acceptance-report*、version-change-log、project-summary-report | 每条=编号+读数/事实+归因 | 无编号、无读数的定性描述 |
| MX 跨级 | requirement-trace-matrix、quality-assurance-plan、configuration-management-plan、development-plan、deployment-plan、decision-record、development-task-book*、user-manual* | 判据继承其服务对象所在级：RTM 继承全级键链路、QA/CM 继承流程判据、ADR 继承被裁定文档级、部署计划继承 L7 运行判据、用户手册继承 L6 操作粒度 | 继承对应级的越界禁止 |

\* 判级存在歧义，转 §11 U-1/U-2/U-3 裁定，裁定前按本表执行。

### 7.2 MX 横切文档治理规则

- MX 文档必须在 frontmatter 用 `grade-serves` 键声明其服务的目标级（如 RTM：L1-L8），门禁按目标级集合检查其内容边界。
- RTM 沿用既有 W-RTM 三门禁；ADR 沿用 decision-record 模板的 Nygard 结构，其结论回写被裁定文档的 frontmatter。

### 7.3 W-GRADE 越界检查项（一期六类，全部确定性可查）

- W-GRADE-001 禁接口字段：L1/L2 文档正文出现字段定义句式（`字段名: 类型` 行、DDL 片段）。
- W-GRADE-002 禁伪代码/实现方案：L2 文档出现 if/for/return 代码围栏或伪代码关键词。
- W-GRADE-003 禁留白：L5 文档出现"详见代码/略/同上"式占位。
- W-GRADE-004 用例结构：L6 用例步骤缺"操作+可观察预期"两列结构。
- W-GRADE-005 阈值默认值：L7 出现"由填写者自定/自行确定"且无默认基线数值（基线：覆盖率 80%/70%、需求覆盖 ≥95%）。
- W-GRADE-006 记录结构：L8 记录条目缺编号或读数（编号正则 + 数值/哈希/文件引用检测）。
- 附带 W-GRADE-000：grade 缺失，按映射表回落并提示。
- 豁免规则：代码围栏与 <占位符> 豁免（对齐 RTM 门禁既有豁免口径）；mermaid 围栏豁免。

### 7.4 frontmatter 扩展

- 白名单新增：`grade`（L1-L8|MX）、`grade-serves`（仅 MX 必填，L 级列表）。
- W-FM-002 白名单外字段检查同步扩展；存量 116 文件按映射表批量迁移，迁移不改原文语义（仅 frontmatter 加键）。

### 7.5 看板集成

- 卡片元行新增 L 级徽标；顶部筛选条新增"L 级"维度，与既有六维联动（取交集）。
- /api/board 的 dims 增加 grades 数组，cards 携带 grade 字段。

### 7.6 阶段放行与 Unknown 联动

- 阶段放行规则记为台账事件（E-GATE，watermark 递增），违规放行返回 E-GATE-001。
- 判级歧义走 Unknown 五元组（编号 U-x、阻塞对象、责任人、关闭条件、最迟关闭日期），超期触发 E-UNKNOWN-001 硬门禁，判级未裁定的文档不得 confirmed（对齐 E-UNKNOWN-003 精神）。

## 8. 验证方案与可行性论证

- V-G1 门禁单测：W-GRADE-000~006 各配正例/反例（复用 tests/ 目录模式），目标新增 ≥14 项，全量通过。
- V-G2 全库演练：对 plans+research 116 文件执行判级回落，统计分布并人工抽验 5 篇（含 1 篇歧义文档）。
- V-G3 看板验证：L 级筛选与六维交集正确；confirmed 卡片在越界命中时被拒绝（E-STATE-001 语义扩展验证）。
- V-G4 性能验证：全量 rebuild 计时 ≤5s，不达标则对 W-GRADE 正则做预编译优化。
- V-G5 回归验证：既有 33 项测试全部通过，claimId 无漂移（首目录无前缀规则不受影响）。

## 9. 主张（Claims）

```claim
op: assert
key: governance.grade-ladder-authority
type: fact
topic: 文档治理/全流程治理计划
scope: implementation=governance-doc.template.md 粒度阶梯节
statement: L1-L8 阶梯与每级必须判据、越界禁止已在基准模板固化，本文只做映射与机器化，不另立判据。
verify: 基准模板 L1-L8 表逐条回读
support: §1 D-DEC-01、§4 既有资产
```

```claim
op: assert
key: governance.template-mapping-complete
type: inference
topic: 文档治理/全流程治理计划
scope: dataset=templates/ 24 模板
statement: 16 个正文类模板恰好覆盖 L1-L8 全部八级（每级 1-4 篇），8 个管理类模板可归 MX 继承判据，映射无遗漏。
verify: §7.1 映射表逐项对照模板目录
support: §2 C-01
```

```claim
op: assert
key: governance.grade-gate-feasibility
type: inference
topic: 文档治理/全流程治理计划
scope: implementation=W-GRADE 门禁
statement: 阶梯越界禁止列可拆解为六类确定性检查项，一期覆盖率约七成，其余为跨文档一致性检查留待二期。
verify: §7.3 检查项逐条与阶梯判据对照
support: §2 C-02
```

```claim
op: assert
key: governance.infrastructure-ready
type: fact
topic: 文档治理/全流程治理计划
scope: implementation=src/gov/engine.mjs; src/web/server.mjs
statement: 多源扫描、SQLite 台账、状态机护栏与 33 项测试基线已就绪，grade 键与 W-GRADE 可在现有注册点内实现，无需存储结构变更。
verify: engine.mjs 门禁注册点回读 + tests 33/33
support: §2 C-03、§4 环境探查
```

```claim
op: assert
key: governance.stage-gate-dependency
type: fact
topic: 文档治理/全流程治理计划
scope: implementation=阶段编排
statement: 阶段放行条件可归约为键依赖检查：下游模板消费的键必须在上游已 confirmed 文档中登记，该检查与既有 W-RTM 键链路同源。
verify: §6 阶段契约与 §11.0 键表对照
support: §6、§7.6
```

## 10. 边界与风险

| 场景 | 是否成立 | 说明/规避方式 |
|---|---|---|
| 同一文档跨级（如可研含接口附录） | 成立 | 附录显式降级标注，门禁按节判级；无法标注的按整档最高级从紧检查 |
| 正则误报（正文引用反例） | 成立 | 豁免代码围栏/<占位符>/mermaid；误报走门禁豁免登记，不做静默放行 |
| 模板与实际产出漂移 | 成立 | 映射表以模板文件为唯一锚，模板变更须同步修订本文 §7.1 并记 ADR |
| 存量迁移破坏 claimId | 不成立 | grade 仅加 frontmatter 键，不进 claimId 计算；迁移后跑 33 项回归 |
| 判级歧义悬而未决 | 成立 | U-1/U-2/U-3 设最迟关闭日期，超期按 E-UNKNOWN-001 阻断 confirmed |

## 11. Unknown 与未决策项

**未决 Unknown**：

| 编号 | Unknown 项 | 阻塞对象 | 责任人 | 关闭条件 | 最迟关闭日期 |
|---|---|---|---|---|---|
| U-1 | acceptance-report 判 L7 还是 L8 | §7.1 映射表冻结、W-GRADE-006 检查范围 | 用户 | 用户裁定并在 ADR 登记 | 2026-11-17 |
| U-2 | development-task-book 判 L5 还是 MX | §7.1 映射表冻结 | 用户 | 同上 | 2026-11-17 |
| U-3 | user-manual 是否纳入 MX 并强制 grade-serves=L6 | §7.1 映射表冻结、frontmatter 迁移脚本 | 用户 | 同上 | 2026-11-17 |

**未决策项（需用户拍板）**：

| 编号 | 待决问题 | 候选方案 | 阻塞了什么 | 需要谁裁定 | 期望裁定时间 |
|---|---|---|---|---|---|
| D-1 | W-GRADE 一期是否含 W-GRADE-004（用例结构检查） | a) 含（六项全上）；b) 先上五项，用例结构随测试模板一起评审 | 一期范围与测试工作量 | 用户 | 一期开发前 |
| D-2 | 阶段放行是否一期就做机器阻断（E-GATE-001） | a) 一期仅提示（W-GATE-001）；b) 一期即硬阻断 | 三期是否提前 | 用户 | 二期完成前 |

**已关闭项**：

| 编号 | 问题 | 关闭结论 | 关闭日期 |
|---|---|---|---|
| C-1 | 治理基础设施是否需要变更以承载判级 | 不需要：grade 走 frontmatter 白名单扩展，状态机/封套/存储全部复用 | 2026-11-10 |

## 12. 来源

- templates/governance-doc.template.md（粒度阶梯、三锚点、键表、上下游契约节）
- templates/ 下 23 个流程模板（映射对象）
- src/gov/engine.mjs、src/web/server.mjs（既有门禁与看板实现）
- tests/（rtm-gate、unknown-gate、web-kanban、mcp-stdio，33 项基线）
- plans/、research/ 存量文档（116 文件、327 claims，迁移对象）
