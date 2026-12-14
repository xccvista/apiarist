//! capability 测试公共设施：临时库与能力登记。

use super::super::*;
use crate::state::{CapabilityInput, Store};
use crate::testkit::TempDir;
use serde_json::Value;

pub(super) fn setup() -> (Store, TempDir) {
    let dir = crate::testkit::temp_dir("cap-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    (store, dir)
}

pub(super) fn register(store: &Store, kind: &str, id: &str, manifest: Value) {
    validate_manifest(kind, &manifest).unwrap();
    store
        .register_capability(CapabilityInput {
            kind,
            id,
            name: "测试能力",
            version: Some("0.1.0"),
            description: Some("desc"),
            scope: "user",
            project_id: None,
            path: None,
            manifest: &manifest,
            triggers: &["报告".into()],
            source: "local",
        })
        .unwrap();
}
