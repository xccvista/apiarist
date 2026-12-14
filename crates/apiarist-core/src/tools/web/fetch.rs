//! `web_fetch` 工具：抓取单个 URL 并返回正文文本（无 JS 渲染、无浏览器）。
//!
//! 分层定位（OpenClaw web tools 口径）：`web_search` 找链接 → `web_fetch` 读正文
//! → JS 重页面 / 登录态走浏览器 MCP 委托（内核不内置浏览器，见 README）。
//!
//! 边界：
//! - 仅接受 http/https（file、javascript 等 scheme 直接拒绝），URL 含控制字符拒绝；
//! - 正文按流读取、上限 [`MAX_BODY_BYTES`]，超限截断并显式标注，不让单页打爆内核内存；
//! - HTML 走 [`super::html::extract_text`] 抽正文，纯文本 / JSON / XML 原样返回，
//!   其余 content-type（图片 / PDF 等二进制）明确报错不猜；
//! - 免授权（只读 GET，能力严格弱于已授权的 `run_script`；SSRF 立场见模块文档）；
//! - 审计只记 scheme+host+path（URL query 常带 token，去 query/fragment 后落库）。

use super::html;
use super::{arg_str, ToolEnv, ToolOutcome, UNTRUSTED_NOTE};
use crate::audit::{self, AuditEvent};
use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use tokio::sync::watch;

/// 正文读取上限（字节）：超限停读并标注截断。
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
/// 抽取文本的缺省 / 最大字符数；上限对齐 `tools::MAX_OUTPUT`。
const DEFAULT_CHARS: usize = 8000;
const MAX_CHARS: usize = 24000;

pub(crate) async fn run(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let url = arg_str(args, "url")
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .ok_or_else(|| anyhow!("缺少 url 或 url 为空"))?;
    validate_url(url)?;
    let max_chars = parse_max_chars(args);

    // 总超时与取消口径对齐 web_search：select! 三分支，谁先到谁生效。
    let fetched = tokio::select! {
        r = grab(url) => r,
        _ = cancel_rx.changed() => return Ok(ToolOutcome::cancelled()),
        _ = tokio::time::sleep(std::time::Duration::from_secs(
            super::providers::TIMEOUT_SECS,
        )) => {
            record_audit(env, url, None, 0, false, Some("超时"));
            return Ok(ToolOutcome::err(format!(
                "网页抓取超时（{} 秒），请稍后重试或检查地址。",
                super::providers::TIMEOUT_SECS
            )));
        }
    };
    let f = match fetched {
        Ok(f) => f,
        Err(e) => {
            record_audit(env, url, None, 0, false, Some(&e.to_string()));
            return Ok(ToolOutcome::err(format!("网页抓取失败：{e}")));
        }
    };
    let (text, clipped) = clip(&f.text, max_chars);
    let truncated = clipped || f.body_truncated;
    record_audit(
        env,
        url,
        Some(&f.content_type),
        text.chars().count(),
        truncated,
        None,
    );
    Ok(ToolOutcome::ok(format_page(&f, &text, truncated)))
}

/// 仅放行 http/https；控制字符（换行注入等）一并拒绝。
fn validate_url(url: &str) -> Result<()> {
    if url.chars().any(|c| c.is_control()) {
        return Err(anyhow!("url 含控制字符，已拒绝"));
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        Ok(())
    } else {
        Err(anyhow!(
            "web_fetch 仅支持 http/https 地址（file、javascript 等其他 scheme 不允许）"
        ))
    }
}

struct Fetched {
    final_url: String,
    content_type: String,
    text: String,
    /// 正文超过 [`MAX_BODY_BYTES`] 被截断。
    body_truncated: bool,
}

/// 请求体类型分流：HTML 抽正文；纯文本类原样；二进制拒绝。
enum BodyKind {
    Html,
    Plain,
    Unsupported(String),
}

