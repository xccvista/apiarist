/// v11：行业包（需求 §8 / ADR 0014 D1）。
///
/// - `industry_packs` 是注册表，只保存当前正式修订的摘要字段；
/// - `pack_revisions` 是不可变的已发布修订（触发器拒绝 UPDATE）；
/// - `pack_drafts` 每个包最多一份草稿，发布后删除，不影响正式修订；
/// - 项目绑定行业包并记录 `industry_rev`，会话在创建时固定该修订。
pub(crate) const MIGRATION_V11: &str = r#"
CREATE TABLE IF NOT EXISTS industry_packs (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    version    TEXT NOT NULL,
    industry   TEXT,
    summary    TEXT,
    rev        INTEGER NOT NULL,
    digest     TEXT NOT NULL,
    deleted    INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_industry_packs_deleted ON industry_packs(deleted, created_at);

CREATE TABLE IF NOT EXISTS pack_revisions (
    id           TEXT PRIMARY KEY,
    pack_id      TEXT NOT NULL REFERENCES industry_packs(id) ON DELETE CASCADE,
    rev          INTEGER NOT NULL,
    data_json    TEXT NOT NULL,
    digest       TEXT NOT NULL,
    note         TEXT,
    author       TEXT NOT NULL,
    published_at INTEGER NOT NULL,
    UNIQUE(pack_id, rev)
);
CREATE INDEX IF NOT EXISTS idx_pack_revisions_pack ON pack_revisions(pack_id, rev);
CREATE TRIGGER IF NOT EXISTS pack_revisions_no_update
BEFORE UPDATE ON pack_revisions
BEGIN SELECT RAISE(ABORT, 'pack_revisions is immutable'); END;

CREATE TABLE IF NOT EXISTS pack_drafts (
    pack_id      TEXT PRIMARY KEY REFERENCES industry_packs(id) ON DELETE CASCADE,
    base_rev     INTEGER NOT NULL,
    rev          INTEGER NOT NULL,
    data_json    TEXT NOT NULL,
    digest       TEXT NOT NULL,
    changes_json TEXT NOT NULL,
    author       TEXT NOT NULL,
    note         TEXT,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);

ALTER TABLE projects ADD COLUMN industry TEXT;
ALTER TABLE projects ADD COLUMN industry_rev INTEGER;
ALTER TABLE sessions ADD COLUMN industry_rev INTEGER;
"#;

/// v12：治理收件箱（需求 §11.1）。
///
/// `risk` 需确认、`blocked` 已拦截、`notice` 容量/保留提醒；
/// 待决数按项目统计，供 rail 徽标与收件箱页共用同一口径。
pub(crate) const MIGRATION_V12: &str = r#"
CREATE TABLE IF NOT EXISTS inbox_items (
    id           TEXT PRIMARY KEY,
    project_id   TEXT NOT NULL,
    session_id   TEXT,
    kind         TEXT NOT NULL CHECK(kind IN ('risk','blocked','notice')),
    title        TEXT NOT NULL,
    reason       TEXT,
    risk         TEXT NOT NULL DEFAULT 'low' CHECK(risk IN ('low','medium','high')),
    state        TEXT NOT NULL DEFAULT 'pending'
                 CHECK(state IN ('pending','approved','rejected','deferred','resolved')),
    payload_json TEXT,
    source       TEXT,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    decided_at   INTEGER,
    decided_by   TEXT
);
CREATE INDEX IF NOT EXISTS idx_inbox_project_state ON inbox_items(project_id, state, created_at);
CREATE INDEX IF NOT EXISTS idx_inbox_session ON inbox_items(session_id);
"#;

/// v13：能力账本（需求 §12.2 / §12.3）。
///
/// 插件与 Skill 只登记声明与文本；默认停用，显式启用后才进入装配。
/// 列表查询只返回发现阶段字段（name / description / triggers），
/// 完整体（manifest / SKILL.md）只在激活时读取（FR-CAP-05）。
pub(crate) const MIGRATION_V13: &str = r#"
CREATE TABLE IF NOT EXISTS capabilities (
    id                TEXT NOT NULL,
    kind              TEXT NOT NULL CHECK(kind IN ('plugin','skill')),
    name              TEXT NOT NULL,
    version           TEXT,
    description       TEXT,
    scope             TEXT NOT NULL DEFAULT 'user'
                      CHECK(scope IN ('builtin','project','user')),
    project_id        TEXT,
    path              TEXT,
    manifest_json     TEXT NOT NULL,
    triggers_json     TEXT,
    enabled           INTEGER NOT NULL DEFAULT 0,
    status            TEXT NOT NULL DEFAULT 'valid'
                      CHECK(status IN ('unverified','valid','invalid')),
    source            TEXT NOT NULL DEFAULT 'local'
                      CHECK(source IN ('builtin','local','community','import')),
    activation_count  INTEGER NOT NULL DEFAULT 0,
    last_activated_at INTEGER,
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL,
    PRIMARY KEY(kind, id)
);
CREATE INDEX IF NOT EXISTS idx_capabilities_enabled ON capabilities(kind, enabled);
CREATE INDEX IF NOT EXISTS idx_capabilities_project ON capabilities(project_id);
"#;

/// v14：授权记忆读写与事件游标（P0-2，U17 / ADR 0013 D2）。
///
/// `permission_grants` 表已在 v4 建好，这里不重建，只补客户端事件日志与游标表。
/// 批准类事件标记 `replayable=0`，增量拉取时默认过滤，避免重连后重复执行批准。
pub(crate) const MIGRATION_V14: &str = r#"
CREATE TABLE IF NOT EXISTS client_events (
    seq          INTEGER PRIMARY KEY AUTOINCREMENT,
    at           INTEGER NOT NULL,
    session_id   TEXT,
    project_id   TEXT,
    kind         TEXT NOT NULL,
    replayable   INTEGER NOT NULL DEFAULT 1 CHECK(replayable IN (0, 1)),
    payload_json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_client_events_replay ON client_events(replayable, seq);
CREATE INDEX IF NOT EXISTS idx_client_events_session ON client_events(session_id, seq);
CREATE TRIGGER IF NOT EXISTS client_events_no_update BEFORE UPDATE ON client_events
BEGIN SELECT RAISE(ABORT, 'client_events append-only'); END;
CREATE TRIGGER IF NOT EXISTS client_events_no_delete BEFORE DELETE ON client_events
BEGIN SELECT RAISE(ABORT, 'client_events append-only'); END;

CREATE TABLE IF NOT EXISTS client_cursors (
    client_id  TEXT PRIMARY KEY,
    last_seq   INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
"#;

/// v15：剩余内存事实状态落库（四项）。
///
/// - `permission_requests`：待审批项。oneshot sender 天然不可跨重启恢复，
///   因此只持久化**请求事实 + grant 草稿 + 状态**，重启后恢复为可查询的
///   `expired` 待办；批准事件仍不可重放。
/// - `session_overrides`：会话级 temperature / reasoningEffort（源码原 V1 计划）。
/// - `session_drafts`：视图未发送文本，随会话删除级联清理（FR-SESS-19）。
/// - `mcp_pins`：工具定义指纹，跨重启保留才能发现停机期间的定义漂移。
pub(crate) const MIGRATION_V15: &str = r#"
CREATE TABLE IF NOT EXISTS permission_requests (
    id            TEXT PRIMARY KEY,           -- requestId（UUID）
    session_id    TEXT NOT NULL,
    kind          TEXT NOT NULL,              -- fs | exec | env | mcp
    summary       TEXT NOT NULL,
    detail        TEXT NOT NULL,
    scope         TEXT NOT NULL,
    grant_json    TEXT,                       -- AllowSession 将记忆的 Grant 草稿
    state         TEXT NOT NULL DEFAULT 'pending' CHECK(state IN ('pending','resolved','cancelled','timeout')),
    decision      TEXT,                       -- allow_once | allow_session | deny
    created_at    INTEGER NOT NULL,
    resolved_at   INTEGER
);
CREATE INDEX IF NOT EXISTS idx_permission_requests_session ON permission_requests(session_id, state);
CREATE INDEX IF NOT EXISTS idx_permission_requests_state ON permission_requests(state, created_at);

CREATE TABLE IF NOT EXISTS session_overrides (
    session_id       TEXT PRIMARY KEY,
    temperature      REAL,
    reasoning_effort TEXT,
    updated_at       INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS session_drafts (
    session_id TEXT PRIMARY KEY,
    text       TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS mcp_pins (
    server     TEXT PRIMARY KEY,
    pin        TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
"#;

/// v16：变更集与变更审查（FR-SESS-14 / FR-SESS-25）。
///
/// `change_sets` 只追加：BEFORE UPDATE/DELETE 触发器拒绝任何修改与删除。
/// `change_reviews` 以 (session_id, dir) 为主键，记录每个目录的审查状态。
pub(crate) const MIGRATION_V16: &str = r#"
CREATE TABLE IF NOT EXISTS change_sets (
    id         TEXT PRIMARY KEY,
    project_id TEXT,
    session_id TEXT NOT NULL,
    task_id    TEXT,
    path       TEXT NOT NULL,
    dir        TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK(kind IN ('create','modify','delete')),
    hash_before TEXT,
    hash_after  TEXT,
    before_text TEXT,
    after_text  TEXT,
    additions  INTEGER NOT NULL DEFAULT 0,
    deletions  INTEGER NOT NULL DEFAULT 0,
    bytes      INTEGER NOT NULL DEFAULT 0,
    truncated  INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_change_sets_session ON change_sets(session_id, created_at);
CREATE INDEX IF NOT EXISTS idx_change_sets_dir ON change_sets(session_id, dir);
CREATE TRIGGER IF NOT EXISTS change_sets_no_update BEFORE UPDATE ON change_sets
BEGIN SELECT RAISE(ABORT, 'change_sets is append-only'); END;
CREATE TRIGGER IF NOT EXISTS change_sets_no_delete BEFORE DELETE ON change_sets
BEGIN SELECT RAISE(ABORT, 'change_sets is append-only'); END;

CREATE TABLE IF NOT EXISTS change_reviews (
    session_id TEXT NOT NULL,
    dir        TEXT NOT NULL,
    state      TEXT NOT NULL DEFAULT 'pending' CHECK(state IN ('pending','approved','rejected')),
    decided_at INTEGER,
    PRIMARY KEY(session_id, dir)
);
"#;
