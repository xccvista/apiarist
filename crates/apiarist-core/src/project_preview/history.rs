use super::{check_link, History};
use anyhow::{bail, ensure, Context, Result};
use std::{collections::HashSet, fs, path::Path, process::Command};

const SUBJECT_LIMIT: usize = 300;

pub(super) fn read(root: &Path, limit: usize) -> Result<Vec<History>> {
    let dot = root.join(".git");
    let meta = fs::symlink_metadata(&dot).context("未找到项目 Git 历史")?;
    ensure!(meta.is_dir(), "仅支持项目根自身 .git 目录");
    check_link(&dot).context("无法检查 Git 目录")?;
    let count = limit.to_string();
    let global = std::env::temp_dir().join(format!("apiarist-gitconfig-{}", uuid::Uuid::new_v4()));
    let mut cmd = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW：视图为无控制台 GUI 进程，避免每次读历史弹出终端
    }
    let output = cmd
        .arg("-C")
        .arg(root)
        .args([
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.pager=cat",
            "-c",
            "gc.auto=0",
            "-c",
            "i18n.logOutputEncoding=UTF-8",
            "log",
            "-n",
            &count,
            "--no-show-signature",
            "--format=%H%x1f%s",
        ])
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", global)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .context("无法读取 Git 历史")?;
    if !output.status.success() {
        let raw = String::from_utf8_lossy(&output.stderr);
        let reason: String = raw
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(160)
            .collect();
        let reason = reason.trim();
        if reason.is_empty() {
            bail!("无法读取 Git 历史");
        }
        bail!("无法读取 Git 历史：{reason}");
    }
    ensure!(output.stdout.len() <= 64 * 1024, "Git 历史输出过大");
    let text = String::from_utf8(output.stdout).context("Git 历史不是有效 UTF-8")?;
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for line in text.lines() {
        let mut parts = line.splitn(2, '\x1f');
        let commit = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
        let subject = parts.next().unwrap_or_default();
        if commit.is_empty() {
            continue;
        }
        ensure!(
            commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit()),
            "Git 提交号异常"
        );
        ensure!(seen.insert(commit.clone()), "Git 提交重复");
        items.push(History {
            commit,
            subject: clean(subject),
        });
        if items.len() == limit {
            break;
        }
    }
    ensure!(!items.is_empty(), "未找到可读取的 Git 历史");
    Ok(items)
}

fn clean(subject: &str) -> String {
    let line: String = subject
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line = line.trim();
    if line.chars().count() > SUBJECT_LIMIT {
        let mut out: String = line.chars().take(SUBJECT_LIMIT - 1).collect();
        out.push('…');
        out
    } else {
        line.to_owned()
    }
}
