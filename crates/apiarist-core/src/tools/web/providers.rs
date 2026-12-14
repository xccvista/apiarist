//! 检索提供方：Brave 官方 API / SearXNG（自托管）/ DuckDuckGo（免 key）。
//!
//! 选择顺序对齐 OpenClaw managed `web_search` 的 auto-detection：先认
//! `APIARIST_WEB_SEARCH_PROVIDER` 显式指定，再认 `BRAVE_API_KEY`，再认
//! `SEARXNG_BASE_URL`，最后落免 key DuckDuckGo 兜底。显式指定但缺对应配置时
//! 直接报错、不静默回退，避免「配置了却没生效」的假象。
//!
//! 出口只允许这三个固定域名，不抓取模型给出的任意 URL（SSRF 面极小）。

use super::SearchHit;
use anyhow::{anyhow, Context, Result};
use serde_json::Value;

/// 单次检索的总超时（秒），对齐 OpenClaw 默认 `timeoutSeconds=30`。
/// reqwest 客户端另挂同值 timeout 作双保险；外层 select! 的 sleep 兜住 DNS/连接阶段。
pub(super) const TIMEOUT_SECS: u64 = 30;
/// 一次取回的结果条数上限；用户侧 `max_results` 从中再切片。
pub(super) const FETCH_COUNT: usize = 10;

/// 已选定并解析好配置的提供方；选定后不再持有 Option，分支内直接使用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Selection {
    Brave { api_key: String },
    Searxng { base_url: String },
    Duckduckgo,
}

impl Selection {
    /// 面向模型输出与审计日志的提供方标识。
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Brave { .. } => "brave",
            Self::Searxng { .. } => "searxng",
            Self::Duckduckgo => "duckduckgo",
        }
    }
}

/// provider 选择所需的环境配置；以参数注入便于单测，生产从进程环境变量读取。
#[derive(Debug, Default, Clone)]
pub(super) struct ProviderEnv {
    /// `APIARIST_WEB_SEARCH_PROVIDER`：显式指定 brave / searxng / duckduckgo。
    pub provider: Option<String>,
    /// `BRAVE_API_KEY`：Brave 官方 API 订阅密钥（免费档约 2000 次/月）。
    pub brave_key: Option<String>,
    /// `SEARXNG_BASE_URL`：自托管 SearXNG 实例根 URL（需开启 JSON 输出）。
    pub searxng_base: Option<String>,
}

impl ProviderEnv {
    pub(super) fn from_process_env() -> Self {
        Self {
            provider: env_nonempty("APIARIST_WEB_SEARCH_PROVIDER"),
            brave_key: env_nonempty("BRAVE_API_KEY"),
            searxng_base: env_nonempty("SEARXNG_BASE_URL"),
        }
    }
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 按「显式指定 > API key > 免 key 兜底」选定提供方。
pub(super) fn select(cfg: &ProviderEnv) -> Result<Selection> {
    if let Some(name) = cfg.provider.as_deref() {
        return match name.trim().to_ascii_lowercase().as_str() {
            "brave" => match cfg.brave_key.clone() {
                Some(api_key) => Ok(Selection::Brave { api_key }),
                None => Err(anyhow!("显式指定 brave 但未设置 BRAVE_API_KEY 环境变量")),
            },
            "searxng" => match cfg.searxng_base.clone() {
                Some(base_url) => Ok(Selection::Searxng { base_url }),
                None => Err(anyhow!(
                    "显式指定 searxng 但未设置 SEARXNG_BASE_URL 环境变量"
                )),
            },
            "duckduckgo" | "ddg" => Ok(Selection::Duckduckgo),
            other => Err(anyhow!(
                "APIARIST_WEB_SEARCH_PROVIDER 取值无效：{other}（可选：brave / searxng / duckduckgo）"
            )),
        };
    }
    if let Some(api_key) = cfg.brave_key.as_deref() {
        return Ok(Selection::Brave {
            api_key: api_key.to_string(),
        });
    }
    if let Some(base_url) = cfg.searxng_base.as_deref() {
        return Ok(Selection::Searxng {
            base_url: base_url.to_string(),
        });
    }
    Ok(Selection::Duckduckgo)
}

/// 执行一次检索。调用方负责超时与取消（见 `web::search` 的 select!）。
pub(super) async fn fetch(sel: &Selection, query: &str) -> Result<Vec<SearchHit>> {
    match sel {
        Selection::Brave { api_key } => brave_fetch(api_key, query).await,
        Selection::Searxng { base_url } => searxng_fetch(base_url, query).await,
        Selection::Duckduckgo => super::ddg::fetch(query).await,
    }
}

pub(super) fn build_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(TIMEOUT_SECS))
        .user_agent(super::USER_AGENT)
        .build()
        .context("构建联网检索 HTTP 客户端失败")
}

