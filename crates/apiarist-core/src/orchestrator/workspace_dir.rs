//! 编排 worker 的交付目录结构化（isolation=none 路径）。
//!
//! 代码类任务（isolation=worktree）已有结构化路径 `<data_dir>/worktrees/<projectId>/wt-<n>`；
//! 非代码类任务原先落在 `workspaces/<session-uuid>/`，主会话无法按轮次追溯产物。
//! 本模块对齐 worktree 风格：`<data_dir>/workspaces/<projectId>/<日期>-<时分秒>-t<NNN>[-<slug>]/`，
//! `ls` 即按时间序看到每轮 worker 的交付。
//!
//! 编号项目内单调（整数口径，仿 [`crate::worktree::naming::next_index`]）；占坑用
//! `fs::create_dir` 的原子性——撞号重扫重试，耗尽如实报错，**不静默回落** uuid 目录
//! （回落会让「交付没落在可预期位置」看起来像成功，与 dispatch 的 worktree 准备
//! 失败处理同理由）。存量 `workspaces/<uuid>` 目录不受影响。

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{bail, Context as _, Result};
use serde_json::json;

use crate::audit::{self, AuditEvent};
use crate::state::Store;
use crate::sync_ext::MutexExt;

/// slug 片段长度上限（按 char 截断，避免字节截断撕碎 UTF-8）。
const MAX_SLUG_CHARS: usize = 24;
/// 同秒并发派发下占坑的重扫上限；耗尽按执行失败处理。
const ALLOC_ATTEMPTS: u32 = 8;

/// 交付目录编号分配的流程级锁。
///
/// 内核单进程（kernel.pid 保单实例），把 `allocate_under` 的「扫编号 → create_dir
/// 占坑」临界区串行化即可消除同秒并发派发的撞号：slug 不同时两个同编号分配各自
/// create_dir 都成功，`AlreadyExists` 拦不住（实测 t001/t001 重号）。`allocate_under`
/// 全同步 fs、无 .await，持 std 锁安全；毒化恢复用 `lock_recover`（本仓惯例）。
static ALLOC_LOCK: Mutex<()> = Mutex::new(());

/// 项目的 workspace 根：`<数据根>/workspaces/<project-id>`。
///
/// 数据根取**状态库所在目录**（[`Store::data_dir`]）而非 `paths::data_dir()`：
/// 生产形态两者同一处（`~/.apiarist`），但交付目录必须与引用它的状态库同根——
/// 测试把库开在临时目录时，交付目录也落在临时目录，不碰真实数据目录、
/// 也不用改进程级环境变量。
pub(crate) fn project_root(store: &Store, project_id: &str) -> PathBuf {
    store.data_dir().join("workspaces").join(project_id)
}

/// 任务标题 → 目录名单段安全的 slug；清洗后为空则返回空串（整体省略后缀）。
///
/// 分隔符（空白/控制字符/路径与 shell 敏感字符/`.`）一律折叠为 `-`，
/// `.` 参与折叠是为了杜绝 `..` 段；首尾 `-` 修剪。
pub(crate) fn slug_from_title(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        let sep = c.is_whitespace()
            || c.is_control()
            || matches!(
                c,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '.'
            );
        if sep {
            if !out.is_empty() && !out.ends_with('-') {
                out.push('-');
            }
        } else {
            out.push(c);
        }
    }
    out.chars()
        .take(MAX_SLUG_CHARS)
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// 既有目录名里的下一个编号：按**整数** max+1，空集从 1 起。
///
/// 编号段固定在目录名第三个 `-` 分段（`<日期>-<时分秒>-t<NNN>[-slug]`）；
/// 只认这一位，防止 slug 里 `t` 加数字的词元污染编号（整数口径同
/// `worktree::naming::next_index`：`t3` 与 `t12` 并存时字符串序会算错）。
pub(crate) fn next_round_index(names: impl Iterator<Item = String>) -> u32 {
    names
        .filter_map(|n| {
            n.split('-')
                .nth(2)
                .and_then(|seg| seg.strip_prefix('t'))
                .and_then(|rest| rest.parse::<u32>().ok())
        })
        .max()
        .map_or(1, |m| m.saturating_add(1))
}

