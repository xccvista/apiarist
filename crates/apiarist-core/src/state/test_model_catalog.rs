//! 模型目录对账（v45）：/models 发现结果与目录 diff、退役通知、旧库导入与增量查询。

use super::*;
use crate::catalog::{CatalogProfile, ModelMeta};
use crate::provider::ModelDescriptor;
use std::collections::HashMap;

fn temp_store() -> (crate::testkit::TempDir, Store) {
    let dir = crate::testkit::temp_dir("model-catalog-test");
    let store = Store::open(&dir.join("apiarist.db")).expect("打开状态库");
    (dir, store)
}

fn seed_endpoint(store: &Store, id: &str, models: &[&str], is_default: bool) {
    let owned: Vec<String> = models.iter().map(|m| m.to_string()).collect();
    store
        .upsert_endpoint(EndpointInput {
            id,
            name: id,
            base_url: "http://127.0.0.1:1/v1",
            api_kind: "openai_compatible",
            api_key_ref: None,
            models: &owned,
            make_default: is_default,
        })
        .expect("写入端点");
}

fn descriptor(id: &str, ctx: u32, state: &str) -> ModelDescriptor {
    ModelDescriptor {
        id: id.to_string(),
        context_window: Some(ctx),
        vision: Some(true),
        tool_calling: Some(true),
        reasoning: Some(true),
        reasoning_efforts: vec!["low".into(), "high".into()],
        state: Some(state.to_string()),
    }
}

fn profile(max_concurrency: usize, replaced_by: &[&str]) -> CatalogProfile {
    CatalogProfile {
        max_concurrency: Some(max_concurrency),
        replaced_by: replaced_by.iter().map(|s| s.to_string()).collect(),
        ..CatalogProfile::default()
    }
}

/// 2026-12-21 真实切换样本：端点原有旧清单，/models 实际只剩新模型与替代模型。
#[test]
fn switching_deployment_retires_old_model_and_adds_replacements() {
    let (_dir, store) = temp_store();
    seed_endpoint(
        &store,
        "local-lan",
        &["qwen3.8-27b", "qwen4-35b-a3b-iq8r"],
        true,
    );
    let discovered = vec![
        descriptor("qwen4-35b-a3b-iq8r", 262_144, "resident"),
        descriptor("nemochonk-nano", 1_048_576, "cold"),
    ];
    let profiles = HashMap::from([
        ("qwen4-35b-a3b-iq8r".to_string(), profile(2, &[])),
        ("nemochonk-nano".to_string(), profile(1, &[])),
        (
            "qwen3.8-27b".to_string(),
            profile(1, &["qwen4-35b-a3b-iq8r", "nemochonk-nano"]),
        ),
    ]);

    let outcome = store
        .reconcile_catalog("local-lan", Some(&discovered), &profiles, &[])
        .expect("对账应成功");

    assert_eq!(outcome.retired, vec!["qwen3.8-27b".to_string()]);
    assert_eq!(outcome.added, vec!["nemochonk-nano".to_string()]);
    assert_eq!(
        outcome.changed,
        vec!["qwen4-35b-a3b-iq8r".to_string()],
        "旧库导入的 qwen4 观测从空补齐为 changed"
    );
    assert!(outcome.revision > 0);

    let entries = store.catalog_entries_for("local-lan").expect("读目录");
    let old = entries
        .iter()
        .find(|e| e.model == "qwen3.8-27b")
        .expect("退役条目应保留在目录里");
    assert!(!old.is_active(), "旧模型应标记为 retired");
    assert!(old.retired_at.is_some());
    assert_eq!(
        old.profile.replaced_by,
        vec![
            "qwen4-35b-a3b-iq8r".to_string(),
            "nemochonk-nano".to_string()
        ],
        "替代关系是一对多数组"
    );
    let nano = entries
        .iter()
        .find(|e| e.model == "nemochonk-nano")
        .expect("新模型应入目录");
    assert!(nano.is_active());
    assert_eq!(nano.meta.context_window, Some(1_048_576));
    assert_eq!(nano.meta.state.as_deref(), Some("cold"));

    // 端点行上的模型清单同步为 active 集合（旧模型被移除）。
    let row = store
        .get_endpoint("local-lan")
        .expect("读端点")
        .expect("端点存在");
    assert_eq!(row.models, vec!["qwen4-35b-a3b-iq8r", "nemochonk-nano"]);

    // 通知里退役条目带 replacedBy，且 revision 可增量取回。
    let notices = store.catalog_changes(None, 50).expect("读通知");
    let retired_notice = notices
        .iter()
        .find(|n| n.kind == crate::catalog::CHANGE_RETIRED)
        .expect("应有退役通知");
    assert_eq!(retired_notice.model, "qwen3.8-27b");
    assert_eq!(
        retired_notice.replaced_by,
        vec![
            "qwen4-35b-a3b-iq8r".to_string(),
            "nemochonk-nano".to_string()
        ]
    );
    let empty_since = store
        .catalog_changes(Some(outcome.revision), 50)
        .expect("增量查询");
    assert!(
        empty_since.is_empty(),
        "无新变更时 sinceRevision 增量应为空"
    );
}

