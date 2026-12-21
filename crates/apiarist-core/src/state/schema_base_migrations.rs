pub const SCHEMA_VERSION: i64 = 45;

/// 每张卡一条出处处理结果，不改变 W1 内容态或裁决。
pub(crate) const MIGRATION_V33: &str = r#"
CREATE TABLE IF NOT EXISTS kn_origin_checks (
    card_id TEXT PRIMARY KEY REFERENCES kn_cards(id) ON DELETE CASCADE,
    outcome TEXT NOT NULL CHECK(outcome IN ('gap','invalid','verified')),
    anchor_count INTEGER NOT NULL CHECK(anchor_count >= 0)
);
"#;

/// V0 基础表（幂等创建；新库直接建，旧库已存在则无变化）。
pub(crate) const BASE_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS schema_version (
    version    INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    provider_ref TEXT,
    model       TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    ended_at    TEXT,
    status      TEXT NOT NULL DEFAULT 'active'
);
CREATE TABLE IF NOT EXISTS messages (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    role       TEXT NOT NULL,
    content    TEXT NOT NULL,
    usage_json TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, id);
CREATE TABLE IF NOT EXISTS model_endpoints (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    base_url    TEXT NOT NULL,
    api_kind    TEXT NOT NULL DEFAULT 'openai_compatible',
    api_key_ref TEXT,
    models_json TEXT,
    is_default  INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL
);
"#;

/// 迁移台账：每版一行，`checksum` 为迁移 SQL 的 sha256，用于发现脚本被改动。
pub(crate) const MIGRATION_LEDGER: &str = r#"
CREATE TABLE IF NOT EXISTS schema_migrations (
    version    INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL,
    checksum   TEXT NOT NULL
);
"#;

pub(crate) const MIGRATION_V2: &str = "ALTER TABLE messages ADD COLUMN reasoning TEXT;";

pub(crate) const MIGRATION_V17: &str = "ALTER TABLE sessions ADD COLUMN auth_mode TEXT NOT NULL DEFAULT 'memory' CHECK(auth_mode IN ('confirm','memory','auto'));";

pub(crate) const MIGRATION_V18: &str = "ALTER TABLE scopes ADD COLUMN control_mode TEXT NOT NULL DEFAULT 'auto' CHECK(control_mode IN ('auto','human'));";

pub(crate) const MIGRATION_V19: &str = r#"
-- audit_events 是 append-only，回填历史行需要临时摘掉 no_update 触发器。
ALTER TABLE audit_events ADD COLUMN project_id TEXT;
DROP TRIGGER IF EXISTS audit_events_no_update;
UPDATE audit_events
SET project_id = (
    SELECT s.project_id
    FROM sessions s
    WHERE s.id = audit_events.session_id
)
WHERE project_id IS NULL;
CREATE TRIGGER IF NOT EXISTS audit_events_no_update BEFORE UPDATE ON audit_events
BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only');
END;
CREATE INDEX IF NOT EXISTS idx_audit_events_project ON audit_events(project_id, at);
"#;

/// v20：approval 卡的幂等键（§26.1 裁定「同一 approvalId 幂等、终态走 UPDATE 不追加新行」）。
/// requestId 是 v4 UUID（全局唯一），所以幂等键只需单列部分唯一索引：同一个 requestId
/// 只可能留下一行卡片消息，重复落库与内核重启后重放都落不进第二行；
/// 普通消息 `dedup_key IS NULL`，不受该索引约束。
pub(crate) const MIGRATION_V20: &str = r#"
ALTER TABLE messages ADD COLUMN dedup_key TEXT;
CREATE UNIQUE INDEX IF NOT EXISTS idx_messages_dedup
    ON messages(dedup_key) WHERE dedup_key IS NOT NULL;
"#;

