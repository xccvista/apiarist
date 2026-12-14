# 2026-11-13 项目结构总设计文档 · 评审报告

> **评审对象**：`doc/2026-11-13-project-structure-design.md`（v0.4，1197 行，133 KB）
> **评审方式**：全文通读 + 现场只读 FACT 复核（约 30 项，全部可复跑）+ 全文交叉一致性比对
> **评审边界**：**只读评审。未修改任何既有文件** —— 设计文档、根 `README.md`、`src/`、`tests/`、`scripts/`、`templates/`、`gov-data/`、门禁脚本一律未动；本轮唯一新增文件是本评审报告本身。
> **标注纪律**（沿用项目既有约定）：FACT = 现场实测可回读；INFERENCE = 评审判断；UNKNOWN = 未验证。

---

## 一、总体判定

### 1.1 完整性 —— 结构完整，但「资产登记表」有 5 处遗漏

12 章骨架（现状基线 → 设计原则 → 文档结构 → 软件结构 → 代码结构 → 数据结构 → 漂移清单 → 决策 → 验证 → 交付 → 来源）覆盖了文档治理工程的全部必要面，且每章都带稳定条款 ID（LAY/EPO/IDX/INV）与出口判据（V1~V16），这在本项目里已经是成熟写法。

问题不在"缺章节"，而在**同一批资产在三个登记点（§3.2 目录树 / §5.1 模块树 / §6.4 契约数据表）之间口径不齐**：D-3 的 `shared/stage-map.json`、D-4 的 `mcp-contract.md`、`implementation-validation.md` 都在正文被赋予实质职责，却没进资产表或计数。实施时按图索骥会找不到落点。

### 1.2 正确性 —— 主干正确，3 类事实口径需修正

设计的逻辑主干经现场复核**成立且自洽**：

- 物理隔离（方案 B）与 19 类事件字典不变 → 可行，无第二权威风险
- 五种时间语义分离（账本 / 观测 / 渲染 / 文档 / 基线）→ 与 `render.mjs:368` 的 `generatedAt` 不参与哈希实测一致
- 四维索引（时间 / 需求 / 体系 / 分面）→ 与模板 §11.0 的受控 ID 键表可对接
- "强制力只落在本地确定性门禁" → 与 `doc/intent-model-scale-analysis.md` 实测（规则正文可达 8/8，pointer_only 0/8）一致

需修正的是**事实读数与计数口径**，共 3 类（详见 §二）。这些不影响设计逻辑，但会破坏文档的可回读性——而"可回读"正是本项目自己的最高纪律。

### 1.3 结论

**可作为实施基线。** 但建议在进入 P1（冻结分层契约）之前先修掉 §二 的 3 类口径问题与 §三 的 6 处一致性缺陷，否则会被 P1 固化进合同与 `shared/*.json` 编译产物。

**当前真实阻塞未变**（与文档 §0 判断一致）：源层 `unbound` → `.mcp.json` 的 `MCP_DATA_DIR: "plans"` 指向不存在的目录 → MCP 拒绝启动、CLI 抛 `ENOENT scandir 'D:\codes\hamburger\plans'`、看板无源可扫 → `tests/mcp-stdio.test.mjs` 23 项失败（74 项中 51 pass）。

---

## 二、需修正项清单（FACT 级 · 8 条）

