//! 启动失败处理与窗口几何。

use crate::ui::*;
use crate::view_state;

pub(crate) fn log_startup_failure(msg: &str) {
    use std::io::Write;
    let line = format!(
        "{} apiarist-view 启动失败：{msg}\n",
        chrono::Local::now().to_rfc3339()
    );
    let dir = apiarist_core::paths::log_dir();
    let _ = std::fs::create_dir_all(&dir).and_then(|_| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("view-startup.log"))
            .and_then(|mut f| f.write_all(line.as_bytes()))
    });
    eprintln!("{}", line.trim_end());
}

/// GUI 子系统下 stdout/stderr 不可见，启动失败必须弹框，否则用户只看到「双击没反应」。
#[cfg(windows)]
pub(crate) fn fatal(msg: &str) -> ! {
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    log_startup_failure(msg);
    use windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW;
    let text = wide(msg);
    let title = wide("apiarist-view 启动失败");
    // SAFETY: `wide()` 生成的两个 Vec<u16> 均以 NUL 结尾且在调用期间保持存活（栈上借用），
    // 传给 MessageBoxW 的指针有效；hWnd 传 null 允许，uType 是合法标志组合。
    unsafe {
        // MB_ICONERROR | MB_OK
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            0x0000_0010,
        );
    }
    std::process::exit(1);
}

#[cfg(not(windows))]
pub(crate) fn fatal(msg: &str) -> ! {
    log_startup_failure(msg);
    std::process::exit(1);
}

/// 当前窗口几何 → 视图态几何。宽高非法（含窗口尚未完成布局）时返回 None。
pub(crate) fn rect_from_bounds(bounds: Bounds<Pixels>) -> Option<view_state::WindowRect> {
    let w = bounds.size.width.to_i32();
    let h = bounds.size.height.to_i32();
    if w <= 0 || h <= 0 {
        return None;
    }
    Some(view_state::WindowRect {
        x: bounds.origin.x.to_i32(),
        y: bounds.origin.y.to_i32(),
        w: w as u32,
        h: h as u32,
    })
}

/// 启动窗口几何：上次保存的几何通过校验（宽高下限 + 屏幕边界）才应用，
/// 否则回退到居中的默认尺寸。
pub(crate) fn initial_window_bounds(
    saved: Option<&view_state::ViewState>,
    cx: &App,
) -> WindowBounds {
    match saved
        .and_then(|s| s.window)
        .and_then(view_state::sanitize_window)
    {
        Some(r) => WindowBounds::Windowed(Bounds {
            origin: point(px(r.x as f32), px(r.y as f32)),
            size: size(px(r.w as f32), px(r.h as f32)),
        }),
        None => WindowBounds::centered(size(px(1180.), px(760.)), cx),
    }
}
