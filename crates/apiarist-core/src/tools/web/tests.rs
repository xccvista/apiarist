//! `web_search` 单测：provider 选择、JSON/HTML 解析、缓存语义（见 cache.rs）、
//! 输出格式化与工具注册契约。全部离线（fixture 驱动），不发起真实网络请求。

use super::ddg::{parse_results, percent_decode};
use super::html::clean_text;
use super::providers::{parse_brave_json, parse_searxng_json, select, ProviderEnv, Selection};
use super::{format_hits, parse_max_results, SearchHit, DEFAULT_RESULTS, MAX_RESULTS};
use serde_json::{json, Value};

fn hit(title: &str, url: &str, snippet: &str) -> SearchHit {
    SearchHit {
        title: title.to_string(),
        url: url.to_string(),
        snippet: snippet.to_string(),
    }
}

// ---------- provider 选择 ----------

#[test]
fn select_defaults_to_duckduckgo_without_keys() {
    let sel = select(&ProviderEnv::default()).expect("空配置应退到免 key 源");
    assert_eq!(sel, Selection::Duckduckgo);
    assert_eq!(sel.label(), "duckduckgo");
}

#[test]
fn select_prefers_brave_then_searxng() {
    let both = ProviderEnv {
        provider: None,
        brave_key: Some("k".into()),
        searxng_base: Some("http://sxng".into()),
    };
    assert_eq!(
        select(&both).unwrap(),
        Selection::Brave {
            api_key: "k".into()
        }
    );
    let only_sxng = ProviderEnv {
        provider: None,
        brave_key: None,
        searxng_base: Some("http://sxng".into()),
    };
    assert_eq!(
        select(&only_sxng).unwrap(),
        Selection::Searxng {
            base_url: "http://sxng".into()
        }
    );
}

#[test]
fn select_explicit_override_and_errors() {
    let cfg = |p: &str| ProviderEnv {
        provider: Some(p.to_string()),
        brave_key: Some("k".into()),
        searxng_base: Some("http://sxng".into()),
    };
    assert_eq!(select(&cfg("duckduckgo")).unwrap(), Selection::Duckduckgo);
    assert_eq!(select(&cfg(" DDG ")).unwrap(), Selection::Duckduckgo);
    // 显式指定但缺配置：报错而非静默回退。
    let no_key = ProviderEnv {
        provider: Some("brave".into()),
        brave_key: None,
        searxng_base: None,
    };
    assert!(select(&no_key).is_err());
    let no_base = ProviderEnv {
        provider: Some("searxng".into()),
        brave_key: None,
        searxng_base: None,
    };
    assert!(select(&no_base).is_err());
    assert!(select(&cfg("google")).is_err());
}

// ---------- Brave / SearXNG JSON 解析 ----------

#[test]
fn parse_brave_json_extracts_and_skips_urlless() {
    let v = json!({"web": {"results": [
        {"title": " Brave Setup ", "url": "https://example.com/brave", "description": "Setup guide"},
        {"title": "No url", "description": "skipped"},
        {"title": "Second", "url": "https://example.com/2"}
    ]}});
    let hits = parse_brave_json(&v);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].title, "Brave Setup");
    assert_eq!(hits[0].url, "https://example.com/brave");
    assert_eq!(hits[0].snippet, "Setup guide");
    assert_eq!(hits[1].snippet, "");
    assert!(parse_brave_json(&json!({})).is_empty());
}

#[test]
fn parse_brave_json_caps_at_fetch_count() {
    let results: Vec<Value> = (0..15)
        .map(|i| json!({"title": format!("t{i}"), "url": format!("https://e/{i}")}))
        .collect();
    let hits = parse_brave_json(&json!({"web": {"results": results}}));
    assert_eq!(hits.len(), super::providers::FETCH_COUNT);
}

#[test]
fn parse_searxng_json_uses_content_field() {
    let v = json!({"results": [
        {"title": "T", "url": "https://u1", "content": "C1"},
        {"title": "no url"}
    ]});
    let hits = parse_searxng_json(&v);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].snippet, "C1");
    assert!(parse_searxng_json(&json!({"results": "not-array"})).is_empty());
}

// ---------- DuckDuckGo HTML 提取 ----------

/// 贴近 html.duckduckgo.com/html/ 现役形态的 fixture：含 CSS 误报、两条正常
/// 结果（uddg 跳转链接 + 实体编码摘要）、一条 y.js 广告。
const DDG_HTML: &str = r##"<html><head><style>.result__a { color: blue; }</style></head><body>
<div class="result results_links web-result" id="r1"><div class="result__body">
<h2 class="result__title"><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.rust-lang.org%2F&rut=abc">The Rust Programming Language</a></h2>
<a class="result__snippet" href="#">Rust is a language empowering everyone. &amp; fast!</a>
</div></div>
<div class="result results_links web-result" id="r2"><div class="result__body">
<h2 class="result__title"><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fzh.wikipedia.org%2Fwiki%2F%E9%A6%96%E9%A1%B5&rut=def">首页 - 维基百科</a></h2>
<a class="result__snippet" href="#">维基百科，自由的百科全书。</a>
</div></div>
<div class="result--ad"><a class="result__a" href="//duckduckgo.com/y.js?ad_domain=example.com">Ad</a>
<a class="result__snippet" href="#">Buy stuff</a></div>
</body></html>"##;

