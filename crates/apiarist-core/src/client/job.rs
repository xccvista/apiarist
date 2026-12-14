//! Windows Job Object：把内核及其所有子孙进程绑定到视图进程。
//!
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 表示：父进程一旦退出（正常关窗、panic、
//! `process::exit`、被任务管理器强杀），OS 关闭最后一个 Job 句柄时会终止 Job 内
//! 全部进程 —— **不依赖父进程有机会执行收尾代码**。这是「关视图即关内核」的硬保证。

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

pub(super) fn bind(child: &std::process::Child) -> Option<HANDLE> {
    use std::os::windows::io::AsRawHandle;
    // SAFETY: 以下 Win32 调用均满足各自契约——
    // - `CreateJobObjectW` 允许 lpAttributes/lpName 传 null；返回句柄或 null，均已分支处理；
    // - `mem::zeroed`：`JOBOBJECT_EXTENDED_LIMIT_INFORMATION` 全为整型/布尔 POD 字段，
    //   全零是其合法表示（微软文档建议先 ZeroMemory 再填字段）；
    // - `SetInformationJobObject` 的缓冲指针指向栈上 `info` 且 size 与其类型一致；
    // - `child.as_raw_handle()` 在 `&Child` 借用期内有效，Assign 是同步调用；
    // - `CloseHandle` 只作用于本函数创建且确认不再持有的 job 句柄（成功路径交给调用方）。
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ok == 0 {
            CloseHandle(job);
            return None;
        }
        // 父进程本身可能已处于宿主 Job（Win8+ 允许嵌套 Job）。assign 失败时降级为
        // 「保留 Child 句柄 + 显式 kill」；宿主 Job 收尾同样会带走内核。
        if AssignProcessToJobObject(job, child.as_raw_handle()) == 0 {
            CloseHandle(job);
            return None;
        }
        Some(job)
    }
}

pub(super) fn close(job: HANDLE) {
    // SAFETY: `job` 由 `bind` 创建且仅在 Drop 收尾时传入一次，句柄仍有效；
    // 调用后不再使用该句柄（调用方随后即丢弃）。
    unsafe {
        CloseHandle(job);
    }
}
