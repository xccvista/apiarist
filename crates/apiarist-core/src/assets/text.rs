//! assets：文本资产判定与旧写入入口（`asset/update`，无外部写入冲突校验）。

use crate::state::{AssetRow, Store};

use anyhow::{bail, Result};

use super::text_io::write_text;
use super::*;

/// 文本资产判定：与视图预览口径一致，二进制扩展名一律排除。
pub fn is_text_asset(path: &str, kind: &str) -> bool {
    let lower_path = path.to_ascii_lowercase();
    let lower_kind = kind.to_ascii_lowercase();
    let binary_ext = [
        "png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "zip", "gz", "tar", "exe", "so",
        "dylib", "dll", "bin", "pdf", "doc", "docx", "odt", "parquet", "db", "sqlite",
    ]
    .iter()
    .any(|e| lower_path.ends_with(&format!(".{e}")));
    if binary_ext {
        return false;
    }
    let text_kind = lower_kind.contains("text")
        || lower_kind.contains("markdown")
        || lower_kind.contains("json")
        || lower_kind.contains("code")
        || lower_kind.contains("log")
        || matches!(lower_kind.as_str(), "doc" | "data" | "script");
    let text_ext = [
        "txt", "md", "markdown", "json", "jsonl", "yaml", "yml", "toml", "rs", "ts", "tsx", "js",
        "jsx", "py", "go", "c", "h", "cpp", "hpp", "java", "kt", "rb", "sh", "bash", "zsh", "ps1",
        "html", "css", "xml", "csv", "tsv", "sql", "ini", "cfg", "conf", "log", "env",
    ]
    .iter()
    .any(|e| lower_path.ends_with(&format!(".{e}")));
    text_kind || text_ext
}

/// 文本资产编辑（旧入口）：写意图 → 落盘 → 更新账本 → 审计。
///
/// 不校验磁盘当前内容是否被外部改写；带冲突检测的保存走 [`save_text`]。
pub fn update_text(store: &Store, id: &str, body: &str, editor: &str) -> Result<AssetRow> {
    match write_text(store, id, body, editor, None)? {
        SaveResult::Saved { asset, .. } => Ok(*asset),
        SaveResult::Conflict { .. } => bail!("内部错误：无守卫写入不应返回冲突"),
    }
}
