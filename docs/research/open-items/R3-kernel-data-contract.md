# R3：内核数据契约调研

日期：2026-11-25 · 状态：机制已落地（schema v4）；§6 待定项已调研（§8）并裁定（[ADR 0016](../../decisions/0016-data-governance-audit-encryption-backup.md)，U20） · 关联：[PLAN](PLAN.md) · [architecture.md](../../architecture.md) §3

## 1. 问题

状态库要承载资产、审计、写意图、知识投影与编排，但当前只有 V0 的 4 张表。需要回答：表怎么分、迁移怎么做、备份恢复怎么保证、事务边界在哪。

## 2. 现状（`FACT`，2026-11-25 读码）

| 项 | 现状 | 位置 |
|---|---|---|
| 版本 | `SCHEMA_VERSION = 3` | `state.rs:12`（旧稿；[模块入口](../../../crates/apiarist-core/src/state/mod.rs)） |
| 表 | `schema_version` / `sessions` / `messages` / `model_endpoints`，共 4 张 | `state.rs:79-114`（旧稿；[模块入口](../../../crates/apiarist-core/src/state/mod.rs)） |
| 迁移 | 按 `current < N` 的 if 块，用 `pragma_table_info` 判列是否存在，再 `ALTER TABLE`；最后 `INSERT OR REPLACE` 版本号 | `state.rs:122-168`（旧稿；[模块入口](../../../crates/apiarist-core/src/state/mod.rs)） |
| 连接 | 单连接 + `Mutex`，所有写串行；WAL、`foreign_keys=ON`、`busy_timeout=5s` | `state.rs:61-75`（旧稿；[模块入口](../../../crates/apiarist-core/src/state/mod.rs)） |
| 备份 / 恢复 | **无** | — |
| 资产 / 审计 / 写意图 / 知识 / 编排表 | **未建** | — |
| 写入方 | 只有内核进程写库；CLI / 视图走 loopback WS | 架构 §2 |

> 结论：现在是「单库、单写者、手写增量迁移、无备份」。迁移逻辑可继续用，但缺三样东西：迁移记录表、迁移前备份、跨表事务的统一入口。

## 3. 目标表清单（来自需求文档，`DESIGN`）

| 域 | 表 | 关键字段 | 来源 |
|---|---|---|---|
| 行业 | `industries` / `industry_revisions` | `id`、`rev`、`status(draft/published)`、`manifest_json`、`published_at` | 需求 §8 |
| 项目 | `projects` | `id`、`industry_id`、`industry_rev`、`root_path`、`status` | 需求 §4 / §8 |
| 会话 | `sessions`（扩列） | `project_id`、`industry_rev`、`workspace` | 需求 §5 |
| 资产 | `assets` | `id`、`session_id`、`project_id`、`kind(scratch/artifact/archived/tombstone)`、`path`、`size`、`hash`、`refs` | 需求 §7 |
| 引用信号 | `asset_signals` | `asset_id`、`signal`、`weight`、`at` | 需求 §7.6 |
| 写意图 | `write_intents` | `path`、`session_id`、`lease_until`、`baseline_hash`、`state` | 需求 §7 / [security.md](../../security.md) §4 |
| 审计 | `audit_events` | `id`、`at`、`session_id`、`action`、`path`、`approval`、`hash_before/after` | 需求 §11.3 |
| 知识 | `knowledge_sources` / `knowledge_snapshots` | `project_id`、`source_path`、`snapshot_hash`、`locked` | 需求 §9 |
| 编排 | `scopes` / `tasks` / `task_events` | `project_id`、`state`、`parent_id`、`attempt` | 需求 §10 |
| 需求链路 | `requirement_links` | `req_id`、`task_id`、`receipt_id` | 需求 OPEN-09（R11） |
| 设置 | `settings` | `key`、`value_json`、`updated_at` | 需求 §12 |

**边界**：本表是设计输入，不是已建表；字段名在实现 ADR 中定稿。

## 4. 方案对比

| 方案 | 做法 | 优点 | 缺点 | 结论 |
|---|---|---|---|---|
| A 单库多表 | 继续一个 `apiarist.db`，增量加表 | 事务简单；单写者已成立；跨域查询直接 | 库变大；审计与业务同库，误删风险 | **推荐** |
| B 每项目一库 | 项目级物理隔离 | 隔离强 | 与「内核唯一权威 / 跨项目视图」冲突；迁移与备份按 N 份 | 不采用 |
| C 审计独立库 | 审计单独 append-only 库 | 审计更难被业务误删 | 跨库事务不可用；需两阶段或接受最终一致 | 暂不采用，保留为后续 |

