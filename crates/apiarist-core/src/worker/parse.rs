//! worker：模型输出解析。

use anyhow::{anyhow, Result};

use serde_json::Value;

pub(crate) fn parse_window_summary(text: &str) -> String {
    let start = text.find('{');
    let end = text.rfind('}');
    if let Some((s, e)) = start.zip(end).filter(|(s, e)| e > s) {
        if let Ok(obj) = serde_json::from_str::<Value>(&text[s..=e]) {
            if let Some(summary) = obj.get("summary").and_then(|v| v.as_str()) {
                let summary = summary.trim();
                if !summary.is_empty() {
                    return summary.chars().take(300).collect();
                }
            }
        }
    }
    truncate(text.trim(), 300)
}

/// 从模型输出中拆出 `CLAIM:` 行；没有时用正文首句作为声明。
pub(crate) fn split_claim(text: &str) -> (String, String) {
    let mut claim = None;
    let mut body = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("CLAIM:") {
            let rest = rest.trim();
            if !rest.is_empty() {
                claim = Some(rest.to_string());
                continue;
            }
        }
        body.push(line);
    }
    let body = body.join("\n").trim().to_string();
    let claim = claim.unwrap_or_else(|| {
        body.chars()
            .take(200)
            .collect::<String>()
            .replace('\n', " ")
    });
    (claim, body)
}

/// 解析核对结论（三态）：严格 JSON 优先；无法解析或结论缺失/非法即返回 `Err`，
/// 由调用方按“基础设施/格式未得出有效裁定”进入退避而非判任务失败（ADR 0041 D3）。
pub(crate) fn parse_verdict(text: &str) -> Result<(crate::worker::VerifyVerdict, String)> {
    use crate::worker::VerifyVerdict;
    let start = text.find('{');
    let end = text.rfind('}');
    let parsed = start
        .zip(end)
        .filter(|(s, e)| e > s)
        .and_then(|(s, e)| serde_json::from_str::<Value>(&text[s..=e]).ok());
    let Some(obj) = parsed else {
        return Err(anyhow!("语义核对未返回合法 JSON：{}", truncate(text, 200)));
    };
    let verdict = obj
        .get("verdict")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .ok_or_else(|| anyhow!("语义核对缺少 verdict"))?;
    let parsed_verdict = match verdict.as_str() {
        "pass" | "passed" | "verified" | "true" | "通过" => VerifyVerdict::Pass,
        "fail" | "failed" | "false" | "不通过" => VerifyVerdict::Fail,
        "unknown" | "uncertain" | "abstain" | "无法确定" | "不确定" => {
            VerifyVerdict::Unknown
        }
        other => return Err(anyhow!("语义核对 verdict 非法: {other}")),
    };
    let reason = obj
        .get("reason")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("（未给出理由）")
        .chars()
        .take(300)
        .collect();
    Ok((parsed_verdict, reason))
}

pub(crate) fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    }
}
