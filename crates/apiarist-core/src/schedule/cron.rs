//! schedule：cron 解析与下次触发。

use anyhow::{anyhow, Result};
use chrono::{Datelike, Duration, Local, TimeZone, Timelike};

use super::*;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Field {
    allowed: Vec<bool>,
    restricted: bool,
}

impl Field {
    fn matches(&self, value: usize) -> bool {
        self.allowed.get(value).copied().unwrap_or(false)
    }

    fn any(&self) -> bool {
        self.allowed.iter().any(|v| *v)
    }
}

/// 校验 5 段 cron；返回首个错误（带示例）。
pub fn validate_cron(expr: &str) -> Result<()> {
    parse_cron(expr).map(|_| ())
}

pub(crate) fn parse_cron(expr: &str) -> Result<[Field; 5]> {
    let parts: Vec<&str> = expr.split_whitespace().collect();
    anyhow::ensure!(
        parts.len() == 5,
        "cron 必须是 5 段（分 时 日 月 周）；{CRON_HINT}"
    );
    let specs = [
        (parts[0], 0usize, 59usize, "分"),
        (parts[1], 0, 23, "时"),
        (parts[2], 1, 31, "日"),
        (parts[3], 1, 12, "月"),
        (parts[4], 0, 7, "周"),
    ];
    let mut fields: [Field; 5] = std::array::from_fn(|_| Field {
        allowed: vec![false; 61],
        restricted: false,
    });
    for (idx, (spec, min, max, label)) in specs.into_iter().enumerate() {
        fields[idx] = parse_field(spec, min, max, label)?;
    }
    // 周：0 与 7 都表示周日。
    if fields[4].allowed[7] {
        fields[4].allowed[0] = true;
    }
    anyhow::ensure!(
        fields.iter().all(|f| f.any()),
        "cron 字段没有可匹配的值；{CRON_HINT}"
    );
    Ok(fields)
}

pub(crate) fn parse_field(spec: &str, min: usize, max: usize, label: &str) -> Result<Field> {
    let mut allowed = vec![false; 61];
    let mut restricted = false;
    anyhow::ensure!(!spec.is_empty(), "cron {label} 字段为空；{CRON_HINT}");
    for token in spec.split(',') {
        anyhow::ensure!(!token.is_empty(), "cron {label} 存在空项；{CRON_HINT}");
        let (base, step) = match token.split_once('/') {
            Some((base, step)) => {
                let step: usize = step
                    .parse()
                    .map_err(|_| anyhow!("cron {label} 步长非法: {token}；{CRON_HINT}"))?;
                anyhow::ensure!(step > 0, "cron {label} 步长必须大于 0");
                (base, Some(step))
            }
            None => (token, None),
        };
        let (start, end) = if base == "*" {
            (min, max)
        } else if let Some((a, b)) = base.split_once('-') {
            let a = parse_num(a, label)?;
            let b = parse_num(b, label)?;
            (a, b)
        } else {
            let n = parse_num(base, label)?;
            (n, n)
        };
        anyhow::ensure!(
            start >= min && end <= max && start <= end,
            "cron {label} 取值越界（{min}-{max}）: {token}"
        );
        if start != min || end != max || step.is_some() {
            restricted = true;
        }
        let step = step.unwrap_or(1);
        let mut v = start;
        while v <= end {
            allowed[v] = true;
            v += step;
        }
    }
    Ok(Field {
        allowed,
        restricted,
    })
}

pub(crate) fn parse_num(raw: &str, label: &str) -> Result<usize> {
    raw.parse()
        .map_err(|_| anyhow!("cron {label} 必须是数字: {raw}；{CRON_HINT}"))
}

pub(crate) fn matches(fields: &[Field; 5], t: &chrono::DateTime<Local>) -> bool {
    if !fields[0].matches(t.minute() as usize)
        || !fields[1].matches(t.hour() as usize)
        || !fields[3].matches(t.month() as usize)
    {
        return false;
    }
    let dom = fields[2].matches(t.day() as usize);
    let dow = fields[4].matches(t.weekday().num_days_from_sunday() as usize);
    match (fields[2].restricted, fields[4].restricted) {
        (true, true) => dom || dow,
        (true, false) => dom,
        (false, true) => dow,
        (false, false) => true,
    }
}

/// 下一次触发时间（本地时区，精确到分钟）；一年内无匹配返回 None。
pub fn next_run(expr: &str, from_ms: i64) -> Result<Option<i64>> {
    let fields = parse_cron(expr)?;
    let start = Local
        .timestamp_millis_opt(from_ms)
        .single()
        .ok_or_else(|| anyhow!("时间戳非法: {from_ms}"))?;
    let mut t = start
        .with_second(0)
        .and_then(|x| x.with_nanosecond(0))
        .ok_or_else(|| anyhow!("时间戳无法规范化: {from_ms}"))?
        + Duration::minutes(1);
    for _ in 0..(366 * 24 * 60) {
        if matches(&fields, &t) {
            return Ok(Some(t.timestamp_millis()));
        }
        t += Duration::minutes(1);
    }
    Ok(None)
}
