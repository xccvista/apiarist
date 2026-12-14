//! 状态库测试公用辅助。

#![cfg(test)]

pub(crate) use crate::testkit::TempDir;

/// 临时目录守卫（crate 级 `testkit::TempDir`，Drop 自动清理）。
pub(super) fn temp_dir() -> TempDir {
    crate::testkit::temp_dir("state-test")
}

/// 表是否存在（迁移与 schema 测试共用）。
pub(super) fn table_exists(conn: &rusqlite::Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        rusqlite::params![name],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .unwrap_or(false)
}

pub(super) fn sample_pack(id: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "name": "软件交付",
        "version": "1.0.0",
        "industry": "软件",
        "summary": "从需求到验收",
        "entities": [["需求", ["状态"]]],
        "lifecycle": [["设计", "文档", "需求确认"]],
        "flows": [["迭代", "每日", ["计划", "执行"], "交付包"]],
        "artifact": {"format": "md", "sections": ["目标", "验收"]},
        "evidence": [["测试", "exit=0", "机器"]],
        "claims": [["假设", "未知", "冲突", "RTM"]],
        "gates": [["测试通过", "阻断"]],
        "checkers": [["clippy", "lint", "构建", "机械"]],
        "sources": [["仓库", "只读"]],
        "surfaces": [["看板", "编排页", true]],
        "permissions": [["fs", "询问", true, false]],
    })
}