#[test]
fn ddg_parse_extracts_hits_skips_ads_and_css() {
    let hits = parse_results(DDG_HTML, 10);
    assert_eq!(hits.len(), 2, "广告与 CSS 误报应被跳过：{hits:?}");
    assert_eq!(hits[0].title, "The Rust Programming Language");
    assert_eq!(hits[0].url, "https://www.rust-lang.org/");
    assert_eq!(
        hits[0].snippet,
        "Rust is a language empowering everyone. & fast!"
    );
    assert_eq!(hits[1].title, "首页 - 维基百科");
    assert_eq!(hits[1].url, "https://zh.wikipedia.org/wiki/首页");
}

#[test]
fn ddg_parse_respects_limit_and_handles_garbage() {
    assert_eq!(parse_results(DDG_HTML, 1).len(), 1);
    assert!(parse_results("", 10).is_empty());
    assert!(parse_results("no anchors here", 10).is_empty());
    // 锚点存在但链接不可解（非 uddg、非 http）：跳过而非产出脏数据。
    let bad = r#"<a class="result__a" href="/relative/path">T</a></a>"#;
    assert!(parse_results(bad, 10).is_empty());
}

#[test]
fn percent_decode_covers_spaces_invalid_and_multibyte() {
    assert_eq!(percent_decode("a%20b"), "a b");
    assert_eq!(percent_decode("a+b"), "a b");
    assert_eq!(percent_decode("100%"), "100%");
    assert_eq!(percent_decode("%zz"), "%zz");
    assert_eq!(percent_decode("%2"), "%2");
    assert_eq!(percent_decode("%E9%A6%96"), "首");
    assert_eq!(percent_decode(""), "");
}

#[test]
fn clean_text_strips_tags_and_decodes_entities() {
    assert_eq!(clean_text("<b>hello</b>  world"), "hello world");
    assert_eq!(clean_text("a &amp; b &lt;c&gt;"), "a & b <c>");
    assert_eq!(
        clean_text("&#39;q&#39; &quot;d&quot; &apos;e&apos;"),
        "'q' \"d\" 'e'"
    );
    assert_eq!(clean_text("&#233; &#xE9; &nbsp;x"), "é é x");
    assert_eq!(clean_text("&foo; &"), "&foo; &");
    assert_eq!(clean_text("line1\n  line2\ttab"), "line1 line2 tab");
    assert_eq!(clean_text("unclosed <b tag"), "unclosed");
}

// ---------- 输出格式化 / 参数 ----------

#[test]
fn format_hits_numbers_clips_and_disclaims() {
    let long = "x".repeat(300);
    let hits = vec![
        hit("T1", "https://u1", "S1"),
        hit("T2", "https://u2", &long),
    ];
    let sel = Selection::Duckduckgo;
    let out = format_hits("q", &sel, &hits, 5);
    assert!(out.contains("「q」的联网检索结果（源：duckduckgo，2 条）"));
    assert!(out.contains("1. T1\n   https://u1\n   S1"));
    assert!(out.contains(&"x".repeat(200)));
    assert!(out.contains('…'), "超长摘要应截断并加省略号");
    assert!(
        out.contains(super::UNTRUSTED_NOTE),
        "必须附不可信内容免责声明"
    );
}

#[test]
fn format_hits_respects_want_and_empty_case() {
    let hits = vec![hit("T1", "https://u1", ""), hit("T2", "https://u2", "")];
    let one = format_hits(
        "q",
        &Selection::Brave {
            api_key: "k".into(),
        },
        &hits,
        1,
    );
    assert!(one.contains("1 条") && one.contains("T1") && !one.contains("T2"));
    let empty = format_hits("q", &Selection::Duckduckgo, &[], 5);
    assert!(empty.contains("未找到") && empty.contains("BRAVE_API_KEY"));
}

#[test]
fn parse_max_results_defaults_and_clamps() {
    assert_eq!(parse_max_results(&json!({})), DEFAULT_RESULTS);
    assert_eq!(parse_max_results(&json!({"max_results": 0})), 1);
    assert_eq!(parse_max_results(&json!({"max_results": 99})), MAX_RESULTS);
    assert_eq!(parse_max_results(&json!({"max_results": 3})), 3);
    assert_eq!(
        parse_max_results(&json!({"max_results": "x"})),
        DEFAULT_RESULTS
    );
    assert_eq!(
        parse_max_results(&json!({"max_results": -1})),
        DEFAULT_RESULTS
    );
}

// ---------- 注册契约 ----------

#[test]
fn web_tools_are_registered_in_definitions() {
    let names: Vec<String> = crate::tools::definitions()
        .iter()
        .filter_map(|d| {
            d.pointer("/function/name")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect();
    assert!(names.contains(&"web_search".to_string()));
    assert!(names.contains(&"web_fetch".to_string()));
}
