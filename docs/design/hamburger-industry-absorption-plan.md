# hamburger 吸收融合与软件行业包导入分析建议

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 日期：2026-12-13 · 更新：2026-12-14 · 状态：**已裁定，首批落地完成**（裁定记录与落地状态见 §9）。
> 范围：分析阶段全程只读；2026-12-14 裁定后的代码与资产改动见 §9。
> 对象：hamburger（软件工程治理项目，原设计为 MCP server）→ 吸收融合进 apiarist，并以「软件行业行业包」形式导入。
> 口径：所有关键结论附证据路径（§8）；hamburger 侧沿用其 FACT/INFERENCE/UNKNOWN 标注纪律，不把调研推断当现状。

---

## 0. 结论先行

1. **不搬运行时，只进口域知识。** hamburger 的四大能力域（事件账本、知识投影、文档治理、只读工具域）在 apiarist 均已有第一方承接面；把它作为独立 MCP server 接入等于维护第二套账本、第二套隔离、第二套裁定入口，违反「内核是唯一权威状态方」「投影仅为派生视图」的硬约束。
2. **导入形式 = apiarist 标准行业包。** 一份 `software`（软件行业）manifest 按 14 组声明承载它的领域知识（阶段轴、模板体系、ID 键表、门禁、RTM、裁定语义），24 份文档模板作为文本资产随包保存，检查脚本转为 `toolgen` 声明命令走「试跑 → 人工批准」链。全程零 Rust 代码改动，走 apiarist 现成的注册/扫描/导入/发布/绑定/定时链。
3. **MCP 形态的死刑判据是它自己调研出来的**：协议无 intent 原语、只读边界切断治理闭环、工具名白名单不构成边界（实测 4/4 越界）、模型编造机器字段（24/24）、项目隔离缺失、apiarist 不对外暴露 MCP server。详见 §2。
4. **三件需要先裁定的事**：模板挂载形态（apiarist 行业包目前没有模板声明位）、仓内三份相同拷贝的处置、是否为外部消费保留 MCP 形态（建议不保留）。详见 §6。**（已于 2026-12-14 全部裁定，见 §9）**

---

## 1. 现状盘点

### 1.1 hamburger 是什么

面向软件工程的通用治理型项目：把模糊的自然语言提问收敛为可追溯、可裁定、可重放的工程知识与流程状态。核心资产五块（`industry/hamburger/README.md` §1、§4）：

| 资产 | 内容 | 现状 |
|---|---|---|
| 治理模型 | 24 份软件工程文档模板（L1–L8 粒度阶梯 + MX 横切、三锚点、统一 ID 键表 FR-/PR-/NFR-/IF-/UNIT-/TBL-/TC-/BUG-/CR-/U-/D-/C-/ADR-/V-） | 完整，是项目最厚的资产 |
| 状态机 | claim `draft → confirmed → revoked`（revoked 无出边）；需求阶段轴 `research/brainstorm/analyze/design/impl/test/accept` 只进不退（E-STAGE-001~003） | engine.mjs 内置强制 |
| 门禁 | W-*（警告）/ E-*（硬阻断）十余条：W-FM、W-CLASS、W-CLAIM、W-UNKNOWN、E-UNKNOWN、W-RTM、E-STATE、E-STAGE | engine.mjs 内置，零模型调用 |
| 治理引擎 | 源层 Markdown 只读登记 → `events` append-only 账本 → 物化表 → L0–L3 投影 → `gov-out/*.md` 渲染 | 可运行；但账本是残留态（2 文件 / 0 事件 / 0 claim） |
| 接入层 | MCP stdio 只读域（4 工具 / 10 operation）+ 看板 Web UI（人工裁定）+ CLI | 测试基线 74 项 51 pass / 23 fail（失败全部源于 `plans/` 源层缺失） |

自身已承认的缺口（README §10，FACT）：无版本管理与发布流程、`plans/` 源层不存在、多项目隔离仅文件系统级（库表无 `project_id`）、意图识别仍待裁定。

### 1.2 仓内三份拷贝，零加载

