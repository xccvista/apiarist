# hamburger

> 面向软件工程的通用治理型 MCP Server：把模糊的自然语言提问，收敛为可追溯、可裁定、可重放的工程知识与流程状态。

**状态（2026-11-13）**：调研主体陆续收口，工程骨架已可运行，**尚未发布**。本文描述的是**当前仓库的实际状态**；目标结构（尤其是多项目硬隔离）见 [`doc/2026-11-13-project-structure-design.md`](doc/2026-11-13-project-structure-design.md)，两者不得混引。

---

## 1. 这个项目解决什么

| 目标 | 当前实现形态 |
|---|---|
| **意图识别**：把用户模糊问答落到软件工程各环节（立项、需求分析、业务分析、设计、实现、测试、验收） | 调研结论为「MCP 协议无 intent 原语，意图判定属于 Host/Client 决策层」；当前服务端提供 4 个只读工具 / 10 个白名单 operation，由 **intent → operation 确定性契约 + 服务端二次校验**承接，不引入模型做强制判据 |
| **知识投影**：把杂乱的大模型输出，半自动、人工交互友好地整理为知识 / 业务 / 功能 / 现状 | 模型输出只作 `draft`；人工在看板上裁定为 `confirmed`/`revoked`；账本按 `L0 索引 / L1 结构门禁 / L2 主张聚簇 / L3 知识卡` 四级投影，并渲染为 `gov-out/*.md` |
| **长程一致性**：长程开发任务中保持口径稳定、不漂移 | 源层 Markdown 只读登记 → `events` append-only 权威流水 → 物化表与投影可确定性重建；同一事件序列重建两次投影包哈希一致 |
| **数据硬隔离**：多项目共用同一实例时防止模型误读与污染 | **当前仅有文件系统级隔离**（启动时绑定 `MCP_PROJECT_ROOT` + `GOV_DATA_DIR`）；SQLite 表内无 `project_id`。目标设计见 §10 |

**边界**：MCP 侧是只读数据域，不提供写工具、shell、任意 SQL；所有状态变更走看板 / CLI 的 append-only 事件，且必须经人工动作。强制力落在**本地确定性代码**与**服务端参数校验**，不依赖提示词或模型自评。

---

## 2. 权威性与标注纪律

| 层 | 位置 | 性质 |
|---|---|---|
| **唯一账本** | `gov-data/gov.sqlite` 的 `events` 表 | append-only 权威流水（`seq` 即全局水位），其余表均为可重建物化结果 |
| **源层** | `plans/`（设计草稿与治理源文） | 人写 / 模型 draft，只读登记；**当前磁盘上不存在，见 §9** |
| **派生投影** | `gov-out/`、`gov.sqlite#projections` | 可丢弃重建的缓存，禁止当作第二真相 |
| **调研与报告** | `research/`、`doc/` | 派生投影 / 调研报告，**不是现状清单，不是合同** |
| **模板** | `templates/` | 24 份软件工程文档模板（含基准模板 `governance-doc.template.md`） |

文档标注纪律：**FACT** = 实测或可回读；**INFERENCE** = 基于读数的判断；**UNKNOWN** = 未验证 / 待裁定。`research/` 多数文档来自 hamburger 独立前的归档调研，其中大量条目写着「暂无决策」，引用时必须保留其原始标注，不得升级为结论。

---

## 3. 快速开始

### 3.1 环境

- Node.js **≥ 22.5**（使用内置 `node:sqlite`，实测 v22.22.2 可用；该 API 目前仍是实验特性，运行时会打印 `ExperimentalWarning`）。
- **零 npm 依赖**，全部使用 Node 内置模块：`node:sqlite` / `node:http` / `node:fs` / `node:path` / `node:readline` / `node:test`。
- 仓库当前无 `package.json`，直接用 `node` 运行入口文件。

### 3.2 前置：确认源层

> **重要（FACT）**：仓库里 `.mcp.json`、`src/gov/cli.mjs`、`src/web/server.mjs` 的默认源目录都是 `plans/`，但当前磁盘上**没有 `plans/` 目录**。`scripts/build-research.mjs` 头部注明历史源层在 2026-11-11 的清理中一并移除；完整历史快照在仓库外的 `D:/codes/_hamburger-cleanup-backup-20261111/plans/`。

两种启动方式，任选其一：

