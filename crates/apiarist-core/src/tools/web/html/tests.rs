//! `html` 文本清洗单测：标签剥离、实体解码、正文抽取与块级边界判定。

use super::*;

#[test]
fn strip_tags_and_entities() {
    assert_eq!(strip_tags("a <b>c</b> d"), "a c d");
    // strip_tags 只去标签，不收敛空白；收敛由 clean_text 负责。
    assert_eq!(clean_text("unclosed <b tag"), "unclosed");
    assert_eq!(decode_entities("a &amp; b &lt;c&gt;"), "a & b <c>");
    assert_eq!(decode_entities("&#39;q&#39; &#xE9;"), "'q' é");
    assert_eq!(decode_entities("&foo; &"), "&foo; &");
    assert_eq!(decode_entities("&#; &#x;"), "&#; &#x;");
}

#[test]
fn extract_text_drops_noise_keeps_structure() {
    let page = concat!(
        "<html><head><title>页面标题</title><meta charset=\"utf-8\"></head><body>",
        "<script>var x = \"<ignored>\";</script>",
        "<style>.a { color: red; }</style>",
        "<svg><circle/></svg>",
        "<h1>大标题</h1><p>段落一 &amp; 实体。</p>",
        "<div>列表：<ul><li>one</li><li>two</li></ul></div>",
        "<br><p>第二段</p></body></html>"
    );
    let text = extract_text(page);
    assert!(text.contains("页面标题"), "title 应保留：{text}");
    assert!(text.contains("大标题") && text.contains("段落一 & 实体。"));
    assert!(text.contains("one") && text.contains("two"));
    assert!(text.contains("第二段"));
    assert!(!text.contains("var x"), "script 内容应被移除：{text}");
    assert!(!text.contains("color: red"), "style 内容应被移除：{text}");
    assert!(!text.contains("circle"), "svg 内容应被移除：{text}");
    assert!(!text.contains("<meta"), "标签不应残留");
    // 块级边界产生换行：大标题与段落不在同一行。
    assert!(text.lines().count() >= 4, "应保留段落结构：{text}");
}

#[test]
fn extract_text_handles_unclosed_and_case() {
    let page = "<DIV>甲</DIV><SCRIPT>坏</SCRIPT>乙<script type=\"x\">坏2</script>末";
    // script 整体移除后不留分隔符（脚本属内联噪声，不构成段落边界）。
    let text = extract_text(page);
    assert_eq!(text, "甲\n乙末");
    // 未闭合标签：其后内容按噪声丢弃。
    assert_eq!(extract_text("<p>甲<p>乙"), "甲\n乙");
    assert_eq!(extract_text("<p>甲<script>无闭合"), "甲");
}

#[test]
fn is_block_boundary_matrix() {
    // 开/闭合同等对待；br/hr 无条件；属性被忽略；span/a/img 不是边界。
    assert!(is_block_boundary(&['/', 'p']));
    assert!(is_block_boundary(&['p']));
    assert!(is_block_boundary(&['P']));
    assert!(is_block_boundary(&['b', 'r']));
    assert!(is_block_boundary(&['b', 'r', '/']));
    assert!(is_block_boundary(&['/', 'h', '1']));
    assert!(!is_block_boundary(&['s', 'p', 'a', 'n']));
    assert!(!is_block_boundary(&['s', 'p', 'a', 'n', ' ', 'c']));
    assert!(!is_block_boundary(&['a']));
    assert!(!is_block_boundary(&['i', 'm', 'g']));
    assert!(!is_block_boundary(&[]));
}
