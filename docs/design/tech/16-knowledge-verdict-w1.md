# 16 · 知识真值裁决（W1）详细设计

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：FR-KN、ADR 0021。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

日期：2026-12-06 · 状态：**`DESIGN`**（落代码前必须立 ADR）
上游依据：[知识投影·资产账本调研](../../research/knowledge-projection-and-assets.md) §3.1 / §3.2 / §9.1(b) / §9.1(h) / §9.4 W1
波次定位：**W1**（W2 渲染落盘、W3 自指资产、W4 读入口收敛 均以本文为数据地基）

> 本文是**详细设计**，不是实现记录。文中所有 Rust/SQL 签名是**待实现契约**。
> 本轮**未改动任何代码、迁移或既有文档**，未跑门禁、未提交。
> 与上游研究文档草案的**三处修正**在 §2，逐条需要裁定。
> 2026-12-06 review 修订：逐条回读代码后修正 3 处事实锚点（`state/` 文件数、审计前缀查询行号、台账条目写法），收敛 3 处内部不一致（无记录≠建 `unverified` 行、`EffectiveVerdict` 枚举变体、锚点计数），并补齐 `kn_provenance` 写路径边界（U-9）与测试模块注册提醒（§12）；复核 §4.1/§7.1 时另修正 §12 表驱动样例与 §7.2 优先级 3 的矛盾（`Confirmed` + `evidence: None` 到不了 `AssetChanged`）。
> 2026-12-06 实现计划轮：§6.1 锚点修正（行结构体在 `types_records.rs`、mapper 在 `row_mappers_schema.rs`，补 `list_kn_verdicts_for_project`），§11 补第四处同步点 `purge_project_rows`——执行细节见[实现计划 17](./17-knowledge-verdict-w1-impl-plan.md)。

---

## 1. 范围与非目标

### 1.1 W1 要解决的唯一问题

用户裁定（`USER` 2026-12-06）要求投影「派生记录正确的结论、明确标注探索过的错误路径」，其**唯一前置**是：**每条结论必须有一个内核能判、模型不能自升的真值状态**。W1 只做这一层数据地基。

| W1 交付 | 说明 |
|---|---|
| `kn_verdicts` 表 + V23 迁移 | 每张知识卡一条活裁决 |
| `kn_provenance` 表 + V23 迁移 | 结构化出处行：表 + Store 读写 + `effective_status` 消费；**生产写路径本波不接线**（§3.3 边界注、U-9） |
| `knowledge/projection/verdict.rs` 纯函数 | 有效态判定 + 升态资格判定，零 IO |
| `state/knowledge_verdicts.rs` / `state/knowledge_provenance.rs` | Store 领域方法 |
| `knowledge/verdict.rs` 业务门面 | 升态守卫 + 审计留痕 |
| RPC `knowledge/verdict/decide`、`knowledge/verdict/list` | 只新增，不改既有方法 |

### 1.2 明确非目标（越界即改设计）

| 不做 | 归属 | 理由 |
|---|---|---|
| 渲染投影 Markdown、落盘投影目录 | W2 | W1 无产物文件；`rejected` 否定前缀等措辞纪律在 W2 固化 |
| 投影文档进 `assets` 账本 / `asset_roots` | W3 | 自指坑（研究 §3.2）在 W3 堵 |
| 检索类工具默认只搜投影、源文档来源信封 | W4 | 读入口收敛 |
| `projection_cursor`、dirty 现算、`knowledge/projection/state` | W5 | 调度依据，W1 无调度 |
| 注册任何工具面方法给模型 | 永不 | §5.3 纪律；工具面不注册升态工具 |
| UI 呈现（视图新增裁决列/徽标） | W2+ | W1 零 UI 改动；RPC 已可读，视图接入不阻塞 |
| 改 `kn_cards.status`、`kn_snapshots.claims_json`、`kn_cards.provenance_json` 的语义 | 永不 | 会破坏既有 RPC 契约（研究 §9.5 R1） |

---

## 2. 对上游草案的三处修正（**需裁定**）

| # | 研究文档草案 | 本文改为 | 为什么 |
|---|---|---|---|
| **D-1** | `kn_verdicts(id INTEGER PRIMARY KEY, card_id TEXT NOT NULL, ...)` + `idx_kn_verdicts_card(card_id,status)` | **`card_id TEXT PRIMARY KEY`**（一卡一条活裁决），主键即索引 | 草案的自增主键 + 普通索引允许**一卡多条同时存活**的裁决，「当前态是哪条」要靠 `MAX(rowid)` 猜——这正是 §3.1 自己批评的「不靠时间戳猜」。历史留痕交给只追加的 `audit_events`（§9），不需要在裁决表里堆版本 |
| **D-2** | `status` 含 `'stale'`，源 hash 变化时**写库降级**为 `stale` | **`stale` 不入表**，是**读侧现算谓词**（`verdict.rs::effective_status`）；表内 CHECK 只允许 `unverified / confirmed / rejected / superseded` | 与研究 §1 结论 #3 同源：`dirty` 不该是「被 UPDATE 的列」，`stale` 同理——它是「记录的 hash vs 当前 hash」的**差值**，写出来就会与真值脱钩，且需要一条无人保证完备的写路径去追所有源。副作用正好符合 W1「零行为变更、风险低」：源保存路径**不新增任何写操作** |
| **D-3** | RPC `knowledge/verdict/decide` 由调用方表达「谁裁决的」 | 入参**不含 `decidedBy`**，内核在该方法内**固定写 `'user'`** | 若 `decidedBy` 是入参，模型只要走同一条 RPC 自称 `user` 就能自升 `confirmed`，§5.3 的整条纪律当场归零。内核自升（确定性证据）走内部 Rust 路径，**不经 RPC**（§5.3） |

**D-2 的连带影响（须确认接受）**：`stale` 的**呈现与收件箱通知**（「你确证过的结论已失效」）随之推到 W2——W1 只保证「读得到正确的有效态」，不保证「主动通知」。这是 W1 风险从「低」保持住的前提。

---

## 3. 数据模型

### 3.1 为什么是独立表，不给 `kn_cards` 加列

`kn_cards.status`（`finalized | draft | conflict | unknown`）是**内容态**——描述这张卡写完了没有、是否与别的卡冲突。`kn_verdicts.status` 是**真值态**——描述这条结论**对不对**。两轴正交：

