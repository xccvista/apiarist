//! 视图与内核的生命周期绑定：`KernelGuard` 与优雅停机请求。

use serde_json::json;

/// 视图与其拉起的内核之间的生命周期绑定。
///
/// - `owns() == true`：内核是本进程拉起的**子进程**，收尾时必须一并关闭；
/// - `owns() == false`：复用外部手动 `apiarist serve`，不干涉其生命周期。
///
/// `Drop` 也会收尾；但更硬的保证来自 Job Object —— 即使 GUI 走 `process::exit`
/// 或崩溃导致 `Drop` 根本没机会执行，OS 也会在关闭 Job 句柄时终止内核。
pub struct KernelGuard {
    pub(super) child: Option<std::process::Child>,
    pub(super) pid: u32,
    #[cfg(windows)]
    pub(super) job: Option<windows_sys::Win32::Foundation::HANDLE>,
    pub(super) stopped: bool,
}

impl KernelGuard {
    /// 是否为本次启动拉起的内核。
    pub fn owns(&self) -> bool {
        self.child.is_some()
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// 非阻塞探测子进程是否已退出；返回 `Some(status)` 表示已退出。
    ///
    /// 复用外部内核（没有子进程句柄）时恒为 `None`；`try_wait` 本身出错也按
    /// 「尚未退出」处理 —— 调用点都是在等待端口就绪的轮询里，下一轮会重试。
    pub(super) fn try_exit_status(&mut self) -> Option<std::process::ExitStatus> {
        self.child.as_mut()?.try_wait().ok().flatten()
    }

    /// 正常收尾：先请求优雅停机，退不掉就强杀。
    pub fn stop(&mut self) {
        self.stop_with(true)
    }

    /// 启动失败路径：不做无谓的停机请求，直接结束刚拉起的进程。
    pub(super) fn stop_hard(&mut self) {
        self.stop_with(false)
    }

    fn stop_with(&mut self, graceful: bool) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        // 复用的外部内核没有子进程句柄：不干涉它的生命周期。
        let Some(child) = self.child.as_mut() else {
            return;
        };
        if graceful {
            request_graceful_shutdown();
        }
        // 优雅停机给 1.5s；超时就 kill（不能再靠 taskkill，保留 Child 句柄才不会误杀 pid 复用者）
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(50))
                }
                _ => {
                    // 强杀收尾：kill 失败通常意味着进程已退出，wait 只是回收僵尸；静默。
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }
        // 强杀不会走 server.rs 的收尾，endpoint.json 会残留；仅清理属于本次内核的那份。
        if let Some(info) = crate::server::read_endpoint_info() {
            if info.pid == self.pid {
                // 收尾/通知路径：失败无可补救（对端已断开、文件本就不在），刻意静默。
                let _ = std::fs::remove_file(crate::paths::endpoint_path());
            }
        }
        crate::runtime::remove_if(self.pid);
        // Linux：内核是进程组长（见 ensure_kernel 的 setpgid），组内可能还有 run_script /
        // MCP 子孙；子进程已 wait，此时负 pid 只命中该组，不会误伤视图自身。
        #[cfg(target_os = "linux")]
        // SAFETY: 纯整数参数的 kill 调用，无指针。self.pid 记录的是本 guard 拉起的
        // 进程组组长；走到这里子进程已 wait，负 pid 只清扫其子孙所在的进程组。
        unsafe {
            libc::kill(-(self.pid as libc::pid_t), libc::SIGKILL);
        }
        #[cfg(windows)]
        if let Some(job) = self.job.take() {
            // 关闭 Job 会终止仍挂在该 Job 里的所有子孙进程（兜底 run_script 拉起的 PowerShell）
            super::job::close(job);
        }
    }
}

impl Drop for KernelGuard {
    fn drop(&mut self) {
        self.stop_with(true);
    }
}

/// 通过 loopback 请求内核优雅退出。放独立线程跑 tokio，避免与调用方的运行时冲突。
fn request_graceful_shutdown() {
    let spawned = std::thread::Builder::new()
        .name("apiarist-kernel-shutdown".into())
        .spawn(|| {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async {
                // 收尾/通知路径：失败无可补救（对端已断开、文件本就不在），刻意静默。
                let _ = tokio::time::timeout(std::time::Duration::from_millis(1200), async {
                    if let Ok(mut c) = super::rpc::Client::connect().await {
                        // 收尾/通知路径：失败无可补救（对端已断开、文件本就不在），刻意静默。
                        let _ = c.call("kernel/shutdown", json!({}), |_| {}).await;
                    }
                })
                .await;
            });
        });
    if let Ok(handle) = spawned {
        // 收尾/通知路径：失败无可补救（对端已断开、文件本就不在），刻意静默。
        let _ = handle.join();
    }
}
