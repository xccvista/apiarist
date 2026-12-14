# spec 契约层与软件生命周期角色 Skill 层：缺口分析与调研报告

> 日期：2026-11-13　状态：调研报告（工作草稿，未改任何治理状态、未新增门禁、未修改台账）
> 标注纪律：**FACT** = 现场回读或可复跑读数；**INFERENCE** = 基于读数的判断与建议；**UNKNOWN** = 未验证 / 需裁定。
> 范围：只做现状盘点、外部调研与目标结构设计；不实施、不安装依赖、不创建权威目录、不修改 `gov-data/`。

---

## 0. 结论先行（TL;DR）

1. **缺的不是「再写 24 份文档」，而是两类性质不同的资产**：`spec` 是「目标合同」（MUST / 不得 + 稳定条款 ID + 门禁映射），`role skill` 是「角色执行包」（谁、在哪个阶段、按什么判据、产出什么、失败怎么退）。现有 24 个模板回答的是「文档长什么样」，无法替代其中任何一类。（INFERENCE）
2. **spec 不是从零缺失，而是「实体被迁出、引用仍悬空」**：当前项目内无 `plans/specs/` 目录，但 `src/mcp/server.mjs`、`src/mcp/governance.mjs`、`scripts/probe-model-governance.mjs` 与治理草稿共 6+ 处引用其中的 `interface-contracts.md` / `host-deployment.md` / `README.md`；7 份规格（965 行）仍完整保存在备份目录 `D:/codes/_hamburger-cleanup-backup-20261111/plans/specs/`。（FACT）
3. **项目内 0 个自有 `SKILL.md`**；`reference/mcode-stack-main/` 下 17 个 SKILL.md 是外部参考，不是本项目资产。角色只在治理计划中以「写作者 / 评审者 / 裁定人」三个抽象词出现，且该计划明确把「组织架构与角色授权体系」列为非范围。（FACT）
4. **建议采用三层正交模型 + 5 个 skill**：职责域角色（8）／权限主体（4）／状态裁定角色（3）分离；spec 放独立目录并配零模型调用的确定性校验器；skill 按「可判定的门禁动作」聚合成 5 个，不按角色一对一铺开。（INFERENCE，依据 §3 实测红线与 §4 外部调研）
5. **实施前必须先收口三套并存的阶段口径**（24 模板 / L1–L8 + P1–P8 / 看板 7 阶段 `STAGES`），否则角色与模板的绑定轴无法确定。（FACT + INFERENCE）

---

## 1. 口径校准：先纠正「24 个阶段」

用户表述为「覆盖了软件开发流程中的 24 个阶段」。回读仓库后，实际存在的是四套不同的轴，其中没有一套是「24 阶段」：（FACT）

| 轴 | 实体 | 数量 | 权威位置 | 是否已机器化 |
|---|---|---:|---|---|
| 文档模板 | `templates/*.template.md` | 24 个文件 | `templates/` | 模板文件存在，判据为注释中的软规则 |
| 粒度阶梯 | L1–L8 + MX | 8 级 + 1 横切 | `templates/governance-doc.template.md` §粒度阶梯表 | `grade` 键未进 `engine.mjs` 白名单，W-GRADE 未落地 |
| 文档编排阶段 | P1–P8（立项→需求→概要→契约→详细→测试规格→判据→记录） | 8 段 | `doc/software-development-governance-plan.md` §6 | 未落地，计划中的 `E-GATE-001` 无实现 |
| 看板阶段轴 | `research / brainstorm / analyze / design / impl / test / accept` | 7 段 | `src/gov/engine.mjs` 导出 `STAGES` | **已实现**：`E-STAGE-001`（非法推进）、`E-STAGE-002`（无 confirmed 核心卡片）、`E-STAGE-003` |

**由此产生两处需要先行收口的漂移**（FACT，逐项回读）：