- `industry/hamburger`（原始）、`apiarist/plugins/hamburger`、`apiarist/industry/hamburger` 三处内容**完全相同**（`diff -rq` 实测零差异）。
- `plugins/hamburger` 与 `industry/hamburger` 在 Rust 代码、`apiarist.toml`、脚本中**零引用**，仅两处文档提及：[0018-first-party-intent-default-on.md](../decisions/0018-first-party-intent-default-on.md)（「仓内已有 plugins/hamburger/ 的意图识别参考实现，但它不参与内核主轮」）与 `.trae/documents/intent-recognition-default-plugin.md`（引用其调研文档作背景）。
- 即：hamburger 目前在 apiarist 里是**纯素材拷贝**，没有任何运行时地位。融合不存在「拆运行时」的负担，只有「素材归位」的问题。

### 1.3 与 apiarist 已有裁定的关系

- 意图识别已经按 [ADR 0018](../decisions/0018-first-party-intent-default-on.md) 落为内核第一方能力（`crates/apiarist-core/src/endpoint/intent/`），hamburger 在其中只是调研素材来源——这块**已经吸收完毕**，不在本建议范围内重复。
- apiarist 的 MCP 纪律（[ADR 0010](../decisions/0010-mcp-client-integration.md) 口径）：MCP 是内核**可选入站工具来源**，apiarist 不对外暴露 MCP server；对外集成走 RPC 三路径（CLI 透传 / loopback WebSocket / Rust 库，`docs/integration/README.md` §1–2）。

---

## 2. 为什么 MCP 形态是死路：能力限制清单

用户前提是「原先打算设计为 MCP，但 MCP 能力的限制」。以下八条全部有实证或规范出处，前三条来自 hamburger 自己的调研（[intent-recognition-mcp-research.md](../../industry/hamburger/doc/intent-recognition-mcp-research.md)），后五条来自 apiarist 侧现状：

1. **协议无 intent 原语，治理语义没有协议落点。** MCP 2026-07-28 规范把编排、授权、上下文聚合明确划给 Host，Server 只暴露 resources/tools/prompts（research §0 结论 2、§5.1，规范页面已回读）。hamburger 的核心目标恰是「把模糊提问落到软件工程各环节」——这是意图/路由层工作，MCP 形态下只能靠 Host 自觉，协议不提供任何强制点。apiarist 融合后治理语义走内核注入（行业 brief、意图能力、worker 任务卡），每一层都有确定性落点。
2. **只读边界切断治理闭环，逼出双入口。** hamburger 的 MCP 侧是只读数据域，所有状态变更必须走看板/CLI 人工动作（README §1「边界」）。结果是人裁入口（看板 HTTP）与数据入口（MCP）分裂，且两套封套实现并不完全一致（[project-structure-design.md](../../industry/hamburger/doc/2026-11-13-project-structure-design.md) §1.1「HTTP 封套与 MCP 并不完全相同」，FACT）。apiarist 里人工裁定原生就是收件箱 + 知识裁决（`knowledge/verdict/decide`），单入口、带审计。
3. **工具名白名单不构成边界（实测）。** 去掉提示词禁令后，4/4 越界或写入请求都被「合法工具 + 合法 operation」执行（绝对路径塞进 `read.path`、写台账走 `ledger_read.claims`）；强制力只能落在服务端参数级校验（research §5.4、§6.1，FACT）。MCP 形态要求 hamburger 服务端长期自担这套校验；融进 apiarist 后校验方就是内核本身，这层防线天然内建且受门禁保护。
4. **模型编造机器字段，outputSchema 拦不住。** 实测 24/24 份结构合规输出把 `observedAt` 编造成 5 个月前，故 hamburger 自己的红线是「机器生成字段必须由本地程序生成」（research §6.1，FACT）。MCP 输出封套无法解决；apiarist 内核内机器字段（水位、哈希、时间、退出码）本就由内核生成。
5. **项目隔离要重建第二套。** hamburger 库表无 `project_id`，多项目隔离仅靠启动时绑定目录（README §1、§10，FACT）。apiarist 已有全量项目维度隔离：项目作用域、write-intent 单写者仲裁、资产 `root_dir` 门、审计按项目归属。保留 MCP 形态 = 长期维护第二套隔离体系，且永远对不上 apiarist 的审计口径。
6. **进程与依赖面是纯成本。** Node ≥ 22.5 + 实验性 `node:sqlite` + 独立 stdio 进程生命周期 + 协议版本协商；其本地服务仍走有状态 `initialize`，与 2026-07-28 无状态规范的兼容性未实测（research §6.1、§7.7，UNKNOWN）。融合为 apiarist 行业包后这些全部消失：声明是 JSON，检查命令走 apiarist 既有 sandbox 执行链（`industry/toolgen` 试跑），零新增常驻进程、零新增依赖。
7. **MCP 只能被动产出，apiarist 需要主动治理。** MCP 工具域是「等人来读」；apiarist 的消费方式是主动的——行业 brief 每轮注入主会话 system（`industry/brief.rs`）、待裁定队列（`kn_cards` 非 finalized 即 pending）、定时流程编排（`schedule/` 按 flows 声明派发）、worker 任务卡上游注入（`worker/prompts.rs`）。「定时治理流程」「阶段推进提醒」「裁决队列」这些 hamburger 想做而 MCP 形态做不了的事，在 apiarist 是现成机制。
8. **apiarist 不对外暴露 MCP server，孤岛化是注定的。** 即便 hamburger 保留 MCP 形态，在 apiarist 体系内也只能作为入站工具被配置（`[[mcp]]`），其 4 工具只读域的全部内容（台账摘要、文档大纲、投影读取）都能映射为 apiarist RPC 查询；为它养一个 MCP server 进程，换来的只是第三方 host 的一份可读性，代价是双份数据与双份裁定语义。

