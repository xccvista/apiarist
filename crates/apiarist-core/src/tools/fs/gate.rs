//! 文件系统工具：写路径授权门。

use crate::tools::auth::{audit_path, authorize, Authz, DenyReason};

use crate::tools::ToolEnv;

use crate::audit;

use crate::permission::{covers_path, Approval, Need};

use anyhow::Result;

use serde_json::json;

use std::path::{Path, PathBuf};

use tokio::sync::watch;

use super::*;

/// 受保护系统目录（D7 trash 护栏，mcode mavis-trash「受保护目录祖先拒绝」的吸收）：
/// 写侧落其内即硬拒绝，授权与 worker 模式都绕不开。
const PROTECTED_SYSTEM_DIRS: &[&str] = &[
    "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/boot", "/dev", "/proc", "/sys",
];

/// home 直下敏感子目录（与 `$HOME` 拼接后比较；凭据不可变区）。
const PROTECTED_HOME_DIRS: &[&str] = &[".ssh", ".gnupg", ".password-store"];

/// 写保护只作词法匹配，不取代操作系统沙箱。目标与授权前缀用同一套路径规则。
fn protected_ancestor(path: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let abs = normalize(path);
    if abs.has_root() && crate::permission::is_root_like(&abs) {
        return Some(abs);
    }
    for dir in PROTECTED_SYSTEM_DIRS {
        if abs.starts_with(dir) {
            return Some(PathBuf::from(dir));
        }
    }
    #[cfg(windows)]
    for var in [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
    ] {
        if let Some(dir) = std::env::var_os(var).map(PathBuf::from) {
            if dir.is_absolute() && covers_path(&abs, &dir) {
                return Some(dir);
            }
        }
    }
    let home = normalize(home?);
    PROTECTED_HOME_DIRS
        .iter()
        .map(|name| home.join(name))
        .find(|dir| covers_path(&abs, dir))
}

