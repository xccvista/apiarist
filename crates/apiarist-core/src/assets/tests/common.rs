//! assets 测试公共设施。

use crate::state::Store;
use crate::testkit::TempDir;
use std::path::Path;

pub(super) fn setup() -> (TempDir, Store, std::path::PathBuf) {
    let root = crate::testkit::temp_dir("asset-test");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let store = Store::open(&data.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    (root, store, workspace)
}

pub(super) fn write(path: &Path, body: &str) {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(path, body).unwrap();
}
