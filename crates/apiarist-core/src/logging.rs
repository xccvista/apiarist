//! 日志门面接线与「失败留痕」扩展。
//!
//! apiarist-core 是 lib，只依赖 `log` 门面，不绑架可执行程序的日志实现选择；
//! 本模块提供两样东西：
//!
//! 1. [`init_stderr`]：一个零额外依赖的极简 stderr logger，供两个二进制
//!    （`apiarist` / `apiarist-view`）在入口安装。级别取 `RUST_LOG`（只识别
//!    `off|error|warn|info|debug|trace` 单词，缺省 `info`）。不引 env_logger：
//!    本项目只需要「一个级别 + stderr」，自写 ~40 行比拉入 regex 更划算。
//! 2. [`LogErr`]：把「不想中断、但绝不能无声」的错误统一留痕，替代裸
//!    `let _ = ...`（review M4）。
//!
//! # 用法
//!
//! ```
//! use apiarist_core::logging::LogErr;
//!
//! let r: Result<(), std::io::Error> = Ok(());
//! r.ignore_with_log("示例写入"); // Ok 时静默；Err 时 log::warn! 留痕
//! ```

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

/// 全局 logger 是否已安装（重复 `init_stderr` 调用取首次，与 log 门面行为一致）。
static INITED: AtomicBool = AtomicBool::new(false);

struct StderrLogger {
    filter: log::LevelFilter,
}

impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= self.filter
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        // 输出走 stderr，永不占用协议通道。格式刻意简短：
        // 级别 + 模块路径 + 消息；GUI 场景由外部重定向或落盘。
        let mut err = std::io::stderr();
        let _ = writeln!(
            err,
            "[{:>5}] {} {}",
            record.level().to_string().to_lowercase(),
            record.target(),
            record.args()
        );
    }

    fn flush(&self) {
        let _ = std::io::stderr().flush();
    }
}

fn filter_from_env() -> log::LevelFilter {
    match std::env::var("RUST_LOG")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "off" => log::LevelFilter::Off,
        "error" => log::LevelFilter::Error,
        "warn" => log::LevelFilter::Warn,
        "debug" => log::LevelFilter::Debug,
        "trace" => log::LevelFilter::Trace,
        // 未设置 / 无法识别的值统一回退 info，与常见门面惯例一致。
        _ => log::LevelFilter::Info,
    }
}

/// 安装 stderr logger。必须在任何日志发生前调用（二进制入口第一件事）；
/// 重复调用无副作用。返回 `false` 表示已有 logger（不视为错误）。
pub fn init_stderr() -> bool {
    if INITED.swap(true, Ordering::SeqCst) {
        return false;
    }
    let filter = filter_from_env();
    // set_logger 只在「已安装 logger」时失败；INITED 已挡住自身重入，
    // 其余情况（外部先装过）保留外部安装并如实返回 false。
    if log::set_boxed_logger(Box::new(StderrLogger { filter })).is_ok() {
        log::set_max_level(filter);
        true
    } else {
        false
    }
}

/// 「不中断，但要留痕」：`Err` 时 `log::warn!` 一行，然后吞掉。
///
/// 使用守则（review M4）：
/// - 只用于**失败可容忍**的次要路径（事件补记、审计附加写、UI 通知等）；
/// - 主流程错误仍必须 `?` 或显式分支处理，不得用本扩展伪装成功；
/// - `label` 写中文短句、说明丢了什么，日志按 `warn` 级出 stderr。
pub trait LogErr {
    /// 丢弃结果；`Err` 时以 `warn` 级记录 `{label}：{错误}`。
    fn ignore_with_log(self, label: &str);
}

impl<T, E: std::fmt::Display> LogErr for Result<T, E> {
    fn ignore_with_log(self, label: &str) {
        if let Err(e) = self {
            log::warn!("{label}：{e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// 捕获 log 输出的替身（spec §6.1：手写替身，不引 mock 框架）。
    /// 容器放全局静态：`set_boxed_logger` 全进程只允许装一次，替身实例
    /// 必须跨用例存活，捕获结果经共享向量传递。
    struct CaptureLogger;

    static CAPTURED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    impl log::Log for CaptureLogger {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() <= log::Level::Warn
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                CAPTURED
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(format!("[{}] {}", record.level(), record.args()));
            }
        }
        fn flush(&self) {}
    }

    /// 串行化「装 logger / 动 RUST_LOG」的用例：log 门面与进程 env 都是
    /// 全局状态，并行跑会互相踩（spec §4.3 确定性）。
    static GLOBAL_LOCK: Mutex<()> = Mutex::new(());

    fn with_capture<R>(f: impl FnOnce() -> R) -> (R, Vec<String>) {
        let _guard = GLOBAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        CAPTURED.lock().unwrap_or_else(|e| e.into_inner()).clear();
        // 首次安装成功，后续用例复用同一替身（install 失败无副作用）。
        let _ = log::set_boxed_logger(Box::new(CaptureLogger));
        log::set_max_level(log::LevelFilter::Warn);
        let r = f();
        let out = std::mem::take(&mut *CAPTURED.lock().unwrap_or_else(|e| e.into_inner()));
        (r, out)
    }

    #[test]
    fn log_err_ok_path_emits_nothing() {
        let (_, out) = with_capture(|| {
            let ok: Result<u8, std::io::Error> = Ok(7);
            ok.ignore_with_log("测试成功路径");
        });
        assert!(out.is_empty(), "Ok 路径不得留痕，实际：{out:?}");
    }

    #[test]
    fn log_err_err_path_warns_with_label_and_error() {
        // 断言 warn 文案含 label 与原始错误（T5：错误路径必须可甄别）。
        let (_, out) = with_capture(|| {
            let bad: Result<(), std::io::Error> = Err(std::io::Error::other("boom"));
            bad.ignore_with_log("测试失败路径");
        });
        assert_eq!(out.len(), 1, "Err 路径应恰好一条 warn，实际：{out:?}");
        assert!(out[0].starts_with("[WARN]"), "应为 warn 级：{}", out[0]);
        assert!(
            out[0].contains("测试失败路径") && out[0].contains("boom"),
            "文案应含 label 与原始错误：{}",
            out[0]
        );
    }

    #[test]
    fn env_filter_parses_known_words() {
        // 进程级 env 与 log 门面全局状态：拿全局锁串行，测毕还原。
        let _guard = GLOBAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("RUST_LOG").ok();
        for (word, expect) in [
            ("off", log::LevelFilter::Off),
            ("error", log::LevelFilter::Error),
            ("warn", log::LevelFilter::Warn),
            ("debug", log::LevelFilter::Debug),
            ("trace", log::LevelFilter::Trace),
            ("INFO", log::LevelFilter::Info),
            ("nonsense", log::LevelFilter::Info),
        ] {
            std::env::set_var("RUST_LOG", word);
            assert_eq!(filter_from_env(), expect, "RUST_LOG={word} 解析错误");
        }
        std::env::remove_var("RUST_LOG");
        assert_eq!(filter_from_env(), log::LevelFilter::Info, "缺省应回退 info");
        match saved {
            Some(v) => std::env::set_var("RUST_LOG", v),
            None => std::env::remove_var("RUST_LOG"),
        }
    }
}