```bash
# 方式 A：恢复历史源层（只读参考，按需自行拷贝）
cp -r D:/codes/_hamburger-cleanup-backup-20261111/plans ./plans

# 方式 B：不恢复源层，直接把现有调研文档作为只读数据根（已实测可用）
#   MCP_DATA_DIR=research  /  GOV_SOURCE_DIR=research
mkdir -p plans          # 或改用一个空的源目录
```

### 3.3 三条主链路

```bash
# ① CLI：全量重建（扫描源 → 折叠事件 → 物化台账 → 生成 L0–L3 投影 → 渲染 gov-out/）
#    注意：build/status/demo 会写 gov-data/gov.sqlite 的物化表与 gov-out/；对已有台账请先备份。
#    另注意：CLI 固定写根级 gov-data/，不读取 GOV_DATA_DIR（看板与 MCP 会读）。
node src/gov/cli.mjs build
node src/gov/cli.mjs status          # 回读水位与状态
node src/gov/cli.mjs demo            # 演示 claim 提交→裁定→撤回与投影传播

# ② 看板：人工裁定工作台（仅绑定 127.0.0.1）
node src/web/server.mjs              # → http://127.0.0.1:7391/
#   自定义源目录：GOV_SOURCE_DIR=plans,research node src/web/server.mjs

# ③ MCP stdio：只读工具域（每行一帧 JSON-RPC 2.0，stdout 仅协议消息）
MCP_PROJECT_ROOT="$(pwd)" MCP_DATA_DIR=research node src/mcp/server.mjs
#   客户端配置样例见 .mcp.json（需把 MCP_DATA_DIR 改成实际存在的目录）
```

### 3.4 验证

```bash
node --test tests/*.mjs
```

> **基线口径（FACT，2026-11-13 实测）**：当前共 **74** 个测试，**51 pass / 23 fail**；23 个失败全部集中在 `tests/mcp-stdio.test.mjs`，根因是该文件用真实项目根 + `MCP_DATA_DIR=plans` 起子进程，而 `plans/` 不存在导致服务端按设计拒绝启动。恢复源层或统一默认目录后应回到历史基线（2026-11-11/12 记录的 **73 pass / 0 fail**；注意「33 项」是文档治理断言口径，不是测试套件口径）。

---

## 4. 目录地图

| 路径 | 职责 | 是否权威 |
|---|---|---|
| `src/gov/` | 治理领域核心：`engine.mjs`（扫描 / 门禁 / 台账折叠 / L0–L3 投影 / `buildAll`）、`warehouse.mjs`（SQLite DDL 与读写）、`render.mjs`（Markdown 投影与 manifest）、`cli.mjs` | 逻辑权威 |
| `src/mcp/` | `server.mjs`（stdio JSON-RPC 帧循环、启动绑定）、`governance.mjs`（4 工具 / 10 operation / 统一 outputSchema / 路径与字段校验） | 只读接入层 |
| `src/web/` | `server.mjs`（看板 HTTP API 与写事件）、`public/kanban.html`（单文件前端） | 人工裁定入口 |
| `gov-data/gov.sqlite` | 唯一账本：10 张表 | **唯一数据权威** |
| `gov-out/` | `index.md` / `knowledge.md` / `conflicts.md` / `unknowns.md` / `manifest.json` / `chains/` / `domains/` | 派生产物，可重建 |
| `templates/` | 24 份软件工程文档模板，含 L1–L8 粒度阶梯、三锚点、§11.0 统一 ID 键表 | 写作规范 |
| `research/` | 38 份调研文档（按主题分目录） | 派生投影 |
| `doc/` | 调研报告、治理计划、意图模型 A/B 物料与读数 | 报告 / 证据 |
| `scripts/` | 探针、评测物料构建、忠实度核验；`build-research.mjs` 已退役 | 工具，非运行时 |
| `tests/` | 10 个 `*.test.mjs`（Node 内置 test runner） | 验证 |
| `reference/` | 外部参考仓库快照（mcode-stack 等） | **非本项目资产** |
| `.mcp.json` | MCP 客户端配置样例 | 配置 |

---

## 5. 三层数据链

