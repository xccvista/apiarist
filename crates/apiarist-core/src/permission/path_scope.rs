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
    #[cfg(windows)]
    {
        let s = p.to_string_lossy().replace('/', "\\");
        let t = s.trim_end_matches('\\');
        if t.len() == 2 && t.ends_with(':') {
            return true; // "D:"
        }
        if t.starts_with("\\\\") {
            return t.matches('\\').count() <= 3; // \\server\share
        }
        t.is_empty() || t == "\\"
    }
    #[cfg(not(windows))]
    {
        p.parent().is_none()
    }
}

/// 路径前缀覆盖判定：按目录边界，避免 `/out` 命中 `/outside`。
///
/// Windows 大小写不敏感；Unix 大小写敏感——大小写不同的路径可能是不同文件，
/// 统一转小写会把目录外路径误判为目录内，进而免确认放行。
pub fn covers_path(target: &Path, prefix: &Path) -> bool {
    fn key(p: &Path) -> String {
        #[cfg(windows)]
        {
            return p.to_string_lossy().replace('/', "\\").to_lowercase();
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
