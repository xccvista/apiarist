//! industry 测试公共设施：临时库与样例包。

use crate::state::Store;
use serde_json::{json, Value};

pub(super) fn setup() -> (crate::testkit::TempDir, Store) {
    let dir = crate::testkit::temp_dir("ind-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    (dir, store)
}

pub(super) fn sample(id: &str) -> Value {
    json!({
        "id": id,
        "name": "软件交付",
        "version": "1.0.0",
        "industry": "软件",
        "summary": "从需求到验收",
        "entities": [["需求", ["状态"]]],
        "lifecycle": [["设计", "文档", "需求确认"]],
        "flows": [["迭代", "每日", ["计划"], "交付包"]],
        "artifact": {"format": "md"},
        "evidence": [["测试", "exit=0", "机器"]],
        "claims": [["假设", "未知", "冲突", "RTM"]],
        "gates": [["测试通过", "阻断"]],
        "checkers": [["clippy", "lint", "构建", "机械"]],
        "sources": [["仓库", "只读"]],
        "surfaces": [["看板", "编排页", true]],
        "permissions": [["fs", "询问", true, false]],
        "generatedTools": [{"name": "保留扩展字段"}],
    })
}
