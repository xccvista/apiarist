//! 文件系统工具：覆盖前快照与资产记忆。

use crate::tools::ToolEnv;

use anyhow::{anyhow, Result};

use std::path::{Path, PathBuf};

pub(crate) struct Archived {
    pub(crate) path: PathBuf,
    pub(crate) old_hash: String,
    pub(crate) new_hash: String,
}

/// 覆盖写前快照：目标已存在且内容不同时，把旧内容写入
/// `trash_root/<session_id>/<时间戳>-<文件名>`。
///
/// 返回 `None` 表示目标不存在或内容未变（无需快照）。
pub(crate) fn archive_before_overwrite(
    trash_root: &Path,
    session_id: &str,
    target: &Path,
    new_content: &[u8],
) -> Result<Option<Archived>> {
    let old = match std::fs::read(target) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(anyhow!("读取 {} 失败：{e}", target.display())),
    };
    let old_hash = sha256_hex(&old);
    let new_hash = sha256_hex(new_content);
    if old_hash == new_hash {
        return Ok(None);
    }
    let dir = trash_root.join(session_id);
    std::fs::create_dir_all(&dir).map_err(|e| anyhow!("创建回收区 {} 失败：{e}", dir.display()))?;
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%.3fZ");
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "unnamed".into());
    let mut dest = dir.join(format!("{stamp}-{name}"));
    let mut seq = 1;
    while dest.exists() {
        dest = dir.join(format!("{stamp}-{seq}-{name}"));
        seq += 1;
    }
    std::fs::write(&dest, &old).map_err(|e| anyhow!("写入回收区 {} 失败：{e}", dest.display()))?;
    Ok(Some(Archived {
        path: dest,
        old_hash,
        new_hash,
    }))
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

pub(crate) fn short_hash(hex: &str) -> &str {
    hex.get(..12).unwrap_or(hex)
}

/// 把会话写出的文件登记进项目资产账本（scratch）。
///
/// 只登记落在项目目录内的文件；返回 `Some(id)` 表示这次是**首次**登记
/// （已存在则不重复提示）。超过 16MB 的文件直接跳过：登记要算 sha256，
/// 大文件会让工具调用明显变慢，用户仍可手动 `asset add`。
pub(crate) fn remember_as_asset(env: &ToolEnv<'_>, target: &Path) -> Result<Option<String>> {
    const MAX_AUTO_ASSET_BYTES: u64 = 16 * 1024 * 1024;
    let Some(session) = env.store.get_session(env.session_id)? else {
        return Ok(None);
    };
    let Some(project_id) = session.project_id.as_deref() else {
        return Ok(None);
    };
    // 边界优先用项目目录；默认项目没有 root_dir 时退回会话工作目录——
    // 否则「不建项目直接开聊」这条最常见的用法永远看不到资产。
    let boundary = match env.store.get_project(project_id)?.and_then(|p| p.root_dir) {
        Some(root) => Path::new(&root).canonicalize().ok(),
        None => env.working_dir.canonicalize().ok(),
    };
    let Some(boundary) = boundary else {
        return Ok(None);
    };
    let Ok(canonical) = target.canonicalize() else {
        return Ok(None);
    };
    // 边界外的写入（临时目录、共享路径）不算项目资产。
    if !canonical.starts_with(&boundary) || !canonical.is_file() {
        return Ok(None);
    }
    if std::fs::metadata(&canonical).map(|m| m.len()).unwrap_or(0) > MAX_AUTO_ASSET_BYTES {
        return Ok(None);
    }
    let canonical_str = canonical.to_string_lossy().to_string();
    if env
        .store
        .find_asset_by_path(project_id, &canonical_str)?
        .is_some()
    {
        return Ok(None);
    }
    let asset = crate::assets::register(
        env.store,
        project_id,
        Some(env.session_id),
        &canonical_str,
        None,
        Some("会话工具写入产出"),
        false,
    )?;
    Ok(Some(asset.id))
}