```mermaid
flowchart LR
  subgraph S["源层 · 只读"]
    A["plans/ Markdown<br/>frontmatter / claim 块 / Unknown 表"]
  end
  subgraph L["台账层 · 唯一权威"]
    B["events (append-only)<br/>seq = watermark"]
    C["物化表<br/>files / sections / claims / requirements<br/>vocabulary / findings / unknowns"]
    B --> C
  end
  subgraph P["投影层 · 可重建"]
    D["projections 表<br/>L0 / L1 / L2 / L3"]
    E["gov-out/*.md<br/>manifest.json"]
    D --> E
  end
  A -->|scanSource 登记| B
  A -->|门禁 W-* / E-*| C
  C --> D
  P -->|gov_*_read| F["MCP 只读工具"]
  P -->|/api/board| G["看板"]
  G -->|人工裁定 → appendEvent| B
```

状态机：`draft → confirmed → revoked` 单向（`revoked` 无出边，非法迁移报 `E-STATE-001`）；需求阶段轴 `research / brainstorm / analyze / design / impl / test / accept` 只进不退（`E-STAGE-001/002/003`）。

---

## 6. 运行入口与环境变量

| 变量 | 默认值 | 作用 |
|---|---|---|
| `MCP_PROJECT_ROOT` | **必填** | 启动时绑定的项目根；缺失即拒绝启动 |
| `MCP_DATA_DIR` | `plans` | 相对项目根的数据根（MCP 文档只读域）；越界一律 `PROJECT_SCOPE` |
| `MCP_PROJECT_ID` | `basename(projectRoot)` | 封套中的项目标识 |
| `GOV_DATA_DIR` | `gov-data` | 台账目录（可传绝对路径，用于测试 / 多实例隔离） |
| `GOV_SOURCE_DIR` | `plans` | 看板扫描源目录，逗号分隔支持多源 |
| `KANBAN_PORT` | `7391` | 看板端口，绑定 `127.0.0.1` |
| `RESEARCH_BACKUP` | `D:/codes/_hamburger-cleanup-backup-20261111` | 忠实度核验脚本的历史快照根 |

看板写接口（全部返回统一封套，写入只追加事件）：`/api/claim/state`、`/api/claim/reregister`、`/api/requirement/*`、`/api/unknown/*`、`/api/vocabulary/add`、`/api/claim/entity`、`/api/projection/review`、`/api/rebuild`；读接口：`/api/board`、`/api/claim/detail`、`/api/requirement/detail`、`/api/projection/doc`。

---

## 7. MCP 工具契约

`CONTRACT_VERSION = 0.3`，stdio / JSON-RPC 2.0，协议版本 `2025-06-18` / `2025-03-26` / `2024-11-05`（legacy 固定协商，不自动探测）。

| 工具 | operation 白名单 | 说明 |
|---|---|---|
| `gov_meta_read` | `capabilities` | 返回绑定项目根、数据根、契约版本与能力集 |
| `gov_doc_read` | `list` / `outline` / `read` | 相对数据根读取 Markdown；`outline` 跳过代码围栏；`read` 支持 `offset`/`limit` |
| `gov_ledger_read` | `summary` / `claims` / `vocabulary` | SQL 直读台账，不接受任意 SQL |
| `gov_proj_read` | `list` / `get` / `markdown` | `get` 的 key 限 `L0–L3`；`markdown` 的 name 以 `gov-out/manifest.json` 清单为唯一白名单 |

**统一封套**：`{ ok, data | error, meta }`，成功与失败共用同一 `outputSchema`。`error = { code, category, message, retry, details }`；`category` 取值 `validation / authorization / conflict / capacity / dependency / cancelled / unknown_effect / integrity`。`meta = { contractVersion, requestId, projectId, replayed, observedAt }`。

错误分层：**协议错误**（未知工具、未知方法、非法 JSON 帧）走 JSON-RPC `error`；**业务拒绝**（参数 / 领域）走 `isError=true` + `ok:false` 封套，主要错误码 `SCHEMA`、`PROJECT_SCOPE`、`RESULT_MISSING`、`CAPABILITY_UNSUPPORTED`。

---

## 8. 治理红线（已由本地代码强制，不依赖模型自觉）

