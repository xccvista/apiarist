//! 知识测试：本文件只声明子模块与共享夹具，不含用例
//! （规范 §2：用例按职责落 snapshot / cards / links / source / verdict）。

use super::*;
use crate::state::Store;

mod cards;
mod links;
mod provenance;
mod snapshot;
mod source;
mod tree;
mod verdict;

fn setup() -> (crate::testkit::TempDir, Store, String) {
    let dir = crate::testkit::temp_dir("kn-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    let project = store.ensure_default_project().unwrap();
    let spec = store.create_spec(&project.id, "需求 A").unwrap();
    (dir, store, spec.id)
}
