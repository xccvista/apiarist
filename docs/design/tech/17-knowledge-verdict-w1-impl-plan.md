# 17 · 知识真值裁决 W1 · T1–T6 详细实现计划

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../../README.md)。

日期：2026-12-06 · 状态：**执行计划**（前置裁定未完成前不得动代码）
设计契约：[16-knowledge-verdict-w1.md](./16-knowledge-verdict-w1.md)（本文只排执行顺序与锚点，**不改设计**；设计有异议先回 16 号文裁定）
锚点核实：2026-12-06 逐文件回读（行号以当日磁盘为准；实现时若漂移，以符号名为准重新定位）

---

## 0. 开工前置（硬门槛，缺一不得动代码）

| # | 事项 | 状态 |
|---|---|---|
| P1 | **U-1**：立 ADR（`docs/decisions/` 顺延编号）并登记进 [重构任务台账](../refactor-tasks-for-local-model.md) | ✅ 已立 [ADR 0021](../../decisions/0021-knowledge-verdict-w1.md)（2026-12-09），台账已登记 |
| P2 | **U-2**：裁定 D-1（主键 card_id）/ D-2（stale 不落库）/ D-3（RPC 无 decidedBy） | ✅ 三项均接受（ADR 0021 §2，含 D-2 连带影响：stale 通知推 W2） |
| P3 | 工作分支 `git checkout -b refactor/w1-verdict`，开工前 `git status` 干净 | 每张卡开工时复核 |
| P4 | 每张卡第一步调用 `rust-best-practices` skill（AGENTS.md §0，不得以「改动小」跳过） | 强制 |
| P5 | 批量改文件前把目标文件抄到 `target/` 作快照（AGENTS.md §4：回滚目标是快照不是 HEAD，本仓常年脏） | 强制 |

**U-9 不阻塞本计划**：`kn_provenance` 本波无生产写路径（16 号文 §3.3 边界注），T3 只交表 + Store + 测试。

## 0.1 预检结论（2026-12-06 已核实，U-4/U-6/U-7 可关闭）

