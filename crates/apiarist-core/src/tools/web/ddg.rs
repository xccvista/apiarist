//! DuckDuckGo 免 key 源：POST `https://html.duckduckgo.com/html/` + 定向 HTML 提取。
//!
//! DuckDuckGo 无官方检索 API，实现口径对齐 ddgs（Python，2026 现役版本）：
//! 表单参数 `q` / `b` / `l`，结果页每条为
//! `<a class="result__a" href="//duckduckgo.com/l/?uddg=<编码目标>&rut=…">标题</a>`
//! 加随后的 `<a class="result__snippet">摘要</a>`；广告链接（`y.js?`）按 ddgs
//! 同口径过滤。不引入 HTML 解析依赖，只做针对这一种页面形态的定向提取——
//! 端点结构变化时返回显式错误并提示切换 brave / searxng，不静默给空结果。
//!
//! 风控：无官方配额，数据中心 IP 可能遇 202/429 软封；调用方的 15 分钟
//! 按 query 缓存（`web::cache`）是主要缓解手段，本模块不做重试。

use super::html::clean_text;
use super::SearchHit;
use anyhow::{anyhow, Context, Result};

const SEARCH_URL: &str = "https://html.duckduckgo.com/html/";
/// 结果锚点标记（标题链接的 class 值）。
const ANCHOR_MARK: &str = "result__a";
/// 摘要锚点标记。
const SNIPPET_MARK: &str = "result__snippet";

pub(super) async fn fetch(query: &str) -> Result<Vec<SearchHit>> {
    let html = fetch_html(query).await?;
    let hits = parse_results(&html, super::providers::FETCH_COUNT);
    if hits.is_empty() && !html.contains(ANCHOR_MARK) {
        return Err(anyhow!(
            "DuckDuckGo 免 key 源解析失败（页面无结果锚点，可能被风控或端点结构已变化）；\
             可设置 BRAVE_API_KEY 或 SEARXNG_BASE_URL 切换检索源"
        ));
    }
    Ok(hits)
}

async fn fetch_html(query: &str) -> Result<String> {
    let resp = super::providers::build_client()?
        .post(SEARCH_URL)
        .header("Accept", "text/html")
        .form(&[("q", query), ("b", ""), ("l", "us-en")])
        .send()
        .await
        .context("连接 DuckDuckGo 失败")?;
    let status = resp.status();
    let body = resp.text().await.context("读取 DuckDuckGo 响应失败")?;
    if !status.is_success() {
        return Err(anyhow!(
            "DuckDuckGo 检索失败（HTTP {}）：{}；可设置 BRAVE_API_KEY 或 SEARXNG_BASE_URL 切换检索源",
            status.as_u16(),
            super::providers::brief_body(&body)
        ));
    }
    Ok(body)
}

/// 从结果页提取至多 `limit` 条 (标题, 链接, 摘要)。
///
/// 逐锚点扫描：每个 `result__a` 出现处尝试解析一条结果，解析失败（页面 CSS/JS
/// 里的同名标记、广告位等）则跳过继续。游标始终前进，保证终止。
pub(super) fn parse_results(html: &str, limit: usize) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    let mut cursor = 0usize;
    while hits.len() < limit {
        let Some(at) = html[cursor..].find(ANCHOR_MARK).map(|p| cursor + p) else {
            break;
        };
        cursor = at + ANCHOR_MARK.len();
        if let Some(hit) = parse_one(html, at) {
            hits.push(hit);
        }
    }
    hits
}

/// 解析单个结果锚点。要求锚点标记后、标签闭合 `>` 前存在 `href`，且标记与
/// `>` 之间无 `<`（排除正文/脚本里的同名文本误报）。
fn parse_one(html: &str, at: usize) -> Option<SearchHit> {
    let tail = &html[at..];
    let tag_close = tail.find('>')?;
    let tag = &tail[..tag_close];
    if tag.contains('<') {
        return None;
    }
    let href_raw = attr_value(tag, "href")?;
    let url = decode_target(&href_raw)?;
    let after_tag = &tail[tag_close + 1..];
    let title_end = after_tag.find("</a>")?;
    let title = clean_text(&after_tag[..title_end]);
    if title.is_empty() {
        return None;
    }
    // 摘要限定在本条结果范围内（下一个标题锚点之前），避免跨条误挂。
    let region = &after_tag[title_end..];
    let bound = region.find(ANCHOR_MARK).unwrap_or(region.len());
    let snippet = extract_snippet(&region[..bound]);
    Some(SearchHit {
        title,
        url,
        snippet,
    })
}

/// 取标签内 `name="value"` 的属性值（只处理双引号写法，DDG 页面恒为此形态）。
fn attr_value(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let start = tag.find(&key)? + key.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// DDG 结果链接是跳转链接：`//duckduckgo.com/l/?uddg=<编码目标>&rut=…`；
/// 广告链接为 `//duckduckgo.com/y.js?…`（ddgs 同口径过滤）。解不出 http(s)
/// 目标的一律视为无效/广告，返回 None。
fn decode_target(href: &str) -> Option<String> {
    if href.contains("y.js?") {
        return None;
    }
    if let Some(pos) = href.find("uddg=") {
        let rest = &href[pos + "uddg=".len()..];
        let encoded = rest.split('&').next().unwrap_or_default();
        let decoded = percent_decode(encoded);
        return http_url(&decoded);
    }
    http_url(href)
}

fn http_url(s: &str) -> Option<String> {
    if s.starts_with("https://") || s.starts_with("http://") {
        Some(s.to_string())
    } else {
        None
    }
}

fn extract_snippet(region: &str) -> String {
    let Some(at) = region.find(SNIPPET_MARK) else {
        return String::new();
    };
    let tail = &region[at..];
    let Some(tag_close) = tail.find('>') else {
        return String::new();
    };
    let after = &tail[tag_close + 1..];
    let Some(end) = after.find('<') else {
        return String::new();
    };
    clean_text(&after[..end])
}

/// 百分号解码：`%XX` 还原字节、`+` 还原空格；非法 `%` 序列原样保留。
/// 按字节处理、末尾统一 UTF-8 转换，多字节字符（中文等）不会被拆坏。
pub(super) fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or_default(),
                16,
            ) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