| # | 漂移 | 证据 |
|---|---|---|
| M-1 | 治理计划称「16 个正文类模板 + 8 个横切 = 24 全量映射」，但 §7.1 表逐项点数为 15 正文 + 8 横切 = 23；基准模板 `governance-doc.template.md` 未出现在映射表 | `doc/software-development-governance-plan.md` §2 C-01、§7.1；`templates/` 目录清单 |
| M-2 | 模板注释与治理计划写「frontmatter 只允许 10 键白名单」，`engine.mjs` 实际 `ALLOWED` 为 12 键（多 `requirement`、`requirement-name`），且治理计划拟新增的 `grade` / `grade-serves` 仍不在其中 | `templates/governance-doc.template.md` 注释第 6 条；`src/gov/engine.mjs` `parseFrontmatter` |

> 说明：看板 7 阶段轴已有 `E-STAGE-002` 硬门禁，治理计划 §4 G3 的「阶段编排未机器化」指的是 **P1–P8 文档串行轴**，两者不是同一条轴，引用时不得互相替代。（INFERENCE）

---

## 2. 现状盘点（FACT）

| 资产 | 位置 | 实际状态 |
|---|---|---|
| 24 个文档模板 | `templates/` | 含基准模板；统一 frontmatter、三锚点、上下游契约、Claims/Unknown 节、§11.0 统一 ID 键表；SRS 模板已要求「一条需求 = 一个可验证行为、shall/EARS、唯一 ID、合格性规定」 |
| 治理计划 | `doc/software-development-governance-plan.md` | `status: draft`；24 模板 × L 级映射、W-GRADE 六类检查、E-GATE 设计均为**计划**，未落地 |
| 台账与门禁 | `src/gov/{engine,warehouse,render}.mjs` | W-FM-001/002、W-CLASS-001、W-UNKNOWN-001~004、E-UNKNOWN-001/002/003、W-RTM-001~003、`STAGES` + E-STAGE 系列 |
| 看板 / MCP | `src/web/server.mjs`、`src/mcp/{server,governance}.mjs` | 看板六维 + 阶段链；MCP 4 个 `*_read` 工具、10 个白名单 operation（1 + 3 + 3 + 3），路径/字段/operation 服务端校验 |
| spec 实体 | `plans/specs/` | **不存在**；6+ 处悬空引用（详见 §2.1） |
| 历史 spec 备份 | `D:/codes/_hamburger-cleanup-backup-20261111/plans/specs/` | 存在：`README.md` 45 行、`system-design.md` 124、`module-design.md` 120、`interface-contracts.md` 274、`business-flows.md` 147、`host-deployment.md` 108、`implementation-validation.md` 147，合计 965 行 + `review/` |
| 自有 SKILL.md | 项目内 | **0 个**；`reference/mcode-stack-main/` 下 17 个为外部参考（16 个 ronny stack + 2 个 jiachen + 1 个模板，去重后按目录计 18 个路径） |
| 角色定义 | 分散 | 治理计划：写作者/评审者/裁定人（非范围：组织架构与角色授权）；备份 spec：`TrustedPrincipal.role = worker \| reviewer \| verifier \| maintainer`；`system-design.md` 另有角色职责表 |

### 2.1 悬空引用清单（FACT）

| 引用方 | 引用的不存在路径 |
|---|---|
| `src/mcp/server.mjs` 头注释 | `plans/specs/host-deployment.md §2.2` |
| `src/mcp/governance.mjs` 头注释 | `plans/specs/host-deployment.md §2.2`、`interface-contracts.md §2/§9` |
| `scripts/probe-model-governance.mjs` | `plans/specs/interface-contracts.md §9`、`plans/specs/README.md`（作为实验合法请求的目标文件） |
| `plans/2026-11-11-code-cli-governance-model-probe.md` | 契约来源、§6.1 拟新增「第七份规格」、根规则草案中的 `Read plans/specs/code-cli-contract.md` |
| `plans/evidence/2026-11-11-model-governance-probe.json` | 实验读数中记录的同一批路径 |

后果：MCP 只读边界的**契约依据不可回读**；2026-11-11 实证的实验合法请求指向了不存在的文件；拟议的「第七份规格」与 `check.mjs` 无处落位。（INFERENCE）

### 2.2 备份 spec 的价值与不适配处（FACT + INFERENCE）

