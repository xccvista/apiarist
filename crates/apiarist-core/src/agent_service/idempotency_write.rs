//! 幂等日志的持久化写入与冲突判定：fsync 后替换，冲突用独立错误类型。

use super::idempotency::{Begin, JournalRecord};
use anyhow::Result;
/// 请求键已被不同请求体占用；用独立错误类型让上层无需匹配中文文案。
#[derive(Debug)]
pub struct RequestConflict;

impl std::fmt::Display for RequestConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("requestId 已用于另一份请求体；同一 requestId 只能对应同一请求")
    }
}

impl std::error::Error for RequestConflict {}

/// 写临时文件并落盘（fsync）后再继续，降低掉电后只剩半截/空文件的风险。
pub(super) fn write_durable(path: &std::path::Path, text: &str) -> Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(())
}

pub(super) fn classify(existing: JournalRecord, request_hash: &str) -> Result<Begin> {
    if existing.request_hash != request_hash {
        return Err(anyhow::Error::new(RequestConflict));
    }
    if existing.is_done() {
        Ok(Begin::Done(existing))
    } else {
        Ok(Begin::Pending(existing))
    }
}
