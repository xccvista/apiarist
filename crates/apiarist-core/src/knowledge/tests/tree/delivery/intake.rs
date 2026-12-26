//! 实际请求验证：项目来源发布后，历史待复核说明不得进入提供方收到的请求。
use super::*;
use crate::knowledge::publication::{Authority, Publications, Right};
use crate::knowledge::tree::Actor;
use crate::project_intake::{confirm, pending_history, Confirm};
use crate::project_preview::Preview;
use std::path::Path;
use std::process::Command;

const MARKER: &str = "HISTORY_ONLY_SECRET_MARKER";

struct Local;
impl Authority for Local {
    fn subject(&self) -> &str {
        "user"
    }
    fn actor(&self) -> Actor {
        Actor::User
    }
    fn allows(&self, _: &str, _: &str, right: Right<'_>) -> bool {
        right != Right::Repair
    }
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
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn project_intake_history_never_reaches_provider_request() {
    let f = Case::new();
    let repo = f.dir.join("intake-repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("README.md"), "old full doc body").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", &format!("旧需求 {MARKER}")]);
    let names = vec!["README.md".to_owned()];
    let p = Preview::analyze_scope(&repo, &names, true).unwrap();
    assert!(p.history()[0].subject.contains(MARKER));

    let out = confirm(
        &f.store,
        "default",
        &p,
        Confirm {
            key: "quick",
            files: &[1],
            history: &[1],
        },
        |_, _| true,
    )
    .unwrap();
    let cur = Publications {
        store: &f.store,
        project: "default",
        spec: &out.spec,
        authority: &Local,
    }
    .current(None)
    .unwrap()
    .unwrap();
    let primary = cur
        .catalog
        .nodes
        .iter()
        .find(|(_, node)| node.parent.is_none())
        .map(|(id, _)| id.clone())
        .unwrap();
    let references: Vec<_> = cur
        .catalog
        .nodes
        .keys()
        .filter(|id| **id != primary)
        .cloned()
        .collect();
    let grant = json!({
        "specId": out.spec,
        "stamp": cur.stamp,
        "primary": primary,
        "references": references,
        "sources": [],
        "sentences": [],
        "budgetBytes": 8192
    });

    let body = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let mut sink = Sink::open(&f, None).await;
            sink.bind(grant);
            sink.send().await.unwrap();
            sink.received()
        });

    let raw = body.to_string();
    assert!(
        !raw.contains(MARKER),
        "history leaked into provider request"
    );
    assert!(
        !raw.contains("旧需求"),
        "history subject leaked into request"
    );
    assert_eq!(pending_history(&f.store, "default").unwrap().len(), 1);
}
