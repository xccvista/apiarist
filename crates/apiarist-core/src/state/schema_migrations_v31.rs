//! 状态库建表脚本：v31（工作态账本 MVP，mcode 吸收点 D2）。

/// v31：编排 scope 的工作态账本（`work_ledger`）。
///
/// - 一行一条「修正 / 约束 / 未决问题 / 上下文缺口」，按 scope 隔离；
/// - `seq` 是 scope 内单调序号（写入时 `COALESCE(MAX(seq),0)+1`），注入 worker
///   提示词时按它排序，保证稳定前缀；
/// - 状态机 `active → closed / superseded`：关账不删行，留痕可回查；
/// - `kind` / `status` 用 CHECK 词表兜底，写入侧另有一层前置校验（报错更可读）。
pub(crate) const MIGRATION_V31: &str = r#"
CREATE TABLE IF NOT EXISTS work_ledger (
    id            TEXT PRIMARY KEY,
    scope_id      TEXT NOT NULL,
    kind          TEXT NOT NULL CHECK(kind IN ('correction','constraint','open_question','context_gap')),
    content       TEXT NOT NULL,
    status        TEXT NOT NULL DEFAULT 'active' CHECK(status IN ('active','closed','superseded')),
    superseded_by TEXT,
    close_reason  TEXT,
    seq           INTEGER NOT NULL,
    created_at    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_work_ledger_scope ON work_ledger(scope_id, status, seq);
"#;