**MCP 形态仅存的合理用途**：给 apiarist 之外的 agent 提供可搬运的只读消费。但该需求 apiarist 已用 `docs/integration/` RPC 三路径覆盖；若将来确有需要，可把「治理数据只读导出」做成 apiarist 侧的一个导出能力，而不是养一个独立 server。

---

## 3. 能力域对照与处置决定

| # | hamburger 能力域 | 现形态 | 处置 | apiarist 落点与证据 |
|---|---|---|---|---|
| 1 | 24 份文档模板 + L1–L8 粒度阶梯 + 三锚点 | `templates/*.md` | **吸收为文本资产** |  apiarist 行业包目前没有模板声明位（schema 缺口，见 Q3）；近期以包目录文本文件 + `artifact` 声明引用，长期可升格为声明组 |
| 2 | 统一 ID 键表（FR-/PR-/…/V-，跨文档引用 `文档名#键号`） | `governance-doc.template.md` §11.0 | **吸收** | 模板正文自带；manifest `artifact.semantic` 与 `entities` 声明引用 |
| 3 | 需求阶段轴（7 值只进不退） | engine.mjs E-STAGE-* 强制 | **转为声明** | 行业包 `lifecycle` 组（阶段/产出/进入条件 3 列）；读侧推进已有 `industry/stage.rs::stage_advance`。注意：apiarist 的 lifecycle 声明**无写守卫运行时**（「只进不退」不再由内核强制，见 Q5） |
| 4 | 门禁 W-*/E-* | engine.mjs 内置 | **转为声明 + toolgen** | `gates` 组（条件/处置 2 列）承载展示与 brief 注入；真实强制力靠 `toolgen` 声明的外部检查命令（试跑 → 人工批准 → 进 checkers） |
| 5 | claim/unknown/vocabulary/RTM 裁定语义 | 物化表 + 看板 | **转为声明 + 映射知识投影** | `claims` 组声明四要素；裁定落 apiarist 知识投影：`kn_cards.status`（finalized/draft/conflict/unknown）+ `kn_verdicts.status`（unverified/confirmed/rejected/superseded + 读侧 stale） |
| 6 | 事件账本（events append-only 唯一账本） | gov.sqlite | **不搬引擎** | apiarist 已有四张分域 append-only 账本（audit_events / task_events / asset_events / kn_provenance，均触发器禁改禁删）；不再建统一治理账本（Q5） |
| 7 | L0–L3 投影渲染 Markdown | engine.mjs + render.mjs | **不搬；需求输入 W2+** | apiarist `knowledge/projection/` 目前只有裁决纯函数层，「渲染落盘 / 调度归 W2+」（模块头自述）；hamburger 的四级投影与「未裁决不进正文」规则可作为 W2+ 的设计输入 |
| 8 | 物化表（files/sections/findings/requirements） | gov.sqlite | **不搬** | 与 apiarist `kn_sources` / `kn_snapshot_docs` / `kn_cards` / `specs` 语义同构 |
| 9 | MCP server（4 工具 / 10 operation） | src/mcp/ | **退役运行时** | 治理数据经 apiarist RPC 消费；对外走 `docs/integration/` |
| 10 | 看板 Web UI | src/web/ | **不搬** | apiarist 无 WebView，插件视图是声明式纯文本契约（`capability/types.rs`）；人工裁定走 apiarist 收件箱/知识裁决页，只读概览走 `governance-drawer` 插槽卡 |
| 11 | 意图识别 | 调研 + 参考实现 | **已吸收完毕** | `endpoint/intent/`（ADR 0018）；hamburger 仅剩调研素材角色 |
| 12 | scripts/*.mjs（9 个：门禁探针、忠实度核验、QA bank 构建等） | 独立脚本 | **转为 toolgen 声明命令** | 其中与治理相关的门禁/核验逻辑需从 engine.mjs **抽成独立脚本**后才能声明（现逻辑埋在引擎内部，是阶段 3 的实际工作量） |
| 13 | research/ 38 篇调研 | 调研文档 | **归档** | 落 `docs/research/` 或包素材区，保留 FACT/INFERENCE/UNKNOWN 原始标注，标「派生素材，非现状清单」 |
| 14 | gov.sqlite / gov-out 残留 | 残留态（2 文件 / 0 事件 / 0 claim / 4 投影） | **丢弃** | 无迁移价值；投影本就可重建 |

**状态词表映射**（hamburger → apiarist 知识投影，供后续实现对照）：

| hamburger | apiarist 对应 | 差异说明 |
|---|---|---|
| claim `draft` | `kn_cards.status='draft'` | 同名同义 |
| claim `confirmed` | `kn_cards.status='finalized'` + `kn_verdicts.status='confirmed'`（须挂活证据资产并冻结 hash） | apiarist 更严：确认必须绑定证据 |
| claim `revoked`（无出边） | `kn_verdicts.status='superseded'`（终态） | apiarist 另有 `rejected` 可撤回回 `unverified`、撤回保留行——语义比 hamburger 丰富，不冲突 |
| `conflict` | `kn_cards.status='conflict'` | 同名同义 |
| unknown 表 | `kn_cards.status='unknown'`，待裁定 = `status != 'finalized'` 查询口径 | apiarist 无独立 unknown 表，未决项就在卡表里 |
| 阶段轴 7 值 | **apiarist 无运行时等价物**；只有行业包 `lifecycle` 声明 + `stage_advance` 读侧推进 | 主要缺口，见 Q5 |
| vocabulary 受控词表 | **apiarist 无等价物**（只有各表硬编码 CHECK 枚举） | 降级为模板 + 声明词表；不进内核 |

---

## 4. 导入形式设计：软件行业行业包

### 4.1 定位

- 一个行业包：`id=software`（名称待裁定 Q1），领域=软件开发。
- 它承载的是**领域知识**（阶段、产物、门禁、裁定语义、模板引用），不是可执行引擎；所有强制力落在 apiarist 既有机制（校验、审批收件箱、toolgen 沙箱、worker 语义核对、审计）。
- 导入后符合 apiarist 全部行业包不变量：修订不可变（DB 触发器）、项目实例钉修订、定时固定 `包@修订`、声明 ≠ 授权。

### 4.2 Manifest 14 组声明草案

按 apiarist 校验规则起草（`industry/validate_more.rs`、`validate.rs`；lifecycle 3 列 / flows 4 列 / gates 2 列；id 须过 slug 正则）：

```json
{
  "id": "software",
  "name": "软件开发治理",
  "version": "1.0.0",
  "industry": "软件",
  "summary": "软件工程全流程治理：从立项调研到验收的七阶段只进不退阶段轴，24 份文档模板与统一 ID 键表，门禁与 RTM 追溯，claim 裁定语义。",
  "entities": [
    ["需求", ["id", "名称", "阶段", "状态", "负责人"]],
    ["主张", ["id", "内容", "状态", "证据"]],
    ["未知项", ["id", "问题", "范围", "状态"]],
    ["决策", ["id", "背景", "选择", "状态"]],
    ["术语", ["词", "定义"]]
  ],
  "lifecycle": [
    ["research", "调研与构想文档", "立项登记、源文登记"],
    ["brainstorm", "候选方案清单", "调研文档已登记"],
    ["analyze", "软件需求规格（SRS）", "候选方案已有裁定记录"],
    ["design", "概要/详细设计文档", "SRS 无未裁定未知项"],
    ["impl", "源码与单元测试", "设计文档已过评审"],
    ["test", "测试计划与测试报告", "实现完成且自测通过"],
    ["accept", "验收报告与总结", "测试用例全部执行"]
  ],
  "flows": [
    ["阶段门检查", "每次阶段推进", ["读取该阶段 gates 声明", "核对 unknown 与 conflict 卡", "产出门禁报告"], "门禁报告"],
    ["需求追溯检查", "每迭代", ["生成 RTM 矩阵", "标记未覆盖需求"], "RTM 矩阵"],
    ["待裁定汇总", "每日", ["扫描非 finalized 知识卡", "汇总进裁定队列"], "待裁定清单"]
  ],
  "artifact": {
    "format": "md",
    "sections": ["需求规格", "概要设计", "详细设计", "测试计划", "测试报告", "验收报告"],
    "required": ["id", "状态", "阶段"],
    "semantic": "阶段产物遵循统一 ID 键表（FR-/PR-/NFR-/IF-/UNIT-/TBL-/TC-/BUG-/CR-/U-/D-/C-/ADR-/V-），跨文档引用写 文档名#键号；L1-L8+MX 粒度阶梯与三锚点以 governance-doc 模板为准"
  },
  "evidence": [
    ["测试报告", "exit=0 且用例全过", "机器"],
    ["评审记录", "人工签署", "人工"],
    ["门禁报告", "无硬阻断项", "机器"]
  ],
  "claims": [
    ["主张", "未知项", "冲突", "RTM"]
  ],
  "gates": [
    ["阶段产物已登记为资产", "阻断"],
    ["该阶段无未裁定未知项", "阻断"],
    ["测试用例已全部执行", "阻断"],
    ["出现词表外术语", "提示"]
  ],
  "checkers": [
    ["node --test", "治理脚本回归", "构建", "机械"],
    ["doc-gate", "模板结构与 ID 键表合规", "生成后", "机械"]
  ],
  "toolgen": [
    {
      "id": "gov-doc-gate",
      "name": "治理文档门禁检查",
      "command": "node",
      "args": ["scripts/gov-doc-gate.mjs", "{input}"],
      "timeoutMs": 30000,
      "network": false,
      "produces": "exit_code"
    }
  ],
  "actions": [
    ["提交主张", "write-intent", "治理事件追加"],
    ["推进阶段", "询问", "lifecycle 阶段"],
    ["发起流程编排", "询问", "编排任务"]
  ],
  "sources": [
    ["项目源码", "只读"],
    ["治理账本", "受控"],
    ["阶段产物", "write-intent"]
  ],
  "surfaces": [
    ["治理概览", "governance-drawer", true],
    ["待裁定队列", "inspector", false]
  ],
  "permissions": [
    ["fs", "询问", true, false],
    ["orchestration", "询问", true, false]
  ]
}
```

草案注意事项：

- **这是示意稿**，字段值须由包作者按真实业务校对后落地；apiarist 校验只硬约束形状（列数、slug、toolgen 条目 schema），语义质量靠人工。
- `toolgen` 里的 `scripts/gov-doc-gate.mjs` **目前不存在**——hamburger 的门禁逻辑埋在 `engine.mjs` 内部，需先抽成独立脚本（阶段 3 工作），否则试跑必失败。
- 已知 schema 小坑：数组形状校验的组名是 `perms`，而 14 组声明名单写 `permissions`（`industry/validate.rs:40` vs `industry/consts.rs:17`）；草案用 `permissions`（与需求文档与测试夹具一致），导入前实测确认。
- ~~brief 注入上限 1200 字符~~ **已失效（2026-12-14 裁定）**：`industry/brief.rs` 的长度截断已移除，lifecycle/flows/gates 全量注入；未注入的声明组与模板资产由指引行引导模型按需读取项目目录下的包快照（`.apiarist/industry/packs/<pack_id>-r*.json`）。

### 4.3 非 manifest 资产的处置

| 资产 | 处置 |
|---|---|
| 24 份模板 | 作为**文本资产**随包保存（满足「黑箱能力必须提供可查看、可修改的文本入口」硬约束）。挂载形态三选一，见 Q3 |
| `research/` 38 篇 | 归档 `docs/research/`，保留原始 FACT/INFERENCE/UNKNOWN 标注，标「派生素材」 |
| `scripts/*.mjs` | 治理相关的抽独立脚本 → toolgen 声明；纯调研探针（intent-model-ab 等）随素材归档 |
| `doc/` 设计与调研 | 归档；其中 MCP 限制结论（§2 的出处）已在 apiarist 侧有对应裁定（ADR 0010/0018），无独占价值 |
| `gov.sqlite` / `gov-out/` | 丢弃（残留态、可重建） |
| `src/mcp/` `src/web/` | 不搬；MCP 契约文档（4 工具/10 operation）可作为将来「治理数据导出 RPC」的设计参考 |
| `reference/` | 外部参考快照，非本项目资产，随素材归档或删除 |

### 4.4 导入路径（全走 apiarist 现成链，零代码改动）

1. manifest JSON 落扫描目录（建议 `industry/packs/software.json`，与素材区 `industry/hamburger/` 并列）。
2. `scan_dir` 预览 → 四态判定（new/draft/unchanged/invalid，`industry/import_export.rs`）。
3. `apply_import` 确认 → 注册为 rev1 正式修订（同事务写注册表 + 首条修订 + 审计 `industry.pack.register`）。
4. 后续修订一律走「编辑生成草稿 → 发布」；已发布修订由 DB 触发器禁改。
5. 项目目录快照可选：`export_pack_snapshot` 会把当前修订写到项目 `<root>/.apiarist/industry/packs/`，权威仍在注册表。

### 4.5 导入后的运行消费链

```
行业包 software@rev
  │  绑定：项目 bind → 项目实例（行业 → 项目实例）
  │  会话：建会话继承 industry_rev（钉修订，不漂移）
  ▼
每轮主会话 system ← industry brief（身份 + lifecycle/flows/gates，≤1200 字）
  │
  ├─ 定时作业：flows 里的流程名必须在该修订声明内；创建时固定 包@rev（ADR 0014 D1）
  ├─ 阶段推进：stage_advance 按 verified 裁决数逐阶推（读路径，不落库）
  ├─ 人工裁定：kn_cards 待裁定队列 + knowledge/verdict/decide（审计含 from/to/evidence_hash）
  ├─ 检查强制：toolgen 试跑 → 收件箱人工批准 → 进 checkers
  └─ 产物治理：阶段文档登记为资产（scratch/artifact 状态机、回收区、写意图单写者）
```

---

## 5. 分阶段实施路径

| 阶段 | 内容 | 验收 |
|---|---|---|
| **0 素材归位** | 裁定三份拷贝处置（Q2）；明确 `industry/hamburger/` 为包素材区（模板/脚本/调研），清理重复 | `diff` 确认单一事实源；仓内不再有三份漂移 |
| **1 包落地** | 校对 §4.2 草案 → 实测 `scan_dir`/`apply_import` → 注册 rev1；模板文本资产就位 | `industry/list` 可见 software 包；`industry/get` 字段完整；审计有 register 记录 |
| **2 绑定试点** | 试点项目绑 software 包；建会话验证 brief 注入（**重点观察 1200 字截断表现**）；试跑 `stage_advance` 与 flows 定时 | 会话 system 含行业身份行；定时创建被 flow 声明校验接受/拒绝行为正确 |
| **3 检查强制** | 从 engine.mjs 抽出治理门禁为独立 node 脚本（确定性、零模型调用，沿用 hamburger 红线）→ toolgen 试跑 → 批准 → 进 checkers | 试跑经 `sandbox::run` 真实执行并审计 `checker.trial`；越界样例被脚本拒绝 |
| **4 语义反哺** | 阶段轴 / RTM / 门禁语义输入两处设计：知识投影 W2+ 渲染（「未裁决不进正文」裁剪可直接复用 `knowledge/projection/verdict.rs` 纯函数）；worker 任务卡模板（按阶段产物契约出卡） | 设计文档更新；不动现有 RPC/UI |
| **5 素材归档** | research/ 与 doc/ 落 `docs/research/`，标派生素材；MCP 契约文档留档供导出 RPC 参考 | 归档完成，hamburger 目录只剩包素材 |

依赖关系：0 → 1 → 2 串行；3、4、5 可并行。阶段 1–2 零 Rust 改动；阶段 3 的脚本属包素材（Node，经 toolgen 沙箱），不进内核源码；阶段 4 若落代码另立卡。

---

## 6. 需要用户裁定的事项

| # | 问题 | 选项与建议 |
|---|---|---|
| **Q1** | 包命名 | 建议 `id=software`、`name=软件开发治理`、`industry=软件`。若将来会有多个软件类包（如「软件运维」），可改用 `software-dev` 预留空间 |
| **Q2** | 三份拷贝处置 | 建议：删 `apiarist/plugins/hamburger`（其调研价值已被 ADR 0018 + `endpoint/intent` 覆盖）；`apiarist/industry/hamburger` 留作包素材区；原始 `industry/hamburger` 由用户决定去留。反对长期保留两份以上相同拷贝 |
| **Q3** | 模板挂载形态 | **A（建议近期）**：模板作为包目录文本文件，manifest 用 `artifact` 声明引用——零 schema 改动，立即可用，但模板不随包修订版本化；**B（建议长期）**：行业包新增 `templates` 声明组（路径 + 校验），模板进修订不可变链，项目实例钉修订即钉模板版本——需要 schema 演进 + 校验 + 导入规则，另立卡；**C**：走第一方 skill 资产范式（`capability/builtin_skill.rs` 先例）——与行业包修订链脱钩，不推荐 |
| **Q4** | 是否为外部消费保留 MCP 形态 | 建议**不保留**：退役 `src/mcp/` 运行时；将来确需对外只读消费，做 apiarist 侧「治理数据导出 RPC」（走 `docs/integration/` 既有通道），不养独立 server |
| **Q5** | 阶段轴强制力 | apiarist 的 `lifecycle` 声明无写守卫运行时（「只进不退」不再由内核强制）。选项：**(a) 接受声明化**（阶段纪律靠 brief 注入 + 门禁脚本 + 人工，零开发）；**(b)** 立卡给内核加阶段轴写守卫（改动大，涉及状态机与 RPC，需单独设计）。建议先 (a)，试点后视需要再裁定 (b) |

---

## 7. 红线核对（对照 AGENTS.md 与项目硬约束）

| 约束 | 本建议的符合性 |
|---|---|
| 内核是唯一权威状态方，视图仅投影 | ✅ 不搬 hamburger 的 SQLite 第二账本；治理状态全落 apiarist 既有账本 |
| 知识投影唯一真相源为事件账本，投影只读派生 | ✅ L0–L3 渲染需求输入 W2+ 设计，不引入第二投影真相 |
| 文本资产必须可查看、可修改 | ✅ 模板以文本文件挂载（Q3），不进黑箱 |
| 审计只追加 | ✅ 注册/导入/试跑/批准全走 apiarist 既有审计点 |
| 写操作走写意图/审批 | ✅ 阶段产物声明为 write-intent；toolgen 批准人必须是用户（FR-IND-29） |
| 不改 RPC 方法名 / JSON 字段 / UI 行为 | ✅ 阶段 1–2 零代码；纯声明导入 |
| 不新增依赖 | ✅ toolgen 复用既有 sandbox 执行链；Node 脚本只作声明的外部命令 |
| 声明 ≠ 授权 | ✅ gates/permissions 组只声明；强制力在 toolgen 审批与内核校验 |
| 行业包修订不可变、实例钉修订 | ✅ 走 apiarist 现成机制，天然满足 |

---

## 8. 证据清单

**hamburger 侧**（`industry/hamburger/`）：

- `README.md` §1（能力与边界）、§3.4（测试基线 74/51/23）、§5（三层数据链与状态机）、§7（MCP 契约）、§8（治理红线）、§9（ID 键表与门禁编号）、§10（已知缺口，FACT）
- `doc/intent-recognition-mcp-research.md` §0（MCP 无 intent 原语）、§5.1（Host 职责边界）、§5.4/§6.1（4/4 越界实测、24/24 编造 observedAt、10–90s 调用、协议版本差）
- `doc/2026-11-13-project-structure-design.md` §1.1（HTTP/MCP 封套不一致）、§0（六层落位等设计原则）
- `doc/software-development-governance-plan.md` §1（24 模板 × L1–L8 映射、D-DEC-01~05）
- `templates/` 实测 24 份；`scripts/` 实测 9 份；`research/` 6 个主题目录

**apiarist 侧**（`<repo-root>/`）：

- 行业包契约：`crates/apiarist-core/src/industry/consts.rs:3-18`（14 组）、`validate_more.rs:11-81`（校验）、`validate.rs:30-45`（数组组）、`columns.rs:20-24`（列数）、`packs.rs:11-28`（内置 general 包）、`brief.rs:22,27-36`（1200 字注入）、`stage.rs:13-61`（阶段推进）、`import_export.rs:53-121`（四态）、`scan.rs:113-147`
- 生命周期与绑定：`state/schema_migrations_v11_v16.rs:1-54`（三表 + 不可变触发器）、`state/project_bindings.rs:92-118`、`schedule/lifecycle.rs:68-114`（flow 校验 + 固定修订）、`schedule/ops.rs:45-131`（used_rev 与 launch_scope）
- toolgen：`endpoint/dispatch/industry_pack.rs:107-186`（试跑/提交）、`industry/validate.rs:130-219`（批准入草稿）
- 知识投影：`state/schema_migrations_v7_v10.rs:169-226`（kn_* 表与卡片词表）、`schema_migrations_v29.rs:10-37`（verdicts/provenance）、`knowledge/projection/verdict.rs`（纯函数层）、`knowledge/projection/mod.rs:1`（W2+ 自述）、`state/knowledge_cards.rs:100-176`（pending 口径）
- 插件/能力：`capability/consts.rs:3-24`（插槽与 effect 词表）、`capability/types.rs:71-93`（声明式纯文本契约）、`capability/builtin_skill.rs:97-123`（第一方先例）
- 集成面：`docs/integration/README.md` §1–2（RPC 三路径、不暴露 MCP server）
- 既有裁定：`docs/decisions/0018-first-party-intent-default-on.md`（hamburger 参考实现定位）、ADR 0010（MCP 入站纪律）、ADR 0014 D1（包@修订）
- 测试夹具样例：`crates/apiarist-core/src/industry/tests/common.rs:13-33`

**实测**（本次分析执行）：三份 hamburger 拷贝 `diff -rq` 零差异；`templates/` 24 份、`scripts/` 9 份计数；hamburger `doc/` 全文 grep `apiarist` 零命中（融合方向此前无既有设计，本文是首份）。

---

## 9. 裁定记录与落地状态（2026-12-14）

用户裁定：**「去掉 lifecycle 长度限制，提供摘要，指引让模型按需读取。其他按照建议处理。」**

### 9.1 裁定结果

| # | 事项 | 裁定 |
|---|---|---|
| — | brief 注入策略 | **去掉长度限制**（移除 1200 字符截断）；摘要照常注入；新增指引行让模型按需读取包快照 |
| Q1 | 包命名 | 按建议：`id=software`、`name=软件开发治理`、`industry=软件` |
| Q2 | 三份拷贝处置 | 按建议：删除 `apiarist/plugins/hamburger`；`apiarist/industry/hamburger` 留作包素材区 |
| Q3 | 模板挂载形态 | 按建议取 A：模板作为包目录文本文件，`artifact` 声明引用；零 schema 改动 |
| Q4 | MCP 形态 | 按建议：不保留；`src/mcp/` 不迁移（素材区内源文件留档） |
| Q5 | 阶段轴强制力 | 按建议取 (a)：接受声明化（brief 注入 + 门禁脚本 + 人工），暂不给内核加写守卫 |

### 9.2 已落地改动

| 改动 | 位置 | 验证 |
|---|---|---|
| brief 去截断 + 按需读取指引 | `crates/apiarist-core/src/industry/brief.rs`：删除 `MAX_BRIEF_CHARS`/`truncate`；`render` 增加 `pack_id` 入参并追加指引行（指向 `.apiarist/industry/packs/<pack_id>-r*.json`，含「读不到向用户确认」「不要凭空编造」护栏） | `cargo test -p apiarist-core --lib industry` 23 passed（含新用例 `brief_injects_full_declaration_without_truncation`、`brief_points_to_pack_snapshot_for_on_demand_reading`；原 `brief_is_capped` 按裁定修订） |
| 软件行业包 manifest | `industry/packs/software.json`（§4.2 草案定稿，toolgen 路径指向素材区脚本） | 临时单测走内核真实 `register` 链（校验+规范化+落库）通过后删除 |
| 删除重复拷贝 | `plugins/hamburger/`（147 个跟踪文件经 `git rm`，103 个未跟踪残留清除） | `git status` 147 条 staged 删除；`plugins/` 已空 |

### 9.3 未做（后续阶段）

- manifest 尚未注册进内核数据库（需运行内核经 `industry/register` 或 scan/import 链，见 §4.4）——落地动作，非代码改动。
- §5 阶段 3（门禁脚本抽取）、阶段 4（语义反哺）、阶段 5（素材归档）按路线图另行推进。
- 原始 `industry/hamburger` 仓库去留仍由用户决定（Q2 裁定只覆盖 apiarist 仓内两份）。