### 4.1 迁移

- 保留现有「按版本 if 块 + 列探测」的幂等做法，但补：
  1. `schema_migrations(version, applied_at, checksum)` 记录表；
  2. **每次升级前自动备份**：`VACUUM INTO 'apiarist-backup-v<old>-<ts>.db'`（SQLite 3.27+），失败则中止升级；
  3. 迁移在单事务内执行；SQLite 的 `ALTER TABLE` 可回滚，但需确认 `PRAGMA foreign_keys` 在事务内的行为；
  4. 只前进不后退；回退靠备份文件。
- 判据：用一份 V0 库升级到最新版，记录耗时、备份大小、行数一致性。

### 4.2 事务边界

- 领域变更、`audit_events`、`outbox`（待执行动作）必须在**同一事务**提交；提交成功后才启动执行器。
- 现实现是「先写消息再执行工具」，没有 outbox；引入编排后需要显式的 outbox 表或事件表。
- 建议事件表与业务表同库（方案 A），视图重连走「快照 + 游标」。

### 4.3 备份与恢复

- 在线备份用 SQLite Backup API（`rusqlite::backup`）或 `VACUUM INTO`；WAL 模式下不能直接 copy `.db`。
- 恢复演练：停内核 → 用备份替换 → 打开并校验 `schema_version` 与行数 → 跑只读查询。
- 冷归档（资产文件）与状态库备份分开：库备份不包含工作区文件，资产清单以路径 + hash 关联。

## 5. 建议

1. 采用 **A 单库多表**，先加 `assets` / `write_intents` / `audit_events` 三张表（资产治理的最小闭环），再按需求补知识 / 编排。
2. 迁移前备份 + `schema_migrations` 记录表先落地，成本低、收益直接。
3. 审计表只追加：用触发器拒绝 `UPDATE` / `DELETE`，或应用层禁止；两者都做。
4. 数据契约定稿前不建表；本记录只提供 DDL 草案与顺序。

## 6. 待定

- 审计保留期与库体积上限（与 R4 配额一起定）——见 §8.1。
- 是否需要对 `api_key_ref` 之外的字段做静态加密（当前凭证走 keyring，库内只存引用）——见 §8.2。
- 事件表是否需要单独的 WAL 调优（编排事件量级未知）——见 §8.3。

## 7. 实现记录（2026-11-25）

- `SCHEMA_VERSION = 4`。新增迁移台账 `schema_migrations(version, applied_at, checksum)`，checksum 为迁移 SQL 的 sha256。
- 升级前自动备份：`VACUUM INTO` 生成 `apiarist-backup-v<旧版本>-<时间戳>.db` 到状态库同目录；备份失败中止升级。新库（无数据）不备份。
- v2–v4 迁移统一包在单事务内；列探测保留（兼容部分迁移的旧库）。
- 建表（字段按 R5 / R6 草案）：`permission_grants`（唯一键 = 会话 + 类别 + 范围 + server + tool）、`write_intents`、`trash_items`、`audit_events`（触发器拒绝 UPDATE / DELETE）。
- 测试：新库表齐全与台账 3 条；v3 旧库升级生成备份且旧行保留；审计表拒绝改写。
- **未做**：`assets` / 知识 / 编排表（待各自 ADR 定稿），业务写入方与 outbox。批次建议见 §8.5。

### 7.1 v5 与审计写入（2026-11-25）

按 [ADR 0016](../../decisions/0016-data-governance-audit-encryption-backup.md) 落地：

- `SCHEMA_VERSION = 5`，新增 `settings` / `specs` / `spec_revisions` / `spec_requirements` / `requirement_links`（枚举 `CHECK`、级联、索引）；迁移仍在单事务内并写台账 checksum。
- `Store::settings_get/settings_set`；`append_audit_event` 只追加。
- 新增 `audit` 模块：`write` / `overwrite_snapshot` / `exec` / `env_read` / `mcp_call` / `denied` 六类事件；尽力而为写入，失败只打日志；命令、环境变量值、MCP 参数均脱敏。
- 权限：数据目录 `0700`，库 / WAL / SHM / 备份 `0600`；备份迁移成功后按旧版本保留最近 2 份。
- 测试：`cargo test -p apiarist-core --lib` 27 项通过（含 v5 升级备份、枚举级联、审计不可改写、权限位、备份清理）。
- 真实 v4 库升级演练：启动后 `schema_version=5`、5 张表齐全；目录 `0700`、库与备份 `0600`；同版本旧备份按时间保留最近 2 份（畸形命名不删）；`write_file` 产生 `write`（approval `auto`、前后 hash），覆盖再写产生 `overwrite_snapshot`。

