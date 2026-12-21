use super::*;
use crate::knowledge::publication::{Authority, Current, Publications, Right};
use crate::knowledge::tree::Actor;
use crate::project_preview::Preview;
use crate::state::Store;
use crate::testkit::{temp_dir, TempDir};
use std::path::{Path, PathBuf};
use std::process::Command;

mod history;
mod history_reject;
mod publish;
mod staging;

pub(super) struct Fixture {
    _dir: TempDir,
    pub(super) store: Store,
    pub(super) project: String,
    pub(super) root: PathBuf,
}

pub(super) fn setup(marker: &str) -> Fixture {
    let dir = temp_dir("project-intake");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    let project = store.ensure_default_project().unwrap().id;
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
    Fixture {
        _dir: dir,
        store,
        project,
        root,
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
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

struct LocalAuthority<'a> {
    project: &'a str,
}

impl Authority for LocalAuthority<'_> {
    fn subject(&self) -> &str {
        "user"
    }
    fn actor(&self) -> Actor {
        Actor::User
    }
    fn allows(&self, project: &str, _: &str, right: Right<'_>) -> bool {
        project == self.project && right != Right::Repair
    }
}

pub(super) fn current(f: &Fixture, spec: &str) -> Current {
    let owner = LocalAuthority {
        project: &f.project,
    };
    Publications {
        store: &f.store,
        project: &f.project,
        spec,
        authority: &owner,
    }
    .current(None)
    .unwrap()
    .unwrap()
}

pub(super) fn count(f: &Fixture, table: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {table}");
    f.store.conn().query_row(&sql, [], |r| r.get(0)).unwrap()
}

pub(super) fn files(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

pub(super) fn preview(f: &Fixture, names: &[&str], history: bool) -> Preview {
    Preview::analyze_scope(&f.root, &files(names), history).unwrap()
}

pub(super) fn confirm_files(
    f: &Fixture,
    p: &Preview,
    key: &str,
    file_ids: &[usize],
    history_ids: &[usize],
) -> Result<Published> {
    confirm(
        &f.store,
        &f.project,
        p,
        Confirm {
            key,
            files: file_ids,
            history: history_ids,
        },
        |_, _| true,
    )
}
