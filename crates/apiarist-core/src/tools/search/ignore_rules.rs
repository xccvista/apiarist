//! 遍历底座装配：敏感文件恒排除 + .gitignore + 依赖/构建/缓存目录默认排除。
//!
//! 敏感清单以 [`crate::redact`] 的敏感字段口径为锚（token / secret / password /
//! api_key / authorization / cookie / credential / private_key），映射到文件路径
//! 形态；设计 §5.7 举例（.env、私钥、ssh 配置）全部覆盖。排除走 ignore 的
//! walk 级 `filter_entry`——内核强制，`include_ignored` 绕不开。

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use std::path::Path;
use std::sync::OnceLock;

/// 敏感文件 glob 清单（相对 root 的路径形态；`**` 前缀表示任意深度）。
/// 口径：redact.rs 敏感字段（token/secret/password/api_key/credential/private_key）
/// 映射到文件路径形态 + §5.7 举例（.env、私钥、ssh 配置）。
const SENSITIVE_GLOBS: &[&str] = &[
    // 环境变量文件（.env 及常见变体）
    ".env",
    ".env.*",
    "**/.env",
    "**/.env.*",
    // 私钥 / 凭据文件
    "id_rsa",
    "id_rsa.pub",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    "id_ed25519.pub",
    "id_openssh",
    "id_openssh.pub",
    "*.pem",
    "*.p12",
    "*.pfx",
    "*.key",
    "*.keystore",
    "authorized_keys",
    "known_hosts",
    "**/id_rsa",
    "**/id_dsa",
    "**/id_ecdsa",
    "**/id_ed25519",
    "**/id_openssh",
    "**/*.pem",
    "**/*.p12",
    "**/*.pfx",
    "**/*.key",
    "**/*.keystore",
    "**/authorized_keys",
    "**/known_hosts",
    // 凭据 / 令牌 / 会话文件
    "credentials",
    "credentials.json",
    "service-account*.json",
    "npmrc",
    ".npmrc",
    ".netrc",
    ".pgpass",
    ".docker/config.json",
    "**/credentials",
    "**/credentials.json",
    "**/service-account*.json",
    "**/npmrc",
    "**/.npmrc",
    "**/.netrc",
    "**/.pgpass",
    "**/.docker/config.json",
];

/// 依赖 / 构建 / 缓存目录（按路径组件名匹配，任意深度）。
const DEPENDENCY_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "__pycache__",
    ".git",
    ".venv",
    "venv",
    ".tox",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".next",
    ".nuxt",
    ".cache",
    "vendor",
    "Pods",
    "DerivedData",
    ".gradle",
    ".idea",
    ".vscode",
];

/// 敏感文件匹配器（大小写不敏感；匹配相对 root 的路径）。
/// 内置清单是常量，构建失败只可能来自清单本身写错——防御性跳过非法项，
/// 不让检索核心因清单问题 panic。
fn sensitive_matcher() -> &'static GlobSet {
    static MATCHER: OnceLock<GlobSet> = OnceLock::new();
    MATCHER.get_or_init(|| {
        let mut builder = GlobSetBuilder::new();
        for pattern in SENSITIVE_GLOBS {
            // 大小写不敏感是 per-Glob 设定（GlobSetBuilder 无全局开关）：
            // 清单虽全小写，.ENV/.PEM 等变体也要拦。
            match GlobBuilder::new(pattern).case_insensitive(true).build() {
                Ok(glob) => {
                    builder.add(glob);
                }
                Err(e) => eprintln!("内置敏感 glob 非法，已跳过：{pattern}（{e}）"),
            }
        }
        builder.build().unwrap_or_else(|e| {
            eprintln!("敏感 GlobSet 构建失败：{e}");
            GlobSet::empty()
        })
    })
}

/// 是否敏感路径（相对 root 的路径，POSIX 分隔符）。
pub(crate) fn is_sensitive(rel: &str) -> bool {
    sensitive_matcher().is_match(rel)
}

/// 是否依赖/构建/缓存目录（按路径组件名）。
pub(crate) fn is_dependency_dir(rel: &str) -> bool {
    rel.split('/').any(|c| DEPENDENCY_DIRS.contains(&c))
}

/// 装配目录遍历器：
/// - `include_ignored = false`：尊重 .gitignore + 隐藏文件默认排除 + 依赖目录排除；
/// - `include_ignored = true`：放回 .gitignore 命中项与隐藏文件，但敏感文件与
///   依赖/构建/缓存目录**仍恒排除**（内核强制，绕不开）。
pub(crate) fn base_builder(root: &Path, include_ignored: bool) -> WalkBuilder {
    // WalkBuilder 的配置方法都返回 &mut Self（builder 惯例），语句式装配后返回本体。
    let mut builder = WalkBuilder::new(root);
    builder.git_ignore(!include_ignored);
    builder.hidden(!include_ignored);
    builder.standard_filters(!include_ignored);
    builder.require_git(false);
    builder.current_dir(root);
    // filter_entry 的闭包要求 'static：root 是借用参数，move 捕获其 owned 副本。
    let root_owned = root.to_path_buf();
    builder.filter_entry(move |entry| {
        let rel = entry
            .path()
            .strip_prefix(&root_owned)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        if rel.is_empty() {
            return true;
        }
        !is_sensitive(&rel) && !is_dependency_dir(&rel)
    });
    builder
}
