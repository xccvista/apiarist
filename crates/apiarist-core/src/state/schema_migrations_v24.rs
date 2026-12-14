//! v24：编排 DAG（台账 D3）。下游 D4（调度门控）/ D7（人机决策）/ D9（推送唤醒）
//! 不再自带迁移，全部 DDL 由本版一次做完。单独成文件是因为
//! `schema_base_migrations.rs` 已逼近 300 行门禁，按 v7_v10 / v11_v16 先例拆分。

/// v24 四部分，顺序固定：
/// 1. `task_deps` 依赖边：`task_id` 是下游、`depends_on` 是上游；反向索引供 D4
///    的依赖门控按上游反查下游。
/// 2. **重建 `tasks` 表**——SQLite 的 CHECK 不可原地改，这次重建是唯一扩白名单的
///    机会：`kind` 扩 `human`（D7 人机决策节点）、`status` 扩 `awaiting_input`
///    （D7）与 `skipped`（D4 上游失败的传递不可达）；另加 `ask_json`（D7 的
///    问题与分支模板）与 `role`（D5 角色透传）两列。既有行**逐列等值搬移**，
///    新列回填 NULL，不改名、不加默认值。
/// 3. `scopes` 加 `notify_session`（D9 唤醒收件人；为空 → 进收件箱 + warn，
///    不再静默跳过）。单列可 ALTER。
/// 4. `wake_outbox` 推送唤醒外呼表（D9）：收敛时同事务落一行，幂等靠
///    `dedupe_key`；部分索引只圈未投递行。
pub(crate) const MIGRATION_V24: &str = r#"
CREATE TABLE IF NOT EXISTS task_deps (
    scope_id   TEXT NOT NULL,
    task_id    TEXT NOT NULL,   -- 下游
    depends_on TEXT NOT NULL,   -- 上游 task id
    PRIMARY KEY (task_id, depends_on)
);
CREATE INDEX IF NOT EXISTS idx_task_deps_upstream ON task_deps(depends_on);

CREATE TABLE tasks_v24 (
    id                  TEXT PRIMARY KEY,
    scope_id            TEXT NOT NULL REFERENCES scopes(id) ON DELETE CASCADE,
    project_id          TEXT NOT NULL,
    epoch               INTEGER NOT NULL DEFAULT 1,
    title               TEXT NOT NULL,
    model               TEXT,
    status              TEXT NOT NULL CHECK(status IN
        ('pending','running','awaiting','awaiting_input','paused','verifying','verified','failed','cancelled','skipped')),
    lease_until         INTEGER,
    budget_remaining_ms INTEGER,
    watchdog            TEXT NOT NULL DEFAULT 'normal' CHECK(watchdog IN ('normal','suspect','probe')),
    claim_json          TEXT,
    evidence_json       TEXT,
    verdict             TEXT CHECK(verdict IN ('verified','failed','pending')),
    artifacts_json      TEXT,
    parent_session_id   TEXT,
    kind                TEXT NOT NULL DEFAULT 'llm' CHECK(kind IN ('llm','command','human')),
    command             TEXT,
    ask_json            TEXT,
    role                TEXT,
    created_at          INTEGER NOT NULL,
    updated_at          INTEGER NOT NULL
);
INSERT INTO tasks_v24 (id, scope_id, project_id, epoch, title, model, status, lease_until,
                       budget_remaining_ms, watchdog, claim_json, evidence_json, verdict,
                       artifacts_json, parent_session_id, kind, command, created_at, updated_at)
SELECT id, scope_id, project_id, epoch, title, model, status, lease_until,
       budget_remaining_ms, watchdog, claim_json, evidence_json, verdict,
       artifacts_json, parent_session_id, kind, command, created_at, updated_at
FROM tasks;
DROP TABLE tasks;
ALTER TABLE tasks_v24 RENAME TO tasks;
CREATE INDEX IF NOT EXISTS idx_tasks_scope_status ON tasks(scope_id, status);
CREATE INDEX IF NOT EXISTS idx_tasks_project_status ON tasks(project_id, status);
CREATE INDEX IF NOT EXISTS idx_tasks_status_lease ON tasks(status, lease_until);

ALTER TABLE scopes ADD COLUMN notify_session TEXT;

CREATE TABLE IF NOT EXISTS wake_outbox (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    scope_id     TEXT NOT NULL,
    session_id   TEXT NOT NULL,          -- 收件人（解析后的 notify_session）
    reason       TEXT NOT NULL,          -- 'scope_terminal'（一期唯一取值）
    dedupe_key   TEXT NOT NULL UNIQUE,   -- 'wake-{scope_id}'，幂等靠它
    created_at   INTEGER NOT NULL,
    delivered_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_wake_outbox_pending ON wake_outbox(delivered_at) WHERE delivered_at IS NULL;
"#;
