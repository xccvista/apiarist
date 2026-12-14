//! 内核运行期登记：PID 记录、残留分类与启动决策（NFR-04 / 09 C10）。
//!
//! Linux 上视图进程被 `SIGKILL` 时，`PR_SET_PDEATHSIG` 与 Job Object 都来不及生效，
//! 内核可能成为孤儿继续占着端口与状态库。本模块把「谁拉起的这个内核」落成
//! `kernel.pid` 记录，下次启动时据此决定**复用 / 回收 / 拒绝 / 重新拉起**：
//!
//! - 只有 `owner == "view"` 且拉起它的视图进程已死的记录才允许回收（`Reclaim`）；
//! - 外部手动 `apiarist serve`、或所属视图仍在运行的记录一律视为 `Foreign`，绝不误杀；
//! - 记录存在但内核进程已经不在 → 陈旧文件，按无残留处理（`None`），启动时清掉。
//!
//! 判定逻辑是纯函数（[`classify`] / [`plan_startup`]），便于无头测试覆盖全部分支；
//! 真正终止进程只在 `#[cfg(target_os = "linux")]` 下执行。

use crate::paths;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 视图自拉内核的拥有者标记。
pub const OWNER_VIEW: &str = "view";

/// `kernel.pid` 的内容：内核 pid、拥有者、拉起它的视图 pid、启动时间。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PidRecord {
    pub pid: u32,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub view_pid: Option<u32>,
    #[serde(default)]
    pub started_at: Option<String>,
}

impl PidRecord {
    /// 当前进程作为内核写下的记录；`owner` / `view_pid` 来自环境变量。
    ///
    /// 手动 `apiarist serve` 没有这些变量 → 记为 `external`，启动判定时只会被复用、
    /// 不会被回收。
    pub fn current() -> Self {
        let owner =
            std::env::var("APIARIST_KERNEL_OWNER").unwrap_or_else(|_| "external".to_string());
        let view_pid = std::env::var("APIARIST_VIEW_PID")
            .ok()
            .and_then(|v| v.trim().parse().ok());
        Self {
            pid: std::process::id(),
            owner,
            view_pid,
            started_at: Some(chrono::Utc::now().to_rfc3339()),
        }
    }
}

/// 上次启动留下的残留状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Residual {
    /// 无残留（没有记录，或记录对应的内核进程已不在）。
    None,
    /// 记录属于已死亡的视图进程，内核仍在：可以安全回收。
    Reclaim,
    /// 外部手动内核，或所属视图仍活着：不得接管或终止。
    Foreign,
}

/// 启动阶段应执行的动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupAction {
    /// 复用已在监听的内核。
    Reuse,
    /// 先终止残留内核，再重新拉起。
    Reclaim,
    /// 没有可用内核，直接拉起。
    Spawn,
    /// 无法安全判定，拒绝自动启动并给出可读错误。
    Refuse,
}

/// 由记录与两个存活事实判定残留类别。
///
/// - `kernel_alive`：记录里的内核 pid 是否还活着；
/// - `view_alive`：记录里的视图 pid 是否还活着（无记录时为 false）。
pub fn classify(record: Option<&PidRecord>, kernel_alive: bool, view_alive: bool) -> Residual {
    let Some(rec) = record else {
        return Residual::None;
    };
    if !kernel_alive {
        // 内核已死：文件是陈旧的，不构成残留。
        return Residual::None;
    }
    if rec.owner == OWNER_VIEW && rec.view_pid.is_some() {
        if view_alive {
            Residual::Foreign // 视图还在，可能是另一个正在工作的实例
        } else {
            Residual::Reclaim
        }
    } else {
        Residual::Foreign // 外部内核 / 记录不完整：保守处理
    }
}

/// 结合端口状态给出启动动作。
pub fn plan_startup(port_alive: bool, residual: Residual) -> StartupAction {
    match (port_alive, residual) {
        (true, Residual::None) | (true, Residual::Foreign) => StartupAction::Reuse,
        (true, Residual::Reclaim) | (false, Residual::Reclaim) => StartupAction::Reclaim,
        (false, Residual::None) => StartupAction::Spawn,
        (false, Residual::Foreign) => StartupAction::Refuse,
    }
}

/// 读取当前数据目录下的 PID 记录；文件缺失或损坏都视为无记录。
pub fn read() -> Option<PidRecord> {
    read_from(&paths::kernel_pid_path())
}

fn read_from(path: &Path) -> Option<PidRecord> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// 写入当前数据目录下的 PID 记录（含进程信息，显式收紧为 0600）。
pub fn write(record: &PidRecord) -> Result<()> {
    write_to(&paths::kernel_pid_path(), record)
}

fn write_to(path: &Path, record: &PidRecord) -> Result<()> {
    let raw = serde_json::to_string_pretty(record)?;
    std::fs::write(path, raw)?;
    paths::restrict_file(path);
    Ok(())
}

/// 删除 PID 记录（只删自己写的：pid 不匹配时不动他人记录）。
pub fn remove_if(pid: u32) {
    if read().map(|r| r.pid == pid).unwrap_or(false) {
        remove();
    }
}

/// 无条件删除 PID 记录。
pub fn remove() {
    let _ = std::fs::remove_file(paths::kernel_pid_path());
}

/// 读取记录并探测两个进程的存活情况。
pub fn detect() -> Residual {
    let Some(record) = read() else {
        return Residual::None;
    };
    let kernel_alive = process_alive(record.pid);
    let view_alive = record.view_pid.map(process_alive).unwrap_or(false);
    classify(Some(&record), kernel_alive, view_alive)
}

/// 进程是否仍存在（僵尸未回收也算存在）。
#[cfg(target_os = "linux")]
pub fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: `kill(pid, 0)` 是存在性探测，不发送信号；pid 已排除 0，
    // 非负整数直接透传给内核，错误经 errno 判定，无内存访问。
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    if rc == 0 {
        return true;
    }
    // EPERM：进程存在但不属于当前用户。
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// 非 Linux 平台没有进程组语义；Windows 由 Job Object 兜底，这里不做探测。
#[cfg(not(target_os = "linux"))]
pub fn process_alive(_pid: u32) -> bool {
    false
}

/// 终止残留内核及其进程组（先 SIGTERM，限时等待后退到 SIGKILL）。
///
/// 内核由视图以 `setpgid(0, 0)` 拉起，负 pid 只命中该组，不会误伤当前视图。
#[cfg(target_os = "linux")]
pub fn terminate_group(pid: u32) {
    if pid == 0 {
        return;
    }
    let target = pid as libc::pid_t;
    // SAFETY: `kill` 只接受整数 pid 与信号号，无指针参数。pid 来自本程序写入的
    // PID 记录（内核由视图以 setpgid(0,0) 拉起，是组长，负 pid 只命中该组）；
    // pid 复用场景最多多杀一个无关进程属已知残余风险，不构成 UB。
    unsafe {
        libc::kill(-target, libc::SIGTERM);
        libc::kill(target, libc::SIGTERM);
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1000);
    while std::time::Instant::now() < deadline && process_alive(pid) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // SAFETY: 同上——SIGTERM 后的兜底 SIGKILL，参数约束一致。
    unsafe {
        libc::kill(-target, libc::SIGKILL);
        libc::kill(target, libc::SIGKILL);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn terminate_group(_pid: u32) {}

/// 回收残留：终止进程组并清掉属于它的记录。
pub fn reclaim(record: &PidRecord) {
    terminate_group(record.pid);
    remove_if(record.pid);
}

#[cfg(test)]
mod tests;
