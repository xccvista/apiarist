# 知识投影 · 资产账本 · 行业包 · 编排：外部实践调研与内核实现分析

日期：2026-12-06 · 状态：外部一手事实 `FACT/A` + 本仓源码回读 `FACT/S` + 代理建议 `DESIGN` + `UNKNOWN`。
标记体系见 [README](../../README.md)，证据等级定义见 [evidence.md](evidence.md)。

> **本轮范围**：承接 [agent 文件工具·上下文·注入调研](agent-file-tool-context-injection.md)（下称 **前一轮**）。前一轮回答的是「怎么把文件系统与工具开放给模型」；本轮回答的是**项目态功能自身**——知识投影、资产账本、行业包契约、编排调度、只追加审计——**内核该怎么实现、业界把同类机制做对的具体做法、以及这些项目事实以什么形态开放给对话模式**。
>
> **等级口径**（本轮新增 `FACT/S`）：
> `FACT/A` = 外部官方规范 / 固定版本文档 / 固定 tag 源码 / arXiv 原文可回读；
> `FACT/S` = 本仓源码与迁移脚本逐行回读（文件:行号可复核），**只证明代码存在，不证明功能可用**；
> `DESIGN` = 代理推断与落地建议，**须经 ADR 裁定**；
> `UNKNOWN` = 搜过但未取到权威来源，**禁止凭印象写进实现**。
>
> **本轮未改动任何代码、迁移、ADR 或既有文档**；工作区既有的未提交改动来自更早的重构波，与本轮无关。全部落地建议集中在 §9，**均为 `DESIGN`**。

---

## 0. 校准登记（前一轮 C1/C2 · 本轮 C3/C4 用户纠正）

> **C3（2026-12-06 用户裁定，`USER`）**：投影**就是要派生**，输出到投影文档目录，正文记录已确证结论、把探索过的错误路径独立成章并显式标注为已否定，防止模型读到过期/错误文档越走越偏。本文 §3.1 先前「不是派生 / 只有锁定快照才物化」的口径**已按此重写**，§9.1(h)、§9.4 W1–W4 相应新增与重排。
> **C4（2026-12-06 用户纠正，`USER`）**：**不存在「没有 UI 设计稿就不可改 UI」这条约束**，本文先前由 AGENTS.md「不改 RPC 方法名 / JSON 字段 / UI 行为」推演出的"须先有设计稿/裁定才能收紧守卫"属**臆造**，§9.5 R3 已撤回。

| 编号 | 校准内容 | 等级 |
|---|---|---|
| C1 | [前一轮 §1 结论 7](agent-file-tool-context-injection.md) 把「保守注入优于『窗口还有空间』」与 `FACT/A` 同格。Chroma《Context Rot》原文口径只有「models do **not** use their context uniformly; their performance grows **increasingly unreliable as input length grows**」（18 模型、194,480 次调用、固定任务只变输入长度），**没有**任何「注入 N 条以内更安全」的阈值，也没有百分比降幅数字（网络上流传的「95%→60–70%」是二手转述）。→ 正文 §6 的逐字引文准确、**不改**；**结论 7 的后半句应从 `FACT/A` 降为 `INFERENCE`**。本轮引用该报告时只引原文那句。 | `FACT/A` |
| C2 | **Anthropic 官方从未发布 grep vs BM25 vs 混合检索的对照数字**。可回读的只有《Contextual Retrieval》里 `1 − recall@20` 这组：Contextual Embeddings 5.7%→3.7%（−35%）、叠加 Contextual BM25 →2.9%（−49%）、再加 rerank →1.9%（−67%）；且同文明确「知识库 <200K token 时直接全量塞进 prompt（配 prompt caching），不需要 RAG」。「Claude Code 用 grep 而非 embedding 索引」属二手。 | `FACT/A` + `UNKNOWN` |

另记录一条**派发期自我纠错**：ALCE 的正确编号是 **arXiv:2305.14627**（我曾按 2305.14625 下派，被调研代理更正）。

---

## 1. 结论先行（14 条硬结论，#13/#14 为 2026-12-06 用户裁定）

| # | 结论 | 等级 |
|---|---|---|
| 1 | **本仓的「知识投影」目前只是内容冻结、尚未派生**（这是**现状缺口**，不是设计目标——目标见 #13）：`lock_snapshot` 在同一事务里把源文档按名序原文冻结 + 算 hash；**不生成卡片、不调用模型、不读行业包**；`kn_snapshots.claims_json` 硬编码写 `'{}'`；全仓 `grep -i recipe` = **0 命中**。ADR 0014 D5 设想的 append-only `chain_events` 表**不存在**，8 段链路是查询期现算。 | `FACT/S` |
| 2 | **单库单进程规模下，正确形态是「账本 + 查询期现算 + 只物化不可变快照」，不是增量维护派生表**。依据：PostgreSQL `REFRESH MATERIALIZED VIEW` 的官方语义本就是**完全替换内容**，`CONCURRENTLY` 还额外要求「仅由列名组成、覆盖全部行的 UNIQUE 索引」且同一时刻只允许一个 REFRESH——即"物化视图"的价值是**便宜地整张换掉**，不是增量维护；DBSP 证明增量化收益来自富运算（分组聚合 / 单调与非单调递归 / 流式聚合）＋大增量流；SQLite **没有物化视图**。几千～几万事件的单机库达不到增量化回本门槛。 | `FACT/A` |
| 3 | **`dirty` 不该是「被 UPDATE 的列」**：SQLite 官方判定 BEFORE 触发器修改目标行的结果**未定义**，且 append-only 表靠 `BEFORE UPDATE … RAISE(ABORT)` 实现——同一张表上「禁止 UPDATE」与「UPDATE dirty 位」互斥。脏态应由「最新源位置 vs 最新派生位置」**现算**得出。本仓现状恰好是后者（`kn_sources.dirty` 是附加列，快照表另有唯一锁定索引兜底），**方向对，但要防止后续把它演化成业务真值**。 | `FACT/A` + `FACT/S` |
| 4 | **投影的可复现性有三件必抄的硬语义**：checkpoint 三阈值（已处理事件数 / 未处理字节 / 最小间隔；KurrentDB 默认 4000 事件、10 MiB、0ms）、lag 用**暂停读取而非丢事件**（`PendingEventsThreshold`=5000，降到阈值一半才恢复）、**fault = 停并保留最后一致 checkpoint，绝不静默继续**（`ProjectionExecutionTimeout`=250ms 即 fault 且不再处理后续事件）。故障隔离粒度抄 Marten：**出错的那一个分区停车（park），其余继续**。 | `FACT/A` |
| 5 | **「被引用即不删」没有任何成熟系统用引用计数字段**：Nix 用 **GC roots + 可达性扫描**，K8s 用 `ownerReferences` 可达性 + finalizers，Docker 用运行时快照，BuildKit 用声明式多条 `gcpolicy` + LRU。本仓现状是**最弱组合**：`asset_refs` 引用计数字段 + **内核内部零自动打点**（`add_ref` 只有 RPC `asset/ref` 一条写入路径）→ 账本永远不会自动清理，也永远不会自动升级。 | `FACT/A` + `FACT/S` |
| 6 | **回收区应照抄 freedesktop Trash Spec 1.0 的双文件形态**：`files/` + `info/`，`.trashinfo` 首行必须 `[Trash Info]`、键 `Path=`（URL 转义）与 `DeletionDate=`（RFC 3339），**info 必须先用 `O_EXCL` 原子创建再移数据**，同名反复删除**不得覆盖**，且规范明令 **MUST NEVER** 从回收区内文件名反推原名。⚠️ **纠正一条流传假设：Trash Spec 1.0 全文没有过期清理（expiry）条文**，唯一的非规范性提示是「自动清理应当实现，但必须让用户知道」。 | `FACT/A` |
| 7 | **「最后一次被引用时间」必须由内核自己记账，不能用文件系统 atime**：Linux 自 2.6.30 起默认 `relatime`（仅当旧 atime ≤ mtime/ctime 才更新），「读一次」不保证刷新 atime；反面教材是 kubelet `imageMaximumGCAge` **不跨重启、重启即重置计时**。 | `FACT/A` |
| 8 | **模型产出的知识卡要生效，业界实测支持「至少 3 道确定性关卡 + 只对可疑项触发人审」**：来源合法性（指向**锁定快照**的 span 指针，白名单外直接 quarantine，runtime 强制）→ 引用存在性（`cited_text` 与快照 span 逐字相等）→ NLI 蕴含（`φ(concat(evidence), claim)=1` 才允许自动生效，否则降级人审）。纯 LLM 自评只配预筛：ALCE 实测「引用存在」易达标、「引用支持」是最弱环节（ELI5 上最好的模型约 **50%** 情况不具备完整引用支持）；FEVER 端到端冠军 FEVER score 仅 **0.6398**（官方 baseline 0.2771），**判定正确但不给证据 = 零分**。 | `FACT/A`（单源项见 §10） |
| 9 | **未决态建模有现成的 30 年定论可抄**：知识卡应带**双时间线四戳**（`t_valid/t_invalid` 事实何时为真 + `t_created/t_expired` 何时进/出库，与 bitemporal 数据模型逐项同构、与 Zep/Graphiti 算法同构）；`deprecated` 与「历史正确值」必须分开（Wikidata 官方明确：历史正确值不算 deprecated，应打 `start time/end time`）；**给模型的默认视图 = best rank（有 preferred 用 preferred，否则 normal），`deprecated` 永不出现在注入上下文里**；红线是**任何 rank（含 deprecated）都必须可溯源**。 | `FACT/A` |
| 10 | **行业包的「修订不可变 + 运行实例钉旧版」有直接可抄的权威成例**：K8s StatefulSet `spec.updateStrategy.rollingUpdate.partition`——**ordinal < partition 的实例即使被删除重建，仍是旧版本**；Chrome Web Store 按 `deployPercentage` 分批放量且**改比例不触发重新审核**；Terraform 锁文件把不一致判为显式错误 `Error: Inconsistent dependency lock file`，升级必须显式 `init -upgrade`。废弃只需两种**非破坏**语义：`superseded`（= cargo yank / PEP 592 yank：新固定不可选、已固定不受影响、**可逆**）与 `deprecated`（= npm deprecate：仍可取、每次加载显示作者文案）。 | `FACT/A` |
| 11 | **编排参数里最实质的两个洞：缺 fence token、合并窗口语义未定**。防「旧持有者仍在写」的权威做法是**单调令牌 + 写侧校验**（Chubby seqnum 内含 lock generation number；K8s `retryPeriod < renewDeadline < leaseDuration` = 2s < 10s < 15s，即**到期前主动弃权**），**纯超时不被任何一家接受为充分条件**；本仓 `normal→suspect→probe→cancelled` 只有 30s 超时，无任何代次令牌。合并窗口若按 debounce 实现则**无上界**（RxJS `debounceTime`：窗口内来新事件就重排完整 dueTime → 活跃项目的 LLM 核对永远不触发），Alertmanager 的口径是**首窗固定不延长 + 错过首窗进入下一个固定周期**，且 `repeat_interval` 应是 `group_interval` 的整数倍。 | `FACT/A` + `FACT/S` |
| 12 | **项目态开放给模型 = 混合：常驻只注入「项目态头」（硬预算 ~1.5k token），条目正文一律走具名只读工具**。「描述常驻、正文按需」是所有已核实产品的共同方向（Windsurf `trigger: model_decision` 官方明写「系统提示里只放 description，判断相关时才读全文」并给出 Context cost 列；Cursor `alwaysApply`/`globs`；Claude Code 子目录 `CLAUDE.md` 只在读写该目录文件时才加载、`.claude/rules/*.md` 的 `paths:` 命中才注入；OpenHands Skills 的 `paths` 命中才注入且**不向模型宣告该规则存在**）。唯一可引用的预算口径：Aider `--map-tokens` 默认 **1k**、Claude Code「每个 CLAUDE.md 控制在 **200 行以内**，更长的文件消耗更多上下文并降低遵从度」。 | `FACT/A` |

