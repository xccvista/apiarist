//! worktree 原语的真 git 端到端测试（spec §3 / W3 尾）。
//!
//! 单测只覆盖纯函数（`worktree::tests`），这里用现场 `git init` 的临时仓库验证
//! add / list / merge / remove 四个原语在真实 git 上的行为，以及两条安全边界：
//! 越权路径拒绝、冲突不误报成功。
//!
//! 原为单条 185 行巨型用例（测试评审报告 T4 违规），现按「一用例一行为」拆分：
//! 探测 / 首个编号与列表 / 干净合并 / 冲突回显 / 审批闭环 / 越权拒绝 / 移除保分支。
//!
//! **git 缺失时早退**：CI 与最小化环境不一定装 git，缺了不算失败（与运行时的
//! 降级口径一致，ADR 0019 D2），日志留一行说明即可。

use std::path::{Path, PathBuf};

use apiarist_core::approval;
use apiarist_core::state::Store;
use apiarist_core::worktree::{merge_request, naming, primitives, probe};

#[path = "support/git.rs"]
mod git_support;
use git_support::{commit_file, git_available, run, run_stdout};

/// 本文件全部用例的串行锁（理由同 orch_worktree_commit.rs：`APIARIST_DATA_DIR` 是
/// 进程级环境变量，worktree 落位由它推导，并发 set_var 会互相覆盖）。
/// 用 tokio::sync::Mutex：guard 要跨 `.await` 持有。
static DATA_DIR_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 夹具：现场 git init 的临时仓库 + 状态库 + 绑定项目；Drop 自动清理整棵目录树。
/// 每个用例独占一份，互不共享状态。
struct Fixture {
    base: PathBuf,
    repo: PathBuf,
    store: Store,
    project_id: String,
}

impl Fixture {
    /// 建夹具。调用方必须已持有 [`DATA_DIR_LOCK`]（内部会改写 APIARIST_DATA_DIR）。
    fn new(tag: &str) -> Self {
        let base =
            std::env::temp_dir().join(format!("apiarist-wt-git-{tag}-{}", uuid::Uuid::new_v4()));
        let data = base.join("data");
        let repo = base.join("repo");
        std::fs::create_dir_all(&data).expect("创建数据目录");
        std::fs::create_dir_all(&repo).expect("创建仓库目录");
        std::env::set_var("APIARIST_DATA_DIR", &data);

        run(&repo, &["init", "-q"]);
        // 把身份写进**仓库级**配置：内核的合并命令不带 `-c user.*`，且测试环境不应依赖
        // 用户全局 git 配置；worktree 共享同一份 config，合并因此也拿得到身份。
        run(
            &repo,
            &["config", "user.email", "worktree-test@example.com"],
        );
        run(&repo, &["config", "user.name", "Worktree Test"]);
        run(&repo, &["config", "commit.gpgsign", "false"]);
        commit_file(&repo, "readme.txt", "hello\n", "init");

        let store = Store::open(&data.join("state.db")).expect("打开状态库");
        let project = store
            .create_project(tag, Some(repo.to_str().expect("临时路径应为 UTF-8")))
            .expect("创建项目");
        Fixture {
            base,
            repo,
            store,
            project_id: project.id,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.base).ok();
    }
}

#[tokio::test]
async fn probe_sees_a_real_repo_as_available_and_clean() {
    if !git_available() {
        eprintln!("未检测到 git，跳过 worktree 端到端测试");
        return;
    }
    let _guard = DATA_DIR_LOCK.lock().await;
    let f = Fixture::new("probe");

    let probed = probe::probe_uncached(&f.store, &f.project_id)
        .await
        .expect("探测不应失败");
    assert!(
        probed.available,
        "真实 git 仓库应探测可用（reason={:?}）",
        probed.reason
    );
    assert_eq!(probed.dirty_count, 0, "刚提交完应是干净工作区");
}

#[tokio::test]
async fn first_worktree_takes_slot_one_and_lists_clean() {
    if !git_available() {
        eprintln!("未检测到 git，跳过 worktree 端到端测试");
        return;
    }
    let _guard = DATA_DIR_LOCK.lock().await;
    let f = Fixture::new("add");

    // 编号从 1 起，路径落在内核数据目录下、由命名规则生成。
    let add1 = primitives::add_worktree(&f.store, &f.project_id, Some("task-1"))
        .await
        .expect("新建第一个 worktree");
    assert_eq!(add1.worktree.branch, "apiarist/wt-1");
    assert!(add1.warnings.is_empty(), "干净基线不应有警告");
    assert_eq!(
        PathBuf::from(&add1.worktree.path),
        naming::worktree_path(&f.project_id, 1),
        "路径必须由内核命名规则生成"
    );
    assert!(Path::new(&add1.worktree.path).is_dir());

    let listed = primitives::list_worktrees(&f.store, &f.project_id)
        .await
        .expect("列出 worktree");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].branch, "apiarist/wt-1");
    assert!(!listed[0].dirty);
}

#[tokio::test]
async fn clean_merge_lands_on_mainline() {
    if !git_available() {
        eprintln!("未检测到 git，跳过 worktree 端到端测试");
        return;
    }
    let _guard = DATA_DIR_LOCK.lock().await;
    let f = Fixture::new("merge");

    let add = primitives::add_worktree(&f.store, &f.project_id, None)
        .await
        .expect("新建 worktree");
    let wt = PathBuf::from(&add.worktree.path);
    commit_file(&wt, "from-wt1.txt", "wt1\n", "wt1 work");

    let merged = primitives::merge_worktree(&f.store, &f.project_id, &add.worktree.path, "tester")
        .await
        .expect("合并脚本不应抛错");
    assert!(merged.ok, "干净合并应成功（error={:?}）", merged.error);
    assert!(merged.merge_commit.is_some());
    assert!(f.repo.join("from-wt1.txt").is_file(), "主线应看到合并结果");
}