## 8. 待办项调研（2026-11-25）

### 8.1 审计保留期与库体积上限

`FACT`：

- 需求约束冲突需要先看清：`FR-GOV-13` 要求审计**只追加、不可编辑/删除**；`FR-GOV-11/12` 覆盖写入、授权、拒绝、归档、删除、发布、导入，字段为时间、会话、动作、路径、批准方式、前后 hash；`FR-GOV-14` 禁止记录密钥、令牌、完整环境变量。
- 当前 **`audit_events` 没有任何写入方**：工具执行、授权、覆盖写均未落审计。真实量级目前为 0，须先接写入再谈保留。
- 实测存储成本（临时库，DDL 与索引同构，`journal_mode=WAL`，50 万行）：
  - 10 万行 37.2 MB ≈ **390 B/行**；50 万行 185.5 MB ≈ **486 B/行**。
  - 50 万行时：最近 50 条 0.3 ms、近 7 天计数 16 ms、单会话 200 条 0.9 ms。
- 推算（按 410 B/行）：500 / 5k / 50k 事件每天 ≈ **73 MB / 0.75 GB / 7.4 GB** 每年。桌面单用户按 5k/天 估，两年约 1.5 GB。

| 方案 | 做法 | 优点 | 缺点 |
|---|---|---|---|
| A 永不删除 + 容量告警 + 导出（**推荐**） | 审计不设保留期；256 MB 提醒导出、1 GB 强提醒；导出 JSONL.gz（含头尾 hash、条数、可回读校验） | 不违反 `FR-GOV-13`；实现最小 | 库会单调增长，需用户处理导出 |
| B 导出后截断 | 归档导出成功后按水位删除库内旧行 | 库体积可控 | **修改 `FR-GOV-13` 语义**；删除即破坏「只追加」信任 |
| C 审计独立库 | 审计单库 append-only（§4 方案 C） | 与业务隔离 | 跨库事务不可用，V0 单写者下收益低 |

**建议**：选 A。「保留期」只适用于回收区 / 资产，不适用于审计；把「审计体积」当作观测项而不是截断开关。阈值与导出开关存入 `settings`（§8.5 v5）。

**判据**：100 万行内仪表盘「最近事件 / 按会话 / 按动作」查询 <50 ms；导出文件可回读、条数与 hash 链一致；审计写入前对 `get_env` 值、`Authorization`、完整命令做脱敏。

### 8.2 静态加密范围

`FACT`：

