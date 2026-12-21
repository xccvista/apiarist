//! dispatch 测试：project/intake/retain|confirm|status 与快照复核。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use serde_json::{json, Value};
use tokio::sync::watch;

use super::project_intake::dispatch_project_intake;
use super::UNHANDLED;
use crate::endpoint::{App, AppConfig};
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::orchestrator::Orchestrator;
use crate::permission::Broker;
use crate::project_preview::Preview;
use crate::state::Store;
use crate::testkit::{temp_dir, TempDir};

mod edge;
mod retract;

fn test_app(store: Arc<Store>) -> Arc<App> {
    let models = Arc::new(ModelManager::new(store.clone()));
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(McpRegistry::with_store(
        vec![],
        broker.clone(),
        Some(store.clone()),
    ));
    let (shutdown_tx, _shutdown_rx) = watch::channel(false);
    let runtime = crate::agent::AgentRuntime::new(
        store.clone(),
        models.clone(),
        broker.clone(),
        mcp.clone(),
        crate::agent::ProviderOverrides::default(),
    );
    let orch = Orchestrator::with_workers(store.clone(), runtime.clone());
    Arc::new(App {
        store,
        orch,
        models,
        config: AppConfig::default(),
        token: "test".into(),
        runs: std::sync::Mutex::new(std::collections::HashMap::new()),
        broker,
        mcp,
        shutdown: shutdown_tx,
        runtime,
    })
}