/// 时间戳 + 编号 + slug → 一轮交付的目录名。slug 为空则省略后缀。
pub(crate) fn round_dir_name(stamp: &str, index: u32, slug: &str) -> String {
    let head = format!("{stamp}-t{index:03}");
    if slug.is_empty() {
        head
    } else {
        format!("{head}-{slug}")
    }
}

/// 在指定根下占坑一个轮次目录：扫编号 → `create_dir` 原子占坑。
///
/// `create_dir` 对已存在目录报 `AlreadyExists`，撞号（同秒并发被抢）即重扫重试；
/// 其他 IO 错误与重试耗尽都如实上抛，不静默回落。
pub(crate) fn allocate_under(root: &Path, stamp: &str, slug: &str) -> Result<PathBuf> {
    // 串行化扫编号与占坑：同秒并发分配不再算出同一编号（见 ALLOC_LOCK）。
    let _guard = ALLOC_LOCK.lock_recover();
    for _ in 0..ALLOC_ATTEMPTS {
        let names = list_dir_names(root)?;
        let index = next_round_index(names.into_iter());
        let candidate = root.join(round_dir_name(stamp, index, slug));
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(anyhow::Error::new(e).context("创建交付目录失败")),
        }
    }
    bail!("交付目录编号占坑 {ALLOC_ATTEMPTS} 次仍冲突，请重试派发")
}

fn list_dir_names(root: &Path) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let rd = std::fs::read_dir(root).with_context(|| format!("读取目录失败 {}", root.display()))?;
    for entry in rd {
        let entry = entry.context("读取目录项失败")?;
        if let Some(name) = entry.file_name().to_str() {
            out.push(name.to_string());
        }
    }
    Ok(out)
}