1. **只读**：不暴露写入、shell、任意 SQL；operation 与字段双重白名单，未知字段直接 `SCHEMA`。
2. **路径服务端解析**：拒绝绝对路径 / 盘符 / UNC / NUL / `..` / symlink 与 junction 逃逸，命中 `PROJECT_SCOPE`。
3. **机器生成字段由程序生成**：`observedAt`、`requestId`、`projectId`、哈希、水位、退出码不得由模型填写；模型输出只作 `draft`（实测 24/24 编造 `observedAt`）。
4. **门禁零模型调用**：判据由本地确定性脚本给出，不请模型自评，不做同步收尾门禁。
5. **规则正文可达**：根规则须内联最小可判定契约 + 显式回读动作，不能只给指针（实测仅指针组 0/8 合规）。
6. **投影不成为第二真相**：`gov-out/` 与 `projections` 表可随时全量重建，`manifest.json` 是 Markdown 名称的唯一白名单来源。

---

## 9. 文档与编号约定

- 文档 frontmatter 白名单（`engine.mjs` 实际 12 键）：`doc / kind / topic / direction / session / turn / model / created / supersedes-doc / status / requirement / requirement-name`；治理计划拟新增 `grade` / `grade-serves`，**尚未落地**。
- 统一 ID 键表（`templates/governance-doc.template.md §11.0`）：`FR- / PR- / NFR- / IF- / UNIT- / TBL- / TC- / BUG- / CR- / U- / D- / C- / ADR- / V-`；跨文档引用写 `文档名#键号`。禁止自造编号体系。
- 粒度阶梯 `L1 能力级 → L8 记录级` + `MX 横切`，24 模板映射见 `doc/software-development-governance-plan.md §7.1`。
- 门禁编号：`W-*` 警告、`E-*` 硬阻断；现有 `W-FM-001/002`、`W-CLASS-001`、`W-CLAIM-002~004`、`W-UNKNOWN-001~004`、`E-UNKNOWN-001~003`、`W-RTM-001~003`、`E-STATE-001`、`E-STAGE-001~003`。`W-GRADE-*` 与 `E-GATE-001` 为计划项，未实现。

---

## 10. 当前状态、已知缺口与路线图

**FACT（2026-11-13 现场回读）**

| 项 | 现状 |
|---|---|
| 工程元文件 | 无 `package.json` / `LICENSE` / `.gitignore` / `.git`；无版本管理与发布流程 |
| 源层 | `plans/` 不存在；`.mcp.json`、CLI、看板默认值仍指向它 → MCP 拒绝启动、CLI `build/status` 抛 `ENOENT` |
| 悬空引用 | `src/mcp/*.mjs` 与探针脚本引用 `plans/specs/host-deployment.md`、`interface-contracts.md` 等，这些文件仅存在于仓库外备份 |
| 台账 | `gov.sqlite` 当前 2 文件登记 / 0 事件 / 0 claim / 4 投影，属清理后残留态 |
| 测试 | 74 项中 51 pass / 23 fail，失败全部来自 `mcp-stdio.test.mjs` 的 `plans` 依赖 |
| 多项目隔离 | 仅靠启动时绑定目录 + `GOV_DATA_DIR` 绝对路径；库表无 `project_id`，无项目注册表，无跨项目拒绝链 |
| 意图识别 | 4 工具 / 10 operation 的确定性契约已落地；引入专门意图模型仍为待裁定（HF 调研结论：当前规模不构成有效杠杆） |

**目标设计与迁移路径**：见 [`doc/2026-11-13-project-structure-design.md`](doc/2026-11-13-project-structure-design.md)，涵盖文档结构、软件结构（含多项目硬隔离方案对比）、代码结构、数据结构，以及待裁定项清单。该文件是**设计提案**，未修改任何治理状态、账本、门禁或现有源码。

**建议的收口顺序**：① 统一源层默认值并恢复测试基线 → ② 契约层 `specs/` 与悬空引用修复 → ③ 多项目硬隔离落地 → ④ `grade` / W-GRADE / E-GATE 门禁 → ⑤ 工程元文件与发布流程。

---

## 11. 相关文档

- `doc/2026-11-13-project-structure-design.md` — 项目结构总设计（本文的上位设计文档）
- `doc/software-development-governance-plan.md` — 24 模板 × L1–L8 治理计划（draft）
- `doc/intent-recognition-mcp-research.md` — 意图识别与 MCP 协议边界调研
- `doc/2026-11-13-spec-and-role-skill-gap-analysis.md` — spec 契约层与角色 Skill 层缺口分析
- `research/MCP协议与集成/mcp-integration-plan.md` — 只读 stdio 首切片接入计划
- `templates/governance-doc.template.md` — 基准模板（粒度阶梯、三锚点、统一 ID 键表）
