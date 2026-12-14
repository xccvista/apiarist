//! `web_fetch` 单测：URL 门控、审计脱敏、内容类型路由、参数夹紧与输出格式。

use super::*;

#[test]
fn validate_url_scheme_gate() {
    assert!(validate_url("http://a.b").is_ok());
    assert!(validate_url("HTTPS://A.B/x?y=1").is_ok());
    assert!(validate_url(" file:///etc/passwd").is_err());
    assert!(validate_url("javascript:alert(1)").is_err());
    assert!(validate_url("ftp://x.y/z").is_err());
    assert!(validate_url("http://a.b\nInjected: 1").is_err());
}

#[test]
fn audit_url_strips_query_and_fragment() {
    assert_eq!(
        audit_url("https://example.com/p?q=secret#frag"),
        "https://example.com/p"
    );
    assert_eq!(
        audit_url("https://example.com/p?only=query"),
        "https://example.com/p"
    );
    assert_eq!(audit_url("https://example.com/p"), "https://example.com/p");
    assert_eq!(audit_url("no-scheme"), "no-scheme");
}

#[test]
fn body_kind_routing() {
    assert!(matches!(
        BodyKind::of("text/html; charset=utf-8", ""),
        BodyKind::Html
    ));
    assert!(matches!(
        BodyKind::of("APPLICATION/XHTML+XML", ""),
        BodyKind::Html
    ));
    assert!(matches!(
        BodyKind::of("application/xhtml+xml", ""),
        BodyKind::Html
    ));
    assert!(matches!(BodyKind::of("text/plain", ""), BodyKind::Plain));
    assert!(matches!(
        BodyKind::of("application/json", ""),
        BodyKind::Plain
    ));
    assert!(matches!(
        BodyKind::of("application/xml", ""),
        BodyKind::Plain
    ));
    // 缺失 content-type：按首字符嗅探。
    assert!(matches!(BodyKind::of("", "<html>"), BodyKind::Html));
    assert!(matches!(BodyKind::of("", "plain text"), BodyKind::Plain));
    // 二进制：拒绝。
    assert!(matches!(
        BodyKind::of("image/png", ""),
        BodyKind::Unsupported(_)
    ));
    assert!(matches!(
        BodyKind::of("application/pdf", ""),
        BodyKind::Unsupported(_)
    ));
}

#[test]
fn parse_max_chars_and_clip() {
    assert_eq!(parse_max_chars(&json!({})), DEFAULT_CHARS);
    assert_eq!(parse_max_chars(&json!({"max_chars": 0})), 1);
    assert_eq!(parse_max_chars(&json!({"max_chars": 999999})), MAX_CHARS);
    let (short, c1) = clip("abc", 10);
    assert_eq!(short, "abc");
    assert!(!c1);
    let (long, c2) = clip("abcdef", 3);
    assert_eq!(long, "abc");
    assert!(c2);
}

#[test]
fn format_page_carries_note_and_truncation() {
    let f = Fetched {
        final_url: "https://example.com/final".into(),
        content_type: "text/html".into(),
        text: "正文".into(),
        body_truncated: false,
    };
    let out = format_page(&f, "正文", false);
    assert!(out.contains("https://example.com/final") && out.contains("text/html"));
    assert!(out.contains(UNTRUSTED_NOTE));
    assert!(!out.contains("截断"));
    let big = Fetched {
        body_truncated: true,
        ..f
    };
    assert!(format_page(&big, "正文", true).contains("已截断"));
}