struct Fixture {
    _dir: TempDir,
    app: Arc<App>,
    root: PathBuf,
    project: String,
}

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.join(".git-no-config"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn fixture(marker: &str) -> Fixture {
    let dir = temp_dir("project-intake-rpc");
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    let root = dir.join("repo");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q"]);
    std::fs::write(root.join("README.md"), "old full doc body").unwrap();
    std::fs::write(root.join("src.rs"), "fn main() {}\n").unwrap();
    git(&root, &["add", "."]);
    git(
        &root,
        &[
            "commit",
            "-q",
            "-m",
            &format!("旧需求曾要求只导出当前页 {marker}"),
        ],
    );
    let canonical = root.canonicalize().unwrap();
    let project = store
        .create_project("接入测试", canonical.to_str())
        .unwrap()
        .id;
    Fixture {
        _dir: dir,
        app: test_app(store),
        root,
        project,
    }
}

fn call(f: &Fixture, method: &str, params: Value) -> Value {
    let frame = dispatch_project_intake(&f.app, method, &params, json!(1));
    serde_json::from_str(&frame).unwrap()
}

fn count(f: &Fixture, table: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {table}");
    f.app
        .store
        .conn()
        .query_row(&sql, [], |row| row.get(0))
        .unwrap()
}

fn file_claims(preview: &Preview, ids: &[usize]) -> Vec<Value> {
    ids.iter()
        .map(|&id| {
            let source = &preview.sources()[id - 1];
            json!({ "index": id, "path": source.path, "digest": source.digest() })
        })
        .collect()
}

fn history_claims(preview: &Preview, ids: &[usize]) -> Vec<Value> {
    ids.iter()
        .map(|&id| {
            let item = &preview.history()[id - 1];
            json!({ "index": id, "commit": item.commit, "subject": item.subject })
        })
        .collect()
}

#[tokio::test]
async fn retain_history_rpc_keeps_only_pending_rows_and_status_lists_them() {
    let f = fixture("MARKER_RPC_RETAIN");
    let preview = Preview::analyze_scope(&f.root, &[], true).unwrap();
    let params = json!({
        "projectId": f.project,
        "root": preview.root(),
        "selectedHistory": history_claims(&preview, &[1]),
    });

    let out = call(&f, "project/intake/retain", params.clone());

    assert!(out.get("error").is_none(), "{out}");
    let entries = out["result"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["commit"], preview.history()[0].commit);
    let again = call(&f, "project/intake/retain", params);
    assert!(again.get("error").is_none(), "{again}");
    assert_eq!(again["result"]["entries"][0]["id"], entries[0]["id"]);
    assert_eq!(count(&f, "kn_project_history"), 1);
    let status = call(
        &f,
        "project/intake/status",
        json!({ "projectId": f.project }),
    );
    let pending = status["result"]["pendingHistory"].as_array().unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0]["id"], entries[0]["id"]);
    let other = call(&f, "project/intake/status", json!({"projectId":"default"}));
    assert!(other["result"]["pendingHistory"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(count(&f, "specs"), 0);
    assert_eq!(count(&f, "kn_releases"), 0);
    assert_eq!(count(&f, "kn_project_sources"), 0);
}

#[tokio::test]
async fn confirm_rpc_publishes_selected_current_files_and_reuses_on_retry() {
    let f = fixture("MARKER_RPC_CONFIRM");
    let preview =
        Preview::analyze_scope(&f.root, &["README.md".into(), "src.rs".into()], true).unwrap();
    let params = json!({
        "projectId": f.project,
        "root": preview.root(),
        "selectedFiles": file_claims(&preview, &[2, 1]),
        "selectedHistory": history_claims(&preview, &[1]),
    });

    let first = call(&f, "project/intake/confirm", params.clone());

    assert!(first.get("error").is_none(), "{first}");
    let published = &first["result"]["published"];
    let release = published["release"].as_str().unwrap().to_string();
    assert_eq!(published["changed"], true);
    assert_eq!(count(&f, "kn_releases"), 1);
    assert_eq!(count(&f, "kn_project_sources"), 2);
    assert_eq!(count(&f, "kn_project_history"), 1);

    let second = call(&f, "project/intake/confirm", params);

    assert!(second.get("error").is_none(), "{second}");
    assert_eq!(second["result"]["published"]["release"], release.as_str());
    assert_eq!(second["result"]["published"]["changed"], false);
    assert_eq!(count(&f, "kn_releases"), 1);
    assert_eq!(count(&f, "kn_project_history"), 1);
}

#[tokio::test]
async fn confirm_rpc_rejects_changed_file_before_writing() {
    let f = fixture("MARKER_RPC_CHANGED");
    let preview =
        Preview::analyze_scope(&f.root, &["README.md".into(), "src.rs".into()], true).unwrap();
    let params = json!({
        "projectId": f.project,
        "root": preview.root(),
        "selectedFiles": file_claims(&preview, &[1, 2]),
        "selectedHistory": history_claims(&preview, &[1]),
    });
    std::fs::write(f.root.join("README.md"), "new full doc body").unwrap();

    let out = call(&f, "project/intake/confirm", params);

    assert!(
        out["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("来源已变化，请重新分析"),
        "{out}"
    );
    assert_eq!(count(&f, "specs"), 0);
    assert_eq!(count(&f, "kn_releases"), 0);
    assert_eq!(count(&f, "kn_project_sources"), 0);
    assert_eq!(count(&f, "kn_project_history"), 0);
}

#[tokio::test]
async fn intake_rpc_rejects_empty_or_duplicate_claims_without_writing() {
    let f = fixture("MARKER_RPC_BAD");
    let preview = Preview::analyze_scope(&f.root, &[], true).unwrap();
    let duplicate = call(
        &f,
        "project/intake/retain",
        json!({
            "projectId": f.project,
            "root": preview.root(),
            "selectedHistory": [
                history_claims(&preview, &[1])[0].clone(),
                history_claims(&preview, &[1])[0].clone(),
            ],
        }),
    );
    assert!(
        duplicate["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("重复历史编号"),
        "{duplicate}"
    );

    let empty = call(
        &f,
        "project/intake/confirm",
        json!({ "projectId": f.project, "root": preview.root(), "selectedFiles": [] }),
    );
    assert!(
        empty["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("请选择要保存的当前资料"),
        "{empty}"
    );
    assert_eq!(count(&f, "kn_project_history"), 0);
    assert_eq!(count(&f, "kn_releases"), 0);
    assert_eq!(
        dispatch_project_intake(&f.app, "project/other", &json!({}), json!(9)),
        UNHANDLED
    );
}