#[test]
fn reconcile_is_idempotent_when_deployment_is_unchanged() {
    let (_dir, store) = temp_store();
    seed_endpoint(&store, "ep", &["m1"], true);
    let discovered = vec![descriptor("m1", 262_144, "resident")];
    let first = store
        .reconcile_catalog("ep", Some(&discovered), &HashMap::new(), &[])
        .expect("首次对账");
    assert_eq!(
        first.changed,
        vec!["m1".to_string()],
        "旧库静态清单导入时元数据为空，首次发现补齐观测记为 changed"
    );
    assert!(first.added.is_empty() && first.retired.is_empty());

    let second = store
        .reconcile_catalog("ep", Some(&discovered), &HashMap::new(), &[])
        .expect("第二次对账");
    assert!(second.is_empty(), "部署未变时不应产生变更: {second:?}");
    assert_eq!(second.revision, first.revision, "幂等对账不得推进 revision");
}

#[test]
fn newly_appearing_model_emits_model_added_after_initial_sync() {
    let (_dir, store) = temp_store();
    seed_endpoint(&store, "ep", &["m1"], true);
    let initial = vec![descriptor("m1", 262_144, "resident")];
    let r1 = store
        .reconcile_catalog("ep", Some(&initial), &HashMap::new(), &[])
        .expect("初始对账")
        .revision;

    let next = vec![
        descriptor("m1", 262_144, "resident"),
        descriptor("m2", 262_144, "cold"),
    ];
    let outcome = store
        .reconcile_catalog("ep", Some(&next), &HashMap::new(), &[])
        .expect("新增模型对账");
    assert_eq!(outcome.added, vec!["m2".to_string()]);
    assert!(outcome.retired.is_empty() && outcome.changed.is_empty());
    assert!(outcome.revision > r1);
    let notices = store.catalog_changes(Some(r1), 10).expect("增量通知");
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].kind, crate::catalog::CHANGE_ADDED);
    assert_eq!(notices[0].model, "m2");
    let row = store.get_endpoint("ep").expect("读端点").expect("端点存在");
    assert_eq!(row.models, vec!["m1", "m2"]);
}

#[test]
fn failed_discovery_keeps_active_models_and_only_applies_declared_retire() {
    let (_dir, store) = temp_store();
    seed_endpoint(&store, "ep", &["m1", "m2"], true);
    let discovered = vec![
        descriptor("m1", 262_144, "resident"),
        descriptor("m2", 262_144, "cold"),
    ];
    store
        .reconcile_catalog("ep", Some(&discovered), &HashMap::new(), &[])
        .expect("首次对账");

    let profiles = HashMap::from([("m2".to_string(), profile(1, &["m1"]))]);
    let outcome = store
        .reconcile_catalog("ep", None, &profiles, &["m2".to_string()])
        .expect("发现失败时的对账");
    assert_eq!(outcome.retired, vec!["m2".to_string()]);
    assert!(outcome.added.is_empty());

    let entries = store.catalog_entries_for("ep").expect("读目录");
    let m1 = entries.iter().find(|e| e.model == "m1").expect("m1 仍在");
    assert!(m1.is_active(), "发现失败不得把未声明的模型误判退役");
    let m2 = entries
        .iter()
        .find(|e| e.model == "m2")
        .expect("m2 仍在目录");
    assert!(!m2.is_active(), "显式退役声明仍要生效");
    assert_eq!(m2.profile.replaced_by, vec!["m1".to_string()]);

    let row = store.get_endpoint("ep").expect("读端点").expect("端点存在");
    assert_eq!(row.models, vec!["m1"]);
}