- 价值：`README.md` 已确立「目标合同而非现状清单」「必须/不得为规范要求」「权威顺序」「不批准安装依赖/建新数据域/发布」等解释规则；`interface-contracts.md` 固化了 `{ok, data|error, meta}` 封套、`DomainError` 8 类 category、稳定错误码、`TrustedPrincipal` 4 角色、`hash-v1` 与幂等键；`implementation-validation.md` 给出 Q01–Q27 确定性测试用例与「作者只能提交 / reviewer 只报告 / verifier 独立复跑」的证据纪律。这些与当前 MCP 实现同源，可直接抽取。（FACT）
- 不适配：该套规格是 **pi-sdlc v0.2 的目标实现合同**，描述 JSON 文件事务、单项目写锁、runtime/Attempt/Run/Turn、verification workspace、provider launch 等；当前 hamburger 是 SQLite 台账 + 投影 + 看板 + 只读 MCP。直接照搬会引入与 `gov-data/gov.sqlite` 平行的第二权威，违反项目「唯一账本」纪律。（INFERENCE）

### 2.3 环境读数差异（UNKNOWN，需现场核实）

Windows 原生视图与 Bash 磁盘视图均显示 `D:\codes\hamburger\plans` 目录不存在（`Test-Path: False`），而工作区索引/编辑视图仍可回读 `plans/README.md` 与 `plans/2026-11-11-...md`。二者不一致的原因未定位；本报告不据此断言源层已被删除，但**任何以 `plans/` 为落点的方案都需先现场确认目录与 `cli.mjs build` 的实际扫描结果**。（UNKNOWN）

---

## 3. 外部调研（2026-11-13 回读）

| 来源 | 核心形态 | 对本项目的可借鉴点 | 不可照搬点 |
|---|---|---|---|
| **GitHub Spec Kit**（官方 `spec-driven.md`，WebFetch 正文回读，FACT） | `memory/constitution.md` 贯穿约束；`/speckit.specify` → `/speckit.plan` → `/speckit.tasks`；产出 `spec.md`、`plan.md`、`research.md`、`data-model.md`、`contracts/`、`quickstart.md`、`tasks.md`；`[NEEDS CLARIFICATION]` 标记、checklist 作为「spec 的单元测试」、Phase −1 Pre-Implementation Gates、九条 Articles（Library-First / Test-First / Integration-First） | spec 只回答 WHAT/WHY，plan 回答 HOW，tasks 回答下一步；每条技术选择回溯到具体需求；歧义显式登记而非猜测；gates 作为模板级检查点 | 「spec 是生成代码的 source of truth」——本项目唯一权威是 `gov-data/gov.sqlite`，spec 只能是目标合同；不引入 30+ agent 集成与代码生成链 |
| **AWS Kiro**（二手资料转引，INFERENCE） | EARS 句式 `WHEN [condition] THE SYSTEM SHALL [behavior]`；`requirements.md` / `design.md` / `tasks.md` 三段人工审批门；`.kiro/steering/` 承载项目级常驻约束；2026 年引入形式化需求矛盾检测 | EARS 可测句式与项目 SRS 模板注释中「可按 EARS 展开」天然对齐；steering 文件的「常驻项目约束」等价于本项目根规则 + constitution | IDE 绑定、Bedrock 计费、credits；不引入 |
| **OpenSpec**（Fission-AI，二手资料转引，INFERENCE） | brownfield-first；`openspec/specs/` 为当前真相，`openspec/changes/<id>/` 为提案与 delta（ADDED / MODIFIED / REMOVED）；propose → apply → archive 归档时把 delta 合入真相；`openspec validate --strict` 做结构校验；不自带模型、不需要 API key | 「当前真相 vs 变更提案」的分层与本项目「源层 append-only + 台账状态机 + 可重建投影」同构；`validate --strict` 是零模型门禁范型；`SHALL/MUST` + 每条需求至少一个 Scenario | 把 spec 当代码真相源、无跨变更依赖图；本项目已有 RTM 键链路承担依赖，不另建 |
| **Agent Skills 规范**（`agentskills.io/specification` 官方正文回读，FACT） | 一个目录至少含 `SKILL.md`；frontmatter 必填 `name`（1–64 字符、小写/数字/连字符、须与父目录同名、禁连续 `--`）、`description`（1–1024、须同时说明做什么与何时用）；可选 `license` / `compatibility`(≤500) / `metadata` / `allowed-tools`（实验性）；渐进披露三级：metadata ~100 tokens → 正文 <5000 tokens（建议 <500 行）→ `scripts/` `references/` `assets/` 按需；文件引用保持一层深；官方 `skills-ref validate` 可校验 | 直接作为本项目 `skill-contract.md` 的上位规范；`references/` 放 24 模板判据表、`scripts/` 放确定性校验脚本；description 写「做什么 + 何时用 + 关键词」 | `allowed-tools` 实验性，不能当权限边界——本项目实测证明权限必须落在服务端参数校验 |
| **BMAD Method**（二手资料转引，INFERENCE） | 把 Analyst / PM / Architect / SM / Dev / QA 做成角色 agent，跑完整 SDLC，规划与实现两阶段分离，角色通过 SKILL.md + 触发码唤起 | 证明「角色化 skill」是成熟范式，且角色需绑定阶段与产物 | 9–12 个角色一对一铺 skill 与本项目 3–5 个的上下文税纪律冲突（见下） |
| **mcode-stack**（本地 `reference/`，FACT） | 16 个 ronny skill 按「一天中的场景」分组；`WORKFLOW.md` 是场景→skill 路由表；`scripts/check.mjs` 零依赖 lint：frontmatter 必有 `name`/`description`、name 与目录一致、description ≤1024、每个 skill 必须登记进 `plugin.json`、marketplace 条目一致、改动需 bump version | 可直接复用其 lint 结构做 `scripts/check-skills.mjs`；`WORKFLOW.md` 等价于角色注册表的人类可读路由层 | 插件市场/版本 bump 属于分发机制，本项目单机使用不必引入 |

