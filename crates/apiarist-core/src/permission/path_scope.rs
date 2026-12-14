//! 路径范围判定：规范、根识别、前缀覆盖。
//!
//! 这三件事共同决定「一个路径是否落在某个已授权前缀内」，是免确认放行的
//! 唯一依据，因此单独成文件并放在权限模块根的显眼位置 —— 它不该混在
//! grant 序列化代码里。
//!
//! 关键约束：按**目录边界**比较（`/out` 不能命中 `/outside`）；Windows
//! 大小写不敏感、Unix 敏感（转小写会把目录外误判成目录内 → 免确认放行）。

use crate::tools::canonical;

use std::path::{Path, PathBuf};

/// 记忆前的路径规范：复用工具层同一函数，避免授权前缀与请求路径格式不一致。
pub(crate) fn canonical_grant_scope(p: &Path) -> PathBuf {
    canonical(p)
}

/// 文件系统根：这类范围不允许作为「本会话允许」的记忆前缀。
///
/// Windows 含盘符根与 UNC 共享根；Unix 只有 `/`。
pub(crate) fn is_root_like(p: &Path) -> bool {
    p.parent().is_none()
}

/// 标准库 canonicalize 返回扩展路径，工具与 Git 通常使用普通路径。
/// 只合并盘符与 UNC 两种已知别名，不把其他设备路径当作普通目录。
#[cfg(windows)]
pub(crate) fn windows_path_key(path: &str) -> String {
    use std::path::{Component, Prefix};
    let key = path.replace('/', "\\");
    let ordinary = match Path::new(&key).components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::VerbatimDisk(_) => key[4..].to_owned(),
            Prefix::VerbatimUNC(..) => format!(r"\\{}", &key[8..]),
            _ => key,
        },
        _ => key,
    };
    ordinary.to_lowercase()
}

/// 路径前缀覆盖判定：按目录边界，避免 `/out` 命中 `/outside`。
///
/// Windows 大小写不敏感；Unix 大小写敏感——大小写不同的路径可能是不同文件，
/// 统一转小写会把目录外路径误判为目录内，进而免确认放行。
pub fn covers_path(target: &Path, prefix: &Path) -> bool {
    fn key(p: &Path) -> String {
        #[cfg(windows)]
        {
            windows_path_key(&p.to_string_lossy())
        }
        #[cfg(not(windows))]
        {
            p.to_string_lossy().into_owned()
        }
    }
    let sep = std::path::MAIN_SEPARATOR;
    let t = key(target);
    let p = key(prefix);
    if t == p {
        return true;
    }
    let p_sep = if p.ends_with(sep) {
        p
    } else {
        format!("{p}{sep}")
    };
    t.starts_with(&p_sep)
}