impl BodyKind {
    /// content-type 缺失时按首字符嗅探：像标签的按 HTML，否则按纯文本。
    fn of(content_type: &str, raw: &str) -> Self {
        let base = content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if base.is_empty() {
            return if raw.trim_start().starts_with('<') {
                Self::Html
            } else {
                Self::Plain
            };
        }
        if base == "text/html" || base.ends_with("+html") || base == "application/xhtml+xml" {
            return Self::Html;
        }
        if base.starts_with("text/")
            || base == "application/json"
            || base == "application/xml"
            || base.ends_with("+json")
        {
            return Self::Plain;
        }
        Self::Unsupported(base)
    }
}

async fn grab(url: &str) -> Result<Fetched> {
    let resp = super::providers::build_client()?
        .get(url)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,text/plain;q=0.8,*/*;q=0.5",
        )
        .send()
        .await
        .with_context(|| format!("连接失败：{url}"))?;
    let status = resp.status();
    let final_url = resp.url().to_string();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .trim()
        .to_string();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "HTTP {}（{}）：{}",
            status.as_u16(),
            status.canonical_reason().unwrap_or("?"),
            super::providers::brief_body(&body)
        ));
    }
    // 流式限长读取：超限即停，不把整页灌进内存。
    let mut stream = resp;
    let mut bytes: Vec<u8> = Vec::new();
    let mut body_truncated = false;
    while let Some(chunk) = stream.chunk().await.context("读取响应正文失败")? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_BODY_BYTES {
            bytes.truncate(MAX_BODY_BYTES);
            body_truncated = true;
            break;
        }
    }
    let raw = String::from_utf8_lossy(&bytes).into_owned();
    let text = match BodyKind::of(&content_type, &raw) {
        BodyKind::Html => html::extract_text(&raw),
        BodyKind::Plain => raw,
        BodyKind::Unsupported(ct) => {
            return Err(anyhow!(
                "不支持的内容类型（{ct}）：仅支持 HTML 与纯文本类内容（text/plain、JSON、XML 等），图片 / PDF 等二进制文件不支持"
            ));
        }
    };
    Ok(Fetched {
        final_url,
        content_type,
        text,
        body_truncated,
    })
}

/// 审计脱敏：只留 scheme://host/path；query 与 fragment 常带 token，去掉再落库。
fn audit_url(url: &str) -> String {
    let Some(at) = url.find("://") else {
        return url.to_string();
    };
    let rest = &url[at + 3..];
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    format!("{}{}", &url[..at + 3], &rest[..end])
}

fn record_audit(
    env: &ToolEnv<'_>,
    url: &str,
    content_type: Option<&str>,
    chars: usize,
    truncated: bool,
    error: Option<&str>,
) {
    let mut ev = AuditEvent::new(Some(env.session_id.to_string()), "web_fetch");
    ev.detail = Some(json!({
        "url": audit_url(url),
        "content_type": content_type,
        "chars": chars,
        "truncated": truncated,
        "error": error,
    }));
    audit::record(env.store, ev);
}

fn parse_max_chars(args: &Value) -> usize {
    args.get("max_chars")
        .and_then(Value::as_u64)
        .map(|v| (v as usize).clamp(1, MAX_CHARS))
        .unwrap_or(DEFAULT_CHARS)
}

fn clip(text: &str, max_chars: usize) -> (String, bool) {
    let total = text.chars().count();
    if total <= max_chars {
        return (text.to_string(), false);
    }
    (text.chars().take(max_chars).collect(), true)
}

fn format_page(f: &Fetched, text: &str, truncated: bool) -> String {
    let ct = if f.content_type.trim().is_empty() {
        "未标注"
    } else {
        f.content_type.as_str()
    };
    let head = if truncated {
        let note = if f.body_truncated {
            format!("正文超过 {} 字节已截断", MAX_BODY_BYTES)
        } else {
            "正文超长已截断".to_string()
        };
        format!("网页内容（来源：{}，类型：{ct}，{note}）：", f.final_url)
    } else {
        format!("网页内容（来源：{}，类型：{ct}）：", f.final_url)
    };
    format!("{head}\n\n{text}\n\n{UNTRUSTED_NOTE}")
}

#[cfg(test)]
mod tests;
