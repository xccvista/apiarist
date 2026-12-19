# 05 数据模型与存储

2026-12-17 · K02 补充。当前版本 v33，新增 kn_origin_checks，升级时在迁移事务内核验旧卡，沿用 v29 出处表与裁决表。见 [K02 升级与回退](../../research/knowledge-k02-acceptance.md)。下文旧版本号保留为历史说明。

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：实际迁移与 ADR 0016。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `FACT`（表结构、迁移、备份、事务边界、审计写入均取自 2026-11-26 源码）；`DESIGN` / `TARGET` / `OPEN` 单独标注 |
| 代码锚点 | [state/mod.rs](../../../crates/apiarist-core/src/state/mod.rs) · [paths.rs](/crates/apiarist-core/src/paths.rs) · [audit/mod.rs](../../../crates/apiarist-core/src/audit/mod.rs) · [models.rs](/crates/apiarist-core/src/models.rs) · [endpoint/mod.rs](../../../crates/apiarist-core/src/endpoint/mod.rs) · `tools/fs.rs`（旧稿；[模块入口](../../../crates/apiarist-core/src/tools/fs/mod.rs)） |
| 本文范围 | 状态库 schema v15、逐表字段与约束、迁移与备份、事务边界、审计只追加、回收区与资产账本、知识投影、行业包、收件箱、能力账本、授权记忆 / 客户端事件游标、待审批项 / 会话参数 / 草稿 / MCP pin（v15）、保留与恢复 |
| 不在本文 | 协议字段（03）、轮次与工具循环（04）、授权判定（06）、工具语义（07）、CLI 运维（09） |

---

## 1. 存储职责与权威边界

apiarist 的持久化只有两个位置：**SQLite 状态库**与**数据目录下的普通文件**。两者权威范围不同，不能互相推断。

| 数据 | 权威位置 | 说明 |
|---|---|---|
| 会话、消息、工具元数据 | 状态库 | 唯一权威；视图只缓存，不反向写库 |
| 模型端点清单 | 状态库 | 密钥不在库内，见 §5.4 |
| 审计事件 | 状态库 | 只追加；写入尽力而为 |
| 会话授权记忆 | 状态库（`permission_grants`）+ 进程镜像（`Broker`） | v14 起接入读写；跨重启续用默认关闭，显式 opt-in 才恢复，见 §5.7 |
| 会话工作目录内容 | 文件系统 | 库内只存路径字符串 `sessions.working_dir` |
| 覆盖前旧内容快照 | 文件系统（`data_dir/trash`） | 库内 `trash_items` 表未使用，见 §9 |
| 握手端口与 token | `data_dir/endpoint.json` | 进程级运行信息，停机删除 |

**关键结论（`FACT`，2026-11-30 更新）**：授权记忆已落库（v14），但默认不跨内核重启续用；视图游标已持久化到 `data_dir/view-state.json`，内核侧 `client_cursors` 同步推进，重连后按 `events/since` 增量刷新（P2-6）。v15 起四类此前只在内存的事实状态也落库：`permission_requests`（待审批项，重启后遗留 pending 标 timeout）、`session_overrides`（会话参数，内存 HashMap 已移除）、`session_drafts`（未发送草稿）、`mcp_pins`（工具定义指纹）。回收区索引与写意图已落库。剩余 `TARGET` 是分类 TTL 数值与 MCP 数据契约 ADR。

---

## 2. 文件布局

### 2.1 数据根目录解析