#[test]
fn observation_and_profile_changes_emit_model_changed_notices() {
    let (_dir, store) = temp_store();
    seed_endpoint(&store, "ep", &["m1"], true);
    let first = vec![descriptor("m1", 262_144, "cold")];
    let r1 = store
        .reconcile_catalog("ep", Some(&first), &HashMap::new(), &[])
        .expect("首次对账")
        .revision;

    // 观测变化：窗口与 cold → resident。
    let second = vec![descriptor("m1", 1_048_576, "resident")];
    let outcome = store
        .reconcile_catalog("ep", Some(&second), &HashMap::new(), &[])
        .expect("观测变化对账");
    assert_eq!(outcome.changed, vec!["m1".to_string()]);
    assert!(outcome.revision > r1);
    let entry = &store.catalog_entries_for("ep").expect("读目录")[0];
    assert_eq!(entry.meta.context_window, Some(1_048_576));
    assert_eq!(entry.meta.state.as_deref(), Some("resident"));

    // 画像变化：并发上限写入。
    let profiles = HashMap::from([("m1".to_string(), profile(4, &[]))]);
    let outcome = store
        .reconcile_catalog("ep", Some(&second), &profiles, &[])
        .expect("画像变化对账");
    assert_eq!(outcome.changed, vec!["m1".to_string()]);
    let notices = store.catalog_changes(Some(r1), 20).expect("增量通知");
    assert!(
        notices
            .iter()
            .all(|n| n.kind == crate::catalog::CHANGE_CHANGED && n.model == "m1"),
        "增量通知应只含两次 model_changed: {notices:?}"
    );
}

#[test]
fn declared_retire_for_unknown_model_records_retired_stub_without_restoring() {
    let (_dir, store) = temp_store();
    seed_endpoint(&store, "ep", &["m1"], true);
    let profiles = HashMap::from([("old".to_string(), profile(1, &["m1"]))]);
    // 即使 /models 仍报告 old（部署端尚未摘除），声明退役后也不得恢复为 active。
    let discovered = vec![
        descriptor("m1", 8192, "resident"),
        descriptor("old", 8192, "cold"),
    ];
    let outcome = store
        .reconcile_catalog("ep", Some(&discovered), &profiles, &["old".to_string()])
        .expect("对账");
    assert_eq!(outcome.retired, vec!["old".to_string()]);
    let entries = store.catalog_entries_for("ep").expect("读目录");
    let old = entries
        .iter()
        .find(|e| e.model == "old")
        .expect("应有退役存根");
    assert!(!old.is_active());
    assert_eq!(old.profile.replaced_by, vec!["m1".to_string()]);
    let row = store.get_endpoint("ep").expect("读端点").expect("端点存在");
    assert_eq!(row.models, vec!["m1"]);
}

#[test]
fn legacy_import_keeps_meta_empty_until_discovery() {
    let (_dir, store) = temp_store();
    seed_endpoint(&store, "ep", &["legacy-a"], true);
    let outcome = store
        .reconcile_catalog("ep", None, &HashMap::new(), &[])
        .expect("仅画像对账");
    assert!(outcome.is_empty());
    let entries = store.catalog_entries_for("ep").expect("读目录");
    assert_eq!(entries.len(), 1);
    assert!(entries[0].is_active());
    assert_eq!(entries[0].model, "legacy-a");
    assert_eq!(entries[0].meta, ModelMeta::default());
}
