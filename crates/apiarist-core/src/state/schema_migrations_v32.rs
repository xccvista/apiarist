//! 状态库建表脚本：v32（覆盖前文件快照台账，D3 /rewind）。

/// v32：覆盖前文件快照台账（`file_snapshots`）。
///
/// - 一行一条「覆盖写前旧内容快照」登记，锚定登记时刻的 per-session 最大
///   `revision`（messages 表）——回滚按 revision 判定快照属不属被丢弃区间；
/// - `path` 是被覆盖文件的绝对路径，`snapshot_path` 是回收区里旧内容副本的
///   绝对路径（`archive_before_overwrite` 产物），还原 = 把后者拷回前者；
/// - 快照随回滚消费：`delete_messages_from` 同事务清掉 `revision >=` 目标行；
///   压缩（`replace_with_summary`）重开 revision 计数，同事务清空本表防错位；
/// - 只登记覆盖写；新建文件没有旧内容，不进本表（回滚只提示不删除）。
pub(crate) const MIGRATION_V32: &str = r#"
CREATE TABLE IF NOT EXISTS file_snapshots (
    id            TEXT PRIMARY KEY,
    session_id    TEXT NOT NULL,
    revision      INTEGER NOT NULL,
    path          TEXT NOT NULL,
    snapshot_path TEXT NOT NULL,
    created_at    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_file_snapshots_session ON file_snapshots(session_id, revision);
"#;
