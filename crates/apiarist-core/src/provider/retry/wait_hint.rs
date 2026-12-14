//! provider/retry：服务端等待指示（Retry-After / x-ratelimit-reset）的解析。
//!
//! 为什么手搓 HTTP-date：chrono 现有 features（clock+std）不含日期解析，
//! 为一个响应头开 parsing feature 会扩大全 workspace 的构建面；RFC 9110
//! 只要求生成 IMF-fixdate 形态（`Wed, 21 Oct 2015 07:28:00 GMT`），
//! 手搓 + 历法锚点测试更可控。另两种遗留日期形态按解析失败处理
//! （返回 None → 调用方退回指数退避），不值得为它们加兼容表。

use std::time::{Duration, SystemTime};

use reqwest::header::HeaderMap;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// 解析「服务端希望等多久」：Retry-After 优先，其次 x-ratelimit-reset。
/// 两种头的数字语义不同，**必须分流**：Retry-After 的纯数字是「等待秒数」，
/// x-ratelimit-reset 的纯数字是「epoch 秒时刻」（混用会把 2026 年的时刻
/// 当成等几亿年）。仅在头存在且可解析时返回 Some(等待时长)——已过期的时间
/// 按 0 处理（立即可重试）；None = 无有效指示，调用方退回指数退避。
/// `now` 注入以便测试，不依赖真实时钟。
pub(super) fn server_wait(headers: &HeaderMap, now: SystemTime) -> Option<Duration> {
    if let Some(raw) = headers.get("retry-after").and_then(|v| v.to_str().ok()) {
        let v = raw.trim();
        if let Ok(secs) = v.parse::<u64>() {
            return Some(Duration::from_secs(secs));
        }
        return parse_http_date(v, now);
    }
    let raw = headers
        .get("x-ratelimit-reset")
        .and_then(|v| v.to_str().ok())?;
    parse_epoch_seconds(raw.trim(), now)
}

/// epoch 秒形态（x-ratelimit-reset 的兼容路径）：过去时间按 0 处理。
fn parse_epoch_seconds(v: &str, now: SystemTime) -> Option<Duration> {
    let secs: i64 = v.parse().ok()?;
    if secs < 0 {
        return None;
    }
    let target = SystemTime::UNIX_EPOCH + Duration::from_secs(secs as u64);
    Some(target.duration_since(now).unwrap_or_default())
}

/// HTTP-date（IMF-fixdate）形态：算与 `now` 的差值；过去时间按 0 处理。
fn parse_http_date(v: &str, now: SystemTime) -> Option<Duration> {
    let mut it = v.split_whitespace();
    it.next()?; // 星期名（含逗号），不参与计算
    let day: u32 = it.next()?.trim_end_matches(',').parse().ok()?;
    let mon = it.next()?;
    let month = MONTHS.iter().position(|m| m.eq_ignore_ascii_case(mon))? + 1;
    let year: i64 = it.next()?.parse().ok()?;
    let mut clock = it.next()?.split(':');
    let (h, mi, s): (u32, u32, u32) = (
        clock.next()?.parse().ok()?,
        clock.next()?.parse().ok()?,
        clock.next()?.parse().ok()?,
    );
    // s == 60 容忍闰秒；其余越界一律按非法处理。
    if h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let epoch_secs = days_from_civil(year, month as i64, day as i64) * 86_400
        + h as i64 * 3_600
        + mi as i64 * 60
        + s as i64;
    if epoch_secs < 0 {
        return None; // 1970 之前的日期不会出现在 HTTP 里；防负 Duration
    }
    let target = SystemTime::UNIX_EPOCH + Duration::from_secs(epoch_secs as u64);
    Some(target.duration_since(now).unwrap_or_default())
}

///  civil 日期距 epoch 的天数（1970-01-01 = 0）。Howard Hinnant 的
/// days_from_civil，O(1) 无查找表；正确性由锚点测试钉住（epoch / 2000 /
/// 闰日，期望值是手算历法常量而非算法复现）。
pub(super) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = (m + 9) % 12; // 三月当作一年中的第 0 个月
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
