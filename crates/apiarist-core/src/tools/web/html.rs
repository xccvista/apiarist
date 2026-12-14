//! HTML 文本清洗：`ddg.rs`（结果标题/摘要）与 `fetch.rs`（web_fetch 正文）共用。
//!
//! 不引入 HTML 解析依赖：全部是单遍字符扫描。两级形态——
//! - `clean_text`：单行化（去标签 + 解实体 + 压空白），给搜索摘要用；
//! - `extract_text`：保留块级换行的正文抽取，给整页抓取用。
//!
//! 已知局限（基础版有意接受）：属性值里含 `>` 的标签会被截断误判；
//! 需要精确解析的场景应走浏览器 MCP 委托（见 README），不在本模块解决。

/// 常见命名实体 → 字符；数字实体（`&#39;` / `&#x27;`）走 `decode_numeric`。
pub(super) fn decode_entity(name: &[char]) -> Option<char> {
    let name: String = name.iter().collect();
    match name.as_str() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => decode_numeric(&name),
    }
}

fn decode_numeric(name: &str) -> Option<char> {
    let digits = name.strip_prefix('#')?;
    let (hex, rest) = match digits.as_bytes().first() {
        Some(b'x') | Some(b'X') => (true, &digits[1..]),
        _ => (false, digits),
    };
    if rest.is_empty() {
        return None;
    }
    let cp = if hex {
        u32::from_str_radix(rest, 16).ok()?
    } else {
        rest.parse::<u32>().ok()?
    };
    char::from_u32(cp)
}

/// 解码全串实体；未识别的 `&xxx;` 原样保留（不猜、不丢字）。
pub(super) fn decode_entities(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '&' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != ';' && j - i <= 10 {
                j += 1;
            }
            let decoded = (j < chars.len() && chars[j] == ';' && j > i + 1)
                .then(|| decode_entity(&chars[i + 1..j]))
                .flatten();
            if let Some(c) = decoded {
                out.push(c);
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// 去掉 `<...>` 片段；未闭合的 `<` 及其后内容一并丢弃（与旧 clean_text 行为一致）。
pub(super) fn strip_tags(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' {
            while i < chars.len() && chars[i] != '>' {
                i += 1;
            }
            i += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// 去残留 HTML 标签、解码常见实体、压缩空白为单行（标题/摘要进模型上下文前统一清洗）。
pub(super) fn clean_text(raw: &str) -> String {
    collapse_whitespace(&decode_entities(&strip_tags(raw)))
}

fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 整体移除的内容元素（代码/样式噪声，连同标签与内容）。
const NON_CONTENT: [&str; 5] = ["script", "style", "noscript", "template", "svg"];

/// 块级边界元素名：开/闭合都产生换行（兼容未闭合的 `<p>` 连排）。
const BOUNDARY_TAGS: [&str; 31] = [
    "br",
    "hr",
    "p",
    "div",
    "li",
    "ul",
    "ol",
    "tr",
    "td",
    "th",
    "table",
    "section",
    "article",
    "header",
    "footer",
    "aside",
    "nav",
    "main",
    "blockquote",
    "pre",
    "dl",
    "dt",
    "dd",
    "figure",
    "figcaption",
    "address",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
];
// 注：h5 / h6 出现频率低，未入表；如遇到再扩（数组长度需同步）。

/// 正文抽取：去脚本/样式 → 块级边界转换行 → 解实体 → 逐行整理。
/// 保留 `<title>` 等 head 内文本；空行全部丢弃（段落以单换行分隔）。
pub(super) fn extract_text(html: &str) -> String {
    let cleaned = remove_non_content(html);
    let chars: Vec<char> = cleaned.chars().collect();
    let mut out = String::with_capacity(cleaned.len() / 2);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '<' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() && chars[j] != '>' {
            j += 1;
        }
        if j >= chars.len() {
            break; // 未闭合标签：其后内容按噪声丢弃
        }
        if is_block_boundary(&chars[i + 1..j]) {
            out.push('\n');
        }
        i = j + 1;
    }
    tidy_lines(&decode_entities(&out))
}

/// 判断标签是否构成块级边界。解析规则：前导 `/`（闭合标记）跳过；元素名读到
/// 空白或 `/` 为止（属性因此被忽略）；大小写不敏感。开/闭合同等对待。
fn is_block_boundary(tag: &[char]) -> bool {
    let mut name = String::new();
    for &c in tag {
        if c == '/' {
            if name.is_empty() {
                continue;
            }
            break;
        }
        if c.is_ascii_whitespace() {
            break;
        }
        name.push(c.to_ascii_lowercase());
    }
    BOUNDARY_TAGS.contains(&name.as_str())
}

/// 移除 `<script>` / `<style>` 等内容元素（含标签与内容）；未找到闭合标签时
/// 丢弃其后全部内容（浏览器同样会把未闭合脚本吃到文尾）。
fn remove_non_content(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    loop {
        let Some((at, name)) = find_tag_open(rest) else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // 跳过开始标签，再找对应的闭合标签。
        let Some(gt) = rest.find('>') else { break };
        let after_open = &rest[gt + 1..];
        let Some(close_at) = find_tag_close(after_open, name) else {
            break; // 未闭合：脚本内容一直吃到文尾，全部丢弃
        };
        rest = &after_open[close_at..];
        // 跳过闭合标签本身。
        match rest.find('>') {
            Some(gt2) => rest = &rest[gt2 + 1..],
            None => break,
        }
    }
    out
}

/// 在 `hay` 中找最早的 `<name`（大小写不敏感，`name` ∈ NON_CONTENT）开始标签。
/// 返回（字节位置, 标签名）；标签名后必须紧跟空白、`/` 或 `>`（排除 `<scripty` 之类）。
fn find_tag_open(hay: &str) -> Option<(usize, &'static str)> {
    let bytes = hay.as_bytes();
    let mut best: Option<(usize, &'static str)> = None;
    for i in 0..bytes.len() {
        if bytes[i] != b'<' {
            continue;
        }
        for name in NON_CONTENT {
            let start = i + 1;
            let end = start + name.len();
            // 全程按字节比较：不切多字节字符边界。
            if end > bytes.len() || !bytes[start..end].eq_ignore_ascii_case(name.as_bytes()) {
                continue;
            }
            let boundary = matches!(
                bytes.get(end).copied(),
                None | Some(b' ')
                    | Some(b'\t')
                    | Some(b'\r')
                    | Some(b'\n')
                    | Some(b'/')
                    | Some(b'>')
            );
            if boundary && best.is_none_or(|(at, _)| i < at) {
                best = Some((i, name));
                break;
            }
        }
    }
    best
}

/// 在 `hay` 中找 `</name>`（大小写不敏感）的起始字节位置。按字节扫描，不做 str 切片。
fn find_tag_close(hay: &str, name: &str) -> Option<usize> {
    let bytes = hay.as_bytes();
    let name = name.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] != b'<' || bytes.get(i + 1) != Some(&b'/') {
            continue;
        }
        let start = i + 2;
        let end = start + name.len();
        if end > bytes.len() || !bytes[start..end].eq_ignore_ascii_case(name) {
            continue;
        }
        if matches!(
            bytes.get(end).copied(),
            None | Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\r') | Some(b'\n')
        ) {
            return Some(i);
        }
    }
    None
}

/// 逐行去首尾空白、丢弃空行，段落间以单换行分隔。
fn tidy_lines(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests;
