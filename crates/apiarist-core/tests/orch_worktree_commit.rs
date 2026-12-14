//! 编排 worktree 隔离的收尾原语端到端（v27 / ADR 0019 §3 遗留项）。
//!
//! 覆盖四件事，全部跑在真实 git 仓库上：
//!
//! 1. [`changed_files`] 是「真改了代码」的客观证据——已跟踪改动与未跟踪新文件都要出现；
//! 2. [`commit_worktree`] 把改动落成分支提交，工作区干净时是 no-op 而不是错误；
//! 3. **只提交不合并**：未批准前主线看不到改动（ADR 0019 D6）；
//! 4. 仓库配了会失败的 pre-commit 钩子时，内核的记账提交仍要落地（见文件末用例）。
//!
//! 为什么值得单开一个二进制：`APIARIST_DATA_DIR` 是进程级环境变量，而 worktree 落位由它
//! 推导；与 `primitives_git.rs` 共用一个二进制会让两条测试并发改写同一个变量。
//!
//! 但**单开二进制只挡住了跨文件**：同一文件内的用例默认仍是并发跑的，两条都改写
//! `APIARIST_DATA_DIR` 就会互相覆盖——表现为「移除 worktree 失败」这类看似随机的红。
//! 所以文件内再用 [`DATA_DIR_LOCK`] 显式串行（见该常量文档）。
//!
//! git 缺失时早退，与运行时降级口径一致（ADR 0019 D2）。

use std::path::PathBuf;

use apiarist_core::state::Store;
use apiarist_core::worktree::{changed_files, commit_worktree, primitives};

#[path = "support/git.rs"]
mod git_support;
use git_support::{commit_file, git_available, run};

/// 本文件全部用例的串行锁。
///
/// 每个用例都要 `set_var("APIARIST_DATA_DIR", ...)`，而 worktree 落位经
/// `worktree::naming::worktrees_root` → `paths::data_dir()` 读这个**进程级**变量。
/// 并发跑时后设置的会覆盖先设置的，先跑的那条随后按别人的 data_dir 去找自己的
/// worktree，于是失败在看似无关的收尾断言上。
///
/// 用 `tokio::sync::Mutex` 而不是 `std::sync::Mutex`：guard 要跨 `.await` 持有，
/// std 的 guard 不是 `Send`，放进 `#[tokio::test]` 的 future 里编译不过。
static DATA_DIR_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn task_worktree_changes_are_evidenced_and_committed_not_merged() {
    if !git_available() {
        eprintln!("未检测到 git，跳过 worktree 隔离收尾测试");
        return;
    }
    let _guard = DATA_DIR_LOCK.lock().await;

    let base = std::env::temp_dir().join(format!("apiarist-wt-orch-{}", uuid::Uuid::new_v4()));
    let data = base.join("data");
    let repo = base.join("repo");
    std::fs::create_dir_all(&data).expect("创建数据目录");
    std::fs::create_dir_all(&repo).expect("创建仓库目录");
    std::env::set_var("APIARIST_DATA_DIR", &data);

    run(&repo, &["init", "-q"]);
    // 身份由 commit_worktree 自带的 `-c user.*` 给出；这里只关掉签名，
    // 避免全局配置里的 gpgsign 让内核代发提交失败。
    run(&repo, &["config", "commit.gpgsign", "false"]);
    commit_file(&repo, "readme.txt", "hello\n", "init");

    let store = Store::open(&data.join("state.db")).expect("打开状态库");
    let project = store
        .create_project("wt-orch", Some(repo.to_str().expect("临时路径应为 UTF-8")))
        .expect("创建项目");
    let add = primitives::add_worktree(&store, &project.id, Some("task-9"))
        .await
        .expect("为任务建 worktree");
    let wt = PathBuf::from(&add.worktree.path);

    // 干净工作区：取证为空，提交是 no-op（返回 None 而不是错误）。
    assert!(changed_files(&wt).await.is_empty(), "干净工作区不应有证据");
    let nothing = commit_worktree(&store, &project.id, &wt, "task-9", "orch: 空")
        .await
        .expect("干净工作区提交应是 no-op");
    assert!(nothing.is_none(), "无改动时不应产生提交");

    // 改一个已跟踪文件 + 新建一个未跟踪文件：两者都要进证据。
    std::fs::write(wt.join("readme.txt"), "changed\n").expect("改已跟踪文件");
    std::fs::write(wt.join("added.rs"), "fn main() {}\n").expect("新建文件");
    let files = changed_files(&wt).await;
    let names: Vec<&str> = files.iter().filter_map(|f| f["name"].as_str()).collect();
    assert!(
        names.contains(&"readme.txt"),
        "已跟踪改动应进证据：{names:?}"
    );
    assert!(
        names.contains(&"added.rs"),
        "未跟踪新文件应进证据：{names:?}"
    );

    let commit = commit_worktree(&store, &project.id, &wt, "task-9", "orch: 任务改动")
        .await
        .expect("提交不应抛错")
        .expect("有改动时应产生提交");
    assert!(!commit.is_empty(), "应拿到提交后的 HEAD");
    assert!(changed_files(&wt).await.is_empty(), "提交后工作区应干净");

    // 只提交不合并：主线工作区看不到改动（合并须人工批准，ADR 0019 D6）。
    assert!(
        !repo.join("added.rs").exists(),
        "未批准合并前主线不得看到新文件"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("readme.txt")).expect("读主线文件"),
        "hello\n",
        "主线文件不得被任务改动覆盖"
    );

    primitives::remove_worktree(&store, &project.id, &add.worktree.path)
        .await
        .expect("移除 worktree");
    std::fs::remove_dir_all(&base).ok();
}

