//! 端点发现：读取运行中的内核信息、端口探测与内核可执行文件定位。

use anyhow::{anyhow, Result};

use crate::server::EndpointInfo;

/// 读取本机运行中的内核信息；没有内核在跑时给出可操作的提示。
pub fn endpoint_info() -> Result<EndpointInfo> {
    crate::server::read_endpoint_info().ok_or_else(|| {
        anyhow!(
            "未找到运行中的内核（{}）；请先执行 apiarist serve",
            crate::paths::endpoint_path().display()
        )
    })
}

pub(super) fn ws_url(info: &EndpointInfo) -> String {
    format!("ws://127.0.0.1:{}/ws", info.port)
}

/// 同步探测端口（不依赖 tokio 运行时，供进程启动早期使用）。
pub(super) fn port_alive(port: u16) -> bool {
    use std::net::TcpStream;
    use std::time::Duration;
    let addr = format!("127.0.0.1:{port}");
    match addr.parse() {
        Ok(a) => TcpStream::connect_timeout(&a, Duration::from_millis(400)).is_ok(),
        Err(_) => false,
    }
}

/// 定位内核可执行文件：环境变量覆盖 → 与本程序同目录 → PATH。
pub(super) fn find_kernel_exe() -> Result<std::path::PathBuf> {
    if let Ok(p) = std::env::var("APIARIST_KERNEL_EXE") {
        let path = std::path::PathBuf::from(p);
        if path.is_file() {
            return Ok(path);
        }
        return Err(anyhow!(
            "APIARIST_KERNEL_EXE 指向的文件不存在：{}",
            path.display()
        ));
    }
    if let Ok(me) = std::env::current_exe() {
        if let Some(dir) = me.parent() {
            let sibling = dir.join(if cfg!(windows) {
                "apiarist.exe"
            } else {
                "apiarist"
            });
            if sibling.is_file() {
                return Ok(sibling);
            }
        }
    }
    // 交给 PATH 解析；不存在时 spawn 会报错并在此处给出可读信息
    Ok(std::path::PathBuf::from("apiarist"))
}
