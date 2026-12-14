//! search 测试公共设施：真实 temp 目录夹具 + 工具接线测试用的 ToolEnv 装配。

use crate::permission::Broker;
use crate::state::Store;
use crate::tools::{Sandbox, ToolEnv};
use std::path::Path;
use tokio::sync::mpsc;

/// 唯一命名的 temp 根目录（RAII 守卫，Drop 自动清理）。
pub(super) fn temp_root() -> crate::testkit::TempDir {
    crate::testkit::temp_dir("search-test")
}

pub(super) fn temp_store(root: &Path) -> Store {
    Store::open(&root.join("state").join("apiarist.db")).unwrap()
}

/// 工具测试专用 ToolEnv 装配（与 fs/tests/common.rs 同款，跨模块不共享测试夹具）。
pub(super) fn tool_env<'a>(
    root: &Path,
    wd: &Path,
    broker: &'a Broker,
    out_tx: &'a mpsc::Sender<String>,
    store: &'a Store,
    audit_only: bool,
) -> ToolEnv<'a> {
    ToolEnv {
        session_id: "s1",
        working_dir: wd.to_path_buf(),
        sandbox: Sandbox {
            workspaces_root: root.join("workspaces"),
            session_dirs: vec![wd.to_path_buf()],
            trash_root: root.join("trash"),
        },
        broker,
        out_tx,
        mcp: None,
        store,
        audit_only,
        orch_task_id: None,
        orch_scope_id: None,
    }
}

/// 写入多文件树夹具：
/// - src/app.rs / src/util.rs：普通源码（needle 命中）
/// - src/crlf.rs：CRLF 行尾文件（needle 命中）
/// - .env：敏感文件（needle 命中，恒排除）
/// - ignored.txt：被 .gitignore 命中（needle 命中）
/// - node_modules/pkg/index.js：依赖目录（needle 命中，恒排除）
/// - .gitignore：排除 ignored.txt 与 build/
pub(super) fn write_fixture(root: &std::path::Path) {
    std::fs::write(root.join(".gitignore"), "ignored.txt\nbuild/\n").unwrap();
    let src = root.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("app.rs"), "fn main() {\n    needle here\n}\n").unwrap();
    std::fs::write(src.join("util.rs"), "no match\nneedle again\n").unwrap();
    std::fs::write(src.join("crlf.rs"), "line one\r\nneedle crlf\r\n").unwrap();
    std::fs::write(root.join(".env"), "API_KEY=needle-secret\n").unwrap();
    std::fs::write(root.join("ignored.txt"), "needle ignored\n").unwrap();
    let nm = root.join("node_modules").join("pkg");
    std::fs::create_dir_all(&nm).unwrap();
    std::fs::write(nm.join("index.js"), "needle dep\n").unwrap();
}
