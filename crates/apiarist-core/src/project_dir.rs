//! `.apiarist` 项目骨架模块。
//!
//! 提供在给定项目根目录下幂等创建 `.apiarist/` 目录结构并写入 `project.json` 的纯函数。

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const APIARIST_DIR: &str = ".apiarist";
const PROJECT_JSON: &str = "project.json";
const APIARIST_SUBDIRS: &[&str] = &[
    "industry/packs",
    "knowledge/sources",
    "orch/scopes",
    "assets/scratch",
    "trash/assets",
    "audit",
    "logs",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMeta {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub industry: Option<String>,
    pub industry_rev: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaffoldOutcome {
    pub dir: PathBuf,
    pub created: bool,
    pub wrote_project_json: bool,
}

fn entry_type(path: &Path) -> Result<Option<fs::FileType>> {
    match fs::symlink_metadata(path) {
        Ok(info) => Ok(Some(info.file_type())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("无法检查项目目录：{}", path.display())),
    }
}

/// 新登记没有可复用的身份。改绑和补建仅接受同一项目的元数据。
pub(crate) fn check_owner(root: &Path, expected: Option<&str>) -> Result<()> {
    let dir = root.join(APIARIST_DIR);
    let Some(kind) = entry_type(&dir)? else {
        return Ok(());
    };
    anyhow::ensure!(!kind.is_symlink(), "项目目录冲突：.apiarist 是链接");
    if !kind.is_dir() {
        // 普通文件阻挡骨架仍走原有的登记成功 + warn 协议。
        return Ok(());
    }
    let path = dir.join(PROJECT_JSON);
    if let Some(kind) = entry_type(&path)? {
        let id = expected.context("项目目录冲突：已有 project.json，请选择已登记项目或其他目录")?;
        anyhow::ensure!(kind.is_file(), "项目目录冲突：project.json 不是普通文件");
        let raw = fs::read(&path).context("无法读取项目元数据")?;
        let stored: serde_json::Value =
            serde_json::from_slice(&raw).context("项目目录冲突：无法解析 project.json")?;
        anyhow::ensure!(
            stored["id"].as_str() == Some(id),
            "项目目录冲突：project.json 不属于当前项目"
        );
    } else {
        anyhow::ensure!(
            entry_type(&dir.join("project.json.bak"))?.is_none(),
            "项目目录冲突：存在孤立的 project.json.bak，请先核对原项目"
        );
    }
    Ok(())
}

/// 在 `root` 下幂等创建 `.apiarist/` 骨架并处理 `project.json`。
pub fn scaffold_at(root: &Path, meta: &ProjectMeta) -> Result<ScaffoldOutcome> {
    check_owner(root, Some(&meta.id))?;
    let apiarist_dir = root.join(APIARIST_DIR);
    let created = !apiarist_dir.exists();

    fs::create_dir_all(&apiarist_dir)
        .with_context(|| format!("创建 .apiarist 目录失败: {}", apiarist_dir.display()))?;

    for rel in APIARIST_SUBDIRS {
        let dir = apiarist_dir.join(rel);
        fs::create_dir_all(&dir)
            .with_context(|| format!("创建 .apiarist 子目录失败: {}", dir.display()))?;
    }

    let project_json = apiarist_dir.join(PROJECT_JSON);
    let new_content = serde_json::to_string_pretty(meta).context("序列化 project.json 失败")?;

    let wrote_project_json = if entry_type(&project_json)?.is_some() {
        check_owner(root, Some(&meta.id))?;
        false
    } else {
        let mut file = fs::File::create_new(&project_json)
            .with_context(|| format!("无法新建 project.json：{}", project_json.display()))?;
        file.write_all(new_content.as_bytes())
            .context("写入 project.json 失败")?;
        true
    };

    Ok(ScaffoldOutcome {
        dir: apiarist_dir,
        created,
        wrote_project_json,
    })
}

/// 按项目 root_dir 导出行业包当前修订快照（副本，权威仍在包注册表）。
pub fn export_pack_snapshot(
    store: &crate::state::Store,
    project_id: &str,
    pack_id: &str,
) -> Result<PathBuf> {
    let project = store
        .get_project(project_id)?
        .ok_or_else(|| anyhow::anyhow!("项目不存在: {}", project_id))?;
    let root = project
        .root_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("项目缺少 root_dir: {}", project_id))?;

    let pack = store
        .list_industry_packs(false)?
        .into_iter()
        .find(|p| p.id == pack_id)
        .ok_or_else(|| anyhow::anyhow!("行业包不存在: {}", pack_id))?;

    let revision = store
        .get_pack_revision(&pack.id, pack.rev)?
        .ok_or_else(|| anyhow::anyhow!("行业包修订不存在: {}-r{}", pack.id, pack.rev))?;

    let dir = Path::new(root).join(APIARIST_DIR).join("industry/packs");
    fs::create_dir_all(&dir)
        .with_context(|| format!("创建行业包快照目录失败: {}", dir.display()))?;

    let path = dir.join(format!("{}-r{}.json", pack.id, pack.rev));
    let content = serde_json::to_string_pretty(&revision.data)
        .with_context(|| format!("序列化行业包快照失败: {}", path.display()))?;
    fs::write(&path, content).with_context(|| format!("写入行业包快照失败: {}", path.display()))?;

    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::{scaffold_at, ProjectMeta, APIARIST_DIR, PROJECT_JSON};
    use anyhow::Result;
    use std::fs;

    #[test]
    fn scaffold_is_idempotent() -> Result<()> {
        let root = std::env::temp_dir().join(format!("apiarist-scaffold-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root)?;

        let meta = ProjectMeta {
            version: 1,
            id: "p1".into(),
            name: "测试项目".into(),
            industry: Some("demo".into()),
            industry_rev: Some(1),
            created_at: 1_700_000_000_000,
        };

        let first = scaffold_at(&root, &meta)?;
        assert!(first.created);
        assert!(first.wrote_project_json);

        let project_json = root.join(APIARIST_DIR).join(PROJECT_JSON);
        let first_content = fs::read_to_string(&project_json)?;

        let second = scaffold_at(&root, &meta)?;
        assert!(!second.created);
        assert!(!second.wrote_project_json);

        let second_content = fs::read_to_string(&project_json)?;
        assert_eq!(first_content, second_content);

        fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn foreign_metadata_preserves_original_and_backup() -> Result<()> {
        let root = std::env::temp_dir().join(format!("apiarist-owner-{}", uuid::Uuid::new_v4()));
        let dir = root.join(APIARIST_DIR);
        fs::create_dir_all(&dir)?;
        let original = dir.join(PROJECT_JSON);
        let backup = dir.join("project.json.bak");
        fs::write(&original, r#"{"id":"other"}"#)?;
        fs::write(&backup, "earlier")?;
        let meta = ProjectMeta {
            version: 1,
            id: "new".into(),
            name: "项目".into(),
            industry: None,
            industry_rev: None,
            created_at: 1,
        };

        let error = scaffold_at(&root, &meta).unwrap_err();

        assert!(error.to_string().contains("冲突"), "{error}");
        assert_eq!(fs::read_to_string(original)?, r#"{"id":"other"}"#);
        assert_eq!(fs::read_to_string(backup)?, "earlier");
        assert!(!dir.join("knowledge").exists());
        fs::remove_dir_all(&root)?;
        Ok(())
    }
}
