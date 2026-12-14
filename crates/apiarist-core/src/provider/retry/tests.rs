//! provider/retry 单元测试：判定全是纯函数、时间注入，不碰真实网络。
//! 基准 = RFC 9110 §10.2.3（Retry-After）+ 手算历法锚点；用例清单见台账 §11 卡4。

use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

use super::*;

fn headers_with(name: &'static str, value: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(
        HeaderName::from_static(name),
        HeaderValue::from_str(value).unwrap(),
    );
    h
}

/// 固定时钟：epoch + secs，杜绝真实时间依赖（测试规范 §4.3）。
fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

/// U1：服务端给了明确且在上限内的秒数 → 遵守。
#[test]
fn retry_after_seconds_header_is_followed() {
    let h = headers_with("retry-after", "3");
    assert_eq!(
        status_wait(429, &h, 0),
        Some(Duration::from_secs(3)),
        "应遵守服务端的 3s 等待指示"
    );
}

/// U2：没有指示头 → 指数退避（1s、2s），且随 attempt 增长。
#[test]
fn missing_hint_falls_back_to_exponential_backoff() {
    let h = HeaderMap::new();
    assert_eq!(
        status_wait(500, &h, 0),
        Some(Duration::from_secs(1)),
        "首次重试退避 1s"
    );
    assert_eq!(
        status_wait(503, &h, 1),
        Some(Duration::from_secs(2)),
        "第二次重试退避 2s"
    );
}

/// U3：等待指示超过上限 → 不重试，错误直接抛给用户（裁定 3：不让一轮对话干等限流）。
#[test]
fn server_wait_beyond_cap_is_not_retried() {
    let secs = headers_with("retry-after", "3600");
    assert_eq!(
        status_wait(429, &secs, 0),
        None,
        "3600s 的指示超上限，不重试"
    );
    let future_date = headers_with("retry-after", "Fri, 01 Jan 2100 00:00:00 GMT");
    assert_eq!(
        status_wait(500, &future_date, 0),
        None,
        "远未来日期同样超上限，不重试"
    );
}

/// U4：HTTP-date 形态按注入的 now 计算；已过期 → 0（立即重试）。
#[test]
fn http_date_hint_is_computed_against_injected_now() {
    let future = headers_with("retry-after", "Thu, 01 Jan 1970 00:00:15 GMT");
    assert_eq!(
        wait_hint::server_wait(&future, at(10)),
        Some(Duration::from_secs(5)),
        "日期在 now 之后 5s → 等 5s"
    );
    let past = headers_with("retry-after", "Thu, 01 Jan 1970 00:00:05 GMT");
    assert_eq!(
        wait_hint::server_wait(&past, at(10)),
        Some(Duration::ZERO),
        "日期已过去 → 立即重试"
    );
}

/// U5：x-ratelimit-reset 是 epoch 秒；过去时间按 0 处理。
#[test]
fn ratelimit_reset_epoch_seconds_is_followed() {
    let future = headers_with("x-ratelimit-reset", "105");
    assert_eq!(
        wait_hint::server_wait(&future, at(100)),
        Some(Duration::from_secs(5)),
        "reset 在 5s 后 → 等 5s"
    );
    let past = headers_with("x-ratelimit-reset", "95");
    assert_eq!(
        wait_hint::server_wait(&past, at(100)),
        Some(Duration::ZERO),
        "reset 已过去 → 立即重试"
    );
}

/// U6：非法值视为「无指示」，退回指数退避而不是报错放弃。
#[test]
fn malformed_hint_falls_back_to_backoff() {
    let h = headers_with("retry-after", "soon");
    assert_eq!(
        wait_hint::server_wait(&h, at(10)),
        None,
        "解析不出来的值 = 无指示"
    );
    assert_eq!(
        status_wait(429, &h, 0),
        Some(Duration::from_secs(1)),
        "无指示时退回退避重试"
    );
}

/// U7：可重试状态码矩阵——429 与 5xx 可重试，其余（含超窗 413/400）不可。
#[test]
fn retryable_status_matrix() {
    let h = HeaderMap::new();
    for code in [429u16, 500, 502, 503] {
        assert!(is_retryable_status(code), "{code} 属瞬时失败，应可重试");
        assert!(status_wait(code, &h, 0).is_some(), "{code} 应进入重试分支");
    }
    for code in [200u16, 400, 401, 403, 404, 413, 422] {
        assert!(!is_retryable_status(code), "{code} 重发无益");
        assert!(status_wait(code, &h, 0).is_none(), "{code} 不应进重试分支");
    }
}

/// U8：预算封顶——attempt 达到 MAX_RETRIES 后即使可重试也不再重发。
#[test]
fn budget_exhausted_stops_retrying() {
    let h = HeaderMap::new();
    assert_eq!(
        status_wait(429, &h, MAX_RETRIES - 1),
        Some(Duration::from_secs(2)),
        "预算内最后一次仍重试"
    );
    assert_eq!(status_wait(429, &h, MAX_RETRIES), None, "预算用尽不再重试");
    assert_eq!(
        status_wait(500, &h, MAX_RETRIES + 3),
        None,
        "超发的 attempt 同样拦下"
    );
}

/// U9：耗尽文案——没重试过时原样保留（超窗标记等控制流信息不被改写）；
/// 重试过时带上次数，让用户知道「试过了」。
#[test]
fn exhausted_error_only_gains_retry_note_after_retries() {
    let plain = anyhow!("被限流（429）：稍后重试");
    assert_eq!(
        exhausted(plain, 0).to_string(),
        "被限流（429）：稍后重试",
        "未重试时原样保留"
    );
    let noted = exhausted(anyhow!("上游错误（503）"), 2);
    assert!(
        noted.to_string().contains("已自动重试 2 次"),
        "重试过要带次数：{noted}"
    );
}

/// U10：历法锚点——期望值是手算的历法常量（epoch / 2000 年 / 闰日），
/// 不是对算法的复现（测试规范 §4.2 禁自证预言）。
#[test]
fn civil_day_anchors_match_hand_computed_values() {
    assert_eq!(wait_hint::days_from_civil(1970, 1, 1), 0, "epoch 锚点");
    assert_eq!(wait_hint::days_from_civil(2000, 1, 1), 10957, "2000 年锚点");
    assert_eq!(wait_hint::days_from_civil(2024, 2, 29), 19782, "闰日锚点");
}