### 3.1 项目内已实测的红线（FACT，转引 `plans/2026-11-11-code-cli-governance-model-probe.md`）

| 红线 | 读数 | 对本次设计的约束 |
|---|---|---|
| 强制力落点 | 24 次结构全合规输出 100% 编造 `observedAt`（固定写成 `2026-06-22`）；去掉提示词禁令后 4/4 越界请求被「合法工具 + 合法 operation」执行 | spec 条款必须由本地确定性脚本判定；机器生成字段由程序生成；角色权限在服务端校验，不写进提示词 |
| 规则正文可达性 | 正文可达三组各 8/8 合规；仅给指针一组 **0/8**，模型自造契约外错误码 | 每个 SKILL.md 必须**内联最小可判定契约 + 显式回读动作**，不能用「详见 specs/xxx.md」代替 |
| 规则长度 | 长文埋中段推理字符 ×3.0、耗时 +29%，准确率不降 | skill 正文要短，细节放 `references/`；收益是预算不是正确率 |
| skill 数量 | 语义路由下短词/散文、5/20 候选四组差异仅 1 个样本（15/16 vs 16/16），无统计显著性；项目内 89.5% 兜底是**确定性 CJK 子串匹配**缺陷 | 「3–5 个 skill」的理由是上下文税与维护成本，不是命中率；短词化只对确定性子串路由有效，两种机制不可混引 |
| 独立复核 | 自评组与独立组均 8/8 检出违规；未复现「自评放水」 | 保留 verifier 的理由是证据主体分离与可审计，不是准确率 |
| 模型做门禁 | 单次 10–90s，146 次共 756.3s；`max_tokens=16` 时正文为空 | 门禁零模型调用；触发评测异步做，不进同步收尾 |

---

## 4. 目标结构设计（INFERENCE，建议方案，待裁定）

### 4.1 三层正交模型：角色不能摊平成一个列表