| # | 位置 | 文档现值 | 现场实测 | 建议改法 |
|---|---|---|---|---|
| 1 | §0 L15 / §1.1 L38 / §11 L1193 | 台账 **10 张表** | `sqlite_master` 返回 **11 个 table**（业务表 10 + SQLite 自建 `sqlite_sequence`） | 统一改为「10 张业务表 + SQLite 自建 `sqlite_sequence`」；三处同步 |
| 2 | §0 L15 | **8 个 `.mjs`** | `src/` 实为 **7 个 `.mjs` + 1 个 `.html`**（共 8 个文件） | 改为「8 个源文件（7 `.mjs` + 1 `.html`）」，或「7 个 `.mjs` 模块 + 1 个看板页」 |
| 3 | §1.1 L37 | `reference/` **57 个**外部参考文件 | **93**（含隐藏）/ **76**（非隐藏）；顶层仅 `mcode-stack-main/`：stacks 52 / docs 6 / notes 6 / templates 4 / scripts 2 / 其他 4 | 标出计数口径（推荐「76 个非隐藏文件，含 50 篇 `.md`」） |
| 4 | §1.1 L37 | `doc/intent-model-ab/` **30 个**数据文件 | **45 个文件**：json 12 / jsonl 17 / md 13 / log 2 / mjs 1 | 标出口径（30 ≈ md 13 + jsonl 17，或 json+jsonl+log）；两种口径差 15，建议直接写 45 并给分解 |
| 5 | §6.1 ⑪ 行 **L833** | `gov-out/indexes/{timeline,by-req,by-unit}/*.md` | **漏 `by-facet`**；与 L187 / L254 / L359-362 / L485 / L1085 的四轴口径直接冲突 | 补为 `{timeline,by-req,by-unit,by-facet}`，并回看 §6.1 表内是否还有同源遗漏 |
| 6 | §1.1 L38 | `files` 2 条 | 两条登记指向 `2026-11-11-code-cli-governance-model-probe.md` 与 `README.md`，**两个实体文件在仓库均已不存在** | 补一句「`files` 登记亦为清理前残留，不可当作现存源层清单」，避免被 V7 类回读判据误用 |
| 7 | §1.1 L38 | 行数列举 | 实测 `vocabulary = 3` 行，文档行数列举中**未列 vocabulary** | 补 `vocabulary` 3 行 |
| 8 | §3.4 **L220** | 「新增 **8 份** + `decisions/` + 3 份（v0.3）」 | §3.2 树 `specs/` 实列 **12 份 `.md`** + `decisions/`（8 份 + `README.md` + 3 份 v0.3 + `implementation-validation.md`） | 统一计数口径（建议写「12 份 + `decisions/`」），并让 §3.2.1 序 2 行同步 |

---

## 三、内部一致性缺陷（不改事实，但会误导实施 · 6 条）

