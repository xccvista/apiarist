//! OS 级沙箱预检（NFR-14 / ADR 0012）。
//!
//! ADR 0012 把「机制与默认档位」标为 `OPEN`：本模块**只探测**宿主是否具备可用的
//! 沙箱组件，不启用、不改变任何执行行为，也不宣称隔离。`active` 恒为 `false`，
//! 直到机制裁定并接入工具执行链路后才可改变。

use serde::Serialize;
use std::time::{Duration, Instant};

/// 一种候选隔离机制及其在宿主上的可用性。
#[derive(Debug, Clone, Serialize)]
pub struct SandboxMechanism {
    pub id: String,
    pub available: bool,
    pub detail: String,
}

/// 预检结果；`active = false` 表示隔离尚未生效。
#[derive(Debug, Clone, Serialize)]
pub struct SandboxStatus {
    pub os: String,
    pub active: bool,
    pub note: String,
    pub mechanisms: Vec<SandboxMechanism>,
}

/// 探测宿主可用的沙箱机制（只读，不执行用户代码）。
pub fn preflight() -> SandboxStatus {
    let os = std::env::consts::OS.to_string();
    let mut mechanisms = Vec::new();
    if cfg!(target_os = "linux") {
        mechanisms.push(probe(
            "bubblewrap",
            &["bwrap"],
            "用户命名空间 + bind mount；需内核允许非特权 user namespace",
        ));
        mechanisms.push(probe(
            "landlock",
            &[],
            "需内核 5.13+；当前只做组件探测，未接入执行",
        ));
    } else if cfg!(target_os = "macos") {
        mechanisms.push(probe(
            "sandbox-exec",
            &["sandbox-exec"],
            "macOS Seatbelt；已废弃但多数版本仍可用",
        ));
    } else if cfg!(target_os = "windows") {
        mechanisms.push(SandboxMechanism {
            id: "appcontainer".into(),
            available: false,
            detail: "AppContainer / LPAC 需单独适配，当前未实现".into(),
        });
    }
    SandboxStatus {
        os,
        active: false,
        note: "沙箱未启用：ADR 0012 的机制与默认档位仍为 OPEN，本结果仅作预检".into(),
        mechanisms,
    }
}

fn probe(id: &str, bins: &[&str], detail: &str) -> SandboxMechanism {
    match bins.iter().find(|b| command_exists(b)) {
        Some(bin) => SandboxMechanism {
            id: id.into(),
            available: true,
            detail: format!("{detail}；找到 {bin}"),
        },
        None => SandboxMechanism {
            id: id.into(),
            available: false,
            detail: format!("{detail}；未找到可执行组件（已探测 PATH 与常见目录）"),
        },
    }
}

fn command_exists(bin: &str) -> bool {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend([
        std::path::PathBuf::from("/usr/bin"),
        std::path::PathBuf::from("/usr/local/bin"),
        std::path::PathBuf::from("/bin"),
    ]);
    dirs.iter().any(|d| d.join(bin).is_file())
}

// ---------------------------------------------------------------------------
// 检查工具试跑（ADR 0012 裁定：bwrap 优先；不可用时需显式 allow_host）
// ---------------------------------------------------------------------------

/// 一次试跑的结果；输出只保留尾部 64KB。
#[derive(Debug, Clone, Serialize)]
pub struct RunOutcome {
    pub exit: i32,
    pub stdout_tail: String,
    pub stderr_tail: String,
    pub duration_ms: u64,
    pub isolated: bool,
    pub mechanism: String,
    pub truncated: bool,
}

const OUTPUT_TAIL: usize = 64 * 1024;

/// 取字节尾部并保证 UTF-8 字符边界；返回 (文本, 是否截断)。
fn tail_text(bytes: &[u8]) -> (String, bool) {
    if bytes.len() <= OUTPUT_TAIL {
        return (String::from_utf8_lossy(bytes).into_owned(), false);
    }
    let mut start = bytes.len() - OUTPUT_TAIL;
    while start < bytes.len() && (bytes[start] & 0b1100_0000) == 0b1000_0000 {
        start += 1;
    }
    (String::from_utf8_lossy(&bytes[start..]).into_owned(), true)
}

/// 在隔离环境（bwrap 可用）或宿主（显式 allow_host）执行一次命令。
pub async fn run(
    program: &str,
    args: &[String],
    timeout: Duration,
    allow_host: bool,
) -> anyhow::Result<RunOutcome> {
    let isolated = command_exists("bwrap");
    if !isolated && !allow_host {
        anyhow::bail!("沙箱不可用（未找到 bwrap）；如确需在宿主执行，请显式确认");
    }
    let started = Instant::now();
    let mut cmd = if isolated {
        let mut c = tokio::process::Command::new("bwrap");
        c.arg("--unshare-net")
            .arg("--die-with-parent")
            .arg("--proc")
            .arg("/proc")
            .arg("--dev")
            .arg("/dev")
            .arg("--tmpfs")
            .arg("/tmp")
            .arg("--chdir")
            .arg("/tmp");
        for p in ["/usr", "/bin", "/lib", "/lib64"] {
            if std::path::Path::new(p).exists() {
                c.arg("--ro-bind").arg(p).arg(p);
            }
        }
        c.arg("--").arg(program).args(args);
        c
    } else {
        let mut c = tokio::process::Command::new(program);
        c.args(args).current_dir(std::env::temp_dir());
        c
    };
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let child = cmd.spawn()?;
    let mechanism = if isolated { "bubblewrap" } else { "host" };
    let output = match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(r) => r?,
        Err(_) => {
            return Ok(RunOutcome {
                exit: -1,
                stdout_tail: String::new(),
                stderr_tail: format!("执行超时（{} ms）", timeout.as_millis()),
                duration_ms: started.elapsed().as_millis() as u64,
                isolated,
                mechanism: mechanism.to_string(),
                truncated: false,
            });
        }
    };
    let (stdout_tail, out_truncated) = tail_text(&output.stdout);
    let (stderr_tail, err_truncated) = tail_text(&output.stderr);
    Ok(RunOutcome {
        exit: output.status.code().unwrap_or(-1),
        stdout_tail,
        stderr_tail,
        duration_ms: started.elapsed().as_millis() as u64,
        isolated,
        mechanism: mechanism.to_string(),
        truncated: out_truncated || err_truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_text_truncates_at_char_boundary() {
        let (s, t) = tail_text(b"short");
        assert_eq!(s, "short");
        assert!(!t);

        let big = vec![b'a'; OUTPUT_TAIL + 10];
        let (s, t) = tail_text(&big);
        assert!(t);
        assert_eq!(s.len(), OUTPUT_TAIL);

        let mut cjk = vec![0u8; OUTPUT_TAIL];
        cjk.extend_from_slice("中文".as_bytes());
        let (s, t) = tail_text(&cjk);
        assert!(t);
        assert!(s.ends_with("中文"));
    }

    #[test]
    fn preflight_never_claims_active_isolation() {
        let s = preflight();
        assert!(!s.active, "机制未裁定前不得宣称隔离生效");
        assert!(s.note.contains("OPEN"));
        assert!(!s.mechanisms.is_empty());
        for m in &s.mechanisms {
            assert!(!m.id.is_empty());
            assert!(!m.detail.is_empty());
        }
    }
}
