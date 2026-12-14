//! 知识页共用的时间显示工具。
//!
//! 知识投影各表（源文档 / 快照 / 知识卡）写入的都是**毫秒** Unix 时间戳，
//! 而面板要显示给人看。格式化口径只在这里定义一份，避免各区块各写一套。

/// 毫秒时间戳 → 「YYYY-MM-DD HH:MM」。
///
/// 解析不出来返回空串而不是占位文案：宁可少一个字段，也不要显示一个假时间。
pub(super) fn kn_time_label(millis: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(millis)
        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::kn_time_label;

    #[test]
    fn formats_millis_as_minute_precision() {
        // 2026-12-08T00:00:00Z 的毫秒值。
        assert_eq!(kn_time_label(1_796_688_000_000), "2026-12-08 00:00");
    }

    #[test]
    fn out_of_range_returns_empty_instead_of_a_fake_time() {
        assert_eq!(kn_time_label(i64::MAX), "");
        assert_eq!(kn_time_label(0), "1970-01-01 00:00");
    }
}
