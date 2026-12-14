//! 内核自动拉起：确认内核在跑，否则作为无控制台子进程启动并等待端口就绪。

use anyhow::{anyhow, Result};

use super::endpoint::{find_kernel_exe, port_alive};
use super::guard::KernelGuard;
use crate::server::EndpointInfo;

/// 确认内核在跑；没有则**作为无控制台的子进程**拉起 `apiarist serve` 并等待端口就绪。
///
/// - 复用同一数据目录（继承 `APIARIST_DATA_DIR`），状态无缝；
/// - 残留的旧 `endpoint.json`（内核已死）会被新实例覆盖；
/// - 子进程 stdout/stderr 全部落 `null`（**绝不接管道**，规避「日志写满无人读取 →
///   阻塞内核运行时」事故，见 GUI 证据包 §3 事故二）；
/// - Windows 下 `CREATE_NO_WINDOW` 不弹控制台；**不再 BREAKAWAY_FROM_JOB**：内核是
///   本进程的直接子进程，并放进 `KILL_ON_JOB_CLOSE` 的 Job，随视图一同结束；
/// - 返回 [`KernelGuard`]，调用方须持有到视图关闭并调用 `stop()`。
///   复用外部手动启动的内核时 guard 为借用态，`stop()` 不关闭它。
pub fn ensure_kernel() -> Result<(EndpointInfo, KernelGuard)> {
    // 1) 判定已有内核：复用 / 回收强杀残留 / 拒绝 / 重新拉起（NFR-04）。
    let endpoint = crate::server::read_endpoint_info();
    let port_live = endpoint
        .as_ref()
        .map(|info| port_alive(info.port))
        .unwrap_or(false);
    match crate::runtime::plan_startup(port_live, crate::runtime::detect()) {
        crate::runtime::StartupAction::Reuse => {
            // plan_startup 保证端口活着；端点信息来自上面的读取。
            if let Some(info) = endpoint {
                let pid = info.pid;
                return Ok((
                    info,
                    KernelGuard {
                        child: None,
                        pid,
                        #[cfg(windows)]
                        job: None,
                        stopped: true,
                    },
                ));
            }
        }
        crate::runtime::StartupAction::Reclaim => {
            // 记录属于已死的视图进程：终止内核进程组，清掉记录与陈旧端点。
            if let Some(record) = crate::runtime::read() {
                crate::runtime::reclaim(&record);
            }
            // 清理残留端点文件：本就不在或无权限删除都无需中断启动。
            let _ = std::fs::remove_file(crate::paths::endpoint_path());
        }
        crate::runtime::StartupAction::Refuse => {
            let pid = crate::runtime::read().map(|r| r.pid).unwrap_or(0);
            return Err(anyhow!(
                "检测到内核进程（pid {pid}）仍在运行但端点不可达；为避免误杀外部 `apiarist serve`，已拒绝自动接管。请稍候重试或先结束该进程"
            ));
        }
        crate::runtime::StartupAction::Spawn => {
            // 没有活内核：清掉陈旧的端点信息与 PID 记录，避免新实例误连。
            if endpoint.is_some() {
                // 清理残留端点文件：本就不在或无权限删除都无需中断启动。
                let _ = std::fs::remove_file(crate::paths::endpoint_path());
            }
            crate::runtime::remove();
        }
    }

    // 2) 找内核并以无控制台子进程方式启动
    let kernel = find_kernel_exe()?;
    let mut cmd = std::process::Command::new(&kernel);
    cmd.arg("serve")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        // 让内核把「视图自拉」写进 kernel.pid，下次启动才能识别强杀残留。
        .env("APIARIST_KERNEL_OWNER", crate::runtime::OWNER_VIEW)
        .env("APIARIST_VIEW_PID", std::process::id().to_string());

    #[cfg(windows)]
    let child = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| anyhow!("已尝试自动启动内核（{}）但失败: {e}", kernel.display()))?
    };
    #[cfg(not(windows))]
    let child = {
        // Linux 生命周期双保险（ADR 0014 D6）：
        // - `PR_SET_PDEATHSIG`：创建线程消失即向内核对发 SIGTERM，视图崩溃/被 SIGKILL 时
        //   内核走既有优雅停机，不留孤儿；因此本函数必须从常驻线程（视图 main）调用。
        // - `setpgid(0, 0)`：内核自成进程组，收尾时 `kill(-pid)` 可一并清掉 run_script /
        //   MCP 等子孙进程；手动 `apiarist serve` 不经此路径，互不影响。
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::process::CommandExt;
            // SAFETY: `pre_exec` 的闭包在 fork 与 exec 之间执行，只能调用 async-signal-safe
            // 函数——这里只调 `setpgid` / `prctl` 两个 libc 直接调用，不触碰堆、锁或 std IO；
            // 失败以 io::Error 返回并转为 exec 失败，不会带着半初始化状态继续。
            unsafe {
                cmd.pre_exec(|| {
                    if libc::setpgid(0, 0) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }
        cmd.spawn()
            .map_err(|e| anyhow!("已尝试自动启动内核（{}）但失败: {e}", kernel.display()))?
    };

    let pid = child.id();
    #[cfg(windows)]
    let job = super::job::bind(&child);
    let mut guard = KernelGuard {
        child: Some(child),
        pid,
        #[cfg(windows)]
        job,
        stopped: false,
    };

    // 3) 等端口就绪（内核要开 SQLite / 绑端口，给足余量；提前退出则快速失败）
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        if let Some(status) = guard.try_exit_status() {
            guard.stop_hard();
            return Err(anyhow!(
                "内核进程启动后立即退出（{status}）；可手动运行 `apiarist serve` 查看报错"
            ));
        }
        // 运行信息必须来自本次拉起的内核，避免误连并发启动的另一实例
        if let Some(info) = crate::server::read_endpoint_info() {
            if info.pid == pid && port_alive(info.port) {
                return Ok((info, guard));
            }
        }
        if std::time::Instant::now() >= deadline {
            guard.stop_hard();
            return Err(anyhow!(
                "等待内核就绪超时（15s）；可手动运行 `apiarist serve` 排查"
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}
