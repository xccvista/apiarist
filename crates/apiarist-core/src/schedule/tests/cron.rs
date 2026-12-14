//! schedule 测试：cron。

use super::super::*;
use chrono::{Datelike, Local, TimeZone, Timelike};

#[test]
fn cron_validation_accepts_common_forms_and_rejects_bad() {
    for ok in [
        "* * * * *",
        "0 9 * * 1-5",
        "*/15 0-6 1,15 * *",
        "30 2 * * 7",
    ] {
        assert!(validate_cron(ok).is_ok(), "应接受: {ok}");
    }
    for bad in [
        "",
        "* * * *",
        "60 * * * *",
        "* 24 * * *",
        "0 9 * 13 *",
        "x * * * *",
        "*/0 * * * *",
    ] {
        assert!(validate_cron(bad).is_err(), "应拒绝: {bad}");
    }
}

#[test]
fn next_run_is_strictly_after_from() {
    let from = chrono::Local
        .with_ymd_and_hms(2026, 3, 2, 8, 30, 0)
        .single()
        .unwrap()
        .timestamp_millis();
    // 每天 09:00 → 当天 09:00。
    let next = next_run("0 9 * * *", from).unwrap().unwrap();
    let t = Local.timestamp_millis_opt(next).single().unwrap();
    assert_eq!((t.hour(), t.minute()), (9, 0));
    assert_eq!(t.day(), 2);
    // 周一 09:00 → 下一个周一。
    let next = next_run("0 9 * * 1", from).unwrap().unwrap();
    let t = Local.timestamp_millis_opt(next).single().unwrap();
    assert_eq!(t.weekday(), chrono::Weekday::Mon);
}