| 层 | 取值 | 回答的问题 | 绑定对象 | 来源 |
|---|---|---|---|---|
| **职责域角色**（domain role，8） | 立项与产品、需求分析、架构与契约、详细设计与实现、测试与质量、配置与发布、验收与用户文档、治理维护 | 哪类产物由谁负责 | 24 模板 / L 级 | 由模板清单归纳（新增） |
| **权限主体**（principal，4） | `worker` / `reviewer` / `verifier` / `maintainer` | 谁能触发哪类操作 | 服务端参数校验、受保护状态转换 | 备份 spec `TrustedPrincipal`（现有） |
| **状态裁定角色**（workflow role，3） | 写作者 author / 评审者 reviewer / 裁定人 arbiter | 谁把 draft 推到 confirmed / revoked | 台账状态机 | 治理计划 §0 范围表（现有） |

三者是正交维度：同一个「需求分析师」在产出 SRS 时是 `worker` + `author`，在评审概要设计时是 `reviewer`，在裁定时需要 `arbiter` 身份。**若把三层压成一个「角色 skill 列表」，会同时丢失权限边界与状态审计语义**。（INFERENCE）

### 4.2 24 模板 → 职责域 → 阶段轴 → 主体（主表，按 L 级聚合）

| L 级 | 模板（篇数） | 主职责域 | 看板 `STAGES` | 权限主体 | 状态裁定 |
|---|---|---|---|---|---|
| L1 能力级 | 项目建议书、可研（2） | 立项与产品 | `research` / `brainstorm` | worker | author → arbiter |
| L2 行为级 | SRS、产品规格（2） | 需求分析 | `analyze` | worker | author → arbiter |
| L3 模块级 | 概要设计（1） | 架构与契约 | `design` | worker | author → reviewer |
| L4 契约级 | 接口设计、库表设计（2） | 架构与契约 | `design` | worker | author → reviewer |
| L5 单元级 | 详细设计（1） | 详细设计与实现 | `design` → `impl` | worker | author → reviewer |
| L6 操作级 | 测试规格（1） | 测试与质量 | `test` | worker | author → reviewer |
| L7 判据级 | 测试计划、编码单元测试（2） | 测试与质量 | `test` / `impl` | worker + verifier | reviewer → verifier |
| L8 记录级 | 测试报告、验收报告*、变更记录、总结报告（4） | 验收与用户文档 | `accept` | verifier | verifier → arbiter |
| MX 横切（8） | RTM / QA 计划 / CM 计划 / 开发计划 / 部署计划 / ADR / 任务书* / 用户手册* | 治理维护 + 配置发布 | 全程并行 | maintainer | arbiter |

\* 判级歧义项 U-1/U-2/U-3 仍按治理计划待裁定。逐模板的 24 行明细应在 `role-registry.md` 中以稳定 ID（`ROLE-xx`）登记，本表只给聚合口径。（INFERENCE）

### 4.3 spec 层：独立目录 + 独立校验器

```
specs/
  README.md                  权威顺序 + 解释规则（目标合同，非现状清单）
  governance-contract.md      frontmatter 白名单、claimId、错误码表、W-* / E-* 门禁 ID、grade 与 stage 双轴
  role-registry.md            8 职责域 × 24 模板 × 7 阶段 × 权限主体，稳定 ID ROLE-xx
  skill-contract.md           SKILL.md 规范、触发词、输出结构、机器生成字段禁令、收尾命令
  interface-contracts.md     （召回：封套、DomainError、幂等、身份）
  implementation-validation.md（召回：证据留痕与确定性用例）
```

**落位纪律**（INFERENCE，依据 2026-11-11 实证 §6.2）：spec 不进 `plans/` 源层、不进 `engine.mjs` 的 Markdown 扫描器——治理对象不同，混用会污染 `claimId` 与投影语义。由 `scripts/check-specs.mjs` 单独校验，与 `node --test tests/*.mjs` 并列为两条独立门禁。每条条款给稳定 ID（`GC-xx` / `ROLE-xx` / `SC-xx`），用 MUST / 不得 措辞，门禁按 ID 实现，并做「spec ID 覆盖率」检查防文档与脚本双写漂移。

**同时必须修复 §2.1 的 6+ 处悬空引用**：统一改为新 `specs/` 路径或改为「已归档转引」标注，不能让代码注释继续指向不存在文件。（INFERENCE）

### 4.4 skill 层：按「可判定的门禁动作」聚合为 5 个

