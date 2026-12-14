//! assets：资产登记。

use crate::state::{AssetInput, AssetRow, Store};

use anyhow::{anyhow, bail, Result};

use serde_json::json;

use std::path::Path;

use super::*;

/// 登记资产。路径必须是已存在的绝对文件；项目设置了 `root_dir` 时必须在其中。
///
/// 同一路径的活跃资产重复登记时直接返回既有行（幂等）。
pub fn register(
    store: &Store,
    project_id: &str,
    session_id: Option<&str>,
    raw_path: &str,
    kind: Option<&str>,
    purpose: Option<&str>,
    preserve: bool,
) -> Result<AssetRow> {
    let path = Path::new(raw_path);
    if !path.is_absolute() {
        bail!("资产路径必须是绝对路径: {raw_path}");
    }
    let project = store
        .get_project(project_id)?
        .ok_or_else(|| anyhow!("项目不存在: {project_id}"))?;
    let canonical = path
        .canonicalize()
        .map_err(|e| anyhow!("资产路径不可用（{}）：{e}", path.display()))?;
    if !canonical.is_file() {
        bail!("资产必须是文件: {}", canonical.display());
    }
    if let Some(root) = project.root_dir.as_deref() {
        let root = Path::new(root)
            .canonicalize()
            .map_err(|e| anyhow!("项目目录不可用（{root}）：{e}"))?;
        if !canonical.starts_with(&root) {
            bail!(
                "资产不在项目目录内（项目隔离）：{} 不在 {} 之下",
                canonical.display(),
                root.display()
            );
        }
    }
    let canonical_str = canonical.to_string_lossy().to_string();
    if let Some(existing) = store.find_asset_by_path(project_id, &canonical_str)? {
        return Ok(existing);
    }

    let meta = std::fs::metadata(&canonical)
        .map_err(|e| anyhow!("读取资产元信息失败（{}）：{e}", canonical.display()))?;
    let size = meta.len() as i64;
    let hash = hash_file(&canonical)?;
    let name = canonical
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "unnamed".to_string());
    let kind = kind
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| infer_kind(&canonical).to_string());
    let state = if preserve { "artifact" } else { "scratch" };
    let origin = if session_id.is_some() {
        "session"
    } else {
        "manual"
    };
    let asset = store.create_asset(AssetInput {
        project_id,
        session_id,
        name: &name,
        path: &canonical_str,
        kind: &kind,
        purpose,
        state,
        size,
        content_hash: Some(&hash),
        origin,
    })?;
    record(
        store,
        &asset,
        "asset.register",
        json!({
            "asset_id": asset.id,
            "kind": kind,
            "state": state,
            "size": size,
            "origin": origin,
        }),
    );
    Ok(asset)
}

/// 按扩展名推断资产类型；未知归 `other`。
pub fn infer_kind(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "rs" | "py" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "go" | "java" | "kt" | "c"
        | "h" | "cc" | "cpp" | "hpp" | "cs" | "rb" | "php" | "swift" | "lua" => "code",
        "json" | "yaml" | "yml" | "toml" | "csv" | "tsv" | "xml" | "sql" | "db" | "sqlite"
        | "parquet" => "data",
        "md" | "txt" | "rst" | "pdf" | "doc" | "docx" | "odt" | "html" | "htm" => "doc",
        "sh" | "bash" | "zsh" | "ps1" | "bat" | "cmd" | "fish" => "script",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "zip" | "gz" | "tar" | "exe"
        | "so" | "dylib" | "dll" | "bin" => "binary",
        _ => "other",
    }
}

pub(crate) fn hash_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut f =
        std::fs::File::open(path).map_err(|e| anyhow!("读取 {} 失败：{e}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut f, &mut buf)
            .map_err(|e| anyhow!("读取 {} 失败：{e}", path.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