- `finalized` **不蕴含** `confirmed`：草稿定稿 ≠ 实验验证过。今天 `knowledge/card/decide` 的语义就是内容裁定，改它等于改既有 RPC 契约。
- `unknown`（内容未知）也可以是 `rejected`（明确否定过的路径），而「已否定的路径」恰恰要求内容写清楚错在哪——研究 §3.1 的独立章节需要它。

W1 **不引入任何跨轴约束**（例如「必须 `finalized` 才能 `confirmed`」）。是否收紧留给 W2 渲染时裁定（§12 U-3）。

### 3.2 V23 建表 SQL（**照本仓风格**：`INTEGER` 毫秒时间戳、单行小写蛇形 CHECK、`REFERENCES ... ON DELETE CASCADE`）

新分段文件 `crates/apiarist-core/src/state/schema_migrations_v23.rs`：

```rust
//! 状态库建表脚本：v23（知识真值裁决与结构化出处，W1）。

/// v23：知识真值裁决（`kn_verdicts`）与结构化出处（`kn_provenance`）。
///
/// - `kn_verdicts` 一卡一条活裁决，主键即 `card_id`，历史留痕走只追加的 `audit_events`；
/// - `status` 只存**写入态**：`stale` 由 `knowledge/projection/verdict.rs` 读侧现算，不落库；
/// - `evidence_hash` 是**升态当时冻结**的资产 sha256，与 `kn_provenance.doc_hash` 同一失效链；
/// - 两张表都随 `kn_cards` 级联删除：卡没了，它的裁决与出处同时失去意义。
pub(crate) const MIGRATION_V23: &str = r#"
CREATE TABLE IF NOT EXISTS kn_verdicts (
    card_id        TEXT PRIMARY KEY REFERENCES kn_cards(id) ON DELETE CASCADE,
    status         TEXT NOT NULL CHECK(status IN ('unverified','confirmed','rejected','superseded')),
    superseded_by  TEXT,
    evidence_asset TEXT,
    evidence_hash  TEXT,
    decided_by     TEXT NOT NULL,
    decided_at     INTEGER NOT NULL,
    note           TEXT
);
CREATE INDEX IF NOT EXISTS idx_kn_verdicts_status ON kn_verdicts(status);
CREATE INDEX IF NOT EXISTS idx_kn_verdicts_evidence
    ON kn_verdicts(evidence_asset, evidence_hash) WHERE evidence_asset IS NOT NULL;

CREATE TABLE IF NOT EXISTS kn_provenance (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    card_id       TEXT NOT NULL REFERENCES kn_cards(id) ON DELETE CASCADE,
    kind          TEXT NOT NULL CHECK(kind IN ('source','snapshot_doc','asset','web','message')),
    ref_id        TEXT,
    doc_hash      TEXT,
    quote_text    TEXT NOT NULL,
    quote_offset  INTEGER,
    verified_at   INTEGER,
    verify_mode   TEXT NOT NULL DEFAULT 'pending' CHECK(verify_mode IN ('exact','normalized','pending')),
    created_at    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_kn_provenance_card ON kn_provenance(card_id);
CREATE INDEX IF NOT EXISTS idx_kn_provenance_ref ON kn_provenance(kind, ref_id);
"#;
```