| # | 位置 | 冲突内容 | 影响 | 建议 |
|---|---|---|---|---|
| 1 | §4.1 **L518** vs §0 **L17** / §4.4 **L588** | 依赖图写 `DOM --> INF`（domain 依赖 infra），但 §0 结论与 §4.4 文字均为 `transport → app → domain ← infra`（infra 依赖 domain） | 方向完全相反；若按图实施会把 domain 与 infra 绑死，LAY-03「domain 零 IO」失效 | 图中箭头改为 `INF --> DOM`，并复核 §4.4 表 |
| 2 | §4.2 **L531** / §5.1 **L694** / §6.4 **L889** | intent-routing 编译归属三处不一致：§4.2「由 `scripts/check-specs.mjs` 生成/校验」、§5.1 注释「check-specs 校验」、§6.4「`scripts/check-intent-routing.mjs` 编译」 | 编译归属不唯一，`--compile` 的门禁边界不清 | 明确单一归属（建议 `check-intent-routing.mjs` 编译 + `check-specs.mjs --refs` 只做引用完整性），三处统一措辞 |
| 3 | §8.1 **D-4 L1102** / §10 **L1112** | D-4 引入 **`mcp-contract.md`**（治理专属 4 份合同之一），L1112 也写「4 份合同」，但 **§3.2 树 `specs/` 无此文件**；且树中 `interface-contracts.md` 已覆盖「封套 / 错误码 / 幂等 / 身份」 | 出现**树外文件**，与 LAY-01「封闭枚举」自相矛盾；实施者无处落盘 | 二选一：①把 `mcp-contract.md` 补进 §3.2 树；②判定其内容已被 `interface-contracts.md` 覆盖，从 D-4 与 L1112 中删去，改称「3 份合同」 |
| 4 | §8.1 **D-3 L1101** / §10 **L1112** | D-3 把阶段映射落在 **`shared/stage-map.json`**，L1112 也列入 P1 静态数据，但 **§5.1 `src/shared/` 树只有** `intent-routing.json` / `source-layout.json` / `epochs.json` / `index-axes.json`，**无 `stage-map.json`**；§3.2 树与 §6.4 契约数据表同样未登记 | D-3 的唯一落点在资产清单中不存在，等于"已裁定但无处实施" | 在 §5.1 `src/shared/` 下补 `stage-map.json` 一行，并在 §6.4 表补一行（编译方 = `check-specs.mjs --compile`，出口 = V10 映射表无孤儿阶段） |
| 5 | §3.6.4 **L413** vs §6.10 **L1024** | L413：「`run.json.epochId` 由 `infra/draft-writer.mjs` 按 **`(runSeq, observedAt)`** 查表生成」；L1024：「查 `shared/epochs.json`」 | `epochs.json` 结构是 `opensAt` / `closesAt` **区间语义**（L409-410），`runSeq` 不是查表键；按 `(runSeq, observedAt)` 无法确定落区 | 改为「按 `observedAt` 落区查询（`opensAt ≤ observedAt < closesAt`，`closesAt=null` 表示当前基线），`runSeq` 不参与查表」 |
| 6 | §3.2 **L133** | `implementation-validation.md`（V-xx）在**全文只出现这 1 次**：未被 §3.4 计数、未被 §6.4 契约表登记、未被任何章节引用 | 树内孤儿资产 | 或补进 §6.4 契约数据表 + V1~V16 判据引用，或从 §3.2 树移除 |

---

## 四、文档未覆盖的实施级风险（建议新增 M-12 ~ M-14）

这几处是代码与目标结构之间的**真实冲突**，文档 §7 漂移清单未收录。它们比上述文档内一致性缺陷风险更高，因为会被 P3 物理隔离直接放大。

### M-12（建议新增）`render.mjs` 硬编码 `gov-out/` 前缀 vs 项目隔离布局

- **实测**：`src/gov/render.mjs:371` — `manifest.docs.push({ name, path: \`gov-out/${relPath...}\`, ... })`，**输出路径前缀硬编码**。
- **冲突**：§3.2 目标树为 `data/projects/<id>/gov-out/`，§6.8 的 `manifest.docs[].path` 示例也写 `gov-out/indexes/...`（L438）。P3 搬迁后两者必然不同层。
- **风险**：MCP 的 `markdown` operation 以 `manifest.docs[].path` / `name` 为**唯一白名单**（INV-07）。前缀不一致时，MCP 找不到投影文档 → 干净克隆下白名单为空（D-7 已识别此风险但归因于 `.gitignore`，未归因于路径基准）。
- **建议**：§7 增 M-12，P2 阶段把 `gov-out/` 前缀参数化为 `govOutDirOf()` 单一来源；§6.8 的 path 示例改为「相对 `govOutDirOf()` 的路径」，避免第二处硬编码。

### M-13（建议新增）`scanSource` 多目录前缀规则与"六层同构"冲突

- **实测**：`src/gov/engine.mjs:377` — `const prefix = dirs.length > 1 && dir !== dirs[0] ? \`${dir...}/\` : '';`
- **行为**：扫描多目录时，**第一组目录不加前缀，第二组起加 `dir/` 前缀**。因此 `files.path` 与 `claimId` 的 `origin` 在不同层之间**格式不统一**；且 `subdir = rel.split('/')[0]`（L391）在首层取到的是层内子目录名，在其余层取到的是层名 → **主题分类（topic）跨层不一致**。
- **冲突**：§3.2「四组目录 `sources / drafts / evidence / gov-out` 复用同一套层名」、§3.5 的落点路径生成规则，均假定路径以层名开头。
- **风险**：P3 迁移后同一层名在不同组下产生不同 `claimId` 前缀 → LAY-09 证据链与 V11 可回读性受损。
- **建议**：§7 增 M-13，明确"`claimId` 的 `origin` **必须**以层名开头"；实现侧把 prefix 规则改为无条件 `dir/` 前缀（属 P2 行为变更，需同步 74 项测试）。

