//! 派生文件只用于一致性检查。文件名由内核生成，不拼接标题或外部项目名。
use super::*;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

fn render(c: &Catalog) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    let mut index = String::from("# 当前知识\n");
    for (id, node) in &c.nodes {
        ensure!(Uuid::parse_str(id)?.to_string() == *id, "节点标识异常");
        let title = node.title.replace(['\n', '\r'], " ");
        index.push_str(&format!(
            "\n- [{id}]({id}.md) {title} · 上级 {}\n",
            node.parent.as_deref().unwrap_or("根")
        ));
        let mut text = format!("# {title}\n\n环境 {}\n", node.environment);
        for (key, line) in c.sentences.iter().filter(|(_, s)| s.node == *id) {
            let label = if matches!(line.kind, Kind::Goal) {
                "目标"
            } else {
                "观察"
            };
            text.push_str(&format!(
                "\n## {label} · {}\n\n{}\n\n限制 {}\n\n依据 {key}\n",
                line.aspect, line.text, line.limits
            ));
        }
        if c.gaps.contains(id) {
            text.push_str("\n待核验\n");
        }
        for item in c.materials.get(id).into_iter().flatten() {
            text.push_str(&format!(
                "\n来源 {} · {} · {} 字节 · {} 行\n",
                item.path, item.digest, item.bytes, item.lines
            ));
        }
        files.insert(format!("{id}.md"), text);
    }
    files.insert("index.md".into(), index);
    files.insert("evidence.json".into(), serde_json::to_string(&c.sentences)?);
    if !c.materials.is_empty() {
        files.insert(
            "materials.json".into(),
            serde_json::to_string(&c.materials)?,
        );
    }
    Ok(files)
}
fn digests(files: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    files
        .iter()
        .map(|(name, data)| (name.clone(), sha256_hex(data.as_bytes())))
        .collect()
}
fn real_dir(path: &Path) -> bool {
    path.is_dir() && path.canonicalize().is_ok_and(|real| real == path)
}
fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    fs::File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    ensure!(real_dir(path), "派生目录不可用");
    Ok(())
}
fn checked(path: &Path, expected: &BTreeMap<String, String>) -> Result<()> {
    ensure!(real_dir(path), "派生目录缺失或改向");
    let mut count = 0;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let file = entry.path();
        let name = entry.file_name();
        let digest = expected
            .get(name.to_str().context("文件名异常")?)
            .context("派生目录出现额外文件")?;
        ensure!(
            entry.file_type()?.is_file()
                && file.canonicalize()? == file
                && entry.metadata()?.permissions().readonly()
                && crate::assets::hash_file(&file)? == *digest,
            "派生文件损坏，请隔离重建"
        );
        count += 1;
    }
    ensure!(count == expected.len(), "派生文件缺失，请隔离重建");
    Ok(())
}
impl Publications<'_> {
    pub(super) fn directory(&self, create: bool) -> Result<PathBuf> {
        let mut path = self.store.data_dir().canonicalize()?;
        for name in [
            "knowledge-releases".to_owned(),
            sha256_hex(self.project.as_bytes()),
        ] {
            path.push(name);
            if create {
                match fs::create_dir(&path) {
                    Ok(()) => sync_directory(path.parent().context("缺少数据根")?)?,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.into()),
                }
            }
            ensure!(real_dir(&path), "受管目录不存在或已改向");
        }
        Ok(path)
    }
    pub(super) fn verify(&self, m: &Manifest) -> Result<()> {
        ensure!(Uuid::parse_str(&m.id)?.to_string() == m.id, "发布标识异常");
        checked(&self.directory(false)?.join(&m.id), &m.files)
    }
    /// 暂存件与正式目录隔离。仅进入数据库写事务后才将暂存件改名为正式版本。
    pub(super) fn stage(&self, m: &mut Manifest) -> Result<PathBuf> {
        let files = render(&m.catalog)?;
        let expected = digests(&files);
        ensure!(
            m.files.is_empty() || m.files == expected,
            "清单无法按原规则复原"
        );
        m.files = expected;
        let dir = self
            .directory(true)?
            .join(format!("pending-{}", Uuid::new_v4()));
        fs::create_dir(&dir)?;
        for (name, content) in files {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.join(name))?;
            file.write_all(content.as_bytes())?;
            let mut perms = file.metadata()?.permissions();
            perms.set_readonly(true);
            file.set_permissions(perms)?;
            file.sync_all()?;
        }
        sync_directory(&dir)?;
        checked(&dir, &m.files)?;
        Ok(dir)
    }
    pub(super) fn install_files(&self, staged: &Path, m: &Manifest) -> Result<()> {
        let root = self.directory(false)?;
        ensure!(
            staged.parent() == Some(&root) && Uuid::parse_str(&m.id)?.to_string() == m.id,
            "派生路径异常"
        );
        let target = root.join(&m.id);
        ensure!(!target.try_exists()?, "版本目录已存在");
        fs::rename(staged, target)?;
        sync_directory(&root)?;
        self.verify(m)
    }
    /// 由受信维护入口显式修复。只重建已提交版本，不更改数据库或指针。
    pub fn repair(&self, id: &str) -> Result<bool> {
        let mut guard = self.store.conn();
        let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let scope = self.scope(&tx, Right::Repair)?;
        self.check(Right::Read)?;
        let mut m = scope.release(id)?;
        self.authorize(&m.catalog)?;
        ensure!(
            !m.files.is_empty() && Uuid::parse_str(id)?.to_string() == id,
            "无效清单"
        );
        if self.verify(&m).is_ok() {
            return Ok(false);
        }
        let staged = self.stage(&mut m)?;
        let root = self.directory(false)?;
        let old = root.join(id);
        if old.try_exists()? {
            fs::rename(
                &old,
                root.join(format!("quarantine-{id}-{}", Uuid::new_v4())),
            )?;
        }
        self.install_files(&staged, &m)?;
        tx.commit()?;
        Ok(true)
    }
    /// 仅扫描已正式改名但事务未落库的孤立版本。pending 始终隔离，可能仍有写者。
    pub fn isolate_orphans(&self) -> Result<usize> {
        let mut guard = self.store.conn();
        let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.scope(&tx, Right::Repair)?;
        let root = self.directory(true)?;
        let mut count = 0;
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(id) = name.to_str() else { continue };
            if Uuid::parse_str(id).is_err() || !entry.file_type()?.is_dir() {
                continue;
            }
            let known: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM kn_releases WHERE project_id=?1 AND id=?2)",
                [self.project, id],
                |r| r.get(0),
            )?;
            if !known {
                fs::rename(
                    entry.path(),
                    root.join(format!("quarantine-{id}-{}", Uuid::new_v4())),
                )?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }
}
