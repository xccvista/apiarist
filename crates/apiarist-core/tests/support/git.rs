//! 集成测试共用的 git 夹具（被 `tests/*.rs` 以 `#[path]` 引入，本身不是测试目标）。
//!
//! 抽出来的理由：worktree 端到端测试要现场 `git init` 临时仓库，夹具（可用性探测 /
//! 跑 git / 提交文件）在多个测试二进制里逐字重复会漂移——尤其「清除 git 环境变量
//! 注入面」这一段，漏一处就会在 pre-commit 钩子内跑出「.git/index 不是目录」。

use std::path::Path;

/// git 可执行文件在不在。缺失时调用方应早退而不是失败（与运行时降级口径一致，ADR 0019 D2）。
pub fn git_available() -> bool {
    std::process::Command::new("git")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// 构造一条测试用 git 命令：统一身份与关闭签名（避免依赖全局配置），
/// 并清除 git 环境变量注入面。
fn git_command(dir: &Path, args: &[&str]) -> std::process::Command {
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.email=worktree-test@example.com",
            "-c",
            "user.name=Worktree Test",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args);
    // 清除 git 环境变量注入面：pre-commit 钩子会带 GIT_DIR / GIT_INDEX_FILE 等，
    // 它们会让 `git -C <dir>` 改去操作别的仓库（详见 git_exec.rs 同处注释）。
    for var in [
        "GIT_DIR",
        "GIT_INDEX_FILE",
        "GIT_WORK_TREE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_COMMON_DIR",
        "GIT_PREFIX",
    ] {
        cmd.env_remove(var);
    }
    cmd
}

/// 跑一条 git 命令并断言成功；统一带上测试用身份与关闭签名，避免依赖全局配置。
fn run_checked(dir: &Path, args: &[&str]) -> std::process::Output {
    let out = git_command(dir, args).output().expect("启动 git 子进程");
    assert!(
        out.status.success(),
        "git {args:?} 失败：{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

pub fn run(dir: &Path, args: &[&str]) {
    run_checked(dir, args);
}

/// 跑一条 git 命令并返回 stdout（查询类命令用，如 `branch --list`）；
/// 同样断言成功并清除环境变量注入面——查询命令绕开本夹具手写 Command 会漂移。
// 两个测试二进制（primitives_git / orch_worktree_commit）共用本夹具，
// 当前仅 primitives_git 用到查询；未用单元里属预期 dead code。
#[allow(dead_code)]
pub fn run_stdout(dir: &Path, args: &[&str]) -> String {
    String::from_utf8_lossy(&run_checked(dir, args).stdout).to_string()
}

/// 提交 `repo` 中指定文件（先 add 再 commit）。
pub fn commit_file(repo: &Path, name: &str, content: &str, message: &str) {
    std::fs::write(repo.join(name), content).expect("写文件");
    run(repo, &["add", name]);
    run(repo, &["commit", "-q", "-m", message]);
}