### M-14（建议新增）`files` 表残留登记不可回读

见 §二 第 6 条。建议在 §1.1 与 §7 各记一次：台账不是源层清单的镜像，清理后残留登记会让"账本有 2 条 files"被误读为"源层有 2 篇文档"。

### M-15（建议新增）`README.md` 与 D-1 裁定冲突未闭环

- **实测**：`README.md` L51-54 仍建议 `cp -r .../plans ./plans` 与 `mkdir -p plans`；L196 台账行、L205 收口顺序沿用旧口径。
- **文档已登记**：M-10（L1065）已如实记录这一点，**故这不是遗漏，是已知待办**。
- **建议**：把 M-10 提到 §0 结论或 §9 验证清单的"下一轮必做"里——它与 `.mcp.json` 阻塞同源，是恢复可用性的必经一步。

---

## 五、未决策项建议（D-3 ~ D-12）

文档 §8.1 已给出十条"已建议裁定"，质量很高：每条都有现场 FACT 依据、影响面/出口判据、以及**否决退路**，符合本项目的"判定必须可回读"纪律。以下是评审意见。

### 5.1 逐项评估

| # | 文档建议 | 评审意见 | 关键依据 / 需补强处 |
|---|---|---|---|
| **D-3** 阶段轴 | 不新增第四套主轴，三轴用 `shared/stage-map.json` 显式映射 | ✅ **同意** | 依据成立：`engine.mjs:437` 的 `STAGES` 7 段是生命周期状态机，与六层目录的写入落点不是同一维度。**但落点未登记** —— 必须补进 §5.1 `src/shared/` 树与 §6.4 表（见 §三 第 4 条），否则"已裁定但无处实施" |
| **D-4** 备份召回 | 混合召回，抽取四部分重写为治理专属 4 份合同 | ✅ **同意，但需先做三分类表** | 依据扎实（备份 `specs/` 7 份共 965 行、v0.2 runtime 会引入第二权威）。**实施前必须先出"召回 / 重写 / 弃用"逐份判定表**，并解决 `mcp-contract.md` 树外问题（§三 第 3 条）。建议同时明确：`interface-contracts.md` 与 `mcp-contract.md` 的职责边界，避免两份都声称权威 |
| **D-5** skill 数量 | 5 个动作族（采集/起草/裁定/校验/发布） | ✅ **同意** | 与 §1.4 实测红线一致（强制力只能落确定性门禁）。建议在验收判据里加一条：**每个 skill 至少对应一个零模型调用判据**（文档已有此表述，建议提升为硬性否决条件） |
| **D-6** `claims.facet` | 新增四类受控枚举 `knowledge/business/function/as-is`，允许 `NULL` | ✅ **强烈同意** | 评审方**实测验证**：`ALTER TABLE claims ADD COLUMN facet TEXT CHECK (...)` 在 `node:sqlite` 下执行成功且 CHECK 生效；`claims` 当前 0 行 → **零回填成本**，技术上无阻力。建议 `facet` 同时落 `claims` 表与 `run.json`（文档已列），并明确 `NULL` 仅代表"存量/未声明"，不参与 `by-facet/` 分组 |
| **D-7** `gov-out/` 版本管理 | 提交 `manifest.json` + 4 篇主文档，忽略派生索引 | ✅ **同意，但前置条件要写进 P0** | 逻辑无误（干净克隆若丢 `manifest.json`，MCP 白名单为空）。**建议把"先建 `.gitignore`"从 §5.4 第 1 步提升为 D-7 的硬前置**，否则 §3.2.1 序 0 与 D-7 之间存在无主依赖。另需叠加 M-12（前缀基准） |
| **D-8** 主体权限 | 延后到 P5，一期只做注册表 allowlist + 显式 `projectId` | ✅ **同意，但加一条最低动作** | 依据充分：`web/server.mjs` 10 处 `actor: 'kanban'` 硬编码（行号 535/644/676/692/714/737/747/764/826/869，逐条实测一致）、无登录/会话/角色表。**建议即使不落主体权限，也应先把 10 处硬编码集中为单一常量**，否则 P5 改造面被放大 10 倍 |
| **D-9** epoch 粒度 | 按 ADR/里程碑开闭，`EPOCH-YYYYMMDD[-slug]`，机器查表生成 | ✅ **同意，但需修正查表规则** | 依据成立（`events` 0 行、`generatedAt` 是渲染时间、全库 grep `epoch`/`timeline` 0 命中）。**唯一需改**：查表按 `observedAt` 落区（`opensAt ≤ observedAt < closesAt`），`runSeq` 不参与（见 §三 第 5 条） |
| **D-10** 索引命名空间 | 统一收拢为单一 `gov-out/indexes/{timeline,by-req,by-unit,by-facet}/` | ✅ **同意** | 与 LAY-11 / IDX-07 自洽，且避免 `facets/` 与 `indexes/` 并存导致"两个索引命名空间"。**必须同步修 §6.1 ⑪ 行 L833**（见 §二 第 5 条），否则正文与表格打架 |
| **D-11** 受控 ID 绑定 | 复用 `engine.mjs:116` 的 `CONSUMABLE_KEY_RE` 与模板 §11.0 键表，不建第三套编号 | ✅ **同意** | 行号实测准确。补充一点：`CONSUMABLE_KEY_RE` 当前允许 `TBL/TC/BUG/CR/ADR/V-` 等前缀，而 D-11 只用 `FR-/PR-/NFR-/UNIT-/IF-`。建议在 `index-axes.json` 中显式声明**本次索引采用的前缀子集**，避免白名单过宽导致"登记了不该有索引的键" |
| **D-12** 冷归档 | 一期全留，超阈值按 epoch 打包，保持 `runId` O(1) 反查 | ✅ **同意** | 依据成立（`drafts/` 尚不存在、`events`/`claims` 0 行）。建议把阈值与触发方式写进 `epoch-contract.md` 而非只在设计文档里，否则运行期无判据可依 |