/// 为一个任务分配交付目录：建项目根 → 占坑 → 落审计（对齐 worktree.add 先例，
/// 主会话可经审计追溯每轮目录的归属任务）。
pub(crate) fn allocate(
    store: &Store,
    project_id: &str,
    task_id: &str,
    title: &str,
) -> Result<PathBuf> {
    let root = project_root(store, project_id);
    std::fs::create_dir_all(&root)
        .with_context(|| format!("创建项目 workspace 根失败 {}", root.display()))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let path = allocate_under(&root, &stamp, &slug_from_title(title))?;
    let mut ev = AuditEvent::new(None, "workspace.allocate");
    ev.path = Some(path.display().to_string());
    ev.detail = Some(json!({
        "projectId": project_id,
        "taskId": task_id,
        "path": path.display().to_string(),
    }));
    audit::record(store, ev);
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_keeps_cjk_and_dashes() {
        assert_eq!(slug_from_title("走查-行业页"), "走查-行业页");
    }

    #[test]
    fn slug_folds_separators_and_trims() {
        assert_eq!(slug_from_title("../evil/name"), "evil-name");
        assert_eq!(slug_from_title("a  b\tc"), "a-b-c");
        assert_eq!(slug_from_title("..."), "");
        assert_eq!(slug_from_title("  "), "");
        assert_eq!(slug_from_title("r|s?t"), "r-s-t");
    }

    #[test]
    fn slug_truncates_by_chars_and_trims_tail_dash() {
        let long = "aaaaaaaaaaaaaaaaaaaaaaaaaaaabbbb";
        let s = slug_from_title(long);
        assert_eq!(s.chars().count(), MAX_SLUG_CHARS);
        // 截断后若以 '-' 结尾必须修剪（这里构造恰好截在词中间，验证不撕 UTF-8）
        assert!(!s.ends_with('-'));
        let dashy = slug_from_title(&"ab-cd".repeat(10));
        assert!(!dashy.ends_with('-'));
    }

    #[test]
    fn next_index_empty_starts_at_one() {
        assert_eq!(next_round_index(Vec::<String>::new().into_iter()), 1);
    }

    #[test]
    fn next_index_uses_integer_max_not_string_order() {
        let names = vec![
            "20261209-133401-t003-x".to_string(),
            "20261209-134000-t012-y".to_string(),
        ];
        assert_eq!(next_round_index(names.into_iter()), 13);
    }

    #[test]
    fn next_index_ignores_slug_tokens_and_stray_names() {
        // slug 里 t9 不得污染编号：只认第三个分段
        let names = vec!["20261209-133401-t003-t9-report".to_string()];
        assert_eq!(next_round_index(names.into_iter()), 4);
        let stray = vec!["wt-2".to_string(), "random".to_string(), "x".to_string()];
        assert_eq!(next_round_index(stray.into_iter()), 1);
    }

    #[test]
    fn round_dir_name_format() {
        assert_eq!(
            round_dir_name("20261209-133401", 3, "走查"),
            "20261209-133401-t003-走查"
        );
        assert_eq!(
            round_dir_name("20261209-133401", 12, ""),
            "20261209-133401-t012"
        );
    }

    #[test]
    fn allocate_under_creates_round_dir() {
        let root = crate::testkit::temp_dir("wsdir");
        let p = allocate_under(&root, "20261209-133401", "走查").unwrap();
        assert!(p.is_dir());
        assert_eq!(p.file_name().unwrap(), "20261209-133401-t001-走查");
        // 第二次分配编号推进
        let p2 = allocate_under(&root, "20261209-133401", "走查").unwrap();
        assert_eq!(p2.file_name().unwrap(), "20261209-133401-t002-走查");
    }

    #[test]
    fn allocate_under_survives_preexisting_names() {
        let root = crate::testkit::temp_dir("wsdir");
        std::fs::create_dir(root.join("20261209-133401-t005-旧轮")).unwrap();
        std::fs::write(root.join("not-a-dir.txt"), "").unwrap();
        let p = allocate_under(&root, "20261209-133401", "x").unwrap();
        assert_eq!(p.file_name().unwrap(), "20261209-133401-t006-x");
    }

    #[test]
    fn allocate_follows_store_data_dir() {
        // 交付目录必须与状态库同根：库开在哪，workspaces 就落在哪。
        let dir = crate::testkit::temp_dir("wsdir-store");
        let store = crate::state::Store::open(&dir.join("state.db")).unwrap();
        let p = allocate(&store, "p-1", "t-1", "走查/行业页").unwrap();
        let expected_root = dir.join("workspaces").join("p-1");
        assert_eq!(p.parent().unwrap(), expected_root);
        assert!(
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with("-t001-走查-行业页"),
            "{}",
            p.display()
        );
    }

    #[test]
    fn concurrent_allocation_of_distinct_slugs_yields_unique_indices() {
        let root = crate::testkit::temp_dir("wsdir-conc");
        let stamp = "20261210-120000";
        let n = 8u32;
        // N 线程同 stamp 不同 slug 并发占坑：无锁会同号双成功（t001 重号），有锁则编号唯一连续。
        let paths = std::thread::scope(|s| {
            let r = &root;
            let hs: Vec<_> = (1..=n)
                .map(|i| s.spawn(move || allocate_under(r, stamp, &format!("slug{i}")).unwrap()))
                .collect();
            hs.into_iter()
                .map(|h| h.join().unwrap())
                .collect::<Vec<PathBuf>>()
        });
        let mut idx: Vec<u32> = paths
            .iter()
            .map(|p| {
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                let seg = name.split('-').nth(2).unwrap();
                seg.strip_prefix('t').unwrap().parse::<u32>().unwrap()
            })
            .collect();
        idx.sort();
        assert_eq!(
            idx,
            (1..=n).collect::<Vec<_>>(),
            "并发分配编号应唯一且连续，实际: {idx:?}"
        );
    }
}