| 13 | **投影必须派生输出到「投影文档目录」**（`USER` 2026-12-06 裁定，推翻本文先前口径）：治理后的文档由内核**派生**成投影文档落盘；投影正文**记录已确证的结论**，并把**探索过的错误路径独立成章、明确标注为已否定**；目的是**防止模型读到过期/错误文档产生大量幻觉、越走越偏**。落地前提是**每条结论有内核可判的裁决态**（`confirmed` / `rejected` / `superseded` / 默认 `unverified`），**未裁决不得进正文**，升态必须挂机器可核证据、不接受模型自述。详见 §3.1。 | `USER` + `DESIGN` |
| 14 | **不存在「没有 UI 设计稿就不可改 UI」这条约束**（`USER` 2026-12-06 纠正）：本文先前把 AGENTS.md 的「不改 RPC 方法名 / JSON 字段 / UI 行为」推演成"影响界面可见结果的内核改进必须先有设计稿/裁定"，**属臆造**。该条本意是**不顺手改无关的既有行为**；功能正确性需要的改动**照做**，只需在交付说明写清行为变化 + 测试覆盖。§9.5 R3 已按此撤回。 | `USER` |

---

## 2. 本仓现状（`FACT/S`：逐行回读，可复核）

### 2.1 状态库

`SCHEMA_VERSION = 22`（[schema_base_migrations.rs](/crates/apiarist-core/src/state/schema_base_migrations.rs#L1)），迁移带 sha256 checksum 台账 `schema_migrations`。与本主题相关的表：

| 迁移 | 表 | 关键约束（决定设计空间） |
|---|---|---|
| V4 | `permission_grants` `write_intents` `trash_items` `audit_events` | `audit_events` 带 `no_update` / `no_delete` 双触发器 `RAISE(ABORT)` |
| V5 | `specs` `spec_revisions` `spec_requirements` `requirement_links` | `requirement_links.kind IN(session,message,task,audit,asset,inbox,checker)`；`segment IN(intent,plan,execute,evidence,govern,change,asset,trace)`；`UNIQUE(req_id,kind,ref_id)` |
| V7 | `scopes` `tasks` `task_events` `schedules` `outbox` | `task_events` append-only 双触发器；`verdict IN(verified,failed,pending)`；`watchdog IN(normal,suspect,probe)` |
| V9 | `assets` `asset_refs` `asset_events` | `assets.state IN(scratch,artifact,archived,tombstone,deleted)`；`asset_refs.kind IN(session,spec,task,command,message)`；**部分唯一索引** `idx_assets_live_path ON assets(project_id,path) WHERE state != 'deleted'` |
| V10 | `kn_sources` `kn_snapshots` `kn_snapshot_docs` `kn_cards` | `kn_snapshots.status IN(locked,revoked,superseded)`；**`idx_kn_snapshots_one_locked ON kn_snapshots(spec_id) WHERE status='locked'`**；`kn_cards.status IN(finalized,draft,conflict,unknown)` |
| V11 | `industry_packs` `pack_revisions` `pack_drafts` | **`pack_revisions_no_update → RAISE(ABORT,'pack_revisions is immutable')`**；`UNIQUE(pack_id,rev)` |
| V12 / V13 | `inbox_items` / `capabilities` | `inbox_items.state IN(pending,approved,rejected,deferred,resolved)`；`capabilities.enabled DEFAULT 0`（默认停用） |
| V14 / V16 | `client_events`(+`client_cursors`) / `change_sets`(+`change_reviews`) | 均 append-only；`change_reviews` 仅 2 个非迁移文件引用，**最薄** |

**建表未用**：ADR 0014 D5 与 `open-items/R11-requirement-chain-schema.md:125,128` 设想的 append-only **`chain_events` 表不存在**（全仓唯一命中 `chain_events` 是审计哈希链函数 [chain.rs](/crates/apiarist-core/src/audit/chain.rs#L16)）。

### 2.2 五个子系统的真实现状

| 子系统 | 代码规模（行） | 已经真实可用 | **真缺口**（不要当已实现） |
|---|---|---|---|
| 知识投影 `knowledge/` | 485（最大生产文件 `sources.rs` 112） | 源文档 CRUD + 保存前写意图仲裁；快照**唯一锁定 / 撤销 / 重新派生**（DB 层唯一索引兜底）；卡片裁定与未决查询；`dirty` 标记（保存只标脏、不动快照） | ① **无派生引擎**：`lock()` 仅按名序冻结原文，卡片只能由 `knowledge/card/create` 显式写入；② `claims_json` 恒为 `'{}'`；③ **provenance 只有 `kn_cards.provenance_json TEXT` 一列自由 JSON**，值来自 RPC `params["provenance"]` 原样落库——**无固定结构、无源/快照/会话反向引用列**；④ `claim` / `RTM` 两类未决**未建模**（`11-target-domain-architecture.md:176` 自陈 TARGET） |
| 资产账本 `assets/` | 1136（`delete.rs` 202） | 全状态机流转函数齐备；删除申请→收件箱批准→移入回收区→恢复（原路径冲突拒绝）→墓碑→L3；`UNIQUE(asset_id,kind,ref_id)` 去重后才升级状态 | ① **引用信号无内核内自动打点**（`add_ref` 仅 RPC 入口）；② **全仓无任何容量/字节配额判定代码**，`asset/stats` 只做计数（配额数值至今 `OPEN`，`TRASH_WINDOW_DEFAULT_DAYS=7` / `TOMBSTONE_RETENTION_DAYS=30` 注释自陈「只作执行下限」）；③ `purge()` 仅由 RPC 手动触发，**无流水线/定时**；④ 删除/恢复/清除**不经过 `write_intents`**（只有文本编辑走） |
| 行业包 `industry/` | 1596（`lifecycle.rs` 214） | 14 组声明（[consts.rs](/crates/apiarist-core/src/industry/consts.rs#L3-L18)）；canonical JSON digest + 字段级 diff；发布 `rev+1` 原子写；旧修订不可改（DB 触发器）；`projects.industry_rev` / `sessions.industry_rev` 钉修订；自动跟随默认关；解绑/切包暂停定时 | **只有 `toolgen` 做逐字段深校验**（`timeoutMs ∈ 1000..=120000`、`produces ∈ exit_code|json|text` 等）；其余 11 组只校验「是不是数组/对象」，`identity/artifact/actions/permissions` 连数组都不校验；**`claims`/`gates`/`evidence`/`surfaces` 无任何消费方** |
| 编排 `orchestrator/` + `schedule/` | 1314 + 1074 | 500ms tick、租约阶梯、进度预算、outbox drain、1500ms 合并窗口 + 每项目每窗口一次 LLM 核对（严格 JSON，非法返回 Err）、失败降级确定性裁定且**不改任务终态**、join any/quorum/total、cron 非法即拒 | **无 fence token / lease epoch**；5 字段自研 cron 与 Vixie/Quartz/Rust `cron` crate 口径均未对齐；错过触发**只推进下次**（无补跑、无截止、无风暴截断）；缺执行心跳（`PROBE_MS=2000` 可复用） |
| 能力账本 `capability/` | 1428（`manifest.rs` 272） | 默认停用逐条开启；4 个固定视图插槽；正文限额常量；命令 effect 三值 `none/write-intent/workflow-action` | 插件 UI 宿主（OPEN-11）仍 TARGET；`permissions` 组未升级为枚举白名单 |

**纪律现状**：`bash scripts/check_rs_lines.sh` 无超限文件（最大 3 个文件恰好 299 行）。**任何新增内核模块必须从目录模块起笔**——见 §9.2。

---

## 3. A 知识投影：派生到底从哪来

### 3.1 派生机位：派生是目的，但物化单位是**不可变投影文档**，不是可原地改的派生行

> **2026-12-06 用户裁定（`USER`，推翻本节先前口径）**：投影**就是要派生**——把**治理后**的文档派生输出到**投影文档目录**。典型场景是「研究某个算法、经历多次代码实验」：实验记录里有的正确、有的是模型写错的，投影必须**派生记录正确的结论**，同时**明确标注哪些是探索过的错误路径**；目的是**防止模型读到过期/错误文档而产生大量幻觉、越走越偏**。
> 先前把方向写成「只追加账本 + 查询期现算 + 只有锁定快照才物化」是**把手段当成了目的**，本节按裁定重写。**账本 + 游标 + provenance 不作废，它们降级为支撑派生的基础设施**（决定"要不要重建、重建哪些、哪条结论还有资格进正文"）。

| 来源 | 等级 | 可回读结论 |
|---|---|---|
| PostgreSQL `REFRESH MATERIALIZED VIEW`（当前版本文档） | `FACT/A` | 语义是**完全替换内容**；需 `MAINTAIN` 权限；`CONCURRENTLY` 与 `WITH NO DATA` 互斥，且**只允许存在「仅由列名组成、包含全部行（非表达式索引、不带 WHERE）」的 UNIQUE 索引**、视图须已填充；即便如此同一物化视图同时只允许一个 REFRESH；官方明说**大量行受影响时非并发模式更省资源更快** |
| DBSP（arXiv:2203.16684，Budiu/McSherry/Ryzhyk/Tannen） | `FACT/A` | 增量化算法的收益前提是「完整关系查询 + 分组聚合 + 单调/非单调递归 + 流式聚合」这类**富运算**在大增量流上的复用 |
| SQLite `CREATE TRIGGER` 全文 | `FACT/A` | **只有 `FOR EACH ROW`**（无 `FOR EACH STATEMENT`）；`INSTEAD OF` 只用于视图；触发体内 UPDATE/DELETE 不支持 `ORDER BY/LIMIT`、不支持 `db.table` 限定名、不支持顶层 CTE；官方**明确建议 AFTER 优于 BEFORE**（BEFORE 修改/删除目标行的结果未定义）；`RAISE()` 仅可在触发器内用，`RAISE(ABORT)` 返回 `SQLITE_CONSTRAINT`；`RAISE()` 的错误消息自 **3.47.0（2024-10-21）** 起可为 SQL 表达式 |
| SQLite STRICT 表 / WAL | `FACT/A` | STRICT 表自 **3.37.0（2021-11-27）**；WAL 只有一个 WAL 文件故**同一时刻只能有一个 writer**，VFS 不支持共享内存原语时 `journal_mode=wal` **静默不生效** |
| 权威「小数据集直接重算」表述 | `UNKNOWN` | **未在任何官方页检出这句话**。§3.1 的结论是 `DESIGN`，其依据是上面三条官方语义的**合取**，不得写成"某某官方建议" |

**`DESIGN` 结论（按 `USER` 裁定重写）**：

投影的**产物是文件**——投影目录下一份份**不可变 Markdown**，由内核从 SQLite 账本渲染生成。SQLite 里的账本、游标、provenance 是**派生的输入与调度依据**，不是投影本身。因此：

1. **物化单位 = 一份完整投影文档**，一次重建就是整份替换（PG `REFRESH MATERIALIZED VIEW` 的"完全替换"语义在这里是**贴合**的，不是妥协）。「增量维护可原地改的派生行」在这个规模仍然是错的方向——理由不变：SQLite 触发器只有 `FOR EACH ROW`、WAL 单写者、本仓查询不需要 DBSP 那类富运算复用。
2. **`dirty` 仍是现算差值**（源账本最新位置 vs 该投影 checkpoint），但它的用途明确了：**决定"要不要重建哪一份投影文档"**，而不是取代投影本身。
3. **投影文档一旦落盘就是新的不可变事实源**，进 `assets` 账本（`kind=artifact`）并冻结进快照；模型读投影文档 = 读一条有 hash、有出处、可追溯的资产，而不是读一堆散落的实验记录。

**关键新增语义（原方案完全没有的一层）**：投影不是"把治理后的东西抄一遍"，而是**带真值裁决的重新表述**。每条实验结论在进投影正文前必须有内核可判的裁决态，**未裁决不得进正文**：

| 裁决态 | 进投影正文 | 呈现方式 | 升态条件（内核可核，不接受模型自述） |
|---|---|---|---|
| `confirmed` | ✅ 正文「已确证」 | 结论 + 复现方式 + 证据链接 | 挂可回放证据：实验代码/产物资产 id + sha256、运行结果（exit code / 测试计数，走 `worker/parse.rs:7` 的宽松档或 `:48` 的严格档）、或人工裁决记录（谁、何时） |
| `rejected` | ✅ 正文「**已否定的路径**」独立章节 | **正文首句固定否定前缀** + 当时结论 + 否定证据 + 被谁取代 | 同上（否定也要证据，不能只标状态） |
| `superseded` | ❌ 降级到「历史路径」附录 | 一行摘要 + `superseded_by` 指针 | 取代关系**必须显式建边**，不靠时间戳猜 |
| `unverified`（**默认**） | ❌ 只进「未裁决清单」计数 | 只出现条数与 id，**不出现内容** | — |

三条不可让的工程要点：

- **未裁决 ≠ 正确**：默认态是 `unverified`，必须被显裁决才能升态。这是防幻觉的第一道闸门——脏记录进不了正文，也就不会喂给模型。
- **`rejected` 必须在正文措辞上就是否定的**，不能只把状态藏在元数据里而正文仍是一句肯定句：模型读的是正文。固定前缀如「**此路径已否定，勿再采用**」。这正是 §8.2「只标注来源标签不足以防护，要 runtime 强制」在产品层的对应。
- **过期判定靠取代链，不靠时间**：投影正文只渲染链尾；链上其余全部降级。移植 StatefulSet `partition` 那条口径——**desired（源集合 digest + recipe 版本）未变，重建必须回到同一份内容**，否则投影文档无法被引用、无法被缓存。

**读入口必须收敛（否则投影目录等于白做）**：只做投影、不收读口，模型仍会用 `run_script`/grep 撞上原始实验记录——而"命令文本规则不是安全边界"（前一轮 §1 #5）已证明靠约定挡不住。必须同时做两件：① 检索类工具**默认只在投影目录检索**，读源目录需显式参数 + 更高授权档；② 读到源文档时注入「**未治理原文，可能含已否定/过期结论**」来源信封。只做①会漏 `run_script`，只做②默认路径仍是脏的。

### 3.2 投影文档目录的写侧规格（`DESIGN`，直接对应 `USER` 裁定）

**位置**：建议 `<project_root>/.apiarist/projection/<spec_id>/<slug>.md`。放项目内而非 `data_dir` 的理由：这条链路的**全部价值**在于「模型默认读得到投影、默认读不到脏源」，放 `data_dir` 要为读路径额外开口；且 Bazel `outputBase`、freedesktop `$trash` 的成例都是「派生物有**显式且可见**的位置」。代价是要防手改，处置见下。

**文件头元数据块**（人和模型都能读出这份投影的可信度）：

```markdown
<!-- apiarist:projection managed=true recipe-rev=3 sources-digest=sha256:… -->
# <spec 标题> · 投影
- 生成时间：<UTC RFC3339>
- 裁决覆盖：confirmed 7 / rejected 4 / superseded 11（不入正文）/ **unverified 6（不入正文）**
- 未裁决条目：见 `knowledge/projection/state`（正文不含其内容）

## 已确证
### <结论标题>
**此结论已确证**（证据：asset `a-17` sha256 `…`，exit_code=0，测试 42 passed，人工裁决 2026-12-03 by user）
<正文：结论本身 + 可复现方式>

## 已否定的路径（勿再采用）
### <当时结论标题>
**此路径已否定，勿再采用**（否定证据：asset `a-09` sha256 `…`，exit_code=1；被 `a-17` 取代；否定于 2026-11-28）
<当时的做法与错在哪——保留它的唯一目的：防止模型重新踩坑>

## 历史路径（已取代，仅存档）
- <一行摘要> → 见 <取代者>
```

**四条写侧硬要求**：

| 要求 | 理由 |
|---|---|
| **首行 marker + 内核单写者**：重建前比对磁盘内容 hash 与上次落库 hash；不一致 ⇒ 有人手改或被外部工具改写 ⇒ **park + 收件箱**，给「接受覆盖 / 把改动作为源收编」两个出口，**绝不静默覆盖** | 「手改被吞」是这类生成文件最经典的事故；对齐 §3.3 fault 停车与前一轮 §3.4「检测到外部改动 → 回灌现场 → 重试」 |
| **同目录 temp + fsync + rename + 目录 fsync**；重建走 §3.3 三步事务 | 前一轮 §3.3 结论：补上这一步本仓可**超过 Codex / Goose / aider** 三家；投影目录绝不能出现半新半旧 |
| **投影文档自己必须进 `assets` 账本（`kind=artifact`）并建 `asset_roots(kind=projection)`** | 否则会出现自指事故：GC 判定"这份投影没人引用"→ 把刚生成的投影回收掉 |
| **slug 稳定；改名 = 新建 + 旧文件标 superseded**，不原地换内容 | 投影文档一旦被知识卡/会话引用，换名不换身份会让引用悬空（§4.1 可达性同理） |

### 3.3 投影生命周期必须显式化的四件事

| 机制 | 权威口径 | apiarist 对应 |
|---|---|---|
| checkpoint | KurrentDB 三阈值：`CheckpointHandledThreshold` 默认 **4000 事件**、`CheckpointUnhandledBytesThreshold` **10 MiB**、`CheckpointAfterMs` **0**；官方警告「checkpoint 比普通 append 更贵，不要写太勤」 | `DESIGN`：派生游标表 `projection_cursor(projection, source_seq, recipe_rev, updated_at)`；单机以「事件数阈值」为主档、字节阈值防止「大量被过滤事件把游标推太快」 |
| lag / 背压 | `PendingEventsThreshold` 默认 **5000**：超限**暂停投影的读取**，队列降到阈值一半才恢复（不丢事件、不 pass-through） | `DESIGN`：待派生积压超阈值 → 停止接受新派生请求 + 写 `notice`；**绝不跳过事件** |
| fault | `ProjectionExecutionTimeout` 默认 **250ms**：单事件超时即「投影 fault，**不再处理后续事件**」＝停，不 pass；且只能改**已停止**投影的配置。Marten(10) 默认把出错的那一个 identity **park**（记录于 `mt_parked`），其余继续推进 | `DESIGN`：派生失败 → 该 spec 的投影 **park 并保留最后一致 checkpoint**，在投影输出里**显式可见**（进收件箱），不静默降级为"无卡" |
| 重建 | Commanded Ecto projections 官方三步：删投影游标行 → 清空派生表（`TRUNCATE … RESTART IDENTITY`）→ 重置事件存储订阅。「撤销某派生版本」= 回滚游标到该版本之前的 checkpoint + 重放，**不是原地改派生行** | `DESIGN`：`knowledge/snapshot/lock` 的 regenerate 分支保留，但撤销语义改为「游标回退 + 重放」，与现有 `status='revoked'`（不删数据）兼容 |

**声明也要版本化**：KurrentDB 把投影代码与配置本身存在 `$projections-{name}` 流（事件类型 `$ProjectionUpdated`），工具链支持 `gaffer rollback` 把投影**回滚到历史中某个版本**；Axon 用 `@Revision` 让每个事件携带版本、upcaster 在反序列化时把旧 schema 转成当前 schema、**存储中的事件保持不变以保不可变性**（AF5 要求每个事件必须带版本）。→ 行业包的 Recipe 声明必须作为**不可变记录入库并生成版本**，历史快照按**当时版本**重放。

---

## 4. B 资产账本：回收判据、引用信号与不可逆边界

### 4.1 回收的正确判据是「可达性」，不是「引用计数」

| 来源 | 等级 | 可回读结论 |
|---|---|---|
| Nix 官方 `nix-collect-garbage` / store 引用图 | `FACT/A` | GC 判据是**根可达性**：roots 显式列在根集合里（`--print-roots`），可达的 store path 为 live（`--print-live`），不可达为 dead（`--print-dead`）；`--add-root` 把一个 store path 挂成持久根；`--ignore-liveness` 连 dead 也删 |
| Nix 的已知失败模式 | `FACT/A` | **旧 generation 本身算根**——不删旧 generation，其引用的依赖永远不会被回收。官方因此要求用户主动 `--delete-generations`，GC 不会自动收紧根集合 |
| Kubernetes imageGC | `FACT/A`（策略语义） / `UNKNOWN`（默认阈值数值） | 驱逐顺序按镜像**最近最少使用**，触发条件是节点磁盘压力（HighThreshold/ LowThreshold 双水位；**默认 85%/80% 未回读到官方页，标 UNKNOWN**）；`imageMaximumGCAge` 官方注明**不跨重启持久**——重启后计时重置 |
| Kubernetes `ownerReferences` + finalizers | `FACT/A` | 级联删除由 owner 关系决定（foreground/background），**finalizer 是「所有者还没放行就不许真删」的显式握手**；对象只要有非空 finalizers 就停在 terminating |
| Docker `system prune` | `FACT/A` | `--filter until=<timestamp>` 按 **daemon 时钟**过滤；**`--volumes` 默认不参与 prune**，官方理由是卷可能含不可再生数据。悬空镜像/容器/网络默认可清，卷必须显式加旗 |
| BuildKit `gcpolicy` | `FACT/A` | 策略条目是一组**预算**而非计时器：`keepDuration`、`maxUsedSpace`、`minFreeSpace`、`reservedSpace`；按**优先级 + 时间戳**顺序淘汰，直到满足全部预算 |
| Bazel outputBase | `FACT/A` | 输出根按 workspace 路径哈希隔离：`~/.cache/bazel/_bazel_$USER/<md5(workspace)>`——**不同 workspace 天然互不回收**；`bazel clean` 与 `--expunge` 两档，回收动作**由用户显式发起** |

**`DESIGN` 结论（对 apiarist 资产）**：`asset_refs` 的引用计数只能当**快路径提示**，回收判定必须走**根可达性**：显式根 = artifact 状态资产、被 `kn_snapshot_docs` 冻结的文档、被未过期 `write_intents` 持有的路径、被会话 pinned 的项；不可达才允许降级。当前 `mark_asset_cleared` 的守卫条件 `ref_count == 0` 只是必要条件之一，**不足以防「旧 generation 型泄漏」**——需要一个显式 roots 表（§9.1 `asset_roots`），而不是把"谁还在用"隐含在各种外键里。

### 4.2 「最近是否被用过」不能靠 atime

`FACT/A` `mount(8)`：Linux 默认 `relatime`——只有当 atime **旧于** mtime/atime/ctime，或 atime 距今超过一个已提交刷新周期时才更新；`noatime` 完全不更新；`lazytime` 只改内存 inode、延迟写回。

**`DESIGN`**：**不要用 atime 作为「资产被引用」的时间戳**。可靠信号只有内核自己打点的读路径（本仓唯一能强制的位置）：`assets/text.rs` 读取、`knowledge/source/list` 返回、快照冻结、工具实际加载。**内核内部零自动打点是当前最大缺口**——`add_ref` 存在但只有外部显式调用，账本自然长期偏空，GC 判据形同虚设。

### 4.3 删除的正确姿势：可恢复窗口 + 双文件元数据 + 逻辑删除不可跳级

| 来源 | 等级 | 可回读结论 |
|---|---|---|
| freedesktop **Trash Spec 1.0** | `FACT/A`（2026-12-06 逐字回读官方 spec） | `$trash/` 必须含 `info/` 与 `files/` 两个子目录；info 文件名 = `files` 内同名 **+ `.trashinfo`**，`info/` 无子目录；**丢弃时必须先创建 info 文件，且必须以原子方式**——官方直接给出 Unix 做法：先生成名字再 **`O_EXCL` open**，失败就换名；「同名同位置反复丢弃，每一次都**不得覆盖**前一份」；**MUST NEVER** 用 `files/` 里的名字反推原名（info 缺失即"紧急情况，必须如实告知用户"）；info 首行必须 `[Trash Info]`，两个键为 **`Path=`** 与 **`DeletionDate=`**，**只有首行 + 这两个键有意义，其余行 MUST ignore**，重复出现取**第一次**；`Path` 可为**绝对路径**，或**相对于回收区所在目录**的相对路径，**不得含 `..`**，不在该目录下的**必须**用绝对路径，值 SHOULD 按 URL（RFC 2396 §2）转义；`DeletionDate` 为 `YYYY-MM-DDThh:mm:ss`（RFC 3339），**时区是用户/文件系统本地时间**；目录整包含内容搬走，内部名字不得改动 |
| freedesktop Trash Spec 1.0（**没有**的条款） | `FACT/A`（缺失即事实） | **规范正文没有任何过期/expiry 条文**，只有一句非规范性提示：「Automatic trash cleaning may, and probably eventually should be implemented. But the implementation should be somehow known to the user.」→ 保留窗口是**产品决定**，且规范要求**让用户知道** |
| S3 Object Lock | `FACT/A` | 两种模式：`governance`（有 `s3:BypassGovernanceRetention` 权限者可覆盖）与 `compliance`（**任何人包括 root 在保留期内都不能删**）；保留可 per-object-version 设 Retain Until Date，另有无限期 legal hold |
| S3 存储类转换约束 | `FACT/A` | Standard-IA 对 <128KB 对象仍按 128KB 计费、有 30 天最短存储期；Intelligent-Tiering **不监控 <128KB 的对象**；Archive 类**最短 90 天**提前取出要付取回费 |

**本仓实现的两处直接含义**（`DESIGN`）：① apiarist 全库时间戳走 `chrono::Utc`，而 spec 要求 `DeletionDate` 用**本地时间**——落 trashinfo 时必须显式转换，否则其他桌面实现读出的删除时间会整体偏移；② apiarist 的回收区在 `<data_dir>/trash/assets/<project>/`，**不在任何 freedesktop `$trash` 下**，因此**不必**冒充规范实现，但**建议照抄它的形态**（成对 info + `O_EXCL` 先建 + 不得覆盖 + 名字不可反推），因为这套形态恰好解决了 apiarist 现在「撞名加序号」却无法回答"原路径是什么"的问题——`rename` 之后原路径只存在于内存与事件里，一旦进程崩溃就永久丢失。

**`DESIGN`（对 apiarist 三级降级 L1/L2/L3）**：把「热/冷/不可逆」对齐到**账单语义**而不是仅对齐时间——L2 冷存只用于「体量大且极少读」，且**必须写清"提前取回"的代价**（对本仓即"重新生成 vs 直接读盘"的时间成本）；L3 不可逆必须像 compliance 那样**默认无人可越权**，若未来要提供「管理员强制清除」，必须新增独立授权档并全程审计，不能借用现有 `asset.delete` 审批。

**保留窗口必须在 UI 可见**：本仓 settings 已有 `assets.trashWindowDays`（`helpers.rs` 读取并 `clamp(1,30)`），符合规范「让用户知道」的要求；但 `TOMBSTONE_RETENTION_DAYS=30` 是硬编码常量，**用户不可见亦不可调**——要么纳入同一设置项，要么在界面上显式说明。

### 4.4  purge 流水线：一次删除要过几道门

`DESIGN`（综合 §4.1–§4.3 与 §9 表结构）：`purge` 不是「到点就 rm」，而是一条**可中断、可观测、逐步收紧**的流水线，每一道门失败都留下原因：

```
到期候选
 → 根可达性判定（显式 roots 命中 → 续期并记原因）
 → 未过期 write_intents 命中 → 阻塞
 → 仍在 kn_snapshot_docs 冻结中 → 阻塞
 → 移入回收区（先 O_EXCL 建 .trashinfo：Path + DeletionDate(本地时区)，再 move 数据）
 → 保留窗口到期
 → tombstone（记录级保留，可 restore）
 → tombstone && restorable && 无根引用 && purge_at<=now → 物理删（L3，不可逆，强审计）
```

现有实现已覆盖后三段（`purge()`→tombstone、`clear()` 的守卫条件、L3 审计事件 `{level:"L3", irreversible:true}`），**缺前三段**——这正是「根可达性 + 自动引用打点」缺失的直接后果。

---

## 5. C 行业包与能力桥：schema 的严格度要按「谁来消费」定档

### 5.1 JSON Schema 的两个常见坑

`FACT/A` JSON Schema：`additionalProperties` 只作用于**同一对象层**，看不到子 schema 里声明过的属性；**`unevaluatedProperties` 才跨子 schema 生效**（会考虑由 `allOf`/`$ref` 等"评估过"的属性）。Kubernetes CRD 官方：structural schema 下**默认剪裁（prune）未声明字段**，要保留须逐子树标 `x-kubernetes-preserve-unknown-fields`。

**`DESIGN`（对本仓）**：`normalize()` 保留未知扩展字段的做法与 CRD 的「默认剪裁」相反，这是**有意选择**——行业包要能被上游继续演进。但代价是：**声明拼写错误不会报错，只会静默不被消费**。折中做法是「保留但告警」：未知字段仍入库，`industry/validate` 返回 `warnings[]`，把 `identity/entities/…` 这 14 组的**已知键名**作为提示词来源而非硬约束。

### 5.2 严格度三档：按消费方定档，而不是一律严格

| 档 | 适用 | 权威成例 |
|---|---|---|
| **内核必须硬拦** | 执行面：命令、超时、网络、produces | 本仓 `toolgen` 已是唯一逐字段深校验（`timeoutMs ∈ 1000..=120000` 等），方向正确。SemVer 官方：major 递增 **MUST** 在接口不向后兼容时发生——声明的破坏性变更必须显式升版本 |
| **校验但只警告** | 描述面：`entities / lifecycle / flows / evidence / claims / gates / checkers / surfaces / sources` | K8s CRD 剪裁 vs `preserve-unknown-fields` 的分野说明：**字段是否有确定的下游消费者**决定能否硬失败 |
| **只规范化、不校验** | 真扩展位（上游演进用） | 未知扩展字段保留 + warning |

`FACT/A` 声明式 DSL 的边界：Starlark 官方强调**确定性**（无 wall-clock、无随机、禁递归），并提供 `SetMaxExecutionSteps`；文档明确 **steps ≠ CPU time**。CEL 官方：非图灵完备、保证求值终止，`EstimateCost` 给出**确定性** cost。OPA / JSON Logic / Jsonata 的执行步数上限未回读，`UNKNOWN`。

**`DESIGN`**：本仓**不需要图灵完备的投影/校验 DSL**。Recipe 与 checker 用「声明式参数 + 内核内置算子枚举」即可；一旦要引入 Starlark/CEL 这类宿主求值，必须先补「求值预算（steps/cost）+ 超时 + 结果确定性」三件套，否则同一个包在不同机器上可能得出不同投影——直接违反「内核唯一权威」。

### 5.3 权限模型：安装期声明 ≠ 运行时授权，且「不可发布」才是硬约束

| 产品 | 成色 | 关键机制（`FACT/A`） |
|---|---|---|
| Android | 两段式 | **install-time 权限**安装即定；**runtime 权限**运行时逐次授予；Android 10 起**取消权限分组**，改逐权限授予 |
| Chrome MV3 | 两段式 | `optional_permissions` 运行时申请；`host_permissions` 与 `permissions` 分离 |
| VS Code | 提案门 | `enabledApiProposals` 声明 + 启动 `--enable-proposed-api`；官方原话 **"You cannot publish an extension that uses a proposed API"**——未定稿能力的硬约束是**禁止发布**，不是弹框 |
| Slack App Manifest | 声明式 scope 清单 | 安装时按 manifest scopes 授予 |
| Obsidian | 无权限模型 | 社区插件默认全权（**反面参照**：说明"没有模型"是一种可选但更差的解） |
| Zed | `UNKNOWN` | 未回读到扩展权限模型的权威描述 |

**MCP 注解不可信**：`FACT/A` MCP 官方对 `readOnlyHint / destructiveHint / idempotentHint / openWorldHint` 明确是**提示（hint）**性质，不得作为安全判定依据。

**`DESIGN`（对 `capability/`）**：现有 `permissions` 组 + 默认停用逐条开启，方向对齐 Android/MV3 的「两段式」。补两点：① **执行面权限（`effect=write-intent` / `workflow-action`）与展示面权限（`none`）分成两档授予**，前者复用 `permission::ask` 与 300s 审批链，后者可会话内记忆；② 内核**不用 hint 做判定**——第三方能力的破坏性由内核按 effect 枚举判定，不由声明自述。

### 5.4 包不可变与钉版：本仓 `pack_revisions` 已有的做法在业界是主流

`FACT/A` 成例：npm 发布后 **72 小时内**且下载 <300 次且单一 owner 才可 unpublish，同名包 24h 冷静期；crates.io `yank` **不破坏已有依赖解析**；PEP 592 定义 yank 可逆、安装器 **MUST** 忽略 yanked 版本，**除非唯一精确命中**；OCI 镜像 digest 可携带零/一/多 tag，Harbor 提供 Tag Immutability 策略。

`FACT/A` 钉版成例：`package-lock.json`（`version`/`resolved`/`integrity`）、`Cargo.lock`（`name`/`version`/`source`/`checksum`）、`.terraform.lock.hcl`（不匹配即 `Error: Inconsistent dependency lock file`，要显式 `init -upgrade`）。Kubernetes StatefulSet `partition` 官方原话：升级后**"even if they are deleted, they will be recreated at the previous version"**——**desired 未变则重建仍回到旧版本**；Chrome 企业策略 `deployPercentage` 只改比例、**不重新审查已安装用户**。

`FACT/A` 完整性：TUF 四个必需角色 `root / targets / snapshot / timestamp`（各自独立密钥与轮换周期）；SLSA L1/L2/L3 递进（provenance 存在 → 托管构建 → 可审计隔离）；Gradle `verification-metadata.xml` **存在即启用**校验，条目含 `origin` 与 `reason`。

**`DESIGN`（对 apiarist）**：`pack_revisions` 不可变（DB 触发器 `pack_revisions_no_update`）+ `digest()` = canonical JSON sha256 + 自动跟随按 settings 键而非改列——这一组合与业界完全一致，**不要改**。缺的是「**已钉版的重建仍回到旧 digest**」这条语义的显式化：会话/项目记录的是 **revision digest**，恢复会话时按 digest 取包，而不是"取最新"。这是 StatefulSet `partition` 那条经验的直接移植。

---

## 6. D 编排与调度：参数必须互相咬合，且补跑口径要写死

### 6.1 现有参数盘点（`FACT/S`）

| 参数 | 现值 | 位置 | 校验/夹紧 |
|---|---|---|---|
| `TICK_MS` | 500 | `orchestrator/tick.rs:15,28` | 常量 |
| `DEFAULT_LEASE_MS` | 30000 | `orchestrator/consts.rs:11` | — |
| `DEFAULT_BUDGET_MS` | 18000 | `orchestrator/consts.rs:12` | `policy.rs:36` clamp 5s..60s |
| `PROBE_MS` | 2000 | `orchestrator/tick.rs:81-147` | 租约阶梯 `normal→suspect→probe→cancelled` |
| coalesce `DEFAULT_WINDOW_MS` | 1500 | `orchestrator/verification.rs:21` | `policy.rs:46` clamp 0..3000 |
| join 策略 | any=1 / quorum=n/2+1 / 默认 total | `orchestrator/policy.rs:15` | — |
| cron | 5 字段 | `schedule/cron.rs:25 validate_cron`、`:29 parse_cron`、`:111 matches`、`:129 next_run` | — |
| 调度循环 | `MissedTickBehavior::Skip` | `schedule/tick.rs:30 tick`、`:124 spawn_loop` | — |
| outbox | V7 建表，带 `attempts / next_attempt_at / delivered_at` | `state/schema_*` | 重试字段齐备 |

### 6.2 租约：光有时间不够，缺的是 fence token

| 来源 | 等级 | 可回读结论 |
|---|---|---|
| Kubernetes leader election | `FACT/A` | 默认 `leaseDurationSeconds=15`、`renewDeadline=10`、`retryPeriod=2`；官方文档明确要求 **renew 必须小于 lease**；**续租失败应主动弃权**（不是等 lease 自然过期） |
| Chubby | `FACT/A` | lock 自带 **seqnumber，其中包含 lock generation number**——client 持锁期间的每次操作都带这个代际号，锁被他人取得后旧 holder 的操作被服务器拒绝 |
| etcd | `FACT/A` | 全局**单调递增 revision** 是官方语义 |
| 「revision 可直接当 fence token 用」 | `B` | **二手论断，不作结论**（详见 §10） |

**当前缺口**：本仓有 `DEFAULT_LEASE_MS=30000` 与四段阶梯，但**没有 lease epoch / fence token**。这意味着「被判定 `cancelled` 的 worker 其实还活着并继续写」无法被内核拒绝——它写进来的每一条都合法。K8s 的做法是**把代际号交给 holder 并要求每次上报携带**；本仓的移植形态见 §9.1（`orchestrator_runs.lease_epoch` + 写入侧比对）。

同时缺**执行心跳**：`BUDGET_MS=18000 < LEASE_MS=30000` 说明预算是"单次执行上限"，但内核看不到「worker 现在还在干活、干到哪」，只能靠超时推断。Temporal 官方把这一点做成一等能力：Activity **必须**发 heartbeat，heartbeat 可带 details 用于**断点续跑**（`heartbeat details`），且官方明说 **workflow 代码必须确定性、LLM 调用必须放 Activity**。

### 6.3 三参数合并窗口：Alertmanager 是本仓 coalesce 的正确参照

`FACT/A` Alertmanager 路由配置：
- `group_wait`（默认 30s）：**第一个窗口是固定的，不会因为新告警到来而延长**；若告警在窗口结束前已 resolved，则**不发通知**；错过首窗的告警延到下一个 `group_interval`。
- `group_interval`（默认 5m）：`group_wait` 一结束即启动，并被**复用为该组的 context timeout**。
- `repeat_interval`（默认 4h）：**必须是 `group_interval` 的整数倍，否则向上取整对齐**。

对比 `FACT/A` RxJS `debounceTime`：每次事件都**重排完整 dueTime ⇒ 没有上界**。

**`DESIGN`（对 `verification.rs` 的 coalesce）**：1500ms 窗口必须是 **固定首窗 + 不重排**（Alertmanager 语义），不能是 `debounceTime` 语义——否则一条持续产生核对事件的流水线上，核对永远不落地。`clamp(0..3000)` 的上下界合理。**同时补上"整数倍对齐"这条纪律**：未来若加重复核对间隔，必须与窗口对齐，否则会出现「窗口边界永远错开」的病态调度。

`FACT/S` 且**必须保留**的行为：核对事件 kind `scheduler.verified`、`mode: llm | deterministic_fallback | deterministic`、**核对不改任务终态**。这条与 §7 的「判定权」纪律一致：核对是**旁证**，不是裁判。

### 6.4 cron 补跑口径：业界没有任何一家做合并补跑，本仓必须自己写死

| 来源 | 等级 | 可回读结论 |
|---|---|---|
| Rust `cron` crate | `FACT/A` | 表达式是 **6–7 字段、首字段为秒**——与本仓 5 字段口径**不同**，若换库必须显式适配，不能直接塞 |
| `cronexpr` 2.0.0 | `FACT/A` | 要求表达式**自带时区** |
| `croner` 4.0.3 | `FACT/A` | 时钟**回拨只跑一次**（不重复触发） |
| cronie | `FACT/A` | **>3h 的跳变视为时钟纠正**；spring-forward 落入被跳过区间的**定点任务立即补跑**；fall-back **不跑两次** |
| Quartz | `FACT/A` | 官方明确**不保证**错过补偿 |
| Kubernetes CronJob | `FACT/A` | 每 **10s** 检查一次；超过 `startingDeadlineSeconds` 记为 missed；**missed >100 次**报 `TooManyMissedTimes`，且**仍然只补最近一次** |
| Argo Workflows CronWorkflow | `FACT/A` | 并发策略 `Replace` / `Forbid`；`startingDeadlineSeconds`；`CRON_SYNC_PERIOD=10s` |

**关键事实**：**没有任何一家做「合并补跑 N 次」**——都是「只补最近一次 + 记 missed 数」。`MissedTickBehavior::Skip` 与这个成例**方向一致**，不要改。要补的是**可观测性**：missed 计数必须可见并可被收件箱消费（K8s 用 event，本仓用 `inbox_items`），以及 `startingDeadlineSeconds` 的等价物——「错过多久就干脆放弃」。

**cronie 那条 3h 阈值值得直接移植**为「时钟纠正 vs 休眠唤醒」的判据：桌面环境最常见的正是笔记本合盖休眠导致的数小时跳变，**必须区分**「用户改了系统时间」与「机器睡了一觉」。

### 6.5 outbox：at-least-once + 幂等键是唯一诚实的组合

`FACT/A` microservices.io Outbox 模式：投递器（relay）**会重复投递**，消费方**必须**按 message id 幂等。`FACT/A` Kafka exactly-once：需要 `read_committed` + `enable.auto.commit=false` + `transactional.id`，且**保证范围仅限 Kafka 内部**（跨系统仍是 at-least-once）。

`DESIGN`：`outbox_messages` 已有 `attempts / next_attempt_at / delivered_at`，**缺显式幂等键列**（`message_key` 或复用现有唯一索引）。至少要保证「同一业务事件的重复投递在接收侧可判定为同一事件」，否则 §4.2 的自动引用打点会变成重复计数——账本一旦重复，§4.1 的可达性判定就开始偏。

---

## 7. E 审计链与长等待排序

### 7.1 审计只追加不够，需要「锚点」才能证明没被整段替换

`FACT/A` RFC 6962（Certificate Transparency）三个可验证结构：**Signed Tree Head（STH）** = 树根哈希 + 签名 + 时间戳；**inclusion proof** = 证明某条目在这棵树里；**consistency proof** = 证明「这棵树是上棵树的追加延伸、旧条目未变」。

`DESIGN`（对 `audit/chain.rs`）：本仓审计只追加已经正确，但缺一把「对外可自证的锚」：
- **seal 锚点**：定期（按事件数 + 按时间双档）对审计段算根哈希，写入单独的 `audit_seals(seq_from, seq_to, root_hash, sealed_at)`；
- **一致性证明**：新 seal 必须引用上一个 seal，形成「旧段未被整段替换」的链；
- **DB 层不是证明**：能改 SQLite 文件的人也能改 seal 表。锚点的价值在于**可导出、可离线校验、可跨备份比对**，不是防本机篡改。**不要把这一点写成"防篡改"**——那会给出错误的安全承诺（对齐 ADR 0014/0013 的诚实口径）。

### 7.2 审计轮转：双水位 + 单文件封顶比例

| 来源 | 等级 | 可回读结论 |
|---|---|---|
| systemd-journald | `FACT/A` | `SystemMaxUse`（总量上限）、`SystemKeepFree`（给其他用途保留）、**默认封顶 4G**；`SystemMaxFileSize` = **MaxUse 的 1/8、再封顶 128M**（⇒ 约保留 7 个历史文件）；官方注明 vacuum 后**实际占用可能略超** |
| logrotate | `FACT/A` | `rotate <count>` 保留 N 份；**`count=0` 即直接删除、不轮转** |

`DESIGN`：审计与回收区共用「**双水位（总量上限 + 保留给别的用途）+ 单文件封顶为总量的 1/N**」这套参数形状，避免「一个大文件吃满整个预算、导致只剩 1 份历史」。

### 7.3 长等待排序：**审批 300s 是判定权所在，所有等待通道必须严格大于它**

`FACT/S` 本仓红线：`permission::ask::APPROVAL_TIMEOUT_SECS = 300`（判定权在内核）。

`FACT/A` 外部成例（三条独立来源，共同结论是「绝对上限 + 客户端节流 + 终态可失效」）：

| 来源 | 可回读结论 |
|---|---|
| RFC 8628（OAuth 2.0 Device Authorization Grant） | `expires_in` 是 **REQUIRED 的绝对上限**；`interval` 默认 **5 秒**，客户端**不得轮询更快** |
| Kubernetes watch | 服务端返回 **`410 Gone`** 时客户端**必须清空缓存、重新 list、重启 watch**（旧 resourceVersion 不可续） |
| gRPC keepalive | 默认 `MinTime` **5 分钟**；客户端 ping 过快 ⇒ 服务端回 **GOAWAY `ENHANCE_YOUR_CALM`** |

**排序纪律（本仓必须逐条复核）**：

```
客户端 fetch/轮询间隔  >  RFC8628 式 interval（不得更快）
审批等待通道超时      >> 内核 APPROVAL_TIMEOUT_SECS = 300s
投影/核对的旁路超时    <<  300s（旁路不得抢占判定权）
```

任何**新增**的、覆盖审批等待的超时（视图轮询、心跳、单轮 fetch、UI 卡片的"等待中"计时）都必须**严格大于 300s**，否则会把仍在等待的请求渲染成假终态——卡片显示已判否、内核还在等。这是 AGENTS.md §4 已登记的硬约束，本轮的补充是**给它找到外部同构依据**（K8s `410 Gone` = 「终态必须由权威方宣告，客户端不得自行推断」）。

---

## 8. F 项目态如何开放给模型

内核有了账本和投影，下一步才是「让模型看见并使用」。这一节的答案**不是**"把 RPC 全注册成工具"。

### 8.1 四条被验证的开放纪律

| 纪律 | 权威依据（`FACT/A`） | 对 apiarist 的含义 |
|---|---|---|
| **描述常驻、正文按需** | Anthropic Skills 渐进披露：常驻只有 name + description，正文由模型主动读取；Windsurf 的 `model_decision` 只把 description 放进上下文并**给出 Context cost 列**；Cursor 用 `description / globs / alwaysApply` 三键控制；OpenHands Skills 按 `paths` 命中才注入且**不向模型宣告** | 项目态（知识卡、行业包声明、资产清单）也按「头常驻、体按需」切；常驻头必须**自带成本标注** |
| **常驻预算是个硬数** | Aider 仓库地图默认 `--map-tokens 1000`、超限自动 `map-multiplier 2` 扩容；Claude Code CLAUDE.md 四级 + `@` 导入 **4 hops 上限** + 官方口径 **200 行**、外部 import 首次弹框、拒绝即**永久禁用** | 常驻块必须有显式 token 预算与超预算降级策略（截断 + 明确告警），不能让项目态无限挤占对话窗口 |
| **前缀必须 append-only** | Manus 工程博客：把 **KV-cache 命中率作为第一指标**，system prompt 与工具定义**永不改动**、上下文只追加、避免任何"回头改前缀"的操作 | 项目态摘要若插在 system 段，其**位置与格式必须稳定**；每次对话动态改排序 = 每轮全量重算 cache |
| **只读 = 不注册写工具** | GitHub MCP 的只读模式实现方式是**根本不注册写工具**，而不是"注册了再拒绝" | 只读会话档应改变**工具面本身**，不是靠 gate 拦截；这比"注册后拦"少一整类绕过路径 |

`FACT/A` 补充：Anthropic memory tool 定义 6 个 action、根为 `/memories`、`view` 超过 **16,000 字符**截断，且官方明确 `../../secrets.env` 这类**路径穿越校验由宿主实现**——工具定义不含安全保证。Claude Code 对 CLAUDE.md 的原话：**"They aren't enforced configuration. To block an action … use a PreToolUse hook"**。

`FACT/A` 上下文编辑：Anthropic `context-management-2025-06-27` + `clear_tool_uses_20250919`，trigger 默认 **100,000 tokens**；官方报告数字 +39% / +29%、省 **84%** token。OpenAI `file_search` 官方仅暴露 `vector_store_ids` 与 `max_num_results` 可回读。

`FACT/A` 代码执行替代大量工具结果：Anthropic Programmatic Tool Calling 报告 ~150,000 → ~2,000 token（**−98.7%**），另一组 43,588 → 27,297（**−37%**）。

`FACT/A` 并行子代理的反例证据：Cognition 明确**并行 agent 会因局部状态冲突而失败**——把"项目态"开放给多个并行 worker 时，写侧必须是 §4 的单写者仲裁，不能假设模型会自行协调。

### 8.2 写侧默认「待提案」，约束必须内核硬拦

`FACT/A` 论文侧共识（成色见 §10，**均为单源未复核**）：Provenance-Gated Memory 给出「只标注来源标签」不足以防护、**runtime 强制**才把成功攻击降到 0（代价是无攻击时无人参与完成率降到 86%）；SMSR 用写入侧 HMAC-SHA256 签名做来源绑定；MINJA 对照显示「LLM 审计」不如**结构化守卫**（ASR 43.8/41.7 → 12.5/10.4 → 8.3/4.2）。

`DESIGN`（这是本仓能落地且不需要模型自觉的形态）——**三道确定性关卡**，全部在内核、全部可在审计里回放：

```
① 来源白名单（runtime 强制）
   谁能写知识卡 / 改资产账本 / 触发 workflow-action
   → 由 permission::ask 授权 + capability effect 枚举决定，不看模型自述
② cited_text 逐字校验
   知识卡的每条 claim 必须逐字命中其 provenance 指向的原文片段
   → 命中失败即拒绝入库（不是警告），把「幻觉」挡在账本之外
③ 蕴含核对（可选、异步、旁路）
   NLI/LLM 判定 claim 是否被 provenance 蕴含
   → 只写 notice/Review/Quarantine 标签，不改①②的结论、不改任务终态
      （与 §6.3 的 scheduler.verified「不改终态」同一纪律）
```

写侧默认落 **pending proposal**：模型产出的知识卡/资产变更先进 `pending`，由人或有授权的 capability 决定生效。本仓已有 `knowledge/pending/list` 与 `knowledge/card/decide`，**这条通路已经存在**，缺的是「默认进 pending」的策略与②的逐字校验器。

### 8.3 建议的工具面清单（草案，`DESIGN`，须经 ADR 裁定）

**原则**：只读优先、每个工具返回**有界投影 + 续读游标**（对齐前一轮 §3.1）、写侧全部走 `pending proposal` 或 `write_intents`。

| 档 | 工具 | 读/写 | 说明 |
|---|---|---|---|
| 常驻 | `project_state_get` | 读 | 返回项目态**摘要头**（各投影的 checkpoint / dirty 差值 / parked 数），**不返回正文**；供模型决定下一步查什么 |
| 常驻 | `knowledge_search` | 读 | 按 spec/关键词检索知识卡，返回 id + 标题 + 命中片段 + provenance 引用；**有界 + 游标** |
| 按需 | `knowledge_card_get` | 读 | 按 id 取全卡（含 provenance），单次字节封顶 |
| 按需 | `knowledge_snapshot_get` | 读 | 取已锁快照（不可变，可安全长驻引用） |
| 按需 | `asset_list` | 读 | 按状态/会话过滤的资产账本视图，**含 ref 状态与保留窗口剩余天数** |
| 按需 | `chain_projection_get` | 读 | 需求链路投影（复用现有 `chain/projection`） |
| 提案 | `knowledge_card_propose` | 写→pending | 必带 `cited_text` + provenance，过 §8.2 关卡② |
| 提案 | `asset_propose_lifecycle` | 写→pending | 只能提出状态迁移请求，实际执行走既有审批 |
| **不开放** | `snapshot_lock` / `snapshot_revoke` / `asset_purge` / `asset_clear` / `capability_enable` / `industry_submit` | — | 不可逆或影响判定权的操作**不注册为工具**（§8.1「只读=不注册写工具」的反向运用） |

**为什么不做"一把梭 `project_rpc_call`"**：把 RPC 反射成一个万能工具会让授权退化为"是否允许调 RPC"，与 §5.3 的分档授权、§8.1 的"少而确定"完全相反；且模型无法从 schema 得知哪些是不可逆操作。

---

## 9. 内核实现路线（代理 `DESIGN`，**须经 ADR 裁定后才进任务台账**）

> 本节全部是 `DESIGN`。任何一条在落地前都必须先立 ADR；与既有 ADR/红线冲突的地方在 §9.5 逐条列出，**不得就地绕过**。

### 9.1 数据模型增量（V23 起，只加表/加列，不改既有列语义）

**（a）投影游标——把 `dirty` 从"状态"变成"现算差值"**

```sql
-- 每个投影在每个源上只有一个游标；派生 = 「源 > cursor 的部分」
CREATE TABLE IF NOT EXISTS projection_cursor (
  projection   TEXT NOT NULL,   -- 'kn_summary' | 'chain_segment' | 'asset_refgraph' | ...
  project_id   TEXT NOT NULL,
  spec_id      TEXT,            -- 可空：项目级投影
  source_seq   INTEGER NOT NULL DEFAULT 0,
  recipe_rev   INTEGER NOT NULL DEFAULT 1,  -- 声明版本（§3.3 末尾）
  parked_at    TEXT,            -- 非空 = 该投影已 park（§3.3 fault 语义）
  park_reason  TEXT,
  updated_at   TEXT NOT NULL,
  PRIMARY KEY (projection, project_id, spec_id)
) WITHOUT ROWID;
```

**（b）provenance 结构化——替换 `claims_json` 恒 `'{}'` 与自由 JSON**

当前事实：`kn_snapshots.claims_json` 在 `state/knowledge_sources_snapshots.rs:140` 硬编码 `'{}'`；`kn_cards.provenance_json` 是上游 `params["provenance"]` 原样落库（`state/knowledge_cards.rs:14,32-36`）。**不改这两列**（避免破坏既有 RPC 语义），新增规范化表：

```sql
CREATE TABLE IF NOT EXISTS kn_provenance (
  id            INTEGER PRIMARY KEY,
  card_id       TEXT NOT NULL,
  kind          TEXT NOT NULL CHECK (kind IN ('source','snapshot_doc','asset','web','message')),
  ref_id        TEXT,                       -- 指向 source/snapshot/asset/message 的 id
  doc_hash      TEXT,                       -- 或 kn_snapshot_docs 的 hash
  quote_text    TEXT NOT NULL,              -- cited_text：必须逐字命中（关卡②）
  quote_offset  INTEGER,                    -- 可空：命中位置缓存，非判定依据
  verified_at   TEXT,                       -- 关卡②通过时间；NULL = 未校验
  verify_mode   TEXT CHECK (verify_mode IN ('exact','normalized','pending')),
  created_at    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_kn_prov_card ON kn_provenance(card_id);
```

`claims` 同样独立成表（当前无消费方）：`kn_claims(id, card_id, text, status, ...)`，快照锁定时的 `claims_json` 改为**从该表物化**，保留列的对外契约不变。

**（c）资产显式 roots——把 §4.1 的可达性判据落成表**

```sql
CREATE TABLE IF NOT EXISTS asset_roots (
  asset_id    TEXT NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('snapshot','write_intent','pin','spec_binding','session')),
  owner_id    TEXT NOT NULL,                -- snapshot id / intent id / session id ...
  expires_at  TEXT,                         -- 可空 = 永久根
  created_at  TEXT NOT NULL,
  PRIMARY KEY (asset_id, kind, owner_id)
) WITHOUT ROWID;
```

`mark_asset_cleared` 的守卫从 `ref_count == 0` 收紧为 `ref_count == 0 AND NOT EXISTS(root 且未过期)`。**这是功能正确性要求，照做**；界面会因此多显示"仍被 X 持有所以未回收"的原因，属正常同步（§9.5 R3 已撤回原先的阻断定性）。

**（d）lease epoch / fence token（§6.2 缺口）**

```sql
ALTER TABLE orchestration_runs ADD COLUMN lease_epoch INTEGER NOT NULL DEFAULT 0;
```

每次授予/续租租约时 `+1` 并**把值交给 worker**；worker 的每次上报必须携带 epoch；内核比对不匹配即**拒绝写入并记审计**（Chubby seqnumber 的移植）。同时补心跳表：`orchestration_heartbeats(run_id, epoch, seq, details_json, at)`，details 用于断点续跑（Temporal heartbeat details 的移植）。

**（e）审计 seal 锚点（§7.1）**

```sql
CREATE TABLE IF NOT EXISTS audit_seals (
  seq_from   INTEGER NOT NULL,
  seq_to     INTEGER NOT NULL,
  root_hash  TEXT NOT NULL,
  prev_hash  TEXT,                 -- 上一个 seal 的 root_hash：一致性证明的链
  sealed_at  TEXT NOT NULL
);
```

**（f）outbox 幂等键（§6.5）**：优先**复用现有唯一索引**；若无，则 `ALTER TABLE outbox_messages ADD COLUMN message_key TEXT;` + 部分唯一索引。

**（g）missed 计数（§6.4）**：`schedule_state(job_id, last_fire_at, missed_count, last_missed_at)`，missed 达阈值写 `inbox_items`（不新增 RPC）。

**（h）真值裁决 + 投影文档身份（`USER` 裁定的落点，§3.1 / §3.2）**

```sql
-- 每条结论的裁决：默认 unverified，未裁决不得进投影正文
CREATE TABLE IF NOT EXISTS kn_verdicts (
  id            INTEGER PRIMARY KEY,
  card_id       TEXT NOT NULL,              -- 复用 kn_cards 作为结论载体
  status        TEXT NOT NULL CHECK (status IN
      ('unverified','confirmed','rejected','superseded','stale')),
  superseded_by TEXT,                       -- 显式取代边：不靠时间戳猜（§3.1）
  evidence_asset TEXT,                      -- 实验代码/产物资产 id；升 confirmed/rejected 必填
  evidence_hash TEXT,                       -- 落库时冻结的 sha256，源变了即降级 stale
  decided_by    TEXT NOT NULL,              -- 'user' | 'kernel' | capability id
  decided_at    TEXT NOT NULL,
  note          TEXT
);
CREATE INDEX IF NOT EXISTS idx_kn_verdicts_card ON kn_verdicts(card_id, status);

-- 投影文档身份：按哪个声明版本生成、磁盘 hash（防手改被吞）、自指资产
CREATE TABLE IF NOT EXISTS projection_docs (
  path           TEXT PRIMARY KEY,
  project_id     TEXT NOT NULL,
  spec_id        TEXT NOT NULL,
  recipe_rev     INTEGER NOT NULL,
  sources_digest TEXT NOT NULL,
  content_hash   TEXT NOT NULL,             -- 上次内核落盘 hash；与磁盘不符即 park
  asset_id       TEXT,                      -- 进 assets 账本后的 id（§3.2 自指坑）
  parked_reason  TEXT,
  generated_at   TEXT NOT NULL
);
```

`evidence_hash` 与 §9.1(b) `kn_provenance.doc_hash` 是**同一套失效机制**：源实验记录的 sha256 变化 ⇒ 挂在其上的 `confirmed` / `rejected` 自动降 `stale` ⇒ 下次重建把该条从正文移入未裁决清单。**这就是「过期/错误文档喂出幻觉」的机制性堵法**——不靠模型自觉，靠 hash 与裁决态。

配套模块（§9.2 追加两个文件）：`projection/verdict.rs`（升/降态判定，纯函数：证据齐备性 + hash 有效性）、`projection/render.rs`（账本 → Markdown 渲染，**无 IO**，最容易被表驱动测试覆盖，也是"rejected 必须写成否定句"这类措辞纪律唯一能固化的地方）。

**迁移落位**：`SCHEMA_VERSION` 现为 **22**（`schema_base_migrations.rs:1`），本轮建议从 **V23** 起；SQL 常量按现有分段落文件（`schema_migrations_v7_v10.rs` / `schema_migrations_v11_v16.rs` 之后的新分段文件），`migrations.rs` 里加 `if current < 23 { … }` 分支，沿用既有**升级前备份**（`backup_before_upgrade`）路径，`has_column` 幂等守卫照抄 V2/V3/V6 的写法。

### 9.2 目录模块切分（**必须从目录模块起笔**，AGENTS.md §3 单文件 <300 行）

现状可参考的规模：`knowledge/` 485 行、`assets/` 1136 行、`industry/` 1596 行。**新代码不得再往这三处塞平铺文件**，按职责切目录模块：

```
knowledge/
  mod.rs                    // 只做 re-export 与对外门面
  sources.rs  lock.rs  cards.rs  links.rs        // 既有，不动
  projection/mod.rs         // 投影门面（<60 行）
  projection/cursor.rs      // 游标读写 + dirty 现算
  projection/recipe.rs      // 声明加载、digest、版本选择（不可变 revision）
  projection/build.rs       // 派生主循环：checkpoint / 背压 / park
  projection/provenance.rs  // 关卡②逐字校验器（纯函数，最容易测）
  projection/tests/         // 目录模块内子模块可直接读祖先私有字段

assets/
  gc/mod.rs  gc/roots.rs    // 显式 roots 的增删查
  gc/reachability.rs        // 可达性判定（纯逻辑，无 IO）
  gc/pipeline.rs            // §4.4 六门流水线，每门返回原因
  gc/trashinfo.rs           // freedesktop 形态的 info 写出：O_EXCL 先建、Path（URL 转义）、DeletionDate（本地时区）

orchestrator/
  lease/mod.rs  lease/epoch.rs   // 授予/续租/弃权 + epoch 比对
  lease/heartbeat.rs
```

命名纪律：文件按职责/表归属命名，**禁止** `gc/util.rs`、`projection/misc.rs`；state 层同理，新表各归一个 `state/<表归属>.rs`（对齐现有 `state/knowledge_sources_snapshots.rs` 的粒度）。

### 9.3 RPC 增量（**只新增、不改名、不改既有 JSON 字段**）

| 新 RPC | 用途 | 备注 |
|---|---|---|
| `knowledge/projection/state` | 返回游标 + dirty 差值 + parked 列表 | 只读，供视图与 §8.3 工具 |
| `knowledge/projection/rebuild` | 三步重建（§3.3） | 异步，走 outbox 通知完成 |
| `knowledge/card/verify` | 单卡关卡②复验 | 结果写审计 |
| `assets/gc/plan` | **只算不删**：返回候选 + 每门阻塞原因 | 关键：把"为什么没回收"变成可展示的 |
| `assets/gc/run` | 执行 plan | 需审批，复用 `permission::ask` |
| `audit/seal/list` | 锚点列表 | 只读，供导出/离线校验 |
| `orchestrator/run/heartbeat` | worker 心跳（带 epoch） | 内部通道，epoch 不符即拒 |
| `knowledge/verdict/decide` | 人工/内核裁决升态（`confirmed`/`rejected`/`superseded`），必带证据 | **见下条纪律** |
| `knowledge/projection/render` | 触发某 spec 的投影文档重建（§3.3 三步事务） | 异步，走 outbox |

**一条不可让步的裁决纪律（`DESIGN`，直接决定这套东西有没有意义）**：**`confirmed` / `rejected` 不得由模型自己升**。模型只能提出「请求裁决 + 证据指针」，升态方必须是人、或**内核自己算得出的确定性证据**（exit code=0、测试通过计数、`worker/parse.rs:48` 严格 JSON 通过）。理由与前一轮 §1 #3 同源：信模型自述「我验证过了」不可靠；如果模型能自证确证，未裁决闸门就形同虚设，脏实验记录照样进正文、幻觉照旧。**工具面（§8.3）因此不注册任何升态工具**——按 §8.1「只读 = 不注册写工具」的同一手法。

既有 `knowledge/snapshot/lock|revoke`、`assets/*`、`chain/projection`、`capability/*`、`industry/*` **一律不动**。

### 9.4 分波（每波独立可交付、测试只增不减）

| 波 | 内容 | 为什么先做 | 风险 |
|---|---|---|---|
> **2026-12-06 按 `USER` 裁定重排**：派生投影（W1–W4）是主线，前置到最前；原 W1 的 provenance 校验与裁决态合并为地基。**读入口收敛必须与渲染同波或紧随**——只生成投影、不收读口，模型照样撞上脏源，等于白做（§3.1 末段）。

| 波 | 内容 | 为什么在这个位置 | 风险 |
|---|---|---|---|
| **W1** | §9.1(h) `kn_verdicts` + `projection/verdict.rs`（升/降态判定，纯函数）+ §9.1(b) `kn_provenance` + `doc_hash` 失效降级 | 「正确 / 错误 / 过期」的数据地基；纯函数、零行为变更、表驱动测试最好写 | 低 |
| **W2** | `projection/render.rs`（账本 → Markdown，无 IO）+ 投影目录落盘（marker / temp+fsync+rename / 手改检测 park） | **本轮裁定的正身**：派生输出到投影文档目录。渲染无 IO ⇒ 措辞纪律（`rejected` 必须否定句）在这里固化 | 低–中 |
| **W3** | 投影文档进 `assets` 账本 + `asset_roots(kind=projection)` + `write_intents` 持有 | 堵住 §3.2 的自指坑：投影自己被 GC 掉 | 低 |
| **W4** | **读入口收敛**：检索类工具默认只搜投影目录；读源需显式参数 + 更高授权档；源文档注入「未治理原文」信封 | 不做这一步，前 3 波的价值归零 | 中（触及工具面与授权档） |
| **W5** | §9.1(a) `projection_cursor` + dirty 现算 + `knowledge/projection/state` | 决定"要不要重建哪一份"，是 W2 的调度依据 | 低（只读） |
| **W6** | §4.2 自动引用打点（内核读路径）+ `asset_events` | 先攒数据，不改任何回收判定 | 低 |
| **W7** | §9.1(c) `asset_roots` 收紧 + `assets/gc/plan` / `gc/run` | 守卫收紧是功能正确性要求，照做（§9.5 R3）；`plan` 提供"为什么没回收"的可观测性 | 中（不可逆动作需审批 + 审计） |
| **W8** | §6.2 `lease_epoch` + 心跳 + 弃权语义 | 修「僵尸 worker 合法写入」这个正确性洞 | 中高（触及执行路径） |
| **W9** | §7.1 `audit_seals` + §9.1(g) missed 计数 | 自证与可观测，独立不阻塞 | 低 |

### 9.5 与既有红线的冲突点（**必须先裁定，不得就地绕过**）

| # | 冲突 | 具体位置 | 处置建议 |
|---|---|---|---|
| **R1** | 新表/新列触及「SQLite 唯一状态源 + 迁移只加不改」纪律 | §9.1 全部 | 逐表 ADR；沿用 `backup_before_upgrade`；**禁止**改既有列语义（`claims_json`/`provenance_json` 保留原样） |
| **R2** | `write_intents` 单写者硬仲裁 vs 乐观 hash / roots 续期 | §4.1、§9.1(c) | 两者**不合并**：仲裁管「同一路径同时写」，roots 管「谁还引用」。混用会让仲裁失败变成终态，违反前一轮 §3.4「检测到外部改动 → 回灌现场 → 重试」 |
| **R3** | ~~`mark_asset_cleared` 守卫收紧属于 UI 可见行为变化，须先有设计稿/裁定~~ **已撤回（`USER` 2026-12-06）** | §9.1(c) | **撤回理由**：把 AGENTS.md「不改 UI 行为」推演成「影响界面可见结果就不能改」是**臆造**，该条本意是不顺手改无关既有行为。守卫收紧（`ref_count==0` → 且无未过期显式根）是**功能正确性要求，照做**；`assets/gc/plan` 仍然值得做，但理由是**可观测性**（让"为什么没回收"可展示），不是审批前置。交付说明写清行为变化、用例覆盖到收紧后的两类分支即可 |
| **R4** | 新增等待通道必须严格 > `APPROVAL_TIMEOUT_SECS=300s` | §9.3 `gc/run`、`projection/rebuild` | 两条异步任务的轮询/等待通道全部按 §7.3 排序复核，写进代码注释 |
| **R5** | 单文件 <300 行 + 禁止杂物间命名 | §9.2 | 目录模块起笔；每波交付时跑 `check_rs_lines.sh` |
| **R6** | 若引入 Starlark/CEL 求值 → 新依赖 + 确定性风险 | §5.2 | **当前不建议引入**。真要引入须单独 ADR，并附 steps/cost 预算与超时实现 |
| **R7** | 若引入 bwrap/seccomp/portal 类依赖 → 新构建面与降级行为 | 前一轮 §3.6，本轮未新增要求 | 本轮路线**不需要**新的平台 FFI；若后续引入，须按 AGENTS.md §2 逐条说明降级 |
| **R8** | 测试基线只增不减（401） | 全波 | 每波附新增用例数；`projection/provenance.rs` 与 `gc/reachability.rs` 是纯函数，优先做表驱动用例 |
| **R9** | 三处未复核的 2026 论文结论被写进实现 | §8.2 关卡③ | 关卡③**只做标签、不改判定**；论文里的具体数值**不得**写进代码注释或文档作为承诺 |
| **R10** | 新增 RPC 不得与既有方法名/字段撞名 | §9.3 | 全部新命名；实现前对照 `endpoint/dispatch/` 现有清单 |

---

## 10. UNKNOWN 与未复核清单（**不得凭印象写进实现**）

| 主题 | 未核实内容 | 处置 |
|---|---|---|
| 投影重算 | 「小数据集直接重算更优」在**任何官方页均未检出**（§3.1） | 只作 `DESIGN`，不得写"某官方建议" |
| K8s imageGC | 默认 HighThreshold/LowThreshold = 85%/80% **未回读到官方页** | 引用时标 UNKNOWN，不要写进配置注释 |
| fence token 论断 | 「etcd revision 可直接当 fence token」为 **`B` 级二手**；官方只保证 revision 单调 | 本仓用**显式 `lease_epoch`**，不依赖 revision 语义 |
| 声明式 DSL 上限 | OPA / JSON Logic / Jsonata 的执行步数上限**未回读** | 若引入须自行设预算 |
| Zed 扩展权限 | 未回读到权威描述 | 不作对比结论 |
| 2026 论文组（**全部单源、未同行复核**） | arXiv **2611.36401**（Provenance-Gated Memory：仅给标签时 4 模型降到 0–1%，另两模型仍 15%/67%；runtime 强制后 0 成功，代价是无攻击时无人参与完成率降到 86%）；**2609.08747**（MemSentry Accept/Review/Quarantine）；**2606.12703**（SMSR 写入 HMAC-SHA256）；**2608.01637**（同负载 MINJA ASR 43.8/41.7 → LLM 审计 12.5/10.4 → 结构化守卫 8.3/4.2） | **不得作为唯一依据**；只支撑「方向」，不支撑「数值」；R9 |
| 回收区目录大小缓存 | freedesktop `directorysizes` 的**行格式细节**（字段顺序、是否百分号转义、mtime 取值）本轮 fetch 在该节**被截断**，未逐字回读 | 需要时再取一次原文；**不得**先写进实现 |
| `FACT/S` 等级 | 本文新引入的 `FACT/S`（本仓源码逐行回读）**不在 [evidence.md](evidence.md) 现有 A/B/C/U 体系内**；本轮**未改 evidence.md** | 等价于 `FACT/A` 的本仓源码子集；是否正式登记**待用户裁定** |

---

## 11. 引用索引

**前一轮（同目录）**：[对话模式下向模型开放本地能力的调研](agent-file-tool-context-injection.md)（本轮 §0 对其做 C1/C2 两处校准）· [证据纪律](evidence.md) · [Agent 标准体系](agent-standards-landscape.md) · [agent-ux-benchmarks.md](agent-ux-benchmarks.md)

**本仓规范与裁定**（只读引用，未改动）：`AGENTS.md` · [ADR 0004 会话工作目录与资产治理](../decisions/0004-session-workspace-and-asset-governance.md) · [ADR 0006 agent 工具与权限](../decisions/0006-agent-tools-and-permission.md) · [ADR 0008 工具调用档位](../decisions/0008-tool-call-profile-strata.md) · [ADR 0010 MCP 接入](../decisions/0010-mcp-client-integration.md) · [ADR 0013 资产治理基线](../decisions/0013-asset-governance-baseline.md) · [ADR 0014 产品语义基线](../decisions/0014-product-semantics-baseline.md)

**§3 知识投影**：PostgreSQL `REFRESH MATERIALIZED VIEW` 官方文档 · arXiv:2203.16684 DBSP · SQLite `CREATE TRIGGER` / STRICT / WAL 官方文档 · KurrentDB projection 配置（`CheckpointHandledThreshold` / `CheckpointUnhandledBytesThreshold` / `CheckpointAfterMs` / `PendingEventsThreshold` / `ProjectionExecutionTimeout`、`$projections-{name}`、`$ProjectionUpdated`、`gaffer rollback`）· Commanded Ecto projections 重建三步 · Axon `@Revision` / upcaster / AF5

**§4 资产账本**：Nix `nix-collect-garbage`（`--print-roots` / `--print-live` / `--print-dead`、`--add-root`、`--ignore-liveness`）· Kubernetes imageGC 与 `ownerReferences`/finalizers 官方文档 · Docker `system prune`（`--filter until=`、`--volumes` 默认排除）· BuildKit `gcpolicy`（`keepDuration`/`maxUsedSpace`/`minFreeSpace`/`reservedSpace`）· Bazel outputBase 与 `clean/--expunge` · `mount(8)` relatime/noatime/lazytime · freedesktop **Trash Spec 1.0**（`info`+`files` 双目录、`.trashinfo`、`O_EXCL` 原子先建、`Path=` / `DeletionDate=` 本地时区、不得覆盖、MUST NEVER 反推原名、**无 expiry 条文**；2026-12-06 逐字回读 `specifications.freedesktop.org/trash-spec/trashspec-latest.html`）· S3 Object Lock（governance/compliance、per-version Retain Until Date、legal hold）· S3 存储类（IA 128KB/30 天、Intelligent-Tiering 不监控 <128KB、Archive 90 天）

**§5 行业包与能力桥**：JSON Schema `additionalProperties` vs `unevaluatedProperties` · Kubernetes CRD structural schema 剪裁与 `x-kubernetes-preserve-unknown-fields` · SemVer major MUST · Starlark 官方（确定性、禁递归、`SetMaxExecutionSteps`、steps ≠ CPU time）· CEL 官方（非图灵完备、`EstimateCost`）· Android install/runtime 权限与 Android 10 取消分组 · Chrome MV3 `optional_permissions`/`host_permissions` · VS Code `enabledApiProposals` + `--enable-proposed-api` · Slack App Manifest scopes · MCP annotations（`readOnlyHint`/`destructiveHint`/`idempotentHint`/`openWorldHint` 为 hint）· npm unpublish 条件 / crates.io yank / **PEP 592** / OCI tag 语义与 Harbor Tag Immutability · `package-lock.json` / `Cargo.lock` / `.terraform.lock.hcl`（`Error: Inconsistent dependency lock file`、`init -upgrade`）· K8s StatefulSet `partition`（"even if they are deleted, they will be recreated at the previous version"）· Chrome `deployPercentage` · TUF 四必需角色 · SLSA L1/L2/L3 · Gradle `verification-metadata.xml`

**§6 编排调度**：Temporal 官方（workflow 确定性、**LLM 调用必须进 Activity**、retry 1s/2.0/MaxInterval=100×/attempts∞、四超时且 MUST 至少设 Start-To-Close 或 Schedule-To-Close、heartbeat details、不保证幂等）· Argo CronWorkflow（`Replace`/`Forbid`、`startingDeadlineSeconds`、`CRON_SYNC_PERIOD=10s`）· K8s CronJob（10s 检查、`TooManyMissedTimes`、只补最近一次）· Rust `cron` crate（6–7 字段、首字段为秒）/ `cronexpr` 2.0.0（需带时区）/ `croner` 4.0.3（回拨只跑一次）/ cronie（>3h 视为时钟纠正、spring-forward 立即补跑、fall-back 不跑两次）/ Quartz（不保证）· K8s leader election（15/10/2、renew < lease、主动弃权）· Chubby seqnumber（含 lock generation number）· etcd 单调 revision · microservices.io Outbox（relay 会重复投递 ⇒ 按 message id 幂等）· Kafka EoS（`read_committed` + `enable.auto.commit=false` + `transactional.id`，范围仅限 Kafka 内部）· RxJS `debounceTime`（重排 dueTime ⇒ 无上界）· Alertmanager `group_wait`/`group_interval`/`repeat_interval`（首窗固定不延长；错过首窗延到下个 group_interval；repeat 必须整数倍否则向上取整）

**§7 审计与长等待**：RFC 6962（STH / inclusion proof / consistency proof）· systemd-journald（`SystemMaxUse`/`SystemKeepFree`、默认封顶 4G、`SystemMaxFileSize`=MaxUse/8 封顶 128M、vacuum 后可能略超）· logrotate（`rotate count`，`count=0` 即删不轮）· RFC 8628（`expires_in` REQUIRED、`interval` 默认 5s 不得更快）· K8s watch `410 Gone`（清缓存 → list → 重启 watch）· gRPC keepalive（`MinTime` 5min、过快 ⇒ GOAWAY `ENHANCE_YOUR_CALM`）

**§8 开放给模型**：Anthropic memory tool（6 actions、`/memories`、`view` >16,000 字符截断、路径穿越校验由宿主实现）· context editing（`context-management-2025-06-27`、`clear_tool_uses_20250919`、trigger 默认 100,000 tokens、+39%/+29%、省 84%）· Programmatic Tool Calling（~150,000→~2,000 token −98.7%；43,588→27,297 −37%）· OpenAI `file_search`（仅 `vector_store_ids`/`max_num_results` 可回读）· Claude Code CLAUDE.md 四级 + `@` 4 hops + 200 行 + 外部 import 首次弹框拒绝即永久禁用 + **"They aren't enforced configuration. To block an action … use a PreToolUse hook"** · Windsurf `model_decision`（只放 description + Context cost 列）· Cursor `description/globs/alwaysApply` · OpenHands Skills `paths` 命中注入且不宣告 · Cline memory bank 7 文件 · Aider `--map-tokens 1000` / `map-multiplier 2` · Devin description 触发 + Playbooks→Skills(2026-10-24) · GitHub MCP 只读=不注册写工具 · Manus（KV-cache 命中率第一指标、append-only）· Cognition（并行 agent 局部状态冲突）

**§8.2 单源论文**：见 §10 末行的四个 arXiv 编号（**均未复核，不得作数值依据**）。

**本仓源码事实（`FACT/S`）**：`crates/apiarist-core/src/state/schema_base_migrations.rs`（`SCHEMA_VERSION=22`）· `state/migrations.rs`（`if current < N` 分支 + `backup_before_upgrade`）· `state/schema_migrations_v7_v10.rs` / `schema_migrations_v11_v16.rs` · `state/knowledge_sources_snapshots.rs:104-180`（`lock_snapshot` 单事务、`:140` `claims_json='{}'`、`revoke_kn_snapshot`）· `state/knowledge_cards.rs:14,32-36` · `knowledge/{sources,lock,cards,links}.rs` · `endpoint/dispatch/knowledge_card.rs:27,34` · `state/assets_lifecycle.rs:22-183` · `assets/{refs,consts,helpers,delete,text}.rs` · `industry/{consts,validate}.rs` · `capability/{consts,effect}.rs` · `orchestrator/{tick,consts,policy,verification}.rs` · `worker/parse.rs:7,48` · `schedule/{cron,tick}.rs` · `chain/{consts,segments}.rs` · `endpoint/dispatch/chain.rs:17` · `audit/chain.rs`