/// 仓库配了**必然失败**的 pre-commit 钩子时，内核的记账提交仍要成功。
///
/// 真实事故（2026-12-08 试点）：apiarist 仓 `core.hooksPath=.githooks`，钩子跑全套 cargo
/// 门禁要数分钟，把 worktree 收尾提交拖过 30s 超时掐断——worker 明明改了代码，
/// 产出却永远停在暂存区，主线永远拿不到。
#[cfg(unix)]
#[tokio::test]
async fn commit_survives_a_failing_pre_commit_hook() {
    use std::os::unix::fs::PermissionsExt;

    if !git_available() {
        eprintln!("未检测到 git，跳过钩子抗性测试");
        return;
    }
    let _guard = DATA_DIR_LOCK.lock().await;

    let base = std::env::temp_dir().join(format!("apiarist-wt-hook-{}", uuid::Uuid::new_v4()));
    let data = base.join("data");
    let repo = base.join("repo");
    std::fs::create_dir_all(&data).expect("创建数据目录");
    std::fs::create_dir_all(&repo).expect("创建仓库目录");
    std::env::set_var("APIARIST_DATA_DIR", &data);

    run(&repo, &["init", "-q"]);
    run(&repo, &["config", "commit.gpgsign", "false"]);
    // 初始提交要在装钩子**之前**完成：钩子装了之后连人工提交都会失败。
    commit_file(&repo, "readme.txt", "hello\n", "init");

    let hooks = repo.join("hooks");
    std::fs::create_dir_all(&hooks).expect("创建钩子目录");
    let mut hook = hooks.join("pre-commit");
    std::fs::write(&mut hook, "#!/bin/sh\necho 'gate boom' >&2\nexit 1\n")
        .expect("写入必然失败的钩子");
    std::fs::set_permissions(&mut hook, std::fs::Permissions::from_mode(0o755))
        .expect("钩子必须可执行，否则 git 会静默跳过");
    run(&repo, &["config", "core.hooksPath", "hooks"]);

    let store = Store::open(&data.join("state.db")).expect("打开状态库");
    let project = store
        .create_project("wt-hook", Some(repo.to_str().expect("临时路径应为 UTF-8")))
        .expect("创建项目");
    let add = primitives::add_worktree(&store, &project.id, Some("task-hook"))
        .await
        .expect("为任务建 worktree");
    let wt = PathBuf::from(&add.worktree.path);

    std::fs::write(wt.join("feature.rs"), "fn main() {}\n").expect("写入任务产出");
    let commit = commit_worktree(&store, &project.id, &wt, "task-hook", "orch: 钩子抗性")
        .await
        .expect("钩子失败不得让内核提交失败")
        .expect("有改动时应产生提交");
    assert!(!commit.is_empty(), "应拿到提交后的 HEAD");
    assert!(
        changed_files(&wt).await.is_empty(),
        "提交后工作区应干净，产出没有卡在暂存区"
    );

    primitives::remove_worktree(&store, &project.id, &add.worktree.path)
        .await
        .expect("移除 worktree");
    std::fs::remove_dir_all(&base).ok();
}