#[tokio::test]
async fn conflicting_merge_reports_conflicted_files() {
    if !git_available() {
        eprintln!("未检测到 git，跳过 worktree 端到端测试");
        return;
    }
    let _guard = DATA_DIR_LOCK.lock().await;
    let f = Fixture::new("conflict");

    // 两侧改同一文件 → 冲突必须回显而不是报成功。
    let add = primitives::add_worktree(&f.store, &f.project_id, None)
        .await
        .expect("新建 worktree");
    let wt = PathBuf::from(&add.worktree.path);
    commit_file(&wt, "conflict.txt", "from-wt\n", "wt conflict");
    commit_file(&f.repo, "conflict.txt", "from-main\n", "main conflict");

    let conflict =
        primitives::merge_worktree(&f.store, &f.project_id, &add.worktree.path, "tester")
            .await
            .expect("冲突不是调用失败，应走回执");
    assert!(!conflict.ok, "冲突时不能报成功");
    assert!(
        conflict
            .conflicted_files
            .iter()
            .any(|file| file == "conflict.txt"),
        "应回显冲突文件：{:?}",
        conflict.conflicted_files
    );
}

#[tokio::test]
async fn merge_goes_through_approval_before_touching_mainline() {
    if !git_available() {
        eprintln!("未检测到 git，跳过 worktree 端到端测试");
        return;
    }
    let _guard = DATA_DIR_LOCK.lock().await;
    let f = Fixture::new("approve");

    let add = primitives::add_worktree(&f.store, &f.project_id, None)
        .await
        .expect("新建 worktree");
    let wt = PathBuf::from(&add.worktree.path);
    commit_file(&wt, "from-wt.txt", "wt\n", "wt work");

    // 申请只登记（主线不动）→ 重复申请复用同一条 → 人工批准 → 执行合并。
    let request = merge_request::request_merge(&f.store, &f.project_id, &add.worktree.path)
        .await
        .expect("登记合并申请");
    assert_eq!(request.state, "pending");
    assert_eq!(request.payload["action"], "worktree.merge");
    assert_eq!(request.payload["branch"], "apiarist/wt-1");
    let deduped = merge_request::request_merge(&f.store, &f.project_id, &add.worktree.path)
        .await
        .expect("重复申请");
    assert_eq!(deduped.id, request.id, "同一 worktree 的待决申请应复用");
    assert!(!f.repo.join("from-wt.txt").exists(), "未批准前不得执行合并");

    let decided = approval::decide(&f.store, &request.id, "approved", "tester")
        .await
        .expect("批准合并申请");
    assert!(decided.ok);
    assert_eq!(decided.effect["action"], "worktree.merge");
    assert_eq!(decided.effect["ok"], true);
    assert!(
        f.repo.join("from-wt.txt").is_file(),
        "批准后主线应看到合并结果"
    );
}

#[tokio::test]
async fn outside_paths_are_rejected_by_request_and_remove() {
    if !git_available() {
        eprintln!("未检测到 git，跳过 worktree 端到端测试");
        return;
    }
    let _guard = DATA_DIR_LOCK.lock().await;
    let f = Fixture::new("outside");

    // 越权路径拒绝：worktreePath 是本能力唯一的外部入参面，
    // 不在内核 worktree 根下的目录一律拒绝（申请与移除两个入口都要守）。
    let outside = f.base.join("outside");
    std::fs::create_dir_all(&outside).expect("创建外部目录");

    let err = merge_request::request_merge(
        &f.store,
        &f.project_id,
        outside.to_str().expect("临时路径应为 UTF-8"),
    )
    .await
    .expect_err("越权路径必须拒绝");
    assert!(
        err.to_string().contains("只能合并内核创建的 worktree"),
        "合并申请拒绝文案：{err}"
    );

    let err = primitives::remove_worktree(
        &f.store,
        &f.project_id,
        outside.to_str().expect("临时路径应为 UTF-8"),
    )
    .await
    .expect_err("越权路径必须拒绝");
    assert!(
        err.to_string().contains("只能移除内核创建的 worktree"),
        "移除拒绝文案应说明越权：{err}"
    );
}

#[tokio::test]
async fn removing_worktrees_keeps_branches_and_empties_the_list() {
    if !git_available() {
        eprintln!("未检测到 git，跳过 worktree 端到端测试");
        return;
    }
    let _guard = DATA_DIR_LOCK.lock().await;
    let f = Fixture::new("remove");

    let add1 = primitives::add_worktree(&f.store, &f.project_id, None)
        .await
        .expect("新建第一个 worktree");
    let add2 = primitives::add_worktree(&f.store, &f.project_id, None)
        .await
        .expect("新建第二个 worktree");
    let wt2 = PathBuf::from(&add2.worktree.path);

    // 正常移除：工作区删除、分支保留。
    let removed = primitives::remove_worktree(&f.store, &f.project_id, &add2.worktree.path)
        .await
        .expect("移除第二个 worktree");
    assert!(removed.branch_kept, "移除应回报分支保留");
    assert!(!wt2.exists(), "工作区目录应已删除");
    let branches = run_stdout(&f.repo, &["branch", "--list", "apiarist/wt-2"]);
    assert!(
        branches.contains("apiarist/wt-2"),
        "移除工作区不得删除分支（branch --list 输出：{branches}）"
    );

    primitives::remove_worktree(&f.store, &f.project_id, &add1.worktree.path)
        .await
        .expect("移除第一个 worktree");
    let left = primitives::list_worktrees(&f.store, &f.project_id)
        .await
        .expect("列出剩余 worktree");
    assert!(left.is_empty(), "全部移除后列表应为空");
}
