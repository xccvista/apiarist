//! 项目级角色目录表（ADR 0038 / v43）。
//!
//! 内置四角色按项目 seed 副本；旧全局键值 `orch.roleBindings` 不动，兼容读取。

/// v43：项目级角色目录。只增表，不改旧表。
pub(super) const MIGRATION_V43: &str = r#"
CREATE TABLE IF NOT EXISTS project_roles (
  id          TEXT PRIMARY KEY,
  project_id  TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name        TEXT NOT NULL,
  model       TEXT NOT NULL DEFAULT '',
  prompt      TEXT NOT NULL,
  enabled     INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
  revision    INTEGER NOT NULL DEFAULT 1,
  source      TEXT NOT NULL CHECK(source IN ('builtin','custom','copied')),
  builtin_key TEXT,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  UNIQUE(project_id, name),
  UNIQUE(project_id, builtin_key)
);
CREATE INDEX IF NOT EXISTS idx_project_roles_project ON project_roles(project_id);
"#;
