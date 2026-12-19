//! 已有目录的一次性本地盘点。只保留文件摘要，不登记项目或生成知识。
use anyhow::{ensure, Context, Result};
use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
};

mod history;
#[cfg(test)]
mod tests;

const LIMIT: u64 = 1024 * 1024;
const HISTORY_LIMIT: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub path: String,
    pub bytes: usize,
    pub lines: usize,
    digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History {
    pub commit: String,
    pub subject: String,
}

pub struct Preview {
    root: PathBuf,
    sources: Vec<Source>,
    history: Vec<History>,
}

impl Preview {
    /// 每个文件都需要明确指定，不遍历目录。
    pub fn analyze(root: &Path, files: &[String]) -> Result<Self> {
        Self::analyze_scope(root, files, false)
    }

    /// Git 历史默认关闭；显式打开后可与文件混选，也可只选历史。
    pub fn analyze_scope(root: &Path, files: &[String], include_history: bool) -> Result<Self> {
        ensure!(
            files.len() <= 32 && (include_history || !files.is_empty()),
            "请选择 1 至 32 个文件或 Git 历史"
        );
        check_link(root)?;
        let root = root.canonicalize().context("无法定位项目目录")?;
        ensure!(
            !root.iter().filter_map(|p| p.to_str()).any(reserved),
            "不能盘点 Git 或内部目录"
        );
        ensure!(root.is_dir(), "项目根必须为目录");
        let mut seen = HashSet::new();
        for path in files {
            validate(path)?;
            ensure!(
                seen.insert(path.replace('\\', "/").to_lowercase()),
                "重复来源"
            );
        }
        let sources = files
            .iter()
            .map(|path| inspect(&root, path))
            .collect::<Result<_>>()?;
        let history = if include_history {
            history::read(&root, HISTORY_LIMIT)?
        } else {
            Vec::new()
        };
        Ok(Self {
            root,
            sources,
            history,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    pub fn history(&self) -> &[History] {
        &self.history
    }

    /// 一次性复核，从 1 开始编号。调用方提供当前授权，空选择即取消。
    pub fn recheck(
        self,
        selected: &[usize],
        allowed: impl Fn(&Path, &str) -> bool,
    ) -> Result<Vec<Source>> {
        self.verify(selected, allowed)
    }

    pub fn verify(
        &self,
        selected: &[usize],
        allowed: impl Fn(&Path, &str) -> bool,
    ) -> Result<Vec<Source>> {
        let mut results = Vec::new();
        let mut seen = HashSet::new();
        for &id in selected {
            let source = id
                .checked_sub(1)
                .and_then(|i| self.sources.get(i))
                .context("无效来源编号")?;
            ensure!(seen.insert(id), "重复来源编号");
            ensure!(allowed(&self.root, &source.path), "授权已撤回，请重新分析");
            let current = inspect(&self.root, &source.path).context("无法复核来源，请重新分析")?;
            ensure!(current == *source, "来源已变化，请重新分析");
            results.push(current);
        }
        Ok(results)
    }

    /// 历史编号独立于文件；一次读取当前历史并核对所选提交与说明未变化。
    pub fn verify_history(
        &self,
        selected: &[usize],
        allowed: impl Fn(&Path, &str) -> bool,
    ) -> Result<Vec<History>> {
        let mut picked = Vec::with_capacity(selected.len());
        let mut seen = HashSet::new();
        for &id in selected {
            let item = id
                .checked_sub(1)
                .and_then(|i| self.history.get(i))
                .context("无效历史编号")?;
            ensure!(seen.insert(id), "重复历史编号");
            let key = format!("git:{}", item.commit);
            ensure!(allowed(&self.root, &key), "授权已撤回，请重新分析");
            picked.push(item);
        }
        if picked.is_empty() {
            return Ok(Vec::new());
        }
        let current =
            history::read(&self.root, HISTORY_LIMIT).context("无法复核 Git 历史，请重新分析")?;
        let mut results = Vec::with_capacity(picked.len());
        for item in picked {
            ensure!(current.iter().any(|h| h == item), "历史已变化，请重新分析");
            results.push(item.clone());
        }
        Ok(results)
    }
}

impl Source {
    pub fn digest(&self) -> &str {
        &self.digest
    }
}

/// 读取已发布来源时只复验单个路径与摘要，不保留正文。
pub fn verify_published(root: &str, path: &str, digest: &str) -> Result<()> {
    let root = Path::new(root);
    check_link(root)?;
    let root = root.canonicalize().context("无法定位项目目录")?;
    ensure!(
        !root.iter().filter_map(|p| p.to_str()).any(reserved),
        "不能盘点 Git 或内部目录"
    );
    ensure!(root.is_dir(), "项目根必须为目录");
    validate(path)?;
    let current = inspect(&root, path)?;
    ensure!(current.digest == digest, "来源已变化");
    Ok(())
}

fn reserved(part: &str) -> bool {
    part.eq_ignore_ascii_case(".git") || part.eq_ignore_ascii_case(".apiarist")
}

fn validate(path: &str) -> Result<()> {
    ensure!(!path.chars().any(char::is_control), "路径包含控制字符");
    for part in path.split(['/', '\\']) {
        let name = part.to_ascii_lowercase();
        ensure!(
            !part.is_empty()
                && !part.contains(':')
                && !part.ends_with(['.', ' '])
                && !reserved(&name)
                && !name.starts_with(".git~"),
            "仅允许项目内普通相对路径，禁止 Git 和内部资料"
        );
        #[cfg(windows)]
        {
            let stem = name.split('.').next().unwrap_or_default().trim_end();
            ensure!(
                !matches!(stem, "con" | "nul" | "prn" | "aux" | "conin$" | "conout$")
                    && !((stem.starts_with("com") || stem.starts_with("lpt"))
                        && stem.chars().count() == 4
                        && stem.ends_with([
                            '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³'
                        ])),
                "不支持设备路径"
            );
        }
    }
    Ok(())
}

fn check_link(path: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path).context("无法检查来源路径")?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(meta.file_attributes() & 0x400 == 0, "禁止重解析点");
    }
    ensure!(!meta.is_symlink(), "禁止符号链接");
    Ok(meta)
}

fn inspect(root: &Path, name: &str) -> Result<Source> {
    check_link(root)?;
    let mut path = root.to_owned();
    for part in name.split(['/', '\\']) {
        path.push(part);
        check_link(&path)?;
    }
    let canonical = path.canonicalize()?;
    ensure!(
        canonical.starts_with(root) && !canonical.iter().filter_map(|p| p.to_str()).any(reserved),
        "来源越界"
    );
    ensure!(check_link(&path)?.is_file(), "仅支持普通文件");
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(&path).context("无法打开来源")?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= LIMIT,
        "仅支持不超过 1 MiB 的普通文件"
    );
    let mut body = String::new();
    file.take(LIMIT + 1)
        .read_to_string(&mut body)
        .context("读取 UTF-8 来源失败")?;
    ensure!(
        body.len() as u64 <= LIMIT && !body.contains('\0'),
        "文件超限或包含二进制内容"
    );
    Ok(Source {
        path: name.to_owned(),
        bytes: body.len(),
        lines: body.lines().count(),
        digest: crate::state::sha256_hex(body.as_bytes()),
    })
}