[paths.rs](/crates/apiarist-core/src/paths.rs#L6-L17) `data_dir()` 按以下优先级返回（先命中者生效）：

| 顺序 | 条件 | 结果 |
|---|---|---|
| 1 | 环境变量 `APIARIST_DATA_DIR` 非空 | 直接使用（测试 / 便携部署） |
| 2 | 环境变量 `LOCALAPPDATA` 非空 | `%LOCALAPPDATA%/apiarist`（Windows 主路径） |
| 3 | 环境变量 `HOME` 非空 | `~/.apiarist`（Linux / macOS 主路径） |
| 4 | 都未设置 | 相对路径 `.apiarist` |

### 2.2 目录树与权限

```
<data_dir>/
├── apiarist.db                    # 状态库主文件           0600
├── apiarist.db-wal                # WAL 日志                0600
├── apiarist.db-shm                # 共享内存索引            0600
├── apiarist-backup-v<旧版本>-<UTC 时间戳>[-n].db   # 迁移前快照   0600
├── endpoint.json              # {port, token, pid}      显式 0600
├── kernel.pid                 # {pid, owner, view_pid, started_at}  显式 0600
├── view-state.json            # 视图窗口/tab 状态（视图写）
├── logs/                      # 内核日志目录            0700
├── workspaces/<session_id>/   # 自动分配的会话工作目录  默认 umask
└── trash/<session_id>/        # 覆盖写快照              默认 umask
```

| 路径 | 生产者 | 权限事实 |
|---|---|---|
| `apiarist.db` / `-wal` / `-shm` | `Store::open` → `restrict_db_perms` | 显式 `0600`（`state.rs L836-L843`（旧稿；[模块入口](../../../crates/apiarist-core/src/state/mod.rs)）） |
| `data_dir` 本身 | `paths::ensure_data_dir` / `Store::open` | `0700`（[paths.rs](/crates/apiarist-core/src/paths.rs#L42-L47)） |
| `logs/` | `ensure_data_dir` | `0700` |
| 迁移备份 | `backup_before_upgrade` | `0600` |
| `endpoint.json` | `write_endpoint_info` | 写后显式 `0600`（`paths::restrict_file`），不再依赖父目录或 umask |
| `kernel.pid` | `runtime::write` | 写后显式 `0600`；停机或回收时按 pid 匹配删除 |
| `workspaces/<id>` | `assign_working_dir` | **未显式 chmod**，按 umask（见 §10） |
| `trash/<id>` | `archive_before_overwrite` | **未显式 chmod**，按 umask |

> `APIARIST_DATA_DIR` 被指向一个已有目录时，`Store::open` 仍会尝试把该目录收紧到 `0700`（`restrict_dir_perms(parent)`）。这是有意为之，但也意味着不要把它指向共享目录。

---

## 3. 连接、PRAGMA 与并发

`Store` 的形态是**单连接 + 互斥锁**：

```rust
pub struct Store {
    conn: Mutex<Connection>,
    path: PathBuf,
}
```

| 项 | 取值 | 位置 |
|---|---|---|
| 连接数 | 1（进程内） | `Store { conn: Mutex<Connection> }` |
| 日志模式 | `WAL` | `pragma_update(journal_mode)` |
| 外键 | `ON` | `pragma_update(foreign_keys)` |
| 忙等 | 5000 ms | `busy_timeout` |
| 打开失败 | 返回错误 → 内核启动失败 | `Store::open` |

**并发语义（`FACT`）**：

1. 所有读写都先取 `Mutex`，因此同一进程内的数据库操作**完全串行**；没有连接池，也没有只读副本。
2. 任一长查询（如全量 `list_messages`）会阻塞其它请求的数据库访问，包括正在进行的轮次写消息。
3. `busy_timeout` 主要对外部进程（`sqlite3` CLI、备份脚本）并发打开同一库时生效；进程内单连接不会与自己竞争。
4. `foreign_keys = ON` 只在**每个连接**生效；外部工具打开库时默认关闭外键，`ON DELETE CASCADE` 不会自动执行。

> `DESIGN` 取舍：单连接换来了实现简单与事务边界清晰，代价是数据库成为全局串行点。当前会话规模下可接受；若后续引入批量审计查询或资产索引扫描，应改为读写分离的连接池，并先把 `add_message_full` 的两条语句合并进事务（见 §7）。

---

## 4. 逻辑数据模型

### 4.1 运行时核心表

```mermaid
erDiagram
    sessions ||--o{ messages : "session_id (FK, ON DELETE CASCADE)"
    model_endpoints ||--o{ sessions : "provider_ref (逻辑引用, 无 FK)"

    sessions {
        TEXT id PK
        TEXT name
        TEXT provider_ref
        TEXT model
        TEXT created_at
        TEXT updated_at
        TEXT ended_at
        TEXT status
        TEXT working_dir
    }
    messages {
        INTEGER id PK
        TEXT session_id FK
        TEXT role
        TEXT content
        TEXT reasoning
        TEXT usage_json
        TEXT tool_json
        TEXT created_at
    }
    model_endpoints {
        TEXT id PK
        TEXT name
        TEXT base_url
        TEXT api_kind
        TEXT api_key_ref
        TEXT models_json
        INTEGER is_default
        TEXT created_at
    }
```

读图要点：

- 只有 `messages.session_id → sessions.id` 是真正的数据库外键，且带 `ON DELETE CASCADE`；`sessions.provider_ref → model_endpoints.id` 只是应用层引用，删端点不会级联、也不会阻止删除。
- `MessageRow.message_count` / `last_snippet` 不是列，而是查询时用子查询算出来的派生字段（`state.rs L388-L416`（旧稿；[模块入口](../../../crates/apiarist-core/src/state/mod.rs)））。
- 消息按 `id ASC` 读取，`id` 是跨会话全局自增，不能用「会话内第几条」推断。

### 4.2 治理与预留表

```mermaid
erDiagram
    specs ||--o{ spec_revisions : "spec_id (FK, CASCADE)"
    spec_revisions ||--o{ spec_requirements : "spec_rev_id (FK, CASCADE)"
    spec_requirements ||--o{ requirement_links : "req_id (FK, CASCADE)"

    permission_grants {
        TEXT id PK
        TEXT session_id
        TEXT kind
        TEXT scope
        TEXT server
        TEXT tool
    }
    write_intents {
        TEXT id PK
        TEXT session_id
        TEXT path
        TEXT state
    }
    trash_items {
        TEXT id PK
        TEXT session_id
        TEXT original_path
        TEXT stored_path
    }
    audit_events {
        TEXT id PK
        INTEGER at
        TEXT action
        TEXT approval
    }
```

读图要点：

- 上图只画到 v5 的治理与 Spec 家族；v6–v13 的 `projects` / 编排账本 / 资产账本 / 知识投影 / 行业包 / 收件箱 / 能力账本分别在 §5.11–§5.15 与 15 中说明，未并入本图。
- 图中左侧四张表（`permission_grants` / `write_intents` / `trash_items` / `audit_events`）与右侧 Spec 家族**没有任何外键连接**，它们按 `session_id` / `path` 松散关联。
- 有生产写入路径的治理表：`audit_events`、`trash_items`（资产删除 / 恢复）、`write_intents`（共享路径写仲裁）、`assets` / `asset_refs` / `asset_events`、`kn_*`、`industry_packs` / `pack_revisions` / `pack_drafts`、`inbox_items`、`capabilities`、`schedules`、`settings`、`spec_revisions` / `spec_requirements` / `requirement_links`（链路投影）、`permission_grants`（v14 起）、`client_events` / `client_cursors`（v14）、`permission_requests` / `session_overrides` / `session_drafts` / `mcp_pins`（v15）。
- 版本历史里的早期「预留表」表述已随 v14 / v15 落地失效：上述表均已有真实生产读写路径（见 §5.7 与 §6.1）。

---

## 5. 表结构

字段表约定：`类型` 为 SQLite 声明类型；`约束` 只写数据库层约束，应用层校验在「备注」补；`索引` 只列显式创建的索引（主键自带隐式索引）。

### 5.1 `schema_version` / `schema_migrations`

| 表 | 字段 | 类型 | 约束 | 说明 |
|---|---|---|---|---|
| `schema_version` | `version` | INTEGER | PRIMARY KEY | 取 `MAX(version)` 作为当前版本 |
| | `applied_at` | TEXT | NOT NULL | RFC3339 UTC |
| `schema_migrations` | `version` | INTEGER | PRIMARY KEY | 只登记 v2–v13（v1 是基础表） |
| | `applied_at` | TEXT | NOT NULL | 首次落账时间 |
| | `checksum` | TEXT | NOT NULL | 对应迁移 SQL 的 SHA-256 十六进制 |

- 写入方：`init_schema` → `INSERT OR REPLACE INTO schema_version`；`record_migrations` → `INSERT OR IGNORE INTO schema_migrations`。
- **`checksum` 只记录、不校验**（`FACT`）：启动路径没有任何读取 `schema_migrations` 做比对的代码。它当前的价值是离线取证，不能当作「迁移脚本未被改动」的自动保证。

### 5.2 `sessions`

| 字段 | 类型 | 约束 / 默认 | 说明 |
|---|---|---|---|
| `id` | TEXT | PRIMARY KEY | UUID v4 字符串（36 字符） |
| `name` | TEXT | NOT NULL | 新建时固定 `"新会话"`，可重命名 |
| `provider_ref` | TEXT | 可空 | 端点 id；可空表示尚未选模型 |
| `model` | TEXT | 可空 | 模型名；与 `provider_ref` 成对更新 |
| `created_at` | TEXT | NOT NULL | RFC3339 UTC |
| `updated_at` | TEXT | NOT NULL | 每次写消息 / 改名 / 改模型 / 改目录时刷新 |
| `ended_at` | TEXT | 可空 | 结束会话时写入 |
| `status` | TEXT | NOT NULL DEFAULT `'active'` | 当前取值 `active` / `ended`；**无 CHECK**，靠代码保证 |
| `working_dir` | TEXT | 可空（v3 新增） | 绝对路径；空 = 遗留会话，首次 prompt 懒分配 |

- 索引：仅主键。列表查询按 `updated_at DESC, id DESC` 排序，无复合索引；当前会话数量级下全表扫描可接受。
- 写入方：`create_session`、`rename_session`、`set_session_model`、`set_session_working_dir`、`close_session`、`delete_session`；`add_message_full` / `clear_messages` / `replace_with_summary` 会顺带刷新 `updated_at`。
- 读取方：`get_session`、`list_sessions`。
- 删除语义：`delete_session` 显式先删 `messages` 再删 `sessions`，整体在一个事务内；即使外键级联生效也不依赖级联。

### 5.3 `messages`

| 字段 | 类型 | 约束 / 默认 | 说明 |
|---|---|---|---|
| `id` | INTEGER | PRIMARY KEY AUTOINCREMENT | 跨会话全局单调递增 |
| `session_id` | TEXT | NOT NULL, REFERENCES `sessions(id)` ON DELETE CASCADE | 会话归属 |
| `role` | TEXT | NOT NULL | `system` / `user` / `assistant` / `tool`；**无 CHECK** |
| `content` | TEXT | NOT NULL | 正文；工具行存工具输出文本 |
| `usage_json` | TEXT | 可空 | 上游 `usage` 对象原样 JSON |
| `created_at` | TEXT | NOT NULL | RFC3339 UTC |
| `reasoning` | TEXT | 可空（v2 新增） | 模型思考过程，与正文分存 |
| `tool_json` | TEXT | 可空（v3 新增） | 见下 |

- 索引：`idx_messages_session(session_id, id)`，覆盖「按会话顺序取消息」。
- `tool_json` 两种形态（`FACT`，见 `MessageRow` 文档注释）：
  - `assistant` 行：`{"toolCalls":[{"id","name","arguments"}]}`
  - `tool` 行：`{"toolCallId","name","arguments","ok"}`
- 写入方：`add_message_full`（`add_message` / `add_message_with_reasoning` 是它的薄包装）。
- 读取方：`list_messages`（`limit` 为空时上限为 `i64::MAX`，即全量）、`context` 构建上下文。
- 清理语义：`clear_messages` 物理删除该会话全部消息；`replace_with_summary` 在事务内删除全部消息并写入一条 `user` 角色摘要。

### 5.4 `model_endpoints`

| 字段 | 类型 | 约束 / 默认 | 说明 |
|---|---|---|---|
| `id` | TEXT | PRIMARY KEY | 端点 id（配置名） |
| `name` | TEXT | NOT NULL | 展示名 |
| `base_url` | TEXT | NOT NULL | 写入前去掉末尾 `/` |
| `api_kind` | TEXT | NOT NULL DEFAULT `'openai_compatible'` | 当前只写这一种 |
| `api_key_ref` | TEXT | 可空 | **引用**，不是密钥；值为端点 id |
| `models_json` | TEXT | 可空 | JSON 字符串数组 |
| `is_default` | INTEGER | NOT NULL DEFAULT 0 | 0/1；**无唯一约束** |
| `created_at` | TEXT | NOT NULL | RFC3339 UTC |

- 索引：仅主键；`list_endpoints` 按 `is_default DESC, created_at ASC` 排序。
- 默认端点唯一性由应用层事务保证：`upsert_endpoint(make_default=true)` 先 `UPDATE ... SET is_default = 0`，再写目标行；`set_default_endpoint` 同样先清零再置一。
- 密钥存储（`FACT`，[models.rs](/crates/apiarist-core/src/models.rs#L165-L181)）：密钥写入系统凭据库，`service = "apiarist"`、`account = 端点 id`；库内只存 `api_key_ref = id`。读取时按引用回查。
- **删除端点不会删除凭据库条目**（`ModelManager::delete` 只删库行）→ 孤儿密钥，见 §10。

### 5.5 `settings`

| 字段 | 类型 | 约束 | 说明 |
|---|---|---|---|
| `key` | TEXT | PRIMARY KEY | 点分键名 |
| `value_json` | TEXT | NOT NULL | 任意 JSON |
| `updated_at` | TEXT | NOT NULL | RFC3339 UTC |

- 写入方：`settings_set`（`INSERT ... ON CONFLICT(key) DO UPDATE`）。
- 读取方：`settings_get`；**不预填默认值**，调用方自行兜底。
- **生产代码当前没有读取任何 key**（`FACT`）：`audit.warn_bytes`、`backup.keep` 只出现在测试里。备份保留数仍硬编码为 2（§6.4）。

### 5.6 `audit_events`

| 字段 | 类型 | 约束 | 说明 |
|---|---|---|---|
| `id` | TEXT | PRIMARY KEY | UUID v4 |
| `at` | INTEGER | NOT NULL | Unix 毫秒 |
| `session_id` | TEXT | 可空 | 归属会话；系统级事件可空 |
| `action` | TEXT | NOT NULL | 动作名，见 §8.4；**无 CHECK** |
| `path` | TEXT | 可空 | 涉及的文件路径（仅文件类动作） |
| `approval` | TEXT | 可空 | `auto` / `allow_once` / `allow_session` / `denied`；空 = 未经授权门控 |
| `hash_before` | TEXT | 可空 | 写前内容 SHA-256 |
| `hash_after` | TEXT | 可空 | 写后内容 SHA-256 |
| `detail_json` | TEXT | 可空 | 动作专属字段（已脱敏） |

- 索引：`idx_audit_events_at(at)`、`idx_audit_events_session(session_id, at)`。
- 只追加（`FACT`，v4 迁移）：`audit_events_no_update` / `audit_events_no_delete` 两个 `BEFORE` 触发器 `RAISE(ABORT)`，任何 `UPDATE` / `DELETE` 都会失败。
- 写入方：`Store::append_audit_event` ← `audit::insert` ← `audit::record`。`record` 是**尽力而为**：失败只 `eprintln!`，不阻断工具执行。
- 读取方：当前只有测试；内核没有审计查询方法，视图也没有审计页 → `TARGET`（见 09 / 13）。

### 5.7 `permission_grants`（预留，无生产读写）

| 字段 | 类型 | 约束 / 默认 | 设计语义 |
|---|---|---|---|
| `id` | TEXT | PRIMARY KEY | 授权记录 id |
| `session_id` | TEXT | NOT NULL | 归属会话 |
| `kind` | TEXT | NOT NULL | `fs` / `exec` / `env` / `mcp` |
| `scope` | TEXT | 可空 | fs 的规范化路径前缀 |
| `server` | TEXT | 可空 | mcp server |
| `tool` | TEXT | 可空 | mcp 工具 |
| `created_at` | INTEGER | NOT NULL | Unix 毫秒 |
| `expires_at` | INTEGER | 可空 | 空 = 随会话 |
| `revoked_at` | INTEGER | 可空 | 撤销时间 |
| `source` | TEXT | 可空 | 对应 `permission/request` 的 `requestId` |
| `origin` | TEXT | NOT NULL | `session` / `restore` / `optin` |

- 唯一索引：`(session_id, kind, IFNULL(scope,''), IFNULL(server,''), IFNULL(tool,''))`；另有 `session_id` 索引。
- **v14 起已有生产读写**（`FACT`）：`allow_session` 写入 / 刷新行，`permission/list` 查询，`permission/revoke` 软撤销，会话删除级联清理；`Broker` 内存镜像与库保持一致。
- 跨内核重启默认不续用：`auth.persistGrants=false` 时启动不加载旧行；显式 opt-in 才恢复（`origin=optin`）。`expires_at` 过期回收**尚未实现**，`revoked_at` 已落地。恢复不静默扩大权限面：opt-in 是显式开关，分类 TTL 数值仍 `OPEN`。

### 5.7b v15 内存事实状态落库（`FACT`）

用户裁定「状态应在统一 SQLite 库，不应散落内存」后新增四表：

| 表 | 关键字段 | 语义 |
|---|---|---|
| `permission_requests` | `id`、`session_id`、`kind`、`summary` / `detail` / `scope`、`grant_json`、`state`（pending/resolved/cancelled/timeout）、`decision`、`created_at` / `resolved_at` | 待审批项事实 + AllowSession 的 grant 草稿。oneshot sender 只在内存，内核重启时遗留 pending 统一标 `timeout`；视图经 `permission/requests` 只恢复仍可操作项，不留僵尸卡片。批准事件仍 `replayable=0`。 |
| `session_overrides` | `session_id` PRIMARY KEY、`temperature`、`reasoning_effort`、`updated_at` | 会话级模型参数。SQLite 为唯一权威，`App.overrides` 内存 HashMap 已移除（原 V1 计划落地）。 |
| `session_drafts` | `session_id` PRIMARY KEY、`text`、`updated_at` | 未发送文本。视图经 `draft/list` / `draft/set` 读写；空文本删除该行；会话删除级联清理。 |
| `mcp_pins` | `server` PRIMARY KEY、`pin`、`updated_at` | 外部 server 工具定义指纹。跨内核重启保留才能发现停机期间的定义漂移并 `revoke_mcp`；推翻 ADR 0010 M5 早期「pin 只放内存、不新增表」表述。 |

会话删除级联清理 `permission_requests` / `session_overrides` / `session_drafts`（`delete_session` 在同一事务内执行）。MCP pin 按 server 独立增删。轮次取消句柄、流式缓冲、探测缓存、UI 本地态属瞬时状态，按设计不入表。

### 5.8 `write_intents`（共享路径单写者仲裁，`FACT`）

| 字段 | 类型 | 约束 / 默认 | 设计语义 |
|---|---|---|---|
| `id` | TEXT | PRIMARY KEY | 意图 id |
| `session_id` | TEXT | NOT NULL | 归属会话 |
| `path` | TEXT | NOT NULL | 规范化绝对路径 |
| `state` | TEXT | NOT NULL | `pending` / `committed` / `aborted` / `queued`（冲突排队） |
| `baseline_hash` | TEXT | 可空 | 写入前内容 hash（乐观写集） |
| `lease_until` | INTEGER | 可空 | 长任务 lease；空 = 非 lease |
| `created_at` / `updated_at` | INTEGER | NOT NULL | Unix 毫秒 |

- 索引：`path`、`session_id`。
- **生产落点（`FACT`）**：`write_file` 写工作目录外的共享路径前调用 `claim_write_intent`；同会话续期；其他会话持有则登记 `queued` 排队并**拒绝本次写入**，写 `denied` 审计（`write_intent.conflict`，含队列位置）；释放后队头重试即提升为 `pending`。写成功 `commit`、失败 `abort`。无 lease 的短写按 30s 空闲回收，带 lease 的按 `lease_until` 回收，`queued` 按 120s 空闲回收。长任务可经 `write-intent/upgrade` 显式升级 lease（夹紧到 5s–10min）。
- `OPEN`：lease 默认时长、批量阈值、`baseline_hash` 的提交比对口径。

### 5.9 `trash_items`（资产删除已写入；`asset_id` 为 v9 新列）

| 字段 | 类型 | 约束 / 默认 | 设计语义 |
|---|---|---|---|
| `id` | TEXT | PRIMARY KEY | 回收项 id |
| `session_id` | TEXT | NOT NULL | 归属会话 |
| `project_id` | TEXT | 可空 | 项目（目标域预留） |
| `original_path` | TEXT | NOT NULL | 原路径 |
| `stored_path` | TEXT | NOT NULL | 回收区实际路径 |
| `kind` | TEXT | NOT NULL | `delete` / `overwrite` / `move` |
| `size` | INTEGER | 可空 | 字节数 |
| `hash` | TEXT | 可空 | 旧内容 hash |
| `deleted_at` | INTEGER | NOT NULL | Unix 毫秒 |
| `expires_at` | INTEGER | NOT NULL | 过期时间（**从未写入**） |
| `restored_at` | INTEGER | 可空 | 恢复时间 |
| `approval` | TEXT | 可空 | `inbox` / `session` / `auto` |
| `audit_id` | TEXT | 可空 | 关联审计事件 |
| `asset_id` | TEXT | 可空（v9 新增） | 关联资产账本；恢复时按它找最近一条未恢复记录 |

- 索引：`session_id`、`expires_at`、`asset_id`。
- **生产写入**（`FACT`）：`asset/delete` 把文件移入 `trash/assets/<project>/` 后写一行（`kind='delete'`，`expires_at` 为回收窗口截止）；`asset/restore` 回滚后写 `restored_at`。
- **覆盖快照仍只写文件、不写本表**（`write_file` 的 `overwrite` 路径），见 §9。

### 5.10 Spec 家族（`specs` 已用于知识投影；其余三张仍预留）

| 表 | 关键字段 | 约束 |
|---|---|---|
| `specs` | `id` PK、`project_id`、`name`、`status`、`created_at` | `status CHECK IN ('draft','active','archived')` |
| `spec_revisions` | `id` PK、`spec_id` FK CASCADE、`rev`、`source_path`、`content_hash`、`created_at` | `UNIQUE(spec_id, rev)`；`spec_id` 索引 |
| `spec_requirements` | `id` PK、`spec_rev_id` FK CASCADE、`key`、`title`、`acceptance` | `UNIQUE(spec_rev_id, key)`；`spec_rev_id` 索引 |
| `requirement_links` | `id` INTEGER PK AUTOINCREMENT、`req_id` FK CASCADE、`kind`、`ref_id`、`segment`、`created_at` | `kind CHECK IN ('session','message','task','audit','asset','inbox','checker')`；`segment CHECK IN ('intent','plan','execute','evidence','govern','change','asset','trace')`；`UNIQUE(req_id, kind, ref_id)`；`req_id` / `segment` 索引 |

- 设计意图（ADR 0016 D4 / R11）：`requirement_links` 只做引用，不复制事实，不成为第二套任务状态库。
- **现状**（`FACT`）：`specs` 用于知识投影的「需求」归属（`knowledge/spec/create` 写入）；`spec_revisions` / `spec_requirements` / `requirement_links` 已有生产读写（`chain/requirement/add`、`chain/link`）与 8 段只读投影（`chain/projection`）。链路只引用权威对象，段状态由被引用表推导；空段返回 `empty`，失效引用标 `missing`，不预置占位。

### 5.11 资产账本（v9，`FACT`）

| 表 | 关键字段 | 约束 |
|---|---|---|
| `assets` | `id` PK、`project_id`、`session_id`、`name`、`path`、`kind`、`state`、`purpose`、`size`、`content_hash`、`ref_count`、`origin`、`restorable`、`archived_at`、`deleted_at`、`purge_at`、`created_at`、`updated_at` | `kind CHECK IN ('code','data','doc','script','binary','other')`；`state CHECK IN ('scratch','artifact','archived','tombstone','deleted')`；`origin CHECK IN ('session','manual','import')`；唯一索引 `(project_id, path) WHERE state != 'deleted'` |
| `asset_refs` | `id` PK、`asset_id` FK CASCADE、`kind`、`ref_id`、`note`、`at` | `kind CHECK IN ('session','spec','task','command','message')`；`UNIQUE(asset_id, kind, ref_id)` |
| `asset_events` | `seq` INTEGER PK AUTOINCREMENT、`asset_id`、`action`、`detail_json`、`at` | 只追加触发器拒绝 UPDATE / DELETE |

- 状态机由写入路径收缩：`scratch → artifact`（保留 / 被引用）、`→ archived`（手动冷归档）、`→ deleted`（软删除，文件进回收区）、`deleted → tombstone`（超期 + 零引用）、`tombstone → 物理清除`（`restorable=0`，行保留作证据）。
- 文件内容仍以文件系统为权威；账本只存治理状态与引用。跨介质无法原子提交，顺序为「先移动、再落账、后审计；失败回滚移动」。
- 删除条件文案与配额分列见需求 §7.5–§7.9；配额数值仍是 `OPEN`。

### 5.12 知识投影（v10，`FACT`）

| 表 | 关键字段 | 约束 |
|---|---|---|
| `kn_sources` | `id` PK、`project_id`、`spec_id` FK CASCADE、`name`、`path`、`body`、`content_hash`、`dirty`、时间戳 | `UNIQUE(spec_id, name)` |
| `kn_snapshots` | `id` PK、`project_id`、`spec_id` FK CASCADE、`seq`、`status`、`content_hash`、`doc_count`、`claims_json`、`author`、`note`、时间戳 | `UNIQUE(spec_id, seq)`；`status CHECK IN ('locked','revoked','superseded')`；**部分唯一索引** `(spec_id) WHERE status='locked'` |
| `kn_snapshot_docs` | `id` PK、`snapshot_id` FK CASCADE、`source_id`、`name`、`path`、`content_hash`、`body` | `UNIQUE(snapshot_id, source_id)`；冻结内容，不提供更新 API |
| `kn_cards` | `id` PK、`snapshot_id` FK CASCADE、`title`、`body`、`status`、`provenance_json`、`created_at` | `status CHECK IN ('finalized','draft','conflict','unknown')` |

- 锁定派生在一个事务内：读源文档 → 校验无 `locked`（或 `regenerate` 时把旧 locked 标 `superseded`）→ `seq+1` → 写快照与冻结文档 → 源文档 `dirty=0`。
- 撤销只把 `locked` 改 `revoked`，不删快照 / 源文档 / 审计；`snapshot_docs` 保证快照只读。
- `knowledge_summary` 的账本水位取项目内最大 `seq`，与上下文装配共用同一水位（G4 的落点）。
- 未决知识卡按 `kn_cards.status != 'finalized'` 跨快照查询；裁定把状态迁移到 `finalized`（吸收态）或另一种未决状态，并写审计。知识页与需求链路的 `knowledge_pending` 调用同一计数（FR-KN-15）。
- 快照与知识卡的深链由既有 id 确定性拼接：`apiarist://knowledge/<project>/<spec>/snapshot/<snapshot>#card-<card>`；不新增表。
- 源文档保存先写 `write_intents`（路径或 `knowledge://<project>/<spec>/<source>`），冲突拒绝、成功后提交；不触发派生、不改快照。

### 5.13 行业包（v11，`FACT`）

| 表 | 关键字段 | 约束 |
|---|---|---|
| `industry_packs` | `id` PK（slug）、`name`、`version`、`industry`、`summary`、`rev`、`digest`、`deleted`、时间戳 | `rev` 为当前正式修订；软删除不删修订 |
| `pack_revisions` | `id` PK、`pack_id` FK CASCADE、`rev`、`data_json`、`digest`、`note`、`author`、`published_at` | `UNIQUE(pack_id, rev)`；`BEFORE UPDATE` 触发器拒绝修改 |
| `pack_drafts` | `pack_id` PK/FK CASCADE、`base_rev`、`rev`、`data_json`、`digest`、`changes_json`、`author`、`note`、时间戳 | 每个包最多一份草稿；发布后删除 |

- 发布在事务内校验 `draft.base_rev == packs.rev`，写 `rev+1` 不可变修订、更新注册表摘要并删除草稿。
- `projects.industry` / `projects.industry_rev` 与 `sessions.industry_rev` 只加列：项目绑定记录当时修订，新会话固定该修订（FR-IND-13）。
- 导入先经 `industry::validate`（14 组声明 schema）预览，确认后新增 `rev=1` 或为已存在包生成草稿；导出只取正式修订。

### 5.14 治理收件箱（v12，`FACT`）

| 表 | 关键字段 | 约束 |
|---|---|---|
| `inbox_items` | `id` PK、`project_id`、`session_id`、`kind`、`title`、`reason`、`risk`、`state`、`payload_json`、`source`、时间戳、`decided_at`、`decided_by` | `kind CHECK IN ('risk','blocked','notice')`；`state CHECK IN ('pending','approved','rejected','deferred','resolved')` |

- 待决数按 `(project_id, state='pending')` 统计，rail 徽标与收件箱页共用同一查询。
- `decide_inbox_item` 只允许 `pending → 终态`，重复裁定返回 false；裁定写审计；`decide_inbox_items` 批量逐条套用同一约束。
- `FACT`：破坏性动作统一为「申请 → 批准 → 执行」——申请阶段只建 `risk` 条目（`payload.action` 标明动作，目标 id 与参数同存），不动目标；批准前由 `approval::precheck` 做只读校验，失败保留 `pending`；通过后才迁移状态并执行，同一申请最多执行一次。已接入 `asset.delete`（软删除）、`project.archive`（归档）、`schedule.delete` / `schedule.disable`（定时删除 / 停用）。
- `FACT`：`inbox/decide_batch` 改为逐项裁定与逐项回显（`items` 数组），单项前置校验失败不中断整批；`decided` 只统计本次真正迁移的条目。
- `TARGET`：项目删除语义仍 `OPEN-01`；冷归档容量 notice 与配额数值仍 `OPEN`。

### 5.15 能力账本与定时（v13 + v7，`FACT`）

| 表 | 关键字段 | 约束 |
|---|---|---|
| `capabilities` | `kind` + `id` 复合 PK、`name`、`version`、`description`、`scope`、`project_id`、`path`、`manifest_json`、`triggers_json`、`enabled`、`status`、`source`、`activation_count`、`last_activated_at`、时间戳 | `kind CHECK IN ('plugin','skill')`；`scope CHECK IN ('builtin','project','user')`；默认 `enabled=0` |
| `schedules` | `id` PK、`project_id`、`pack_rev`（流程所属包 id）、`flow`、`name`、`cron`、`output`、`enabled`、`next_run_at`、时间戳 | v7 已建；cron 由应用层校验 5 段 |

- 能力列表只返回发现字段；完整体（manifest / SKILL.md）由 `capability/get` 在激活时读取并计数（渐进加载）。
- 定时暂停不参与 `due_schedules`；恢复时按 cron 重算下一次。
- 内核启动即运行自动 tick 循环（`schedule::spawn_loop`）：每 `APIARIST_SCHEDULE_TICK_SECS`（默认 30s，验收可用 `APIARIST_SCHEDULE_TICK_MS`）检查一次，随停机信号退出；`schedule/tick` RPC/CLI 保留用于手动驱动与验收。

---

## 6. Schema 版本与迁移

### 6.1 版本历史

| 版本 | 内容 | 迁移 SQL | 落账 |
|---|---|---|---|
| v1 | `schema_version` / `sessions` / `messages` / `model_endpoints` | `BASE_SCHEMA`（幂等 `CREATE IF NOT EXISTS`，每次启动执行） | 不登记 |
| v2 | `messages.reasoning` | `ALTER TABLE messages ADD COLUMN reasoning TEXT` | 登记 |
| v3 | `sessions.working_dir`、`messages.tool_json` | 两条 `ALTER TABLE` | 登记 |
| v4 | `permission_grants` / `write_intents` / `trash_items` / `audit_events` + 只追加触发器 | `MIGRATION_V4` | 登记 |
| v5 | `settings` + Spec 四表 | `MIGRATION_V5` | 登记 |
| v6 | `projects` + `sessions.project_id` | `MIGRATION_V6` + 加列 | 登记 |
| v7 | `scopes` / `tasks` / `task_events` / `schedules` / `outbox` | `MIGRATION_V7` | 登记 |
| v8 | `messages.kind` | `MIGRATION_V8` | 登记 |
| v9 | `assets` / `asset_refs` / `asset_events` + `trash_items.asset_id` | `MIGRATION_V9` | 登记 |
| v10 | `kn_sources` / `kn_snapshots` / `kn_snapshot_docs` / `kn_cards` | `MIGRATION_V10` | 登记 |
| v11 | `industry_packs` / `pack_revisions` / `pack_drafts` + 项目与会话行业绑定列 | `MIGRATION_V11` | 登记 |
| v12 | `inbox_items` | `MIGRATION_V12` | 登记 |
| v13 | `capabilities` | `MIGRATION_V13` | 登记 |
| v14 | `client_events` / `client_cursors`（批准事件 `replayable=0`） | `MIGRATION_V14` | 登记 |
| v15 | `permission_requests` / `session_overrides` / `session_drafts` / `mcp_pins` | `MIGRATION_V15` | 登记 |

`SCHEMA_VERSION = 15`。全新库直接建到 v15，`schema_migrations` 里有且只有 v2–v15 十四行。

### 6.2 迁移流程

```mermaid
flowchart TD
    A["Store::open(path)"] --> B["建父目录 + 0700"]
    B --> C["Connection::open"]
    C --> D["PRAGMA: WAL / foreign_keys / busy_timeout=5s"]
    D --> E["restrict_db_perms(0600)"]
    E --> F["init_schema()"]
    F --> G["read_version(): 无 schema_version 表 → 0"]
    G --> H{"0 < current < 10 ?"}
    H -->|是| I["backup_before_upgrade(): VACUUM INTO 快照 0600"]
    H -->|否| J
    I --> J["BASE_SCHEMA（幂等）"]
    J --> K["BEGIN"]
    K --> L["CREATE schema_migrations"]
    L --> M["按 current 逐版执行 v2→v13"]
    M --> N["record_migrations(): 登记 checksum"]
    N --> O["INSERT OR REPLACE schema_version=13"]
    O --> P{"全部成功?"}
    P -->|是| Q["COMMIT"]
    P -->|否| R["ROLLBACK，open() 返回错误"]
    Q --> S["cleanup_old_backups(keep=2)"]
```

读图要点：

- 备份发生在**任何 DDL 之前**，且备份失败直接中止（`backup_before_upgrade` 的错误向上传播）；不会出现「结构已改、备份没做」。
- 版本推进整体在一个事务里；失败回滚后库仍是旧结构，下次启动会重试。
- 备份清理在迁移**成功之后**才执行；失败路径不会删任何备份。
- 全新库（`current = 0`）不做备份——没有数据可备份。

### 6.3 实现细节与幂等性

| 细节 | 行为 | 位置 |
|---|---|---|
| 版本读取 | 表不存在返回 0；否则 `MAX(version)` | `read_version` |
| 列存在性 | `pragma_table_info` 计数，避免重复 `ADD COLUMN` | `has_column` |
| 基础表 | `CREATE TABLE IF NOT EXISTS`，每次启动空跑 | `BASE_SCHEMA` |
| 台账 | `INSERT OR IGNORE`，重复启动不产生新行 | `record_migrations` |
| 版本行 | `INSERT OR REPLACE`，只保留/更新目标版本行 | `init_schema` |
| 迁移方向 | 只做**加列 / 建表**，没有 `DROP` / 重建表 | v2–v13 SQL |

**没有降级路径（`FACT`）**：代码不处理 `current > SCHEMA_VERSION`（更高版本库）。若用新内核写过的库拿给旧内核打开，旧内核会照常 `BASE_SCHEMA` 并在 `INSERT OR REPLACE schema_version=5` 处把版本号降回 5，但新表仍在。这是潜在的数据错配点，见 §11。

### 6.4 迁移前备份

| 项 | 事实 |
|---|---|
| 触发条件 | `current > 0 && current < SCHEMA_VERSION` |
| 手段 | `VACUUM INTO '<路径>'`（WAL 下不能直接拷贝 `.db`） |
| 文件名 | `apiarist-backup-v<旧版本>-<YYYYMMDDTHHMMSSZ>[-n].db` |
| 冲突处理 | 同名已存在则追加 `-1`、`-2`… |
| 权限 | `0600` |
| 保留策略 | 同一旧版本保留最近 **2** 份；按 `(时间戳, 序号)` 排序删多余 |
| 不可解析文件 | 一律不删（避免误删用户手工放置的备份） |
| 清理时机 | `Store::open` 成功后 |

`cleanup_old_backups(dir, 2)` 的 `2` 是**硬编码**；`settings` 里的 `backup.keep` 只在测试出现，尚未接线 → `TARGET`。

---

## 7. 事务边界

| 操作 | 语句 | 事务 | 原子性风险 |
|---|---|---|---|
| `init_schema` | 多条 DDL + 台账 + 版本 | **是**（`conn.transaction()`） | 低；失败整体回滚 |
| `create_session` | 1 条 `INSERT` | 隐式 | 无 |
| `add_message_full` | `INSERT messages` + `UPDATE sessions.updated_at` | **否**（自动提交） | 中：第二条失败会留下「消息已写、会话时间未刷新」 |
| `clear_messages` | `DELETE messages` + `UPDATE sessions` | **否** | 低（幂等，重跑可修正） |
| `replace_with_summary` | `DELETE` + `INSERT 摘要` + `UPDATE sessions` | **是** | 低 |
| `delete_session` | `DELETE messages` + `DELETE sessions` | **是** | 低 |
| `upsert_endpoint` | 清默认 + `INSERT ... ON CONFLICT` | **是** | 低 |
| `set_default_endpoint` | 清默认 + 置一（含存在性校验） | **是** | 低 |
| `settings_set` | 1 条 UPSERT | 隐式 | 无 |
| `append_audit_event` | 1 条 `INSERT` | 隐式 | 无 |
| `write_file` 整体 | 读旧内容 → 快照落盘 → 写目标 → 写审计 | **跨介质，无事务** | 高：见下 |

**跨介质一致性（`FACT`）**：文件写入与审计写入不在同一事务里，顺序是「快照 → 写文件 → 审计」。可能的状态：

1. 快照写入后崩溃、目标未写：回收区多一份与目标相同的快照（无害，只是冗余）。
2. 目标已写、审计未写：**改动无审计证据**，只能靠 `overwrite_snapshot` 的前 hash 与文件时间推断。
3. 目标写一半（进程被杀 / 磁盘满）：文件可能截断；没有临时文件 + `rename` 的原子替换。

`TARGET`：写入走「同目录临时文件 → fsync → `rename`」原子替换；审计失败时至少把事件降级写入本地日志，形成双通道。

---

## 8. 审计存储

### 8.1 只追加

两个 `BEFORE` 触发器在数据库层拒绝改写：

```sql
CREATE TRIGGER audit_events_no_update BEFORE UPDATE ON audit_events
BEGIN SELECT RAISE(ABORT, 'audit_events is append-only'); END;
CREATE TRIGGER audit_events_no_delete BEFORE DELETE ON audit_events
BEGIN SELECT RAISE(ABORT, 'audit_events is append-only'); END;
```

这是**库内强制**，不依赖调用方自觉；`audit::tests::record_inserts_and_triggers_still_reject_rewrite` 覆盖了 `UPDATE` / `DELETE` 均失败。

### 8.2 写入路径与失败语义

```
工具分支 → audit::record(store, ev)
              ├─ audit::insert → Store::append_audit_event → INSERT
              └─ Err → eprintln!("审计写入失败（action=…）")
```

- **尽力而为**：审计失败不阻断工具，也不回滚已发生的文件改动。
- 理由（ADR 0016 D1）：文件系统与 SQLite 无法原子提交，与其让用户操作失败，不如保留操作并记日志；追溯靠前后 hash 关联。
- 代价：库损坏 / 磁盘满时审计会静默缺失（只在 stderr 留一行）。

### 8.3 字段语义

| 字段 | 语义 | 空值含义 |
|---|---|---|
| `id` | 事件 id | 永不为空 |
| `at` | 事件时间（毫秒） | 永不为空 |
| `session_id` | 归属会话 | 空 = 系统级事件 |
| `action` | 动作名 | 永不为空 |
| `path` | 目标路径 | 空 = 非文件动作 |
| `approval` | 批准方式 | 空 = 该动作不经授权门控 |
| `hash_before` | 写前内容 hash | 空 = 目标原本不存在 |
| `hash_after` | 写后内容 hash | 空 = 非写入动作 |
| `detail_json` | 动作专属、已脱敏 | 可空 |

### 8.4 动作清单与脱敏

| `action` | 触发点 | 已记录字段 | 明确不记录 |
|---|---|---|---|
| `write` | `write_file` 写盘成功 | `path`、`approval`、`hash_before`、`hash_after`、`detail{bytes, approval}` | 文件内容 |
| `overwrite_snapshot` | 覆盖且内容不同 | `path`、`approval`、`hash_before`、`detail{snapshot_path}` | 旧内容正文（只存文件） |
| `exec` | `run_script` 结束（成功/失败/超时） | `approval`、`detail{command_sha256, command_len, exit_code, timeout?}` | **命令原文、stdout/stderr** |
| `env_read` | `get_env` 返回 | `approval`、`detail{name, set}` | **变量值** |
| `mcp_call` | MCP 调用返回 | `approval`、`detail{server, tool, args_sha256}` | **参数原文** |
| `denied` | 写拒绝 / exec·env·MCP 拒绝 | `path`（仅写）、`approval=denied`、`detail{action, reason}` | 敏感值 |

`denied` 的 `detail.action` 取值：`write` / `exec` / `env_read` / `mcp_call`；写拒绝额外带 `reason.hard_boundary` 布尔值（是否跨会话边界）。

**不产生审计的动作（`FACT`）**：

- `read_file`、`list_dir`、`list_env`：只读且不越权时不落审计。
- 读 / 列目录被用户拒绝：直接返回错误，不写 `denied`（只有写拒绝与 exec/env/mcp 拒绝会落审计）。
- 被取消的工具调用：在任何审计写入之前返回，无事件。
- 授权请求本身（`permission/request` / `permission/reply`）：不落审计；只有最终动作落审计，批准方式体现在 `approval` 列。

> `DESIGN` 取舍：读操作不审计是为了避免把审计表变成访问日志。若后续需要「谁在何时读了哪个目录外文件」的取证能力，应新增只读审计的采样/开关，而不是默认全记。

---

## 9. 回收区与覆盖保护

### 9.1 实际实现

覆盖写保护只发生在 `write_file`（`FACT`，`tools/fs.rs L121-L154`（旧稿；[模块入口](../../../crates/apiarist-core/src/tools/fs/mod.rs)） `archive_before_overwrite`）：

| 步骤 | 行为 |
|---|---|
| 1 | 读目标旧内容；不存在 → 不产生快照 |
| 2 | 旧内容 hash == 新内容 hash → **不产生快照**（避免重复覆盖污染回收区） |
| 3 | 否则写 `trash/<session_id>/<YYYYMMDDTHHMMSS.mmmZ>-<原文件名>`；同名冲突追加 `-1`、`-2`… |
| 4 | 返回旧 hash / 新 hash，供审计与工具输出使用 |

- 回收区根：`data_dir/trash`，按会话分子目录（ADR 0013 D3）。
- 快照落盘失败 → `write_file` 整体失败（不写入目标），工具返回错误。
- 快照写入后、目标写入前崩溃 → 冗余快照，无数据损失。

### 9.2 资产删除与恢复（`FACT`，v9 起）

| 设计能力 | 现状 |
|---|---|
| 删除进回收区（`rename` + 索引） | **已实现**：`asset/delete` / `apiarist asset delete` 把文件移到 `trash/assets/<project>/`，写 `trash_items` |
| `trash_items` 索引（原路径、大小、hash、过期时间） | **已实现**：写入 `asset_id` / `expires_at`（默认 7 天，设置可调 1–30） |
| 回收区恢复（按索引还原到原路径） | **已实现**：`asset/restore` / `apiarist asset restore`；原路径已存在时拒绝覆盖 |
| 过期清理 / 墓碑 | **已实现**：`asset/purge` 把超期且零引用项下沉 `tombstone`；`asset/clear` 在保留期后物理清除 |
| 决策收件箱批量确认与删除批准 | **已实现**：资产删除、项目归档、定时删除 / 停用均走「申请 → 批准 → 执行」；`inbox/decide_batch` 逐项裁定与逐项回显，前置校验失败保留 `pending`；回收窗口设置读写已接线；批量阈值仍 `OPEN` |

**后果边界**：覆盖写快照仍只写文件、不写索引（文件名不含原路径），因此只能按会话目录人工查找；资产删除可从资产页发起申请、在收件箱单项或批量批准，回收区索引可恢复。配额数值仍 `OPEN`。

### 9.3 与设计目标的剩余差距（`TARGET`）

| 设计能力 | 现状 |
|---|---|
| 删除 / 移动作为**工具调用**（模型触发） | `asset/*` 是内核 API 与 CLI；工具层仍只有 `write_file` 覆盖快照 |
| 收件箱一键延期 | 批量裁定与批准副作用已实现；`notice` 一键延期 30 天仍为 `TARGET` |
| 冷归档容量触顶 notice | 未实现；`Archived` 体积已可统计 |

---

## 10. 数据保留、容量与恢复

### 10.1 现状

| 数据 | 保留策略 | 证据 |
|---|---|---|
| 会话 / 消息 | **永久保留**，无自动清理；删除会话才物理删除 | 无清理任务 |
| 审计事件 | **永久保留**，触发器连删除都拒绝 | 只追加 |
| 迁移备份 | 同一旧版本保留 2 份 | `cleanup_old_backups(dir, 2)` |
| 覆盖快照 | 永久保留，无清理 | 无清理任务 |
| `logs/` | 无轮转代码（`FACT`：无相关调用） | 仅创建目录 |
| 凭据库密钥 | 删除端点时**不清理** | `ModelManager::delete` |
| 状态库体积 | 无 `VACUUM` / 归档 | 无相关代码 |

### 10.2 备份与恢复步骤（`DESIGN`，手工流程）

1. 停止内核与视图（确保无写入）。
2. 备份当前库：`cp apiarist.db apiarist.db.before-restore`（或直接保留迁移快照）。
3. 删除 `apiarist.db-wal`、`apiarist.db-shm`（旧 WAL 与新主库不匹配会导致恢复异常）。
4. 用目标备份替换 `apiarist.db`。
5. 启动内核；若备份版本低于 v13，会先做迁移前备份再迁移到 v13。
6. 确认 `endpoint.json` 已被新进程重写（端口与 token 会变）。

> 该流程**没有 CLI 封装**（`TARGET`，见 09）：当前只能手工操作。恢复的是「某个旧版本结构的一致性快照」，不是增量回滚；恢复后旧版本之后产生的消息会丢失。

### 10.3 残余风险与待裁定

| 项 | 类型 | 说明 |
|---|---|---|
| `endpoint.json` 文件权限 | `FACT` | 写入后显式 `0600`；父目录 `0700` 仍作为纵深防御。整体拷贝仍会带走 token，需按凭据处理 |
| 会话工作目录权限 | `FACT` + 风险 | `workspaces/<id>` 与 `trash/<id>` 未收紧，按 umask；多用户机器上可能被同机他人读取 |
| 孤儿密钥 | `FACT` + 风险 | 删端点不删凭据库条目，重建同名端点会复用旧密钥 |
| 库体量无上限 | `FACT` + `OPEN` | 消息与审计无限增长；单连接全量查询会越来越慢 |
| 数据保留期 | `OPEN` | 审计 / 消息 / 快照分别保留多久未裁定 |
| 回收窗口 | `OPEN` | 快照保留天数、配额触发阈值（ADR 0013 未定数值） |
| 静态加密 | `TARGET` | 除系统凭据库外，库与文件均明文；ADR 0016 的加密范围未实现 |
| `current > SCHEMA_VERSION` | `FACT` + 风险 | 旧内核打开新库会把 `schema_version` 写回 5，可能掩盖结构错配 |
| `add_message_full` 非事务 | `FACT` + 风险 | 见 §7 |
| 写入非原子替换 | `FACT` + `TARGET` | 见 §7 |

---

## 11. 待补齐（`TARGET` / `OPEN`）

| 编号 | 类型 | 内容 | 来源 | 建议落点 |
|---|---|---|---|---|
| D1 | `FACT` | 授权记忆落库、撤销、会话级联清理；跨重启 opt-in 恢复 | ADR 0013 D2 | v14 已落地；过期回收与独立授权视图仍 `OPEN` |
| D2 | `FACT` | 回收区索引写入 `trash_items` + 恢复 API | ADR 0013 D3 | v9 已落地：`assets.rs` / `asset/*` / `apiarist asset` |
| D3 | `PARTIAL` | 删除 / 移动工具与回收区联动 | ADR 0013 D3 | 内核 API / CLI 已联动；模型工具层未暴露 |
| D4 | `TARGET` | 共享路径写意图与冲突检测 | ADR 0013 D1 | 07 / 05 |
| D5 | `FACT` | 需求链路 Spec 落库与追溯查询 | ADR 0016 D4 | `specs` 用于知识投影；`spec_revisions` / `spec_requirements` / `requirement_links` 与 8 段只读投影已落地；未决四类中的 claim / RTM 尚未建模（`PARTIAL`） |
| D6 | `TARGET` | 审计查询接口与视图页 | ADR 0016 D5 | 03 / 08 |
| D7 | `PARTIAL` | 数据目录内文件权限统一收紧（endpoint.json / workspaces / trash） | ADR 0016 D2 | `endpoint.json` 已显式 `0600`；workspaces / trash 仍按 umask |
| D8 | `TARGET` | 原子写（临时文件 + rename）与审计失败双通道 | ADR 0016 D1 | 07 |
| D9 | `TARGET` | 备份 / 恢复 / 清理的 CLI 命令；`backup.keep` 接线 | ADR 0016 D3 | 09 |
| D10 | `OPEN` | 消息 / 审计 / 快照的保留期与配额 | ADR 0013 / 0016 | 13 汇总 |
| D11 | `OPEN` | 是否引入静态加密及其范围 | ADR 0016 | 13 汇总 |
| D12 | `OPEN` | 高版本库的拒绝策略（`current > SCHEMA_VERSION`） | 本文 | 05 / 09 |
| D13 | `OPEN` | 只读访问是否需要审计、以何种粒度 | 本文 §8.4 | 13 汇总 |
