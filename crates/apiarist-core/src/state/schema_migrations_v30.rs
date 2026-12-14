//! 状态库建表脚本：v30（历史提交版本号，mcode 吸收点 C2）。

/// v30：messages 加 per-session 单调 `revision`（C2）。
///
/// - `revision` 是**会话内**单调递增的提交版本号（从 1 起），给下游增量同步
///   锚点：视图按 `WHERE revision > ?` 拉增量，不必全量重放；
/// - 存量行按 `id` 顺序回填（`ROW_NUMBER() OVER` 保证与现有 ORDER BY id 一致）；
/// - 新写入由 `add_message_typed` 统一赋值（`COALESCE(MAX(revision),0)+1`），
///   写后回读校验在写入路径内做（「落库即可信」）。
pub(crate) const MIGRATION_V30: &str = r#"
ALTER TABLE messages ADD COLUMN revision INTEGER;
UPDATE messages SET revision = t.rn FROM (
    SELECT id, ROW_NUMBER() OVER (PARTITION BY session_id ORDER BY id) AS rn
    FROM messages
) t WHERE messages.id = t.id;
CREATE INDEX IF NOT EXISTS idx_messages_session_revision
    ON messages(session_id, revision);
"#;
