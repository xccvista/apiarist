//! 文件系统工具：路径解析与门控路径归一。

use crate::tools::ToolEnv;

use crate::permission::covers_path;

use std::path::{Component, Path, PathBuf};

// ---------------------------------------------------------------------------
// 路径与沙箱
// ---------------------------------------------------------------------------

/// 把模型给的路径解析为绝对路径（相对路径基于工作目录）并词法规范化。
pub(crate) fn resolve(base: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    };
    normalize(&abs)
}

/// 词法规范化：消解 . 与 ..（不触盘），保留盘符与根。
pub(crate) fn normalize(p: &Path) -> PathBuf {
    let mut comps: Vec<Component> = Vec::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(comps.last(), Some(Component::Normal(_))) {
                    comps.pop();
                }
            }
            other => comps.push(other),
        }
    }
    let mut out = PathBuf::new();
    for c in comps {
        out.push(c.as_os_str());
    }
    out
}

/// 用于授权判定的路径：存在则 canonicalize（捕获符号链接），否则规范化父目录再拼接。
pub(crate) fn gate_path(abs: &Path) -> PathBuf {
    if abs.exists() {
        return canonical(abs);
    }
    if let Some(parent) = abs.parent() {
        if parent.exists() {
            let name = abs.file_name().unwrap_or_default();
            return canonical(parent).join(name);
        }
    }
    normalize(abs)
}

/// 规范化路径（无法 canonicalize 时退回词法规范化）。
pub(crate) fn canonical(p: &Path) -> PathBuf {
    match std::fs::canonicalize(p) {
        Ok(c) => {
            let s = c.to_string_lossy();
            if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
                PathBuf::from(format!(r"\\{rest}"))
            } else if let Some(rest) = s.strip_prefix(r"\\?\") {
                PathBuf::from(rest)
            } else {
                c
            }
        }
        Err(_) => normalize(p),
    }
}

/// 目录外文件操作的授权记忆前缀：记父目录；父目录是盘符根时退化为路径本身（避免批准整盘）。
pub(crate) fn file_scope(target: &Path) -> PathBuf {
    match target.parent() {
        Some(parent) if parent.parent().is_some() => parent.to_path_buf(),
        _ => target.to_path_buf(),
    }
}

/// 是否落在其他会话的私有工作区（自动分配根下非本会话，或其他会话改绑的目录）。
pub(crate) fn is_other_session(env: &ToolEnv<'_>, target: &Path) -> bool {
    let t = target.to_path_buf();
    if covers_path(&t, &env.sandbox.workspaces_root) {
        return true; // 调用方已排除本会话目录（inside 先行判定）
    }
    env.sandbox
        .session_dirs
        .iter()
        .any(|d| d != &env.working_dir && covers_path(&t, d))
}
