/// v7：编排账本（15 §3）。事件表只追加：触发器拒绝 UPDATE / DELETE。
/// 任务表用 `watchdog` 记录阶梯进度（normal → suspect → probe），重启后可续接。
pub(crate) const MIGRATION_V7: &str = r#"
CREATE TABLE IF NOT EXISTS scopes (
    id             TEXT PRIMARY KEY,
    project_id     TEXT NOT NULL,
    name           TEXT NOT NULL,
    mode           TEXT NOT NULL CHECK(mode IN ('fanout','pipeline','copilot','custom')),
    join_semantics TEXT NOT NULL CHECK(join_semantics IN ('all','any','quorum')),
    status         TEXT NOT NULL CHECK(status IN ('running','paused','stopped','done','failed','deleted')),
    max_tasks      INTEGER NOT NULL DEFAULT 3,
    concurrency    INTEGER NOT NULL DEFAULT 3,
    budget_json    TEXT NOT NULL,
    source         TEXT NOT NULL CHECK(source IN ('manual','session','schedule')),
    created_at     INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_scopes_project_status ON scopes(project_id, status);
CREATE INDEX IF NOT EXISTS idx_scopes_project_created ON scopes(project_id, created_at);

CREATE TABLE IF NOT EXISTS tasks (
    id                  TEXT PRIMARY KEY,
    scope_id            TEXT NOT NULL REFERENCES scopes(id) ON DELETE CASCADE,
    project_id          TEXT NOT NULL,
    epoch               INTEGER NOT NULL DEFAULT 1,
    title               TEXT NOT NULL,
    model               TEXT,
    status              TEXT NOT NULL CHECK(status IN
        ('pending','running','awaiting','paused','verifying','verified','failed','cancelled')),
    lease_until         INTEGER,
    budget_remaining_ms INTEGER,
    watchdog            TEXT NOT NULL DEFAULT 'normal' CHECK(watchdog IN ('normal','suspect','probe')),
    claim_json          TEXT,
    evidence_json       TEXT,
    verdict             TEXT CHECK(verdict IN ('verified','failed','pending')),
    artifacts_json      TEXT,
    parent_session_id   TEXT,
    created_at          INTEGER NOT NULL,
    updated_at          INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_tasks_scope_status ON tasks(scope_id, status);
CREATE INDEX IF NOT EXISTS idx_tasks_project_status ON tasks(project_id, status);
CREATE INDEX IF NOT EXISTS idx_tasks_status_lease ON tasks(status, lease_until);

CREATE TABLE IF NOT EXISTS task_events (
    seq         INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id  TEXT NOT NULL,
    scope_id    TEXT,
    task_id     TEXT,
    type        TEXT NOT NULL,
    category    TEXT NOT NULL CHECK(category IN ('terminal','control','suspect','fence','scheduler')),
    message     TEXT NOT NULL,
    payload_json TEXT,
    dedupe_key  TEXT UNIQUE,
    at          INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_task_events_project ON task_events(project_id, seq);
CREATE INDEX IF NOT EXISTS idx_task_events_scope ON task_events(scope_id, seq);
CREATE INDEX IF NOT EXISTS idx_task_events_task ON task_events(task_id, seq);
CREATE TRIGGER IF NOT EXISTS task_events_no_update
BEFORE UPDATE ON task_events
BEGIN SELECT RAISE(ABORT, 'task_events is append-only'); END;
CREATE TRIGGER IF NOT EXISTS task_events_no_delete
BEFORE DELETE ON task_events
BEGIN SELECT RAISE(ABORT, 'task_events is append-only'); END;

CREATE TABLE IF NOT EXISTS schedules (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL,
    pack_rev    TEXT NOT NULL,
    flow        TEXT NOT NULL,
    name        TEXT NOT NULL,
    cron        TEXT NOT NULL,
    output      TEXT,
    enabled     INTEGER NOT NULL DEFAULT 1,
    next_run_at INTEGER,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_schedules_project ON schedules(project_id, enabled);

CREATE TABLE IF NOT EXISTS outbox (
    id              TEXT PRIMARY KEY,
    project_id      TEXT NOT NULL,
    topic           TEXT NOT NULL,
    payload_json    TEXT NOT NULL,
    attempts        INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER NOT NULL,
    delivered_at    INTEGER,
    created_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_outbox_pending ON outbox(delivered_at, next_attempt_at);
"#;

/// v8：对话消息类型（14 §3.2）。新增 `kind` 列保留 `role` 兼容上游；
/// `text` = 普通对话，其余为结构化卡片（system / summary / plan / spec / dispatch / verify / approval）。
pub(crate) const MIGRATION_V8: &str =
    "ALTER TABLE messages ADD COLUMN kind TEXT NOT NULL DEFAULT 'text';";

/// v9：资产账本（需求 §7.6 / ADR 0013 D3）。
///
/// - `assets` 只存治理状态与文件引用，文件内容仍以文件系统为权威；
/// - `asset_refs` 记录引用信号（会话 / 需求 / 任务 / 命令），引用计数由事务维护；
/// - `asset_events` 只追加，作为「改过什么」的时间线；
/// - `trash_items` 增加 `asset_id`，把回收区与资产账本对齐（只加列，不重建表）。
pub(crate) const MIGRATION_V9: &str = r#"
CREATE TABLE IF NOT EXISTS assets (
    id            TEXT PRIMARY KEY,
    project_id    TEXT NOT NULL,
    session_id    TEXT,
    name          TEXT NOT NULL,
    path          TEXT NOT NULL,
    kind          TEXT NOT NULL CHECK(kind IN ('code','data','doc','script','binary','other')),
    state         TEXT NOT NULL CHECK(state IN ('scratch','artifact','archived','tombstone','deleted')),
    purpose       TEXT,
    size          INTEGER NOT NULL DEFAULT 0,
    content_hash  TEXT,
    ref_count     INTEGER NOT NULL DEFAULT 0,
    origin        TEXT NOT NULL CHECK(origin IN ('session','manual','import')),
    restorable    INTEGER NOT NULL DEFAULT 1,
    archived_at   INTEGER,
    deleted_at    INTEGER,
    purge_at      INTEGER,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_assets_project_state ON assets(project_id, state);
CREATE INDEX IF NOT EXISTS idx_assets_project_created ON assets(project_id, created_at);
CREATE INDEX IF NOT EXISTS idx_assets_session ON assets(session_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_assets_live_path
    ON assets(project_id, path) WHERE state != 'deleted';

CREATE TABLE IF NOT EXISTS asset_refs (
    id       TEXT PRIMARY KEY,
    asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    kind     TEXT NOT NULL CHECK(kind IN ('session','spec','task','command','message')),
    ref_id   TEXT NOT NULL,
    note     TEXT,
    at       INTEGER NOT NULL,
    UNIQUE(asset_id, kind, ref_id)
);
CREATE INDEX IF NOT EXISTS idx_asset_refs_asset ON asset_refs(asset_id);

CREATE TABLE IF NOT EXISTS asset_events (
    seq         INTEGER PRIMARY KEY AUTOINCREMENT,
    asset_id    TEXT NOT NULL,
    action      TEXT NOT NULL,
    detail_json TEXT,
    at          INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_asset_events_asset ON asset_events(asset_id, seq);
CREATE TRIGGER IF NOT EXISTS asset_events_no_update
BEFORE UPDATE ON asset_events
BEGIN SELECT RAISE(ABORT, 'asset_events is append-only'); END;
CREATE TRIGGER IF NOT EXISTS asset_events_no_delete
BEFORE DELETE ON asset_events
BEGIN SELECT RAISE(ABORT, 'asset_events is append-only'); END;

ALTER TABLE trash_items ADD COLUMN asset_id TEXT;
CREATE INDEX IF NOT EXISTS idx_trash_items_asset ON trash_items(asset_id);
"#;

/// v10：知识投影（需求 §9）。
///
/// - `kn_sources` 是源文档工作副本，永远可编辑；保存只标 `dirty=1`；
/// - `kn_snapshots` 是只读快照，部分唯一索引保证同一需求最多一个 `locked`；
/// - `kn_snapshot_docs` 冻结快照当时的文档内容（快照只读的实现基础）；
/// - `kn_cards` 是快照内的知识卡，`status != 'finalized'` 计入待裁定。
pub(crate) const MIGRATION_V10: &str = r#"
CREATE TABLE IF NOT EXISTS kn_sources (
    id           TEXT PRIMARY KEY,
    project_id   TEXT NOT NULL,
    spec_id      TEXT NOT NULL REFERENCES specs(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    path         TEXT,
    body         TEXT NOT NULL DEFAULT '',
    content_hash TEXT NOT NULL,
    dirty        INTEGER NOT NULL DEFAULT 0,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    UNIQUE(spec_id, name)
);
CREATE INDEX IF NOT EXISTS idx_kn_sources_spec ON kn_sources(spec_id);

CREATE TABLE IF NOT EXISTS kn_snapshots (
    id           TEXT PRIMARY KEY,
    project_id   TEXT NOT NULL,
    spec_id      TEXT NOT NULL REFERENCES specs(id) ON DELETE CASCADE,
    seq          INTEGER NOT NULL,
    status       TEXT NOT NULL CHECK(status IN ('locked','revoked','superseded')),
    content_hash TEXT NOT NULL,
    doc_count    INTEGER NOT NULL,
    claims_json  TEXT,
    author       TEXT NOT NULL,
    note         TEXT,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    UNIQUE(spec_id, seq)
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_kn_snapshots_one_locked
    ON kn_snapshots(spec_id) WHERE status = 'locked';
CREATE INDEX IF NOT EXISTS idx_kn_snapshots_project ON kn_snapshots(project_id, created_at);
CREATE INDEX IF NOT EXISTS idx_kn_snapshots_spec ON kn_snapshots(spec_id, seq);

CREATE TABLE IF NOT EXISTS kn_snapshot_docs (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    snapshot_id  TEXT NOT NULL REFERENCES kn_snapshots(id) ON DELETE CASCADE,
    source_id    TEXT NOT NULL,
    name         TEXT NOT NULL,
    path         TEXT,
    content_hash TEXT NOT NULL,
    body         TEXT NOT NULL,
    UNIQUE(snapshot_id, source_id)
);
CREATE INDEX IF NOT EXISTS idx_kn_snapshot_docs_snapshot ON kn_snapshot_docs(snapshot_id);

CREATE TABLE IF NOT EXISTS kn_cards (
    id              TEXT PRIMARY KEY,
    snapshot_id     TEXT NOT NULL REFERENCES kn_snapshots(id) ON DELETE CASCADE,
    title           TEXT NOT NULL,
    body            TEXT NOT NULL,
    status          TEXT NOT NULL CHECK(status IN ('finalized','draft','conflict','unknown')),
    provenance_json TEXT,
    created_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_kn_cards_snapshot ON kn_cards(snapshot_id);
"#;
