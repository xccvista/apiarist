//! O21 只保留来源定位，读取时回到消息表核验原文。
pub(super) const MIGRATION_V40: &str = r#"
CREATE TABLE IF NOT EXISTS requirement_sources (
 id TEXT PRIMARY KEY, project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
 session TEXT NOT NULL, message INTEGER NOT NULL, msg_rev INTEGER NOT NULL,
 digest TEXT NOT NULL, start INTEGER NOT NULL, end INTEGER NOT NULL,
 revision INTEGER NOT NULL DEFAULT 1, state TEXT NOT NULL DEFAULT 'pending',
 requirement TEXT, spec_rev TEXT,
 CHECK(start>=0 AND end>start),
 CHECK((state='proposed' AND requirement IS NOT NULL AND spec_rev IS NOT NULL)
    OR (state IN ('pending','ignored') AND requirement IS NULL AND spec_rev IS NULL)),
 UNIQUE(project,session,message,msg_rev,digest,start,end)
);
CREATE TABLE IF NOT EXISTS requirement_source_ops (
 project TEXT NOT NULL, op TEXT NOT NULL, payload TEXT NOT NULL,
 source TEXT NOT NULL REFERENCES requirement_sources(id) ON DELETE CASCADE,
 revision INTEGER NOT NULL, PRIMARY KEY(project,op)
);
"#;