- 凭证：`models.rs` 把 `api_key` 写入系统 keyring，状态库只存 `api_key_ref`（= 端点 id），keyring 不可用时**直接报错、无明文回退**（[models.rs:165-180](/crates/apiarist-core/src/models.rs#L165-L180)）。
- 应用自建数据目录实测为 `775`、`apiarist.db` 为 `644`（`umask 022`）；备份文件同样继承默认权限。多用户机器上同组/其他用户可读。
- 库内仍存用户正文、工具参数（可能含代码片段、路径）、`base_url`；审计要求禁敏感内容。

| 方案 | 做法 | 优点 | 缺点 |
|---|---|---|---|
| SQLCipher | 整库加密，密钥存 keyring | 文件被拷走也安全 | 依赖与交叉编译成本；备份/迁移须同密钥；密钥与数据同机时防不住本机提权 |
| 字段级加密 | 仅敏感列（如 `detail_json`）加密 | 可精细 | 破坏 SQL 查询与索引；字段边界难界定 |
| 权限 + OS 全盘加密（**推荐**） | 目录 `0700`、库/备份/WAL `0600`；密钥继续 keyring；依赖 LUKS | 零依赖、零迁移 | 防不了同用户进程与已解锁磁盘 |

**建议**：不引入应用层加密。落地动作：数据目录 `0700`、库与备份 `0600`（创建后 `set_permissions`）；日志/审计脱敏；备份导出包后续可选 `age` 口令加密。理由：本地单用户 + 密钥同机时，应用层加密主要防「误拷文件」，权限与磁盘加密已覆盖主要威胁。

**判据**：新建库、WAL、备份权限断言为 `0600`，目录 `0700`；审计/日志扫描无 `sk-`、Bearer token、环境变量值。

### 8.3 WAL 与事件表调优

`FACT`：单连接 + `Mutex` 串行写；WAL、`busy_timeout=5s`、`synchronous` 为默认 `FULL`；尚无 `chain_events` / `tasks` 等高频事件表；审计实测 ~410 B/行。

分析：

- 当前写路径（消息落库、会话更新）每事务毫秒级，远未触及 SQLite 瓶颈；默认 `wal_autocheckpoint=1000` 页（约 4 MB）足够。
- 预调 `synchronous=NORMAL` 可降 fsync 开销，但断电会丢最后若干事务；审计是「事后追责」材料，建议保持 `FULL`。
- 编排落地后事件量级才会变化，届时需要的是**埋点**而非拍脑袋参数：写事务 p95/p99、WAL 峰值、checkpoint 次数与耗时、库增长速率。

**建议**：保持默认；在 v5 建 `settings` 后加只读诊断项；等编排事件表落地并有 2 周数据后再评估。

### 8.4 备份生命周期与恢复演练（实现遗留）

`FACT`：`backup_before_upgrade` 每次升级生成 `apiarist-backup-v<旧>-<时间戳>.db`，**从不清理**（`state.rs:630-643`（旧稿；[模块入口](../../../crates/apiarist-core/src/state/mod.rs)））；备份为 `644`；单测覆盖「备份保留旧结构、旧行保留」，但没有真实恢复脚本；库备份不含工作区文件（资产以路径 + hash 关联）。

**建议**：

1. 升级成功打开库后，保留**同旧版本最近 2 份**，更早的按文件名解析删除（可配置，默认 2）。
2. 备份创建后 `chmod 0600`；目录 `0700`。
3. 后置 `apiarist db backup` / `apiarist db restore`（停内核 → 替换 → 校验 `schema_version`、`schema_migrations`、行数），恢复流程写成脚本 + 演练记录。
4. 冷数据恢复不在库备份内：资产恢复需按清单从回收区 / 冷归档取，文档中明确「库备份 ≠ 全量恢复」。

### 8.5 未建表与 v5 批次

| 域 | 表 | 依赖 | 建议批次 |
|---|---|---|---|
| 设置 | `settings(key, value_json, updated_at)` | 无 | **v5** |
| 需求链路 | `specs` / `spec_revisions` / `spec_requirements` / `requirement_links` | ADR 0014 D5 + [R11](R11-requirement-chain-schema.md) §4 DDL 草案 | **v5** |
| 资产 | `assets` / `asset_signals` | ADR 0013 机制已裁；字段与数值（U17）待定 | v6（先定字段） |
| 知识 | `knowledge_sources` / `knowledge_snapshots` | 需求 §9，无 ADR | 待 ADR |
| 编排 | `scopes` / `tasks` / `task_events` / `chain_events` / outbox | 编排 ADR（含 R11 §8 待定项） | 待 ADR |

- **优先于建表**：把 `audit_events` 的写入方接上（write_file / 覆盖 / run_script / 授权 / 拒绝 / 删除 / 回收区恢复），否则审计表、体积观测、仪表盘都无数据。
- v5 迁移同时补 `settings` 的默认值（审计体积阈值、备份保留份数、授权记忆开关），避免阈值散落在代码常量里。
- `requirement_links.kind` 用 `CHECK` 枚举；`segment` 同样约束（R11 建议 2）。

### 8.6 需裁定

1. 审计策略：**A 永不删除 + 容量告警 + 导出**（推荐）vs B 导出后截断 vs C 独立审计库。
2. 静态加密：**权限 + OS 磁盘加密**（推荐）vs SQLCipher vs 字段级。
3. 备份保留：升级后保留同版本**最近 2 份**（推荐）。
4. v5 批次：**`settings` + Spec 链路**，并先接审计写入；确认后再写 DDL 与迁移。

### 8.7 裁定结果（2026-11-25）

用户采纳 §8.6 全部四项，固化于 [ADR 0016](../../decisions/0016-data-governance-audit-encryption-backup.md)（U20）：D1 审计不删 + 256 MB / 1 GB 告警导出；D2 权限 0700/0600 + keyring + OS 磁盘加密，不做应用层加密；D3 备份保留 2 份；D4 v5 = `settings` + Spec 链路；D5 审计写入契约与脱敏规则。实现见后续 PR 记录。