### 5.2 补充建议（文档未列的未决策项）

| # | 建议 | 理由 |
|---|---|---|
| **D-13（新）** | **§3.2 树中 `specs/` 的合同份数与 §3.4 计数统一**，并把"树内每一份合同都在 §6.4 有对应行"定为 LAY 判据 | 当前树 12 份 / §3.4 写 8 份；`implementation-validation.md` 只出现 1 次。**建议新增条款：资产登记三处（§3.2 / §5.1 / §6.4）必须互为闭集**，否则每次新增资产都会重复出现这次的漂移 |
| **D-14（新）** | **投影输出路径基准从 `gov-out/` 改为参数化**（M-12 的裁定落点） | 硬编码前缀是 P3 物理隔离的确定性断点，且 MCP 白名单依赖 `manifest.docs[].path`。建议与 D-7 合并到 P2 一次性解决 |
| **D-15（新）** | **`claimId` 的 `origin` 必须以层名开头**（M-13 的裁定落点） | 现有多目录扫描首层无前缀，会导致跨层 `claimId` 形态不一致、topic 分类漂移。建议作为 P2 的行为变更项，与 74 项测试同步评估 |

### 5.3 决策项之间的依赖提示

- **D-4 → D-10**：D-4 决定合同份数与命名，D-10 决定索引命名空间。两者都改 `specs/` 与 `shared/*.json`，**必须在同一次 P1 冻结中一起定稿**，否则会出现两轮编译产物互相覆盖。
- **D-6 → D-11**：`facet` 与 `reqIds`/`units` 共用 `run.json` 白名单机制（IDX-05）。建议**一次性把 `facet` 的四值枚举写进 `index-axes.json`**，与 `reqIds`/`units` 同处一份编译产物，避免再开第四个静态数据文件。
- **D-8 → D-7**：D-7 的"干净克隆可回读"若要在 P5 后仍成立，需考虑 `actor` 字段是否入 `manifest`/`events`。建议在 D-8 裁定中一并说明，避免 P5 推翻 D-7。