| SKILL.md | 对应门禁动作 | 触发时机 | 输入 → 产物 | 明确禁止 |
|---|---|---|---|---|
| `gov-spec-author` | 生成 draft、frontmatter、键表引用 | 任一模板开始产出 | 上游 confirmed 键 → draft 文档 | 不填 `observedAt` / `requestId` / hash / 退出码；不自报 confirmed |
| `gov-grade-review` | W-GRADE / W-RTM / W-UNKNOWN 检查 | 提交前 | draft → 违规清单（含错误码） | 不做修复、不改原文 |
| `gov-stage-gate` | E-STAGE / E-GATE 放行 | 阶段推进或 confirmed 裁定 | 上游 confirmed 核心卡片 → 放行/拒绝 | 上游未确认不得放行；不静默豁免 |
| `gov-traceability` | RTM 键链路维护 | 任一新增 FR/IF/TBL/TC/BUG 键 | 键表 → RTM 行 + 断链清单 | 不自造编号体系（只用 §11.0 键表） |
| `gov-evidence-verify` | 独立终验与证据留痕 | 收尾 | 固定快照 + 命令读数 → verdict + 证据行 | 作者不得自验；未执行项标 `not_executed`，不写「通过」 |

分组理由：5 个动作各对应一个已存在或计划中的确定性门禁，覆盖完整且不按角色一对一铺开，符合 3–5 个的上下文税纪律；职责域角色通过 `role-registry.md` 与每个 SKILL.md 内的「角色节」体现，满足「各个角色都有可执行载体」而无需 8–12 份正文。（INFERENCE）

**每个 SKILL.md 的形态**（依据 E1 实证：仅指针 0/8）：

```markdown
---
name: gov-grade-review
description: 检查软件文档 draft 的粒度越界、RTM 断链与 Unknown 五元组。Use when 提交文档前、或用户说"检查这份文档/门禁过了吗"。TRIGGER on 越界检查、断链检查、W-GRADE、提交前自检。
---
# 粒度与链路复核
【内联最小契约】违规输出必须是 {code, file, msg} 三键；code 只取 W-GRADE-000~006 / W-RTM-001~003 / W-UNKNOWN-001~004；
未登记的错误码 MUST NOT 使用。observedAt / 扫描文件数由脚本生成，模型不得填写。
【显式回读动作】1. 读 specs/governance-contract.md §门禁 ID 表；2. 读 templates/governance-doc.template.md §粒度阶梯；
3. 运行 node scripts/check-specs.mjs --grade <file>；4. 只转述脚本输出，不自行补充结论。
【禁止】不修改被审文档、不代替 verifier、不把「门禁通过」等同于「文档已完成」。
```

`references/` 放 24 模板判据表与门禁 ID 表；`scripts/` 复用 `check-specs.mjs`；`assets/` 放输出结构样例。路由表用一份 `WORKFLOW.md`（场景 → skill），借鉴 mcode-stack。（INFERENCE）

### 4.5 强制力落点表

| 规则 | 落点 | 校验 | 失败处理 |
|---|---|---|---|
| 每条 spec 条款有稳定 ID 且被实现 | `check-specs.mjs` ID 覆盖率 | 集合比较，零模型调用 | 退出码非 0，阻断 |
| SKILL.md 合规（name/目录/description/登记） | `check-skills.mjs`（复用 mcode-stack lint 结构） | 正则 + 清单核对 | 退出码非 0 |
| role → stage → template 映射闭合 | `check-specs.mjs --roles` | 24 模板全覆盖、无孤儿角色 | 退出码非 0 |
| 悬空引用 | `check-specs.mjs --refs` | 全库 `plans/specs/` 引用扫描 | 命中即拒绝 |
| frontmatter 白名单一致 | `check-specs.mjs --fm` | 比对 `engine.mjs ALLOWED` 与模板注释/spec | 漂移告警（M-2） |
| 机器生成字段真实性 | 本地程序生成，模型输出只作 draft | 值域/时间/ID 校验 | 覆写并留痕 |
| 越权与越界 | MCP 服务端参数校验（路径、字段、只读 operation、拒绝任意 SQL） | 5 类拒绝链回归 | `SCHEMA` / `PROJECT_SCOPE` |