/// v21：会话任务清单（plan）。§26.1 裁定 plan 是「会话级单例、全量替换，**不是消息**」，
/// 故不进 append-only 的 `messages`：每个会话最多一行，工具 `update_plan` 每次整表替换。
/// 会话流的 `kind="plan"` 卡由读路径（`session/load`）投影，不占消息表。
pub(crate) const MIGRATION_V21: &str = r#"
CREATE TABLE IF NOT EXISTS session_plan (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    items_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
"#;

/// v22：会话未读游标（#130）。`last_read_at` 记「客户端上次打开该会话的时刻」，
/// `session/list` 据此算 `unread_count`，会话列才亮得出真正没看过的条数。
/// 升级时把游标回填成 `updated_at` 而不是留 NULL——否则老库一升级，每条历史消息
/// 都会被算成未读，会话列瞬间全是红点。
pub(crate) const MIGRATION_V22: &str = "
ALTER TABLE sessions ADD COLUMN last_read_at TEXT;
UPDATE sessions SET last_read_at = updated_at WHERE last_read_at IS NULL;
";

/// v23：编排子任务执行单元。`kind` 声明执行方式（llm=模型补全 / command=跑 shell 命令或工具），
/// `command` 是 command 子任务的命令文本（llm 子任务为 NULL）。旧库回填 'llm'，
/// 保持既有「纯模型补全」语义不变。
pub(crate) const MIGRATION_V23: &str = "
ALTER TABLE tasks ADD COLUMN kind TEXT NOT NULL DEFAULT 'llm' CHECK(kind IN ('llm','command'));
ALTER TABLE tasks ADD COLUMN command TEXT;
";

/// v25：schedules 加 notify_session（定时面唤醒收件人固化，台账 D9b / D9 缺口补卡）。
/// 纯加列不重建表；旧行回填 NULL = 无收件人，收敛时走收件箱 + warn 兜底。
pub(crate) const MIGRATION_V25: &str = "ALTER TABLE schedules ADD COLUMN notify_session TEXT;";

/// v26：tasks 加 description（子任务正文）。
/// 纯加列不重建表；旧行回填 NULL，worker 侧回退用标题（语义不劣于旧行为）。
pub(crate) const MIGRATION_V26: &str = "ALTER TABLE tasks ADD COLUMN description TEXT;";

/// v27：scopes 加 isolation（编排级 worktree 隔离，ADR 0019 §3 遗留项）。
/// 纯加列不重建表；旧行回填 'none' = 保持接入前行为（worker 只写自己的交付目录）。
/// 取值 `none` | `worktree`，校验在 `Store::create_scope`，SQL 层不加 CHECK
/// （scopes.mode 等既有枚举列同样不在 SQL 层设限，口径一致）。
pub(crate) const MIGRATION_V27: &str =
    "ALTER TABLE scopes ADD COLUMN isolation TEXT NOT NULL DEFAULT 'none';";

/// v28：sessions 加 kind（会话出身，ADR 0020 §5 遗留项）。
///
/// 出身不能搭在 `name` 上：name 是展示字段，会被自动改名与用户改名改写，
/// 而「这是用户会话还是编排 worker 的执行会话」是结构事实。
/// 回填只认 `worker: ` 前缀——那是派发侧创建 worker 会话时写的唯一痕迹。
/// CHECK 让写错出身在落库时就失败，而不是等到有人按 kind 查询才发现。
pub(crate) const MIGRATION_V28: &str = "
ALTER TABLE sessions ADD COLUMN kind TEXT NOT NULL DEFAULT 'main'
    CHECK (kind IN ('main', 'worker'));
UPDATE sessions SET kind = 'worker' WHERE name LIKE 'worker: %';
";

pub(crate) const MIGRATION_V3: &str = "
ALTER TABLE sessions ADD COLUMN working_dir TEXT;
ALTER TABLE messages ADD COLUMN tool_json TEXT;
";

/// v4：治理最小表集（ADR 0013 D2/D3；字段草案见 R5/R6）。
/// 审计表只追加：触发器拒绝 UPDATE / DELETE（R3 建议 3）。
pub(crate) const MIGRATION_V4: &str = r#"
CREATE TABLE IF NOT EXISTS permission_grants (
    id         TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    kind       TEXT NOT NULL,              -- fs | exec | env | mcp
    scope      TEXT,                       -- fs：规范化路径前缀
    server     TEXT,                       -- mcp
    tool       TEXT,                       -- mcp
    created_at INTEGER NOT NULL,
    expires_at INTEGER,                    -- NULL = 随会话
    revoked_at INTEGER,
    source     TEXT,                       -- 对应 permission/request 的 requestId
    origin     TEXT NOT NULL               -- session | restore | optin
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_permission_grants_key
    ON permission_grants(session_id, kind, IFNULL(scope, ''), IFNULL(server, ''), IFNULL(tool, ''));
CREATE INDEX IF NOT EXISTS idx_permission_grants_session ON permission_grants(session_id);

CREATE TABLE IF NOT EXISTS write_intents (
    id            TEXT PRIMARY KEY,
    session_id    TEXT NOT NULL,
    path          TEXT NOT NULL,           -- 规范化绝对路径
    state         TEXT NOT NULL,           -- pending | committed | aborted
    baseline_hash TEXT,                    -- 写入前内容 hash（乐观写集）
    lease_until   INTEGER,                 -- 长任务 lease；NULL = 非 lease
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_write_intents_path ON write_intents(path);
CREATE INDEX IF NOT EXISTS idx_write_intents_session ON write_intents(session_id);

CREATE TABLE IF NOT EXISTS trash_items (
    id            TEXT PRIMARY KEY,
    session_id    TEXT NOT NULL,
    project_id    TEXT,
    original_path TEXT NOT NULL,
    stored_path   TEXT NOT NULL,
    kind          TEXT NOT NULL,           -- delete | overwrite | move
    size          INTEGER,
    hash          TEXT,                    -- 旧内容 hash
    deleted_at    INTEGER NOT NULL,
    expires_at    INTEGER NOT NULL,
    restored_at   INTEGER,
    approval      TEXT,                    -- inbox | session | auto
    audit_id      TEXT
);
CREATE INDEX IF NOT EXISTS idx_trash_items_session ON trash_items(session_id);
CREATE INDEX IF NOT EXISTS idx_trash_items_expires ON trash_items(expires_at);

CREATE TABLE IF NOT EXISTS audit_events (
    id          TEXT PRIMARY KEY,
    at          INTEGER NOT NULL,
    session_id  TEXT,
    action      TEXT NOT NULL,
    path        TEXT,
    approval    TEXT,
    hash_before TEXT,
    hash_after  TEXT,
    detail_json TEXT
);
CREATE INDEX IF NOT EXISTS idx_audit_events_at ON audit_events(at);
CREATE INDEX IF NOT EXISTS idx_audit_events_session ON audit_events(session_id, at);
CREATE TRIGGER IF NOT EXISTS audit_events_no_update
BEFORE UPDATE ON audit_events
BEGIN SELECT RAISE(ABORT, 'audit_events is append-only'); END;
CREATE TRIGGER IF NOT EXISTS audit_events_no_delete
BEFORE DELETE ON audit_events
BEGIN SELECT RAISE(ABORT, 'audit_events is append-only'); END;
"#;

/// v5：可调项 + 需求链路三张 Spec 表（ADR 0016 D4 / R11 §4）。
///
/// `requirement_links` 只做引用，不复制事实，也不是第二套任务状态库；
/// `kind` / `segment` 用 `CHECK` 枚举，避免自由字符串（R11 建议 2）。
pub(crate) const MIGRATION_V5: &str = r#"
CREATE TABLE IF NOT EXISTS settings (
    key        TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS specs (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    name       TEXT NOT NULL,
    status     TEXT NOT NULL CHECK(status IN ('draft','active','archived')),
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS spec_revisions (
    id           TEXT PRIMARY KEY,
    spec_id      TEXT NOT NULL REFERENCES specs(id) ON DELETE CASCADE,
    rev          INTEGER NOT NULL,
    source_path  TEXT,
    content_hash TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    UNIQUE(spec_id, rev)
);
CREATE INDEX IF NOT EXISTS idx_spec_revisions_spec ON spec_revisions(spec_id);

CREATE TABLE IF NOT EXISTS spec_requirements (
    id          TEXT PRIMARY KEY,
    spec_rev_id TEXT NOT NULL REFERENCES spec_revisions(id) ON DELETE CASCADE,
    key         TEXT NOT NULL,
    title       TEXT NOT NULL,
    acceptance  TEXT,
    UNIQUE(spec_rev_id, key)
);
CREATE INDEX IF NOT EXISTS idx_spec_requirements_rev ON spec_requirements(spec_rev_id);

CREATE TABLE IF NOT EXISTS requirement_links (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    req_id     TEXT NOT NULL REFERENCES spec_requirements(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK(kind IN ('session','message','task','audit','asset','inbox','checker')),
    ref_id     TEXT NOT NULL,
    segment    TEXT NOT NULL CHECK(segment IN ('intent','plan','execute','evidence','govern','change','asset','trace')),
    created_at INTEGER NOT NULL,
    UNIQUE(req_id, kind, ref_id)
);
CREATE INDEX IF NOT EXISTS idx_requirement_links_req ON requirement_links(req_id);
CREATE INDEX IF NOT EXISTS idx_requirement_links_segment ON requirement_links(segment);
"#;

/// v6：项目化。编排与界面都按项目隔离（15 §10），会话归属项目后
/// 「项目切换刷新全部区域」才有稳定口径。
pub(crate) const MIGRATION_V6: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    root_dir   TEXT,
    status     TEXT NOT NULL DEFAULT 'active' CHECK(status IN ('active','archived')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_projects_status ON projects(status, created_at);
"#;
