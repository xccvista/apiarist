//! worktree：git 探测（ADR 0019 D2）。
//!
//! 三条硬约束：
//!
//! 1. **固定 argv、不经 shell**（见 [`super::git_exec`] 的模块文档）；
//! 2. **每条命令独立超时**，失败即降级或如实报错，不重试；
//! 3. **降级是正常返回值，不是异常**：三种仓库状态降级（git 未安装 / 根目录缺失 /
//!    非仓库）走 [`ProbeOutcome::degraded`]；只有「git 根本跑不起来」这类操作性
//!    故障才向上抛错，由 RPC 层转成中文错误帧。
//!
//! 探测**不入启动关键路径**：启动只做能力位注册（零外部调用），探测由 RPC 与
//! 视图展开时触发（ADR 0019 D1 / D2）。

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;

use super::git_exec::{
    git, git_err_message, project_root, GitErr, GIT_TIMEOUT, T_STATUS, T_VERSION,
};
use super::probe_parse::{count_status_lines, first_line};
use super::types::{DegradedReason, ProbeOutcome};
use crate::state::Store;
use crate::sync_ext::MutexExt;

/// 缓存 TTL：探测是派生态，30s 内重复展开治理抽屉不必再跑五条 git。
const CACHE_TTL: Duration = Duration::from_secs(30);

/// 进程内缓存：`project_id → (探测时刻, 结果)`。
///
/// **只在内存、不落库**：真相源是仓库本身，落库就会与仓库漂移（ADR 0019 D7）。
/// 失效钩子见 [`invalidate`]。
static CACHE: LazyLock<Mutex<HashMap<String, (Instant, ProbeOutcome)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 探测一个项目的 git 可用性；命中未过期缓存时不再跑 git。
pub async fn probe(store: &Store, project_id: &str) -> Result<ProbeOutcome> {
    if let Some(hit) = cached(project_id) {
        return Ok(hit);
    }
    let outcome = probe_uncached(store, project_id).await?;
    Ok(remember(project_id, outcome))
}

/// 不带缓存的探测：原语执行前后需要真实读数时走这条。
pub async fn probe_uncached(store: &Store, project_id: &str) -> Result<ProbeOutcome> {
    let Some(root) = project_root(store, project_id)? else {
        anyhow::bail!("该项目未配置根目录，无法探测 git");
    };
    let root_str = root.display().to_string();

    // ① 根目录存在性：不靠 git 报错来推断，直接判目录，避免把「目录没了」
    //    误报成「不是仓库」。
    if !root.is_dir() {
        return Ok(ProbeOutcome::degraded(
            root_str,
            DegradedReason::RootMissing,
        ));
    }
    // ② git 是否安装：只有「找不到可执行文件」才算未安装，其余启动故障如实上抛。
    if let Err(e) = git(None, &["--version"], T_VERSION).await {
        if let GitErr::NotFound = e {
            return Ok(ProbeOutcome::degraded(
                root_str,
                DegradedReason::GitNotInstalled,
            ));
        }
        return Err(anyhow::anyhow!(git_err_message(e)));
    }
    // ③ 是否 git 工作树。非零退出或输出不是 `true` → 非仓库。
    let inside = git(
        Some(&root),
        &["rev-parse", "--is-inside-work-tree"],
        GIT_TIMEOUT,
    )
    .await
    .map_err(|e| anyhow::anyhow!(git_err_message(e)))?;
    if !inside.ok() || inside.stdout.trim() != "true" {
        return Ok(ProbeOutcome::degraded(
            root_str,
            DegradedReason::NotARepository,
        ));
    }
    // ④⑤ 分支与基线 commit。unborn 分支（刚 init、零提交）上二者都非零退出且无输出，
    //     `None` 是合法状态而不是失败（ADR 0019 D2）。
    let branch = first_line_of(
        git(
            Some(&root),
            &["symbolic-ref", "--short", "HEAD"],
            GIT_TIMEOUT,
        )
        .await,
    );
    let head = first_line_of(git(Some(&root), &["rev-parse", "HEAD"], GIT_TIMEOUT).await);
    // ⑥ 工作区是否干净 + 改动条数（ADR 0019 D5 的脏基线回执要用）。
    let dirty_count = match git(Some(&root), &["status", "--porcelain"], T_STATUS).await {
        Ok(out) if out.ok() => count_status_lines(&out.stdout),
        Ok(out) => {
            log::warn!(
                "git status --porcelain 非零退出（按干净处理）：{}",
                out.stderr
            );
            0
        }
        Err(e) => {
            log::warn!("git status 探测失败（按干净处理）：{}", git_err_message(e));
            0
        }
    };
    Ok(ProbeOutcome::ready(root_str, branch, head, dirty_count))
}

/// 单行命令的结果 → 首行非空输出。启动级失败只告警不抛错：分支与基线读不到
/// 不影响「这个项目可用 worktree 隔离」这个结论。
fn first_line_of(res: Result<super::git_exec::GitOut, GitErr>) -> Option<String> {
    match res {
        Ok(out) if out.ok() => first_line(&out.stdout),
        Ok(out) => {
            log::warn!("读取分支/基线时 git 非零退出：{}", out.stderr);
            None
        }
        Err(e) => {
            log::warn!("读取分支/基线时 git 调用失败：{}", git_err_message(e));
            None
        }
    }
}

/// 失效钩子：任何 worktree 原语执行后、`project/rebind-dir` 改根后、能力位启停后调用。
/// 进程重启自然失效。
pub fn invalidate(project_id: &str) {
    CACHE.lock_recover().remove(project_id);
}

/// 全量失效：测试用，也用于「项目被删除」这类全局变更。
pub fn invalidate_all() {
    CACHE.lock_recover().clear();
}

fn cached(project_id: &str) -> Option<ProbeOutcome> {
    CACHE
        .lock_recover()
        .get(project_id)
        .filter(|(at, _)| at.elapsed() < CACHE_TTL)
        .map(|(_, outcome)| outcome.clone())
}

fn remember(project_id: &str, outcome: ProbeOutcome) -> ProbeOutcome {
    CACHE
        .lock_recover()
        .insert(project_id.to_string(), (Instant::now(), outcome.clone()));
    outcome
}