**逐列依据与约束强度**（`FACT/S`：FK 生效已核实——[store.rs](/crates/apiarist-core/src/state/store.rs#L30) 打开库即 `pragma_update(None,"foreign_keys","ON")`）：

| 列 | 约束在哪 | 说明 |
|---|---|---|
| `card_id` | DB 主键 + FK CASCADE | 一卡一条活裁决（D-1）。卡删除即裁决消失，不留孤儿 |
| `status` | DB CHECK | 4 个写入态。`stale` **不在**表内（D-2） |
| `superseded_by` | **仅应用层** | **故意不加 FK**：`ON DELETE SET NULL` 会静默抹掉取代边（研究 §3.1「显式建边、不靠时间戳猜」的反面），`ON DELETE CASCADE` 会连带删掉本卡裁决。取代目标不存在由 §6 守卫报中文错误；卡真被删则读侧降级为 `Stale{取代目标缺失}` |
| `evidence_asset` | 应用层 | 指向 `assets.id`。升 `confirmed` / `rejected` **必填**（§5.2） |
| `evidence_hash` | 应用层 | **升态时从 `assets.content_hash` 冻结**，不由调用方传（传了也不采信）。[assets 表](/crates/apiarist-core/src/state/schema_migrations_v7_v10.rs#L117) 该列可空，故升态要求它非空（§6 守卫 3） |
| `decided_by` | 应用层格式白名单 | `'user'` / `'kernel'` / `'capability:<id>'`；**白名单**而非黑名单，其余一律拒（§5.3） |
| `decided_at` / `created_at` | `now_ms()` | 全库口径：`INTEGER` 毫秒，**不是** RFC3339（对齐 `kn_sources` / `assets`） |
| `verify_mode` | DB CHECK + `DEFAULT 'pending'` | `DEFAULT` 在 `CHECK` 之前，抄 [inbox_items](/crates/apiarist-core/src/state/schema_migrations_v11_v16.rs) 的写法。W1 **只写 `'pending'`**，逐字校验器归 W2（研究 §8.2 关卡②）；先把列建对，避免 W2 再迁移 |
| `doc_hash` | 应用层 | 出处锚点的 sha256。来源三态见 §7 |

### 3.3 失效链：`evidence_hash` 与 `doc_hash` 是同一套东西

```
源文档被改      → kn_sources.content_hash   变 → provenance(kind='source').doc_hash   不符
快照被撤销      → kn_snapshots.status=revoked → provenance(kind='snapshot_doc') 锚点失效
证据资产被改写  → assets.content_hash        变 → provenance(kind='asset').doc_hash   不符
                                                      → kn_verdicts.evidence_hash    不符
```

五类 `kind` 中参与失效的只有 `source` / `snapshot_doc` / `asset` 三类；`web` / `message` **不参与失效**——`message` 不可变，`web` 没有可对比的本地 hash（不做「重新抓取网页」这种不可复现判定）。这条规则写进 `verdict.rs` 的判定表，不靠注释。

> **W1 边界（实现前必读）**：本波 `kn_provenance` 只交付**表 + Store 读写 + `effective_status` 消费**，**生产写路径不接线**（无对应 RPC，`decide` 也不写出处行）。因此 §7.2 的优先级 3–5（`evidence` 链，由 `kn_verdicts.evidence_asset` 驱动）在 W1 **完全生效**；优先级 6 的 `anchors` 入参恒为空数组，`doc_hash` 锚点失效链**结构就位但休眠**，待写路径接线后启用（接线时机另行裁定，见 U-9）。

---

## 4. 状态机（写入态）

### 4.1 迁移表

| from \ to | `unverified` | `confirmed` | `rejected` | `superseded` |
|---|---|---|---|---|
| （无记录） | ❌ 无记录**即**未裁决，不显式建 | ✅ 建 | ✅ 建 | ❌ 无源可取代 |
| `unverified` | ❌ 同态 | ✅ 需证据 | ✅ 需证据 | ❌ |
| `confirmed` | ✅ 撤回裁决 | ❌ **不可直改** | ❌ **不可直改** | ✅ 需 `superseded_by` |
| `rejected` | ✅ 撤回裁决 | ❌ **不可直改** | ❌ 不可直改 | ✅ 需 `superseded_by` |
| `superseded` | ❌ **终态** | ❌ **终态** | ❌ **终态** | ❌ |

三条硬规矩：

- **`confirmed` ↔ `rejected` 不能直接互改**。要翻转必须先回 `unverified`（「撤回裁决」），再走一次升态。理由：这两态都是「有证据的断言」，直接改写会让一条带着「否定证据 hash」的记录悄悄变成「确证证据 hash」，审计链上的证据语义就错位了。这与本仓既有的 `decide_kn_card`「吸收态不可再裁定」手法同源（[knowledge_cards.rs](/crates/apiarist-core/src/state/knowledge_cards.rs)）。
- **`superseded` 是终态**。它是取代链上的历史节点，改它就等于改写历史；要重启这条结论，新建一张卡。
- **撤回裁决保留行**（`status='unverified'`，清空 `evidence_*`、更新 `decided_by/decided_at`），**不删行**。删行会让「这张卡曾经被裁决过」这件事只活在审计里，读侧无法区分「从未裁决」与「裁决被撤回」。

### 4.2 并发：乐观锁，不排队

写路径一律 `UPDATE ... WHERE card_id = ?1 AND status = ?2`，`n == 0` 即报既有同款文案：

```rust
anyhow::ensure!(n > 0, "知识卡裁决已被其他操作修改，请刷新后重试");
```

升态（无记录 → 有记录）用 `INSERT ... ON CONFLICT(card_id) DO NOTHING`，随后 `n == 0` 时回读现态再判迁移合法性——**不做「先读后写」的乐观假设**，与 `decide_inbox_item` 的 `WHERE ... AND state='pending'` 同一手法。

---

## 5. 升态资格（本文的核心纪律）

### 5.1 谁能升

| `decided_by` | 来源 | W1 是否可达 |
|---|---|---|
| `user` | 人（视图 / CLI） | ✅ 经 `knowledge/verdict/decide`，**内核硬编码写入**（D-3） |
| `kernel` | 内核算得出的确定性证据：`exit code`、测试通过计数、[worker/parse.rs](/crates/apiarist-core/src/worker/parse.rs#L48) 严格 JSON 通过 | ❌ W1 只有判定函数，**不接线**。接线须单独 ADR（要定义「哪类 run 算证据」，涉及编排执行路径） |
| `capability:<id>` | 能力桥（V13 `capabilities`） | ❌ 同上 |
| 其它任何值 | — | ❌ 白名单外一律 `anyhow::ensure!` 拒 |

### 5.2 证据齐备性判定表（纯函数，`projection/verdict.rs`）

| 目标态 | 必需 | 拒绝条件（逐条中文文案见 §8） |
|---|---|---|
| `confirmed` | `evidence_asset` 非空 **且** 该资产存在、`content_hash` 非空、`state IN ('artifact','archived')` | 资产不存在 / hash 为空 / 还在 `scratch` / 已 `tombstone` 或 `deleted` |
| `rejected` | 同上（**否定也要证据**，不能只标状态） | 同上 |
| `superseded` | `superseded_by` 非空，指向**存在且已有裁决**的卡；本卡当前必须是 `confirmed` 或 `rejected` | 目标不存在 / 目标无裁决（不能拿一条未裁决的结论去取代已确证的结论） |
| `unverified`（撤回） | 无 | — |

`scratch` 资产不能当证据：草稿文件随时被改写，冻结的 `evidence_hash` 会在下一次普通写入时把结论刷成 `stale`，等于把裁决寿命绑在无关操作上。

### 5.3 模型不得自升（不可让步）

- `confirmed` / `rejected` **不接受模型自述**「我验证过了」。
- **工具面不注册任何升态方法**——与 §8.1「只读 = 不注册写工具」的同一手法。`tools/mod.rs::definitions()` 里**不出现** `verdict` 相关定义。
- 入参面**没有 `decidedBy` 字段**（D-3），所以模型即使能构造 RPC 也拿不到冒充 `user` 的入口。
- 模型能做的只有：把结论与证据指针**写成知识卡**（既有 `knowledge/card/create`），等人或内核裁决。未裁决进不了投影正文，脏实验记录就喂不进模型。

> 这条纪律是整套投影设计有没有意义的开关。若将来某个 ADR 要给它开口子（例如让某个 capability 自动确证），必须同时回答「伪造这条确证的代价是什么」。

---

## 6. Store 层设计

新文件两个，**平铺**（`state/` 目录现状 68 个平铺 `.rs` 文件、无子目录），按表归属命名，**禁止** `knowledge_verdict_utils.rs` 这类杂物间：

| 文件 | 职责 | 行数预算 |
|---|---|---|
| `state/knowledge_verdicts.rs` | `kn_verdicts` 的 upsert / 读 / 取代链 / 按证据查 | <250 |
| `state/knowledge_provenance.rs` | `kn_provenance` 的增 / 按卡查 / 按 (kind,ref_id) 反查 | <180 |

### 6.1 签名（待实现契约）

```rust
impl Store {
    /// 升/改裁决。乐观并发：`from_status` 为 `None` 表示新建（无记录 → 有记录）。
    pub fn set_kn_verdict(&self, input: KnVerdictInput<'_>) -> Result<KnVerdictRow>;
    pub fn get_kn_verdict(&self, card_id: &str) -> Result<Option<KnVerdictRow>>;
    pub fn list_kn_verdicts(&self, status: Option<&str>, limit: i64, offset: i64) -> Result<Vec<KnVerdictRow>>;
    /// 失效链反查用：某资产当前作为证据的全部裁决（走 idx_kn_verdicts_evidence 部分索引）。
    pub fn list_verdicts_by_evidence(&self, asset_id: &str) -> Result<Vec<KnVerdictRow>>;
    /// 项目范围列表（供 `knowledge/verdict/list`）：SQL join kn_cards/kn_snapshots，不在门面内存过滤。
    pub fn list_kn_verdicts_for_project(&self, project_id: &str, spec_id: Option<&str>) -> Result<Vec<KnVerdictRow>>;

    pub fn add_kn_provenance(&self, input: KnProvenanceInput<'_>) -> Result<KnProvenanceRow>;
    pub fn list_kn_provenance(&self, card_id: &str) -> Result<Vec<KnProvenanceRow>>;
    pub fn list_kn_provenance_by_ref(&self, kind: &str, ref_id: &str) -> Result<Vec<KnProvenanceRow>>;
}
```

写法逐条对齐本仓既有惯例：

- 取连接只走 `self.conn()`（[types_store.rs](/crates/apiarist-core/src/state/types_store.rs#L19)），**不写** `self.conn.lock().unwrap()`；写入块结束后**重新取 conn** 回读。
- `KnVerdictInput` / `KnProvenanceInput` 放 [types_inputs.rs](/crates/apiarist-core/src/state/types_inputs.rs)：`set_kn_verdict` 的字段集为 `card_id / status / from_status / superseded_by / evidence_asset / decided_by / note` = **7**，按 AGENTS.md §3 必须用具名入参结构体，函数体首行解构，**不加** `#[allow(clippy::too_many_arguments)]`。
- `KnVerdictRow` / `KnProvenanceRow` 进 `types_records.rs`（**2026-12-06 计划轮修正**：Kn\* 行结构体现状所在，原误写 `types_core.rs`——那里放 ProjectRow/AssetRow 等）；行映射 `kn_verdict_from_row` / `kn_provenance_from_row` 进 `row_mappers_schema.rs`（kn_* mapper 全在此，**位置索引 `r.get(N)?` 风格**，原误写 `row_mappers_core.rs`）。注意行数：`types_records.rs` 现 261 行、逼近 300 红线，追加超限即停并报。
- 枚举校验用 `anyhow::ensure!(matches!(status, "unverified" | "confirmed" | "rejected" | "superseded"), "裁决状态取值：unverified | confirmed | rejected | superseded");`
- 存在性校验用 `.optional()?` + `anyhow::ensure!(..., "知识卡不存在: {card_id}")`。
- 回读失败 `.context("知识卡裁决后读不回")`。
- 时间戳用 `now_ms()`；`evidence_hash` 由本方法内从 `assets.content_hash` **读出后冻结**，不接受入参。

### 6.2 职责边界：Store 不判语义

Store 只做**存在性**与**乐观并发**两类守卫（与 `knowledge_cards.rs` 一致）。「能不能升」「证据够不够」「迁移是否合法」全部在 `projection/verdict.rs` 纯函数里判完，业务门面把结论翻成 `anyhow` 文案。**纯函数不碰 Store**——这是 W1 能被表驱动测试穷举的原因。

---

## 7. 纯函数规格：`knowledge/projection/verdict.rs`

W1 唯一新增的目录模块。**从目录模块起笔**（AGENTS.md §3 单文件 <300 行），照 [assets/](/crates/apiarist-core/src/assets) 的形态（`mod.rs` 逐行 `mod x;` + 逐行 `pub use x::*;`，`tests/` 子模块可直接读祖先私有字段，**不批量升 `pub(crate)`**）：

```
knowledge/projection/
  mod.rs          // 门面 + re-export，<60 行
  verdict.rs      // 有效态与升态资格判定，零 IO，<220 行
  tests/
    mod.rs        // 只 mod verdict; mod provenance;
    verdict.rs    // 表驱动：effective_status 全表 + 升态资格全表
    provenance.rs // 锚点解析（纯结构，不含 SQL）
```

> `projection/cursor.rs` / `recipe.rs` / `build.rs` / `render.rs` / `provenance.rs`（渲染期逐字校验）分属 W2/W5，W1 **不创建空文件占位**。`tests/provenance.rs` 只测 W1 已有的锚点类型。

> **两个 `verdict.rs` 不要混淆**：`knowledge/verdict.rs` 是**业务门面**（IO + Store 编排 + 审计，T5），本节 `knowledge/projection/verdict.rs` 是**纯判定**（零 IO，T4），前者 `use` 后者。同名是刻意的——`knowledge/` 既有文件全部是单名词命名（`sources` / `lock` / `cards` / `links`，见 [knowledge/mod.rs](/crates/apiarist-core/src/knowledge/mod.rs)），门面沿用该惯例，靠目录层级区分角色。**不要把两者合并成一个文件**——合并等于把 IO 拖进纯函数，表驱动穷举的可测性就没了。

### 7.1 输入/输出契约

```rust
/// 裁决表里读出来的写入态（不含 stale）。
pub enum StoredVerdict { Unverified, Confirmed, Rejected, Superseded }

/// 一条证据锚点的现场事实。由调用方（业务门面）从库里查好后灌进来。
pub struct AnchorFacts {
    pub kind: AnchorKind,        // Source | SnapshotDoc | Asset | Web | Message
    pub found: bool,             // 锚点行还在不在
    pub recorded_hash: Option<String>,
    pub current_hash: Option<String>,
    pub anchor_live: bool,       // snapshot_doc：快照 status='locked'；asset：state 未 tombstone/deleted
}

pub struct EvidenceFacts {
    pub asset_found: bool,
    pub recorded_hash: Option<String>,
    pub current_hash: Option<String>,
    pub asset_live: bool,
}

pub enum StaleReason {
    SourceChanged, SnapshotRevoked, AssetChanged,
    AssetGone, EvidenceGone, SupersedeTargetMissing,
}

pub enum EffectiveVerdict { Stored(StoredVerdict), Stale { from: StoredVerdict, reason: StaleReason } }
```

```rust
/// 读侧现算（D-2）。纯函数、零 IO、零 Store。
pub fn effective_status(
    stored: StoredVerdict,
    evidence: Option<&EvidenceFacts>,
    anchors: &[AnchorFacts],
    supersede_target_found: bool,
) -> EffectiveVerdict;

/// 升态资格（§5.2）。纯函数；返回 Err(VerdictReject) 由业务门面翻成中文文案。
pub fn check_upgrade(...) -> Result<(), VerdictReject>;
```

### 7.2 判定优先级（写成代码里的顺序，不是注释）

1. `stored == Unverified` → 直接返回，**不看任何锚点**（未裁决本来就不进正文，失效判定对它无意义）。
2. `stored == Superseded` → 只查 `supersede_target_found`；缺目标 → `Stale{SupersedeTargetMissing}`。
3. `evidence` 缺失或 `!asset_found` → `Stale{EvidenceGone}`（裁决表里 `evidence_asset` 非空却查不到资产）。
4. `!asset_live` → `Stale{AssetGone}`。
5. `recorded_hash != current_hash` → `Stale{AssetChanged}`；任一为 `None` → `Stale{AssetChanged}`（**无法核验即视为过期**，宁可少渲染也不放脏结论进正文）。
6. 逐条 `anchors`：`!found` / `!anchor_live` / hash 不符 → 对应 reason，**取第一条命中的**（判定必须可复现，不做「最严重优先」这类不可解释排序）。

第 5、6 条的「`None` 即过期」是有意的保守：研究 §1 #8 的口径是「判定正确但不给证据 = 零分」，宁可让模型少读一条确证。

---

## 8. 错误处理与文案

统一 `anyhow::Result`，**不引入 `thiserror`**（AGENTS.md §2）。文案直接面向用户，全部中文：

| 位置 | 文案 |
|---|---|
| `status` 非法 | `裁决状态取值：unverified \| confirmed \| rejected \| superseded` |
| `stale` 作为入参 | `stale 由内核按证据 hash 现算，不能作为裁决提交` |
| 无记录却提交 `unverified` | `无记录即未裁决，无需创建裁决`（§4.1：`unverified` 只能由「撤回」到达） |
| 卡不存在 | `知识卡不存在: {card_id}` |
| 同态 | `该知识卡已是「{status}」，无需重复裁决` |
| 终态 | `已取代的裁决是终态，不可修改；如需重启该结论请新建知识卡` |
| `confirmed`→`rejected` | `确证与否定之间不能直接改写，请先撤回裁决` |
| 缺证据 | `升为「{status}」必须提供证据资产（实验代码或产物）` |
| 证据无 hash | `证据资产尚未冻结 hash，无法作为确证依据: {asset_id}` |
| 证据是草稿 | `证据资产仍是草稿态（scratch），不能作为确证依据: {asset_id}` |
| 证据已回收 | `证据资产已删除或已进墓碑，无法作为确证依据: {asset_id}` |
| 取代目标不存在 | `取代目标知识卡不存在: {superseded_by}` |
| 取代目标无裁决 | `取代目标尚未经裁决，不能取代已确证的结论: {superseded_by}` |
| `decided_by` 白名单外 | `裁决方取值：user \| kernel \| capability:<id>` |
| 乐观并发 | `知识卡裁决已被其他操作修改，请刷新后重试` |

**`ignore_with_log` 的使用边界**（AGENTS.md §3）：

- 裁决升态本体、审计写入以外的主流程错误 → 一律 `?`。
- 审计留痕走业务入口 `audit::record(store, ev)`——它内部已 `log::warn!` 且**不返回 `Result`**（[audit/record.rs](/crates/apiarist-core/src/audit/record.rs)），符合「可容忍次要失败不阻断主流程」的既有处置。**不要**在这里再套 `ignore_with_log`，也不要 `let _ =`。
- `effective_status` 是纯函数，**不产生任何错误路径**（判定不了就是 `Stale`），所以它不返回 `Result`。

---

## 9. 审计与收件箱

### 9.1 审计事件（点分 `域.对象.动作`，detail_json **snake_case**）

| action | 触发 | `detail` 示例 |
|---|---|---|
| `knowledge.verdict.decide` | 每次成功升/改/撤回 | `{"card_id":"c-3","from":"unverified","to":"confirmed","evidence_asset":"a-17","evidence_hash":"sha256:…","decided_by":"user","superseded_by":null}` |
| `knowledge.verdict.stale` | W2 起，读侧把降级结果固化/通知时 | `{"card_id":"c-3","from":"confirmed","reason":"AssetChanged","asset_id":"a-17"}` |
| `knowledge.provenance.add` | **出处写路径接线后（W2 起）才有触发点**；W1 无生产写路径（§3.3 边界注、U-9），本波不产生该事件 | `{"card_id":"c-3","kind":"asset","ref_id":"a-17","doc_hash":"sha256:…"}` |

审计前缀查询天然覆盖：`store.list_audit_events(&AuditFilter{action: Some("knowledge.verdict"), ..})` 能同时抓到 `.decide` 与 `.stale`（`list_audit_events` 在 [audit.rs](/crates/apiarist-core/src/state/audit.rs#L68)，前缀匹配在 L43 的 `action = ?2 OR action LIKE ?2 || '.%'`）。

模板照 [knowledge/cards.rs](/crates/apiarist-core/src/knowledge/cards.rs#L20) 抄：

```rust
let row = store.set_kn_verdict(input)?;
let mut ev = AuditEvent::new(None, "knowledge.verdict.decide");
ev.detail = Some(json!({ "card_id": row.card_id, "from": from, "to": row.status, /* … */ }));
audit::record(store, ev);
```

**审计即历史**（D-1 的代价）：裁决表一行一条，改过什么只活在 `audit_events`（该表带 `no_update` / `no_delete` 双触发器）。因此 `detail` 必须同时含 `from` 与 `to`，缺一个就不可回放。

### 9.2 收件箱

W1 **不写收件箱**。理由：D-2 把 `stale` 变成读侧现算后，W1 不存在「内核主动发现的异常」这种事件；「你的确证已失效」是**通知**，与呈现同属 W2（届时按 `assets/delete.rs` 的幂等去重前置法：先 `list_inbox_items` 按 `payload["action"]` + `payload["cardId"]` 命中即返回，不重复建单）。

> 登记一处既有不一致，供 W2 决定：`inbox_items.payload` 现存键是 **camelCase**（`assetId`），而 `audit_events.detail_json` 是 **snake_case**。W1 只碰审计，不受影响；W2 建收件箱时按 `assetId` 同域口径走 camelCase，**不要在同一个 payload 里混两种**。

---

## 10. RPC 契约（只新增两个方法）

### 10.1 `knowledge/verdict/decide`

请求（**camelCase**，无 `decidedBy`——D-3）：

```json
{"projectId":"p-1","cardId":"c-3","status":"confirmed","evidenceAsset":"a-17","note":"实验 a17 复跑 exit=0"}
```

`supersededBy` 仅在 `status="superseded"` 时需要。`supersede` 之外传了 `supersededBy` 直接拒（`取代目标仅在 status=superseded 时使用`）。

`status` 接受 `confirmed` / `rejected` / `superseded` / `unverified`（**撤回**，仅当已有记录时允许；无记录提交 `unverified` 被拒，见 §4.1 与 §8）。`stale` 不可提交。

成功帧带 `deepLink`；错误码固定 `-32000`、`message` 直接是 §8 的中文文案（[frames.rs](/crates/apiarist-core/src/endpoint/frames.rs#L89)）。

### 10.2 `knowledge/verdict/list`（只读，供视图与 W2 渲染前的自检）

返回每条 `{cardId, status, effectiveStatus, staleReason, evidenceAsset, evidenceHash, decidedBy, decidedAt(ms)}`。`effectiveStatus` 是 §7 现算结果——**读侧现算这件事必须在 RPC 上可见**，否则视图会显示库里那个已经滞后的 `status`，正是要避免的「元数据里对、正文里错」的翻版。

### 10.3 注册与域刷新

| 必改点 | 位置 |
|---|---|
| `mod knowledge_verdict;` + `dispatch()` 链里「试调用 + `if f != UNHANDLED { return f; }`」 | [dispatch/mod.rs](/crates/apiarist-core/src/endpoint/dispatch/mod.rs)（knowledge 段现成） |
| dispatch 文件写法 | 照 [dispatch/knowledge_card.rs](/crates/apiarist-core/src/endpoint/dispatch/knowledge_card.rs)：`pub(super) async fn dispatch_knowledge_verdict(app: &Arc<App>, method: &str, params: &Value, id: Value) -> String`；**dispatch 层不校验缺参**，一律 `.and_then(\|v\| v.as_str()).unwrap_or("")`，校验下沉到 `crate::knowledge::*` / `Store`；项目解析走 `resolve_project` |
| 域刷新映射 | **无需改**——[frames.rs](/crates/apiarist-core/src/endpoint/frames.rs#L55) 的 knowledge 通配规则已覆盖 `knowledge/verdict/decide`（触发 `knowledge` 域刷新），而 `knowledge/verdict/list` 以 `/list` 结尾按既有规则不触发刷新 |

### 10.4 命名冲突处置（**不得默默撞名**）

`verdict` 一词在本仓**已被编排任务终态占用**：

| 已占用 | 位置 |
|---|---|
| `tasks.verdict IN ('verified','failed','pending')` | [schema_migrations_v7_v10.rs#L35](/crates/apiarist-core/src/state/schema_migrations_v7_v10.rs#L35) |
| `parse_verdict(text)`（协议值 `pass\|fail`） | [worker/parse.rs#L48](/crates/apiarist-core/src/worker/parse.rs#L48) |
| RPC `orchestration/task/verdict` | `endpoint/dispatch/orchestration_status.rs` |
| 事件 `kind:"task.verdict"`、Store `count_task_verdicts`、视图 `verdict_color` | 编排域各处 |

处置（W1 采用，写进代码注释）：**语义分层，靠前缀隔离，不复用、不改名**——

1. 表名 `kn_verdicts` 带 `kn_` 前缀，与 `tasks.verdict` 无交集；
2. Rust 标识符一律带 `kn_` 或 `knowledge`：`KnVerdictRow`、`set_kn_verdict`、`list_kn_verdicts`、`effective_status`（**不叫** `verdict_status`）；
3. RPC 走 `knowledge/verdict/*` 命名空间，与 `orchestration/task/verdict` 不同前缀；
4. 审计 action `knowledge.verdict.decide`，与事件 `task.verdict` 分属两套账本；
5. 新增视图侧命名（W2+）**禁用裸 `verdict`**，用 `knowledge_verdict` / `truth_state`。
6. 备选方案（**不采纳，仅登记**）：改叫 `kn_truth_states` 彻底避开。代价是与上游研究文档、用户裁定的表述断链，且 `verdict` 在知识域本就是最自然的词；前缀隔离的代价远小于断链。

> 顺带登记一处**既有不一致**（非 W1 范围，勿顺手改）：UI 场景 fixture `10-orchestration-scope-task-schedule.json` 用 `pass`，而内核 `tasks.verdict` 是 `verified|failed`。

---

## 11. 迁移落位：V23 的**四处**同步点（漏一处必挂门禁）

`SCHEMA_VERSION` 现为 **22**（[schema_base_migrations.rs#L1](/crates/apiarist-core/src/state/schema_base_migrations.rs#L1)）。

| # | 位置 | 动作 |
|---|---|---|
| ① | 新分段文件 `state/schema_migrations_v23.rs` | 放 `pub(crate) const MIGRATION_V23`；在 [state/mod.rs](/crates/apiarist-core/src/state/mod.rs#L117) 加 `pub(crate) use schema_migrations_v23::*;`（与 `v7_v10` / `v11_v16` 同法） |
| ② | [migrations.rs](/crates/apiarist-core/src/state/migrations.rs#L138) v22 分支之后 | `// ---- v23：知识真值裁决与结构化出处（W1）----` + `if current < 23 { tx.execute_batch(MIGRATION_V23)?; }`。**建表不加 `has_column`**——语句本身幂等（`CREATE TABLE IF NOT EXISTS`），注释照抄 v21 分支那句 |
| ③ | [backup_maintenance.rs](/crates/apiarist-core/src/state/backup_maintenance.rs#L119) 的 `record_migrations` 台账数组 | **末尾追加** `(23, MIGRATION_V23)`（现有条目仅首项带 `i64` 后缀，其余靠类型推断） |
| ④ | `row_mappers_schema.rs` 的 `purge_project_rows`（L5 起） | **实现计划轮（2026-12-06）新增**：既有风格是逐表显式 DELETE、不依赖 FK 级联；在删 `kn_cards` 之前为 `kn_verdicts` / `kn_provenance` 补显式 DELETE（见[实现计划 17](./17-knowledge-verdict-w1-impl-plan.md) T2；FK CASCADE 只作兜底） |

连带必须同步的**测试断言**（不改会红）：

| 断言 | 位置 | 影响 |
|---|---|---|
| 表存在性数组（38 张） | `state/test_store_core.rs:17-58` | **必须**加入 `kn_verdicts`、`kn_provenance` |
| `assert_eq!(n, SCHEMA_VERSION - 1)` | `test_store_core.rs:59-66`、`test_store_support.rs:99-102`、`test_store_core.rs:237-240` | 做了 ③ 就自动通过；**没做 ③ 会在这里暴露** |
| 逐版 checksum | `test_store_core.rs:67-74` 同款 | 新增一条 `assert_eq!(v23_checksum, sha256_hex(MIGRATION_V23.as_bytes()))` |

备份门 `if current > 0 && current < SCHEMA_VERSION { backup_before_upgrade(...) }` 自动覆盖 v23 升级，无需改动。**不动既有列**，`has_column` 不适用（本次无 `ALTER`）。

---

## 12. 测试用例清单（基线 **401** 只增不减）

计数口径以 `cargo test --workspace` 为准，**不用** `grep -c "#\[test\]"`。下表条数为设计估算，实现时以实测为准并在交付说明里写实际数字。

| 文件 | 用例 | 覆盖点 | 条数 |
|---|---|---|---|
| `state/test_migrations.rs` | 新表建出 | `sqlite_master.sql` 含 `kn_verdicts` / `kn_provenance`；`schema_version() == SCHEMA_VERSION`（模板：现有 v21 `session_plan` 那条） | 2 |
| `state/test_store_core.rs` | checksum 台账 | v23 sha256 断言 + 表存在性数组两项（数组不计条数） | 1 |
| `state/test_knowledge_verdicts.rs`（新） | Store 行为 | `status` CHECK 负例；卡不存在；一卡一条（重复 upsert 不增行）；乐观并发失败；卡删除级联删裁决；`list_verdicts_by_evidence` 命中部分索引 | 6 |
| `state/test_knowledge_provenance.rs`（新） | Store 行为 | `kind` CHECK 负例；`verify_mode` 默认 `'pending'`；按 `(kind,ref_id)` 反查；卡删除级联 | 4 |
| `knowledge/projection/tests/verdict.rs`（新） | **表驱动**，穷举 §7.2 | 4 写入态 × {锚点正常 / 锚点缺失 / hash 不符 / 快照撤销 / 资产墓碑 / 取代目标缺失 / hash 为 `None`} 的判定表 + `check_upgrade` 全部拒绝分支 | 9 |
| `knowledge/projection/tests/provenance.rs`（新） | 锚点解析 | 五类 `kind` 的锚点映射；`web`/`message` 不参与失效 | 2 |
| `knowledge/tests.rs`（既有文件追加） | 业务门面 | 审计留痕可查（`action="knowledge.verdict"` 前缀）；缺证据拒升；`scratch` 资产拒升；`confirmed→rejected` 被拒；取代目标无裁决被拒；`decided_by` 固定为 `user` | 6 |
| dispatch/集成 | RPC | `decide` 缺 `cardId` → `-32000` 中文；`list` 返回 `effectiveStatus`；`stale` 入参被拒 | 3 |

**合计 +33 条**（401 → ≥434）。最厚的一块是 `tests/verdict.rs` 的判定表——W1 选它当前锋，正因为纯函数能被表驱动穷举，这也是 D-2（现算谓词）换来的收益。

表驱动写法照本仓风格（**无 `for (input, expect)` 命名**，用语义化短名元组 + 消息内插）：

```rust
for (name, stored, evidence, anchors, want) in [
    ("未裁决不看锚点", StoredVerdict::Unverified, None, &[][..],
        EffectiveVerdict::Stored(StoredVerdict::Unverified)),
    ("证据资产被改写即过期", StoredVerdict::Confirmed, Some(&evidence_changed()), &[][..],
        EffectiveVerdict::Stale { from: StoredVerdict::Confirmed, reason: StaleReason::AssetChanged }),
] {
    assert_eq!(effective_status(stored, evidence, anchors, true), want, "{name}");
}
```

> 样例纪律：`Confirmed` + `evidence: None` 按 §7.2 优先级 3 必先命中 `EvidenceGone`，**到不了** `AssetChanged`——想测「证据被改写」必须传 `Some(EvidenceFacts{ asset_found: true, asset_live: true, recorded_hash != current_hash, .. })`（fixture 辅助 `evidence_changed()`）。证据链用例走 `evidence` 入参，锚点用例才走 `anchors`，两者不要混用同一条数据。

> **实现时勿忘模块注册**：新测试文件要在 `state/mod.rs` 加 `#[cfg(test)] mod test_knowledge_verdicts;` / `mod test_knowledge_provenance;`（该文件既有写法）；`knowledge/projection/` 与 `knowledge/verdict.rs` 要在 `knowledge/mod.rs` 加 `mod` + `pub use`。漏注册 = 测试静默不跑、门禁全绿但覆盖为零。

---

## 13. 红线对齐表

| 红线 | 本文如何满足 |
|---|---|
| 内核唯一权威 / SQLite 唯一状态源 | 裁决与出处全入库；投影目录 W2 才有文件，且是账本的**产物**而非真值 |
| 迁移只加不改 | V23 只 `CREATE`，零 `ALTER`；`claims_json` / `provenance_json` 原样不动 |
| 生产零 `unwrap/expect/panic/todo` | 全部 `?` / `anyhow::ensure!` / `.optional()?`；纯函数无错误路径 |
| 零新增 `unsafe` | 无 FFI、无 IO（`effective_status` / `check_upgrade` 零 IO） |
| `anyhow::Result`、不加 `thiserror` | §8 全用 `ensure!` + `context` |
| 日志 `apiarist_core::logging` | W1 不新增 logger；审计失败由 `audit::record` 内部 `log::warn!` |
| 取连接只走 `Store::conn()` | §6.1 全部走 `self.conn()` |
| 锁毒化只在 `sync_ext` | 无手写 `into_inner()` |
| `ignore_with_log` 边界 | §8 明确：审计走 `audit::record`，主流程一律 `?` |
| ≥7 参数 → `*Input` | `KnVerdictInput`（7 字段）；零 `#[allow(clippy::too_many_arguments)]` |
| 单文件 <300 行 | §6/§7 逐文件行数预算；`knowledge/projection/` 从目录模块起笔；`state/` 新增两文件各 <250 |
| 命名禁杂物间 | 两文件按表归属命名；无 `misc/helpers/utils/xxx_1` |
| 不改 RPC 方法名 / JSON 字段 | 只新增 2 个方法；`knowledge/card/decide` 等既有方法零改动 |
| 颜色 token | W1 无 UI 改动 |
| 审批超时 > `APPROVAL_TIMEOUT_SECS=300s` | **W1 不新增任何等待通道**（同步 RPC，无异步任务、无心跳、无轮询），红线不触发；R4 由 W2 的 `projection/rebuild` 承接 |
| 测试基线 401 只增不减 | §12：+33 → ≥434 |
| 工具面纪律 | 不注册任何工具；模型无自升入口（§5.3） |

---

## 14. 验收（交付时每波都要全绿）

```bash
cargo test --workspace                                  # 按本次实际结果验收
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
bash scripts/check_rs_lines.sh
python3 scripts/unwrap_scan.py --gate
```

**任务卡切分**（每张独立可交付、跑全部门禁；分支 `git checkout -b refactor/w1-verdict`）：

| 卡 | 内容 | 依赖 |
|---|---|---|
| T1 | V23 三处同步 + 迁移测试（**零行为变更**，先落） | — |
| T2 | `state/knowledge_verdicts.rs` + `types_core`/`types_inputs`/`row_mappers_core` + 单测 | T1 |
| T3 | `state/knowledge_provenance.rs` + 单测 | T1 |
| T4 | `knowledge/projection/` 目录模块 + `verdict.rs` 纯函数 + 判定表穷举 | — （可与 T2/T3 并行） |
| T5 | `knowledge/verdict.rs` 业务门面 + 审计 + 门面测试 | T2 T4 |
| T6 | `endpoint/dispatch/knowledge_verdict.rs` + 注册 + RPC 测试 | T5 |

T4 与 T2/T3 无依赖，可并行——这也是把判定做成纯函数的第二个收益。

---

## 15. 待裁定与 UNKNOWN（**不得凭印象写进实现**）

> **2026-12-09 全部关闭**：裁定收拢于 [ADR 0021](../../decisions/0021-knowledge-verdict-w1.md)（D-1/D-2/D-3 接受；U-3 留 W2 渲染层过滤；U-5 延后单独 ADR；U-8 已登记 evidence.md §12；U-9 方向定「创建时捕获、W2 接线」）。U-4/U-6/U-7 由下方 17 号文 §0.1 预检以代码锚点关闭。

| # | 事项 | 需要谁定 |
|---|---|---|
| U-1 | **本文全部内容为 `DESIGN`**，落代码前须立 ADR 并登记进 [重构任务台账](../refactor-tasks-for-local-model.md) | ✅ ADR 0021 |
| U-2 | **D-1 / D-2 / D-3 三处对上游草案的修正**是否接受（尤其 D-2：`stale` 不落库 → 失效通知推到 W2） | ✅ 三项接受（含 D-2 连带影响） |
| U-3 | 跨轴约束：`confirmed` 是否要求该卡 `kn_cards.status='finalized'`？本文 W1 **不加**，留给 W2 渲染时定 | ✅ W1 不加；W2 渲染层过滤（ADR 0021） |
| U-4 | `knowledge/verdict/decide` 要不要走审批？本文建议按 `knowledge/card/decide` 同级处理（同域、可逆），不新增审批通道以免触发 R4 排序复核。**未核实**既有 knowledge 写方法是否经 `permission::ask` | ✅ 已核实：不走审批（17 号文 §0.1） |
| U-5 | **`kernel` 自升的接线**：哪类 run（exit code / 测试计数 / 严格 JSON）算确定性证据、由谁触发。W1 只留判定函数，不接线 | ✅ 延后，接线须单独 ADR（ADR 0021） |
| U-6 | `assets.content_hash` 的填充覆盖面：`register.rs` 有写 hash，但列可空。**是否所有 `artifact` 态资产都必然有 hash** 未穷尽核实（影响 §5.2「无 hash 即拒升」的误伤率） | ✅ 生产路径成立，防御保留（17 号文 §0.1） |
| U-7 | `kn_cards` 是否存在删除路径（决定 §4.1「撤回保留行」与级联的实际影响面） | ✅ 唯一 DELETE = purge 级联（17 号文 §0.1） |
| U-8 | 上游遗留：`FACT/S` 等级是否登记进 [evidence.md](../../research/evidence.md) | ✅ 已登记 evidence.md §12 |
| U-9 | **`kn_provenance` 生产写路径的接线时机**：本波只有表 + Store + 读消费（§3.3 边界注），`anchors` 恒空、`doc_hash` 失效链休眠。由谁写出处行——W2 渲染时回填 / 改造 `knowledge/card/create` 从 `provenance_json` 落规范化行 / 新增 RPC——未定 | ✅ 方向定「改造 card/create 创建时捕获」，W2 接线（ADR 0021） |

---

## 16. 引用

- 上游：[knowledge-projection-and-assets.md](../../research/knowledge-projection-and-assets.md) §3.1 派生与裁决态表、§3.2 投影目录写侧规格、§8.2 三道确定性关卡、§9.1(b)/(h) DDL 草案、§9.2 目录切分、§9.3 RPC 增量与升态纪律、§9.4 W1 定义、§9.5 R1/R4/R5/R8/R10
- 用户裁定：`USER` 2026-12-06 纠正 1（投影必须派生 + 错误路径独立成章）、纠正 2（无「没有设计稿不可改 UI」这回事）
- 本仓事实 `FACT/S`：`state/schema_migrations_v7_v10.rs`（`assets` / `kn_sources` / `kn_snapshot_docs` / `kn_cards` 原文）、`state/schema_base_migrations.rs#L1`（`SCHEMA_VERSION`）、`state/migrations.rs`（v21/v22 分支与备份门）、`state/backup_maintenance.rs`（`record_migrations` 台账）、`state/store.rs#L30`（`foreign_keys=ON`）、`state/knowledge_cards.rs`（`decide_kn_card` 三条守卫与乐观并发）、`state/types_store.rs#L19`（`Store::conn`）、`state/inbox.rs`（`*Input` 与幂等）、`assets/delete.rs`（收件箱去重）、`audit/record.rs`（best-effort 审计）、`endpoint/dispatch/knowledge_card.rs`、`endpoint/frames.rs`（`result_frame`/`error_frame`/域刷新通配）