| # | 结论 | 证据锚点 |
|---|---|---|
| U-4 ✅ | `knowledge/card/decide`、`knowledge/snapshot/lock` 均**直写 + 事后审计**：无 `permission::ask`、无审批通道；knowledge 域仅 `save_source` 用写意图（仲裁并发编辑，非人工审批）。**W1 裁决沿用同级处理：不走审批、不用写意图** | [knowledge_card.rs#L87](/crates/apiarist-core/src/endpoint/dispatch/knowledge_card.rs#L87)、[knowledge_catalog.rs#L102](/crates/apiarist-core/src/endpoint/dispatch/knowledge_catalog.rs#L102)、[knowledge/sources.rs#L62](/crates/apiarist-core/src/knowledge/sources.rs#L62) |
| U-6 ✅ | `assets.content_hash` 生产写入点全集：唯一 INSERT 源头 `create_asset`（唯一调用方 register 恒 `hash_file` 后传 `Some(&hash)`）；唯一 UPDATE `update_asset_content` 强制传 hash；`preserve_asset` / `add_asset_ref` 不改 hash。**「artifact 态资产必然有 hash」在生产路径层面成立**；但列可空、类型 `Option` → T2/T5 **保留「hash 为空即拒」防御，不得当作不变量删掉** | [assets_lifecycle.rs#L30](/crates/apiarist-core/src/state/assets_lifecycle.rs#L30)、[assets/register.rs#L58](/crates/apiarist-core/src/assets/register.rs#L58) |
| U-7 ✅ | `kn_cards` 全仓唯一 DELETE 路径 = `purge_project_rows`（项目删除级联）；无单卡删除 RPC；快照 revoke 是 UPDATE 不删行。「撤回保留行」不受影响。**新联动点：purge 须为两张新表补显式 DELETE**（见 T2 步骤 8，16 号文原「三处同步点」之外的第四处） | [row_mappers_schema.rs#L5](/crates/apiarist-core/src/state/row_mappers_schema.rs#L5)、L40 |

## 0.2 全局纪律（每张卡都适用）

- **门禁五条，每卡交付前全绿**（pre-commit 也会跑，不得 `--no-verify`）：

```bash
cargo test --workspace                                  # 基线 401，只增不减
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
bash scripts/check_rs_lines.sh                          # 单文件 < 300 行
python3 scripts/unwrap_scan.py --gate                   # 生产 panic 点 = 0
```

- 测试计数以 `cargo test --workspace` 为准，**不用** `grep -c "#\[test\]"`。
- 红线速查：生产零 `unwrap/expect/panic/todo`；零 `unsafe`；`anyhow::Result`（**不引入 thiserror**）；取连接只走 `Store::conn()`；锁毒化只在 `sync_ext`；≥7 参数改 `*Input`；单文件 <300 行；文件按表归属命名（禁 `misc/helpers/utils/xxx_1`）。
- **零新增依赖**：本波只用既有的 `rusqlite / serde_json / anyhow / uuid`。交付说明里写明「无新增 crate」。
- 不改既有 RPC 方法名 / JSON 字段 / UI 行为；**apiarist-view 零改动**（W1 无 UI，16 号文 §1.2）。
- 不顺手修无关旧账（例：`state/mod.rs` L96 `test_session_unread` 缺 `#[cfg(test)]` 是既有不一致，**不动**）。

## 0.3 依赖图与推荐顺序

```
T1 ──┬── T2 ──┬── T5 ── T6
     ├── T3   │      （T5 不消费 provenance，T3 无下游）
     └── T4 ──┘      （T4 与 T2/T3 无依赖，可并行）
```

单分支顺序执行推荐 **T1 → T2 → T3 → T4 → T5 → T6**（编号序即满足全部依赖；T3 无下游、最独立，放哪都行）。
每卡一个 commit，message 带卡号（如 `w1-verdict: T2 kn_verdicts store 层`）。

---

## T1 · V23 迁移（零行为变更，先落）

**目标**：两张新表建出来 + 台账登记，**不改任何既有行为**。无前置卡。

### 文件改动

| 文件 | 动作 | 锚点与要点 |
|---|---|---|
| `state/schema_migrations_v23.rs` | **新建** | `pub(crate) const MIGRATION_V23`，DDL **逐字照抄** 16 号文 §3.2（含文件头 doc 注释：一卡一条活裁决 / stale 不落库 / evidence_hash 冻结 / 级联删除四条理由） |
| `state/schema_base_migrations.rs` | 改 | L1 `SCHEMA_VERSION: i64 = 22` → `23` |
| `state/mod.rs` | 改 | ① L48/49 之间（字母序 `v11_v16` < `v23` < `v7_v10`）加 `mod schema_migrations_v23;`；② L117/118 之间加 `pub(crate) use schema_migrations_v23::*;` |
| `state/migrations.rs` | 改 | L141（v22 分支末）与 L143（`record_migrations(&tx)?` 调用）**之间**插入：`// ---- v23：知识真值裁决与结构化出处（W1）----` + `if current < 23 { tx.execute_batch(MIGRATION_V23)?; }`。**仿 v21 形态（L132-136），不加 `has_column` 守卫**——`CREATE TABLE IF NOT EXISTS` 自带幂等，v21 注释（L133）明说这一点 |
| `state/backup_maintenance.rs` | 改 | `record_migrations` 元组列表（L122-144）**末尾追加 `(23, MIGRATION_V23)`**——现有条目仅首项带 `i64` 后缀，其余靠类型推断 |
| `state/test_migrations.rs` | 改 | 照 v21 模板（`store_v21_creates_session_plan_table`，L79-101）新增 v23 测试：查 `sqlite_master.sql` 断言 `kn_verdicts` 含 `card_id`/`superseded_by`/CHECK 枚举、`kn_provenance` 含 `verify_mode`/`DEFAULT 'pending'`；`schema_version() == SCHEMA_VERSION` |
| `state/test_store_core.rs` | 改 | ① 表数组（L17-56）在 `"kn_cards"`（L44）后加 `"kn_verdicts", "kn_provenance"`；② checksum 断言在 L122（v15 段末）之后加 v23 一段（**checksum 链自 v16 起断过，这是 v23 重新接上的第一条**） |

### 测试与验收

- 测试 +2~3（迁移测试 1-2 条 + checksum 1 条；表数组项不计条数）。16 号文 §12 预算：+3。
- 验收重点：`assert_eq!(n, SCHEMA_VERSION - 1)`（test_store_core L59-66、test_store_support L99-102、test_store_core L237-240 三处）**自动通过**——它通过即证明 `record_migrations` 台账追加成功；没追加会在这里红，这是设计好的暴露点。
- 升级路径：备份门（migrations.rs L13-17 `current > 0 && current < SCHEMA_VERSION`）自动覆盖 v22→v23，无需改动。

### 风险

- 漏 `record_migrations` 追加 → 台账计数断言红（上面已说，属预期暴露）。
- DDL 与 16 号文不一致 → **逐字抄，不即兴发挥**；列序、CHECK 取值、索引名全部以 §3.2 为准。

---

## T2 · `state/knowledge_verdicts.rs` + types/mappers（依赖 T1）

**目标**：`kn_verdicts` 的 Store 领域方法。**Store 只做存在性 + 乐观并发 + hash 冻结三类守卫**（16 号文 §6.2）；「迁移是否合法」「证据够不够」归 T5 门面调 T4 纯函数判。

### 文件改动

| 文件 | 动作 | 锚点与要点 |
|---|---|---|
| `state/knowledge_verdicts.rs` | **新建**（<250 行） | 方法见下 |
| `state/types_records.rs` | 改 | `KnVerdictRow`：snake_case + `pub`，derive 仅 `Debug, Clone, Serialize`，**无 serde rename**（照 `KnCardRow` L124-134）。⚠️ 16 号文 §6.1 原写 `types_core.rs`，**Kn\* 行结构体现状在 `types_records.rs`**（已回写修正）。文件 261 行 → 约 291，**逼近 300 红线**：若实测超限，停下来报告，不要硬塞也不要拆文件 |
| `state/types_inputs.rs` | 改 | `KnVerdictInput<'a>` **7 字段**：`card_id / status / from_status / superseded_by / evidence_asset / decided_by / note`。照 `InboxItemInput`（L110-123）：`Copy`、`&'a str`、枚举取值写 doc 注释（`status`：unverified\|confirmed\|rejected\|superseded；`decided_by`：user\|kernel\|capability:<id>） |
| `state/row_mappers_schema.rs` | 改 | `kn_verdict_from_row`：**位置索引** `r.get(N)?` 风格（照 `kn_card_from_row` L215-226），不是列名风格。⚠️ 16 号文 §6.1 原写 `row_mappers_core.rs`，**kn_\* mapper 现状全在 `row_mappers_schema.rs`**（已回写修正）。252 行 → 约 275，仍 <300 |
| `state/mod.rs` | 改 | `mod knowledge_verdicts;`（L32 `knowledge_summary` 后，字母序）；`#[cfg(test)] mod test_knowledge_verdicts;`（L81 `test_knowledge` 后）。types/mappers 已被 L110/116 整文件汇出，**无需新增 pub use** |
| `state/row_mappers_schema.rs` | 改 | **`purge_project_rows`（L5 起）在 `DELETE FROM kn_cards`（L40）之前补两行显式 DELETE**：`kn_verdicts` / `kn_provenance`（按 card_id 子查询，照 L40 写法）。既有风格是逐表显式枚举、不依赖 FK 级联；`kn_provenance` 的 DELETE 虽属 T3 的表，**也在这里一并加**——两卡并行时避免同函数冲突 |

### `knowledge_verdicts.rs` 方法清单（16 号文 §6.1 + 一处补充）

```rust
pub fn set_kn_verdict(&self, input: KnVerdictInput<'_>) -> Result<KnVerdictRow>;
pub fn get_kn_verdict(&self, card_id: &str) -> Result<Option<KnVerdictRow>>;
pub fn list_kn_verdicts(&self, status: Option<&str>, limit: i64, offset: i64) -> Result<Vec<KnVerdictRow>>;
pub fn list_verdicts_by_evidence(&self, asset_id: &str) -> Result<Vec<KnVerdictRow>>;
// 补充（§6.1 原清单未覆盖 T6 的项目范围场景）：
pub fn list_kn_verdicts_for_project(&self, project_id: &str, spec_id: Option<&str>) -> Result<Vec<KnVerdictRow>>;
```

`list_kn_verdicts_for_project` 用 SQL join（`kn_verdicts` JOIN `kn_cards` ON card_id JOIN `kn_snapshots` ON snapshot_id，WHERE project_id [+ spec_id]），**不在门面内存过滤**——照 `list_kn_snapshots(project_id, spec_id)`（knowledge_sources_snapshots.rs L194-209）的形态。

### `set_kn_verdict` 实现步骤（顺序即守卫顺序，照 `decide_kn_card` L152-176 的守卫序列）

1. 取值守卫：`anyhow::ensure!(matches!(status, "unverified" | "confirmed" | "rejected" | "superseded"), "裁决状态取值：unverified | confirmed | rejected | superseded")`；
2. 卡存在性：`self.get_kn_card(card_id)?.with_context(|| format!("知识卡不存在: {card_id}"))?`；
3. 目标态为 `confirmed`/`rejected` 时：`evidence_asset` 非空守卫（文案见 16 号文 §8「缺证据」行）→ 查资产行 ensure 存在 → **冻结 `evidence_hash = assets.content_hash`，为 `None` 即拒**（「证据资产尚未冻结 hash…」）。**hash 不接受入参**（U-6 结论：生产路径虽有 hash，防御保留）；
4. 写路径二分：`from_status == None` → `INSERT ... ON CONFLICT(card_id) DO NOTHING`；否则 `UPDATE ... WHERE card_id = ?1 AND status = ?2`。两路 `n == 0` 均报 `"知识卡裁决已被其他操作修改，请刷新后重试"`（INSERT 路 n==0 = 并发下别人先建了，让对手赢）；
5. 撤回分支（目标 `unverified`）：`evidence_asset/evidence_hash/superseded_by` 置 NULL、更新 `decided_by/decided_at`——**保留行不删行**（16 号文 §4.1 硬规矩 3）；
6. 写入块结束后**重新取 conn** 回读：`.context("知识卡裁决后读不回")`；
7. `list_verdicts_by_evidence` 的 WHERE 走部分索引 `idx_kn_verdicts_evidence`（`evidence_asset IS NOT NULL`）；
8. 时间戳 `now_ms()`；取连接只走 `self.conn()`。

### 测试（新建 `state/test_knowledge_verdicts.rs`，6 条，16 号文 §12）

1. `status` CHECK 负例（直插 `'stale'` 必须报错）；2. 卡不存在拒写；3. 一卡一条（重复 upsert 不增行）；4. 乐观并发失败（手工改 status 后用旧 `from_status` 更新 → n==0 报错）；5. 项目 purge 后裁决消失（走 `purge_project_rows` 验证 T2 步骤 8 的显式 DELETE）；6. `list_verdicts_by_evidence` 命中。
fixture：`Store::open` 自动建表（**不手写 CREATE TABLE**，照 knowledge/tests.rs `setup()` L6-13 思路）；造卡走 `add_kn_card`。

### 风险

- `types_records.rs` 逼近行数红线（上面已说：超限停下报告）。
- 语义守卫漏进 Store（「confirmed→rejected 不可直改」这类判断**不在本卡**，在 T5）——Store 只管存在性/并发/hash。

---

## T3 · `state/knowledge_provenance.rs`（依赖 T1）

**目标**：`kn_provenance` 的 Store 读写。**W1 边界：本波无生产调用方**（U-9 未裁定写路径接线），方法先行交付、仅测试覆盖；`pub` 方法不触发 `dead_code` 警告。**文件头 doc 注释必须写明这一点**，防止后来者误接。

### 文件改动

| 文件 | 动作 | 要点 |
|---|---|---|
| `state/knowledge_provenance.rs` | **新建**（<180 行） | `add_kn_provenance(KnProvenanceInput<'_>) -> Result<KnProvenanceRow>` / `list_kn_provenance(card_id) -> Result<Vec<KnProvenanceRow>>` / `list_kn_provenance_by_ref(kind, ref_id) -> Result<Vec<KnProvenanceRow>>` |
| `state/types_records.rs` | 改 | `KnProvenanceRow`（10 字段，同 T2 风格）。⚠️ 与 T2 共文件，**若 T2 已把文件推近 300 行，本卡先报行数再动** |
| `state/types_inputs.rs` | 改 | `KnProvenanceInput<'a>`：`card_id / kind / ref_id / doc_hash / quote_text / quote_offset / verified_at / verify_mode / created_at`——**≥7 字段，按守则必须 `*Input`**，函数体首行解构（照 inbox.rs L9-18） |
| `state/row_mappers_schema.rs` | 改 | `kn_provenance_from_row`（位置索引；`quote_offset/verified_at` 为 `Option<i64>`） |
| `state/mod.rs` | 改 | `mod knowledge_provenance;`（L29/30 之间，字母序 provenance < sources_snapshots）；`#[cfg(test)] mod test_knowledge_provenance;`（test_knowledge_verdicts 后） |

### 实现要点

- `kind` 守卫 5 值（source/snapshot_doc/asset/web/message），文案照 16 号文 §8 风格自拟中文；
- `quote_text` 必填非空守卫；
- `verify_mode`：**INSERT 不传该列，让 DB `DEFAULT 'pending'` 生效**（测试断言默认值），不在 Rust 侧重复写默认值；
- `created_at = now_ms()`；purge 的 DELETE 已在 T2 加过——**若执行顺序调整导致 T3 先于 T2，自查 `purge_project_rows` 是否已有本表 DELETE，没有就补**。

### 测试（新建 `state/test_knowledge_provenance.rs`，4 条）

1. `kind` CHECK 负例；2. `verify_mode` 默认 `'pending'`；3. `(kind, ref_id)` 反查命中；4. 卡删除（purge）级联。

---

## T4 · `knowledge/projection/` 纯函数（与 T2/T3 无依赖，可并行）

**目标**：零 IO 判定函数 + 表驱动穷举测试。这是 W1 可测性的核心收益（D-2）。

### 文件改动

| 文件 | 动作 | 要点 |
|---|---|---|
| `knowledge/projection/mod.rs` | **新建**（<60 行） | `mod verdict;` + `pub use verdict::*;` |
| `knowledge/projection/verdict.rs` | **新建**（<220 行） | 类型：`StoredVerdict`（4 值）/ `AnchorKind`（5 值）/ `AnchorFacts` / `EvidenceFacts` / `StaleReason`（6 值）/ `EffectiveVerdict`（**只有 `Stored(StoredVerdict)` 与 `Stale{from, reason}` 两个变体**）/ `VerdictReject`；函数：`effective_status(...)` + `check_upgrade(...)`。契约逐字照 16 号文 §7.1 |
| `knowledge/projection/tests/mod.rs` | **新建** | 只 `mod verdict; mod provenance;` |
| `knowledge/projection/tests/verdict.rs` | **新建** | 表驱动穷举 §7.2 六级优先级（9 条预算） |
| `knowledge/projection/tests/provenance.rs` | **新建** | 锚点映射 2 条：五类 `kind` 的参与/不参与失效；`web`/`message` 不参与 |
| `knowledge/mod.rs` | 改 | 加 `mod projection;` + `pub use projection::*;`（沿用既有 `mod x; pub use x::*;` 风格；字母序放在 `mod links;` 附近即可，**`mod verdict;`（T5 的门面）与 `mod projection;` 是两回事**） |

### 实现要点

- `effective_status` 优先级**写成代码顺序**（16 号文 §7.2 六级）：Unverified 直返 → Superseded 只查目标 → evidence 缺失/资产不在 → 资产墓碑 → hash 不符（**任一 `None` 即 `AssetChanged`，保守**）→ anchors 逐条**取第一条命中**；
- `check_upgrade` 返回 `Result<(), VerdictReject>`，`VerdictReject` 携带原因枚举，**中文文案翻译在 T5 门面**（纯函数不产文案也不返回 `anyhow`）；
- 零 IO、零 Store、无 `Result` 错误路径（判定不了就是 `Stale`）；**不产生 unwrap**（unwrap_scan 门禁）；
- **两个 `verdict.rs` 不得合并**：`knowledge/verdict.rs`（T5 门面，有 IO）≠ `knowledge/projection/verdict.rs`（本卡，纯函数），同名是刻意的（16 号文 §7 消歧注）；
- 表驱动样例**照 16 号文 §12 修订后版本**：证据链用例走 `evidence` 入参（`Confirmed` + `evidence: None` 必先命中 `EvidenceGone`，到不了 `AssetChanged`），锚点用例才走 `anchors`。

### 测试与验收

- +11 条（verdict 9 + provenance 2）。验收 = 门禁五条全绿 + 判定表穷举无遗漏（对照 §7.2 六级 × §5.2 四目标态逐格勾）。

---

## T5 · `knowledge/verdict.rs` 业务门面（依赖 T2 + T4）

**目标**：IO 编排 + 升态守卫 + 审计留痕。**不走审批、不用写意图**（U-4 预检结论）；**不写收件箱**（16 号文 §9.2）。

### 文件改动

| 文件 | 动作 | 要点 |
|---|---|---|
| `knowledge/verdict.rs` | **新建**（<300 行） | `decide_verdict` + `list_verdicts`，签名见下 |
| `knowledge/mod.rs` | 改 | `mod verdict;` + `pub use verdict::*;`（字母序末尾，sources 之后） |
| `knowledge/tests.rs` | 改 | 追加 6 条门面测试（fixture 用既有 `setup()` L6-13） |

### 门面签名（≤6 参数，保持位置参数，**不建 Input**）

```rust
/// D-3：`decided_by` 不作为入参暴露——内核在此固定写 "user"。
/// kernel/capability 自升是后续 ADR（U-5），届时再评估改 `*Input`。
pub fn decide_verdict(
    store: &Store, card_id: &str, status: &str,
    evidence_asset: Option<&str>, superseded_by: Option<&str>, note: Option<&str>,
) -> Result<KnVerdictRow>;

pub fn list_verdicts(
    store: &Store, project_id: &str, spec_id: Option<&str>,
) -> Result<Vec<(KnVerdictRow, EffectiveVerdict)>>;
```

### `decide_verdict` 流程（顺序固定）

1. 取值守卫：4 值白名单 + **`stale` 显式拒**（文案「stale 由内核按证据 hash 现算，不能作为裁决提交」，16 号文 §8）；
2. 卡存在性（同 T2 文案）；
3. `get_kn_verdict(card_id)` 读现态（`None` = 无记录）；
4. 组装 `EvidenceFacts`：`evidence_asset` 非空时查资产行（found / recorded_hash / current_hash / live）；
5. **调 T4 `check_upgrade(现态, 目标态, facts)`**——`confirmed↔rejected` 不可直改、`superseded` 需已有裁决的目标、同态拒绝等**全部语义判定在这里发生**（Store 层不判）；
6. `VerdictReject` → 16 号文 §8 对应中文文案 → `anyhow::bail!`/`ensure!` 返回；
7. `set_kn_verdict(KnVerdictInput{ ..., from_status: 现态, decided_by: "user", .. })`（乐观并发由 Store 兜底：并发输家拿到「已被其他操作修改」）；
8. **审计**：照 [knowledge/cards.rs#L21](/crates/apiarist-core/src/knowledge/cards.rs#L21) 模板——`AuditEvent::new(None, "knowledge.verdict.decide")`，`detail` **必须同时含 `from` 与 `to`**（D-1 代价：审计即历史，缺一个不可回放），另含 `card_id / evidence_asset / evidence_hash / decided_by / superseded_by`（snake_case）；`audit::record(store, ev)`——**它不返回 Result，不要套 `ignore_with_log` 也不要 `let _ =`**（16 号文 §8）；
9. 无记录提交 `unverified` → 拒（「无记录即未裁决，无需创建裁决」，16 号文 §4.1/§8）。

### `list_verdicts` 流程

`list_kn_verdicts_for_project`（T2）→ 逐行取 evidence facts → `effective_status`（T4）→ 返回 `(row, effective)` 对。**RPC 层把 effective 序列化进 `effectiveStatus` 字段**（T6），视图永远不读库里那个滞后的 `status`（16 号文 §10.2）。

### 测试（`knowledge/tests.rs` 追加 6 条，16 号文 §12）

1. 审计留痕可查：`list_audit_events_scoped` 按前缀 `knowledge.verdict` 命中，detail 含 from+to；2. 缺证据拒升 `confirmed`；3. `scratch` 资产拒升；4. `confirmed→rejected` 被拒（须先撤回）；5. 取代目标无裁决被拒；6. **`decided_by` 落库恒为 `user`**（decide 后回读断言）。
fixture 注意：造证据资产走 `store.create_asset`（assets_lifecycle.rs L30-48，`AssetInput.content_hash: Some(...)`、`state: "artifact"`）；造卡链照 tests.rs L72-73（snapshot → `add_card`）。

### 验收

+6 条；语义守卫全部经由纯函数（review 时对照 §5.2 表逐行）；审计 detail 可回放。

---

## T6 · `endpoint/dispatch/knowledge_verdict.rs` + 注册 + RPC 测试（依赖 T5）

**目标**：两个新 RPC 方法。**只新增，不改既有方法**；frames.rs 零改动。

### 文件改动

| 文件 | 动作 | 锚点 |
|---|---|---|
| `endpoint/dispatch/knowledge_verdict.rs` | **新建** | `pub(super) async fn dispatch_knowledge_verdict(app: &Arc<App>, method: &str, params: &Value, id: Value) -> String`，照 [dispatch/knowledge_card.rs](/crates/apiarist-core/src/endpoint/dispatch/knowledge_card.rs) 形态 |
| `endpoint/dispatch/mod.rs` | 改 | ① L21/22 之间（字母序 catalog < verdict）加 `mod knowledge_verdict;`；② L96（knowledge_card 试调用块）之后、L97（orchestration）之前加同款块：`let f = knowledge_verdict::dispatch_knowledge_verdict(app, method, params, id.clone()).await; if f != UNHANDLED { return f; }` |
| `tests/endpoint_ws.rs` | 改 | 追加 3 条 `#[tokio::test]`，**复用既有 `spawn_test_kernel` / `connect` / `send_text` / `recv_json` 助手**（L23-91），不另立文件、不复制助手；若追加后文件超 300 行，改为新建 `tests/knowledge_verdict_rpc.rs` 并在交付说明注明 |
| `endpoint/frames.rs` | **不动** | knowledge 通配（L55-61）已覆盖 `verdict/decide` 的域刷新；`verdict/list` 以 `/list` 结尾按既有规则不触发刷新（16 号文 §10.3） |

### 两个方法契约

- **`knowledge/verdict/decide`**：入参 `{projectId?, cardId, status, evidenceAsset?, supersededBy?, note?}`（camelCase；**无 `decidedBy`**，D-3）。dispatch 层**不校验缺参**（`.and_then(|v| v.as_str()).unwrap_or("")` 下沉，照 knowledge_card.rs）；项目解析走 `resolve_project`；调 T5 `decide_verdict`；成功帧 `result_frame(json!({"verdict": …, "deepLink": …}))`——deepLink 照 knowledge_card.rs 现成链路（card → `get_kn_snapshot` → `card_link`）；失败 `error_frame`（码 `-32000`，message 即门面中文文案）。
- **`knowledge/verdict/list`**：入参 `{projectId, specId?}`；调 T5 `list_verdicts`；items 字段 **camelCase** 照 16 号文 §10.2：`{cardId, status, effectiveStatus, staleReason, evidenceAsset, evidenceHash, decidedBy, decidedAt}`（ms）。`status` 输出库内写入态，`effectiveStatus` 输出读侧现算态——**两个字段都要有**，缺一个视图就会显示滞后状态。

### 测试（3 条，16 号文 §12）

1. `decide` 缺 `cardId` → `-32000` 且 message 为「知识卡不存在: 」（空串形态）；2. `list` 返回契约：空库时 `items: []`，造一条裁决后断言含 `effectiveStatus` 字段（造数走 WS RPC 链 `spec/create → source/create → snapshot/lock → card/create` 太重时，允许降级为「空数组 + 方法已注册不返回 unknown_method」，**在交付说明注明取舍**）；3. `stale` 作为 `status` 入参 → `-32000`「stale 由内核按证据 hash 现算…」。

### 验收

集成测试 8 → 11；门禁五条全绿；`domain_area_for_method("knowledge/verdict/decide")` 落 knowledge 域（frames.rs 通配，无需改，但测试可顺带断言）。

---

## 交付与登记（全部六卡完成后）

1. 总测试数 **≥434**（401 + 33），以 `cargo test --workspace` 实测为准，交付说明写实际数字；
2. [重构任务台账](../refactor-tasks-for-local-model.md) 登记完成状态与豁免（本计划**无门禁豁免项**）；
3. 交付说明写明：新增文件清单、**零新增依赖**、apiarist-view 零改动、U-4/U-6/U-7 预检结论、U-9 仍开放（provenance 写路径未接线）；
4. 16 号文 §15 的 U-1/U-2 状态随 ADR 与用户裁定更新；U-5（kernel 自升接线）保持独立 ADR，不在本波。

## 附录 A · 对 16 号文的锚点修正（2026-12-06 核实，已回写）

| 位置 | 原文 | 修正 |
|---|---|---|
| §6.1 | `KnVerdictRow / KnProvenanceRow` 进 `types_core.rs` | 实为 **`types_records.rs`**（Kn\* 行结构体现状所在；types_core.rs 放 ProjectRow/AssetRow 等） |
| §6.1 | 行映射进 `row_mappers_core.rs` | 实为 **`row_mappers_schema.rs`**（kn_source/kn_snapshot/kn_card mapper 全在此，位置索引风格） |
| §6.1 | 方法清单 4 个 | 补 **`list_kn_verdicts_for_project`**（T6 的 `verdict/list` 需要项目范围，SQL join 在 Store 层做） |
| §11 | 「三处同步点」 | 补第四处联动：**`purge_project_rows` 为两新表加显式 DELETE**（T2 步骤；既有风格逐表显式枚举，不依赖 FK 级联） |