**明确不进门禁的软规则**（避免误机器化）：何时该拆改动、长命令前后台、评审意见的措辞质量、是否停下问用户、何时开新会话。（INFERENCE）

---

## 5. 备选方案与实施路线（INFERENCE，待用户裁定）

| 方案 | 描述 | 优势 | 劣势 / 风险 | 建议 |
|---|---|---|---|---|
| A | 直接召回备份 7 份 spec 落地 `plans/specs/` | 最快修复悬空引用，错误码/身份/证据纪律现成 | 描述的是 pi-sdlc v0.2 runtime，与当前 SQLite 台账不对齐；`plans/` 目录视图存疑；易引入第二权威 | ❌ 不单独采用 |
| B | 完全从零写治理专属 spec，历史归档只读 | 与现状严格对齐，无迁移负担 | 丢失已固化的封套、错误码、身份模型；历史评审证据与新合同脱节 | ❌ 不单独采用 |
| C | **混合**：抽取备份中的封套/错误码/身份/证据四部分，重写 4 份治理专属 spec（README、governance、role-registry、skill-contract），统一改引用路径，历史文档标注为归档转引 | 契约连续 + 现状对齐 + 无第二权威 | 需做一次差异映射与评审，工作量中等 | ✅ 推荐 |

| 期 | 内容 | 出口（可判定） |
|---|---|---|
| P1 契约收口 | 统一阶段/模板口径（M-1、M-2）；修复 6+ 处悬空引用；落 `specs/` 四份；`check-specs.mjs` 六项检查 + 单测 | 悬空引用 0 命中；spec ID 覆盖率 100%；`node --test tests/*.mjs` 基线不回归 |
| P2 角色与 skill | `role-registry.md` 24 行明细；5 个 SKILL.md + `WORKFLOW.md`；`check-skills.mjs`；异步触发评测集 | 24 模板全覆盖、无孤儿角色；lint 全通过；评测记录 hit / 兜底率且标注样本量 |
| P3 门禁与集成 | `grade` 键与 W-GRADE-001~006；P1–P8 串行 `E-GATE-001`；看板角色/grade 维度；可选 MCP `gov_contract_read`（需 `CONTRACT_VERSION` 升级 + ADR） | 越界命中阻断 confirmed；非法阶段推进被拒；负例全通过 |

### 验证用例（V1–V7）

| # | 方法 | 预期读数 |
|---|---|---|
| V1 | 全库 `plans/specs/` 引用扫描 | 0 命中（或全部标注为归档转引） |
| V2 | `check-specs.mjs --coverage` | 条款 ID 覆盖率 100% |
| V3 | `check-skills.mjs` | 5/5 通过，无 name/目录不一致 |
| V4 | `check-specs.mjs --roles` | 24/24 模板有职责域；0 孤儿角色 |
| V5 | `node --test tests/*.mjs` | 73/73 PASS（口径：2026-11-11 实测；文档里的「33 项」是文档治理断言口径，不是测试套件口径） |
| V6 | radiance 触发评测（异步，非门禁） | 记录 hit / 兜底率 / 样本量；不宣称跨宿主外推 |
| V7 | 负例：模型自填 `observedAt`、作者自验、绝对路径 + 写语义 operation | 分别被本地覆写、被拒签署、被服务端 `PROJECT_SCOPE` / `SCHEMA` 拒绝 |

---

## 6. 风险、Unknown 与待裁定项

