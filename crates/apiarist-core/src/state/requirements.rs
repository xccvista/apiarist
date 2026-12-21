//! 需求聚合表（ADR 0037 / v44）：需求、修订、轮次、决定与 Spec 条目桥接。
//!
//! 只增表，不改 `specs` / `spec_requirements` / `requirement_links`。

/// v44：需求生命周期与验收决定第一批表集。
pub(super) const MIGRATION_V44: &str = r#"
CREATE TABLE IF NOT EXISTS requirements (
  id               TEXT PRIMARY KEY,
  project_id       TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  code             TEXT NOT NULL,
  title            TEXT NOT NULL,
  status           TEXT NOT NULL CHECK(status IN ('initiated','in_progress','pending_acceptance','closed','archived')),
  current_revision INTEGER NOT NULL DEFAULT 1,
  current_round    INTEGER NOT NULL DEFAULT 1,
  upstream_id      TEXT REFERENCES requirements(id),
  created_at       INTEGER NOT NULL,
  updated_at       INTEGER NOT NULL,
  UNIQUE(project_id, code)
);
CREATE INDEX IF NOT EXISTS idx_requirements_project ON requirements(project_id);
CREATE INDEX IF NOT EXISTS idx_requirements_upstream ON requirements(upstream_id);

CREATE TABLE IF NOT EXISTS requirement_revisions (
  requirement_id TEXT NOT NULL REFERENCES requirements(id) ON DELETE CASCADE,
  revision       INTEGER NOT NULL,
  goal           TEXT NOT NULL DEFAULT '',
  acceptance     TEXT NOT NULL DEFAULT '',
  created_at     INTEGER NOT NULL,
  PRIMARY KEY(requirement_id, revision)
);

CREATE TABLE IF NOT EXISTS requirement_rounds (
  requirement_id TEXT NOT NULL REFERENCES requirements(id) ON DELETE CASCADE,
  round          INTEGER NOT NULL,
  revision       INTEGER NOT NULL,
  status         TEXT NOT NULL CHECK(status IN ('open','pending_acceptance','accepted','returned','aborted')),
  submitted_at   INTEGER,
  decided_at     INTEGER,
  PRIMARY KEY(requirement_id, round)
);

CREATE TABLE IF NOT EXISTS requirement_decisions (
  id                TEXT PRIMARY KEY,
  requirement_id    TEXT NOT NULL REFERENCES requirements(id) ON DELETE CASCADE,
  revision          INTEGER NOT NULL,
  round             INTEGER NOT NULL,
  decision          TEXT NOT NULL CHECK(decision IN ('confirm','submit','accept','return','terminate','archive','revise')),
  actor             TEXT NOT NULL,
  actor_source      TEXT NOT NULL CHECK(actor_source IN ('default','server')),
  channel           TEXT NOT NULL CHECK(channel IN ('chat_card','inbox','industry')),
  expected_revision INTEGER NOT NULL,
  expected_round    INTEGER NOT NULL,
  payload           TEXT,
  created_at        INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_requirement_decisions_req ON requirement_decisions(requirement_id, created_at);

CREATE TABLE IF NOT EXISTS requirement_spec_links (
  spec_requirement_id TEXT PRIMARY KEY REFERENCES spec_requirements(id) ON DELETE CASCADE,
  requirement_id      TEXT NOT NULL REFERENCES requirements(id) ON DELETE CASCADE,
  created_at          INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_requirement_spec_links_req ON requirement_spec_links(requirement_id);
"#;