---

## 六、建议修订顺序

| 轮次 | 内容 | 判据 |
|---|---|---|
| **第 1 轮（改事实，不改设计）** | §二 的 8 条口径修正 + `vocabulary` 行数补录 | 全文 grep `10 张表` / `8 个 .mjs` / `57 个` / `30 个` 口径统一；§6.1 ⑪ 行含四轴 |
| **第 2 轮（补登记表）** | §三 第 3/4/6 条：`mcp-contract.md` 去留、`stage-map.json` 入 §5.1+§6.4、`implementation-validation.md` 入表或移除 | §3.2 / §5.1 / §6.4 三处对同一资产无矛盾 |
| **第 3 轮（改方向与归属）** | §三 第 1/2/5 条：`DOM ← INF` 箭头、intent-routing 编译归属唯一化、epoch 查表改落区 | §4.1 图与 §0/§4.4 一致；三处编译归属同源 |
| **第 4 轮（增漂移项）** | §7 新增 M-12 / M-13 / M-14；§8.1 增 D-13 / D-14 / D-15 | 新增项均可现场复跑回读 |
| **第 5 轮（下一会话）** | M-10：同步根 `README.md`（L51-54 / L196 / L205） | README 不再建议恢复 `plans/`，与 D-1 裁定一致 |

**不建议**在设计文档中直接写入实施细节（如 epoch 阈值的具体数值、facet 枚举的映射表），这些应落在 `specs/*.md` 合同里，避免同一口径两处维护。

---

## 七、复核方法与可复跑命令

本次评审全部为只读操作，核心复核命令如下（在 `D:/codes/hamburger` 下）：

```bash
# 台账表结构与行数
node -e "const {DatabaseSync}=require('node:sqlite');const db=new DatabaseSync('gov-data/gov.sqlite',{readOnly:true});
console.log(db.prepare(\"SELECT name FROM sqlite_master WHERE type='table'\").all().map(r=>r.name).join(','))"

# 测试基线
node --test tests/*.mjs          # 74 项 / 51 pass / 23 fail（23 项全在 mcp-stdio.test.mjs）

# 计数口径
find reference -type f | wc -l                                   # 93
find doc/intent-model-ab -type f | wc -l                         # 45
find src -type f -name '*.mjs' | wc -l                           # 7
ls -1 templates/*.md | wc -l                                     # 24
find research -type f -name '*.md' | wc -l                        # 38

# 代码级风险点
sed -n '371p' src/gov/render.mjs     # 硬编码 'gov-out/' 前缀
sed -n '377p' src/gov/engine.mjs     # scanSource 首层无前缀规则
sed -n '13p;71p' src/gov/cli.mjs     # SOURCE_DIR='plans' / buildAll 未传 dataDir
sed -n '32p' src/mcp/server.mjs      # MCP_DATA_DIR ?? 'plans'
cat .mcp.json                        # MCP_DATA_DIR: "plans" → 启动拒绝的根因
```

---

## 八、本轮声明

**本轮未修改任何既有文件。** 未改动 `doc/2026-11-13-project-structure-design.md`、根 `README.md`、`src/`、`tests/`、`scripts/`、`templates/`、`gov-data/`、`gov-out/` 与任何门禁脚本；未创建任何目录；未新增事件类型、MCP operation 或顶层目录。本报告为**新增**的评审记录文件，所有修正建议均以建议形式给出，未落地。