/// 错误消息里附响应体片段的上限（字符），避免把整页 HTML 灌进模型上下文。
const BRIEF_BODY_CHARS: usize = 200;

pub(super) fn brief_body(body: &str) -> String {
    let total = body.chars().count();
    let head: String = body.chars().take(BRIEF_BODY_CHARS).collect();
    if total > BRIEF_BODY_CHARS {
        format!("{head}…")
    } else {
        head
    }
}

/// Brave 官方 API（`api.search.brave.com/res/v1/web/search`）：
/// `X-Subscription-Token` 鉴权，返回 `web.results[]`（title / url / description）。
async fn brave_fetch(api_key: &str, query: &str) -> Result<Vec<SearchHit>> {
    let count = FETCH_COUNT.to_string();
    let resp = build_client()?
        .get("https://api.search.brave.com/res/v1/web/search")
        .header("X-Subscription-Token", api_key)
        .header("Accept", "application/json")
        .query(&[("q", query), ("count", count.as_str())])
        .send()
        .await
        .context("连接 Brave 检索失败")?;
    let status = resp.status();
    let body = resp.text().await.context("读取 Brave 检索响应失败")?;
    if !status.is_success() {
        return Err(anyhow!(
            "Brave 检索失败（HTTP {}）：{}",
            status.as_u16(),
            brave_status_hint(status.as_u16(), &body)
        ));
    }
    let parsed: Value = serde_json::from_str(&body).context("Brave 检索响应不是合法 JSON")?;
    Ok(parse_brave_json(&parsed))
}

fn brave_status_hint(code: u16, body: &str) -> String {
    match code {
        401 | 403 => "API key 无效或无权限".to_string(),
        422 => format!("请求参数被拒绝：{}", brief_body(body)),
        429 => "触发限流，请稍后重试".to_string(),
        _ => brief_body(body),
    }
}

/// 解析 Brave `web.results[]`：缺 url 的条目跳过，其余字段缺失退空串。
pub(super) fn parse_brave_json(v: &Value) -> Vec<SearchHit> {
    v.pointer("/web/results")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let url = item.get("url")?.as_str()?.trim();
                    if url.is_empty() {
                        return None;
                    }
                    Some(SearchHit {
                        title: str_field(item, "title"),
                        url: url.to_string(),
                        snippet: str_field(item, "description"),
                    })
                })
                .take(FETCH_COUNT)
                .collect()
        })
        .unwrap_or_default()
}

/// SearXNG（自托管元搜索，免 key）：`{base}/search?q=…&format=json`。
/// 实例需在 `settings.yml` 开启 JSON 输出（`search.formats` 含 json），否则返回 403。
async fn searxng_fetch(base_url: &str, query: &str) -> Result<Vec<SearchHit>> {
    let url = format!("{}/search", base_url.trim_end_matches('/'));
    let resp = build_client()?
        .get(&url)
        .query(&[("q", query), ("format", "json"), ("categories", "general")])
        .send()
        .await
        .with_context(|| format!("连接 SearXNG（{url}）失败"))?;
    let status = resp.status();
    let body = resp.text().await.context("读取 SearXNG 响应失败")?;
    if !status.is_success() {
        let hint = if status.as_u16() == 403 {
            "（实例可能未开启 JSON 输出：settings.yml 的 search.formats 需包含 json）".to_string()
        } else {
            brief_body(&body)
        };
        return Err(anyhow!(
            "SearXNG 检索失败（HTTP {}）：{hint}",
            status.as_u16()
        ));
    }
    let parsed: Value = serde_json::from_str(&body).context("SearXNG 响应不是合法 JSON")?;
    Ok(parse_searxng_json(&parsed))
}

/// 解析 SearXNG `results[]`：摘要字段名为 `content`。
pub(super) fn parse_searxng_json(v: &Value) -> Vec<SearchHit> {
    v.get("results")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let url = item.get("url")?.as_str()?.trim();
                    if url.is_empty() {
                        return None;
                    }
                    Some(SearchHit {
                        title: str_field(item, "title"),
                        url: url.to_string(),
                        snippet: str_field(item, "content"),
                    })
                })
                .take(FETCH_COUNT)
                .collect()
        })
        .unwrap_or_default()
}

fn str_field(item: &Value, key: &str) -> String {
    item.get(key)
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}