/// 文件系统访问门控。`write` 区分读/写（写其他会话目录硬拒绝）；`dir_op` 影响记忆前缀。
/// 可见性对齐返回类型 `Authz`（`pub(super)`=pub(in crate::tools)）：调用方全在 tools 内，
/// `pub mod fs` 提升后 pub(crate) 会让 private_interfaces lint 抓到接口可见性倒挂。
pub(in crate::tools) async fn gate_fs(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    target: &Path,
    write: bool,
    dir_op: bool,
) -> Result<Authz> {
    // D7 trash 护栏：写侧对受保护目录祖先一律硬拒绝（与「写其他会话目录」同级
    // 硬边界，授权 / worker 模式都绕不开；读侧与目录列举不受影响）。
    if write {
        #[cfg(windows)]
        let home = std::env::home_dir();
        #[cfg(not(windows))]
        let home = std::env::var_os("HOME").map(PathBuf::from);
        if protected_ancestor(target, home.as_deref()).is_some() {
            return Ok(Authz::Denied(DenyReason::Refused));
        }
    }
    if env.audit_only {
        // worker 模式（D1，决策 1）：fs 免审批（含目录内确认模式与目录外授权），
        // 对价是 execute 层对每次工具调用落 orch.worker.tool 审计；
        // 「写其他会话目录」硬边界不豁免，与主会话同样直接拒绝。
        // 本会话目录先行判定不能省：worker 的交付目录就在 workspaces 根下，
        // `is_other_session` 的第一分支（落在根下即视为他会话）依赖调用方先排除
        // 本会话目录——少了这一步，worker 写自己的交付文件会被误判成越界。
        if write && !covers_path(target, &env.working_dir) && is_other_session(env, target) {
            return Ok(Authz::Denied(DenyReason::Refused));
        }
        return Ok(Authz::Allowed(Approval::Auto));
    }
    let t = target.to_path_buf();
    let mode = env
        .store
        .session_auth_mode(env.session_id)
        .unwrap_or_else(|_| "memory".into());
    if covers_path(&t, &env.working_dir) {
        if mode == "confirm" {
            let scope = file_scope(target);
            let action = if write {
                "写入工作目录内的文件（确认模式）"
            } else {
                "读取工作目录内的文件（确认模式）"
            };
            let scope_note = if crate::permission::is_root_like(&scope) {
                "该路径是盘符/共享根，出于安全只按「本次允许」处理，不会记忆".to_string()
            } else {
                format!("本会话允许将记住：{}（其子树免问）", scope.display())
            };
            return Ok(authorize(
                env,
                cancel_rx,
                Need::Fs {
                    target: t,
                    scope: scope.clone(),
                },
                "fs",
                action,
                &format!("{action}\n路径：{}", target.display()),
                &scope_note,
            )
            .await);
        }
        if mode == "auto" {
            let mut ev = audit_path(env, "permission.auto_allowed", Approval::Auto, target);
            ev.detail = Some(json!({"write": write}));
            audit::record(env.store, ev);
            return Ok(Authz::Allowed(Approval::Auto));
        }
        return Ok(Authz::Allowed(Approval::Auto));
    }
    if write && is_other_session(env, target) {
        // 硬边界不经询问，来路就是「拒绝」而非超时。
        return Ok(Authz::Denied(DenyReason::Refused));
    }
    let scope = if dir_op {
        t.clone()
    } else {
        file_scope(target)
    };
    let action = if write {
        "写入工作目录外的文件"
    } else if dir_op {
        "列出工作目录外的目录"
    } else {
        "读取工作目录外的文件"
    };
    let scope_note = if crate::permission::is_root_like(&scope) {
        "该路径是盘符/共享根，出于安全只按「本次允许」处理，不会记忆".to_string()
    } else {
        format!("本会话允许将记住：{}（其子树免问）", scope.display())
    };
    Ok(authorize(
        env,
        cancel_rx,
        Need::Fs {
            target: t,
            scope: scope.clone(),
        },
        "fs",
        action,
        &format!("{action}\n路径：{}", target.display()),
        &scope_note,
    )
    .await)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 用例 1：系统受保护目录内（或恰为其本身）的写目标命中，返回受保护祖先。
    #[test]
    fn writes_into_system_protected_dirs_hit_the_ancestor() {
        let cases = [
            ("/etc/hosts", "/etc"),
            ("/usr", "/usr"),
            ("/bin/bash", "/bin"),
            ("/proc/1/cmdline", "/proc"),
        ];
        for (path, ancestor) in cases {
            let hit = protected_ancestor(Path::new(path), None);
            assert_eq!(
                hit.as_deref(),
                Some(Path::new(ancestor)),
                "{path} 应命中受保护祖先 {ancestor}"
            );
        }
    }

    /// 用例 2：根本身是写目标也拒绝（mcode 护栏拒绝 `/` 的对应项）。
    #[test]
    fn the_root_itself_is_protected() {
        assert_eq!(
            protected_ancestor(Path::new("/"), None).as_deref(),
            Some(Path::new("/"))
        );
    }

    /// 用例 3：普通目录不命中；组件边界防误判（/etcx 不是 /etc 的内目录）。
    #[test]
    fn ordinary_and_boundary_paths_do_not_hit() {
        for path in ["/etcx/conf", "/tmp/x", "/home/u/code/project", "/liberty"] {
            assert!(
                protected_ancestor(Path::new(path), None).is_none(),
                "{path} 不应命中受保护目录"
            );
        }
    }

    /// 用例 4：`..` 词法折叠防绕道（/etc/../usr 归一到 /usr）。
    #[test]
    fn parent_dir_segments_are_folded_before_matching() {
        assert_eq!(
            protected_ancestor(Path::new("/etc/../usr"), None).as_deref(),
            Some(Path::new("/usr"))
        );
    }

    /// 用例 5：home 敏感子目录命中；普通 home 文件不命中；他人 home 不受本 home 约束。
    #[test]
    fn sensitive_home_subdirs_hit_but_ordinary_home_files_do_not() {
        let home = Path::new("/home/u");
        assert_eq!(
            protected_ancestor(Path::new("/home/u/.ssh/id_rsa"), Some(home)).as_deref(),
            Some(Path::new("/home/u/.ssh"))
        );
        assert!(protected_ancestor(Path::new("/home/u/.gnupg"), Some(home)).is_some());
        assert!(protected_ancestor(Path::new("/home/u/.bashrc"), Some(home)).is_none());
        assert!(protected_ancestor(Path::new("/home/other/.ssh/x"), Some(home)).is_none());
    }

    /// 用例 6：home 缺省时跳过 home 检查，系统目录检查不受影响。
    #[test]
    fn home_check_is_skipped_when_home_is_absent() {
        assert!(protected_ancestor(Path::new("/home/u/.ssh/x"), None).is_none());
        assert!(protected_ancestor(Path::new("/etc/passwd"), None).is_some());
    }

    #[cfg(windows)]
    #[test]
    fn drive_and_share_roots_are_protected_but_not_their_whole_subtrees() {
        for root in [r"D:\", r"\\server\share", r"\\?\UNC\server\share\"] {
            let path = Path::new(root);
            assert!(protected_ancestor(path, None).is_some(), "{root}");
            assert!(protected_ancestor(&path.join("work"), None).is_none());
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_system_and_profile_checks_respect_case_and_boundaries() {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let home = Path::new(r"D:\Users\开发");

        assert_eq!(
            protected_ancestor(&system.join("System32"), None),
            Some(system)
        );
        assert_eq!(
            protected_ancestor(Path::new(r"d:/users/开发/tmp/../.SSH/key"), Some(home)),
            Some(home.join(".ssh"))
        );
        assert!(protected_ancestor(&home.join(".ssh-backup"), Some(home)).is_none());
    }
}