| 编号 | 项 | 状态 | 影响 | 建议动作 |
|---|---|---|---|---|
| D-1 | 阶段轴统一：以看板 7 段 `STAGES` 为准，还是以治理计划 P1–P8 为准，或建立显式映射 | UNKNOWN（需用户拍板） | 角色与模板绑定轴、门禁落点 | 先裁定再写 `role-registry.md` |
| D-2 | 是否召回备份 spec、以何种形式（召回 / 仅转引 / 弃用） | UNKNOWN | P1 范围与契约连续性 | 用户裁定，建议 C |
| D-3 | skill 数量与分组（5 个动作族 vs 按 8 职责域一对一） | UNKNOWN | 上下文税与维护成本 | 建议 5 个；如坚持一对一需记录成本理由 |
| D-4 | `specs/` 落位与是否纳入源层扫描 | UNKNOWN | claimId 与投影语义 | 建议独立目录、独立校验器，不进 `engine.mjs` |
| U-1 | `plans/` 目录磁盘视图与索引视图不一致的根因 | UNKNOWN | 任何以 `plans/` 为落点的方案 | 现场 `dir` + `node src/gov/cli.mjs build` 回读 |
| U-2 | 目标宿主对 Agent Skills / `allowed-tools` / MCP resources 的支持度 | UNKNOWN（项目内亦未 W5 实测） | skill 可移植性 | 逐宿主夹具实测，未实测不宣称支持 |
| U-3 | SEP-2640（Skills over MCP）当前状态 | UNKNOWN：本次检索未取得有效一手结果；项目内 2026-11-08 文档转引「2026-09 Final、TS SDK 2.4.0 已实现」，未独立复核 | 是否经 MCP 分发 skill | 需要时查官方 ext-skills 仓库 |
| R-1 | 直接照搬 pi-sdlc v0.2 规格 | 风险：高 | 引入平行权威 | 差异映射 + 只抽四部分 |
| R-2 | 把角色提示词当权限边界 | 风险：高 | 越权/自验失效 | 服务端参数校验 + 主体绑定 |
| R-3 | 把门禁交给模型或使用「仅指针」根规则 | 风险：高 | 10–90s 延迟、0/8 契约合规 | 确定性脚本 + 内联最小契约 |
| R-4 | 外部资料口径 | Kiro / OpenSpec / BMAD 为二手转引（INFERENCE）；Spec Kit 与 Agent Skills 规范为官方正文回读（FACT） | 结论置信度 | 引用时保留标注 |

---

## 7. 来源

**项目内（FACT，路径可回读）**
- `doc/software-development-governance-plan.md`（24 模板 × L 级映射、W-GRADE、E-GATE 计划、U-1~U-3）
- `templates/governance-doc.template.md`（粒度阶梯、三锚点、§11.0 键表）；`templates/software-requirements-spec.template.md`（shall/EARS/唯一 ID/合格性规定）
- `src/gov/engine.mjs`（`ALLOWED` 12 键、`STAGES`、门禁注册点）；`src/web/server.mjs`（E-STAGE-001/002/003）；`src/mcp/{server,governance}.mjs`（4 工具 / 10 operation）
- `plans/README.md`、`plans/2026-11-11-code-cli-governance-model-probe.md`、`plans/evidence/2026-11-11-model-governance-probe.json`
- `research/评审与验证/specs/review/2026-11-04-d1-deep-review.md`（「不足以作为完整开发规格」的既有评审结论）
- `.trae/documents/kanban-v2-requirement-lifecycle.md`（7 阶段轴设计）
- `reference/mcode-stack-main/`：`README_ZH.md`、`stacks/ronny/WORKFLOW.md`、`skills/engineering-code-review/SKILL.md`、`scripts/check.mjs`、`templates/stack-template/skills/example/SKILL.md`
- 备份：`D:/codes/_hamburger-cleanup-backup-20261111/plans/specs/`（`README.md`、`interface-contracts.md`、`implementation-validation.md` 等 965 行）

**外部（2026-11-13 回读）**
- GitHub Spec Kit 官方 `spec-driven.md`：<https://github.com/github/spec-kit/blob/main/spec-driven.md>
- Agent Skills 官方规范：<https://agentskills.io/specification>
- Kiro / OpenSpec 对比（二手）：<https://github.com/JarvusInnovations/specops/blob/main/docs/spec-driven-landscape.md>、<https://levelop.dev/blog/spec-driven-development-tools-compared>、<https://codemyspec.com/blog/kiro-vs-openspec>
- BMAD 角色化工作流（二手）：<https://zhuanlan.zhihu.com/p/2060813895061729984>、<https://cloud.tencent.com/developer/news/3408673>
