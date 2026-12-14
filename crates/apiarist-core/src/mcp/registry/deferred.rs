//! 延迟披露（B1，ADR 0010 §4A）：整池延迟判定、server 分组目录与关键词检索。
//!
//! 超过双阈值（数量 / schema 体积）即整池延迟：请求里只注入目录（名称 + 描述）
//! 与两个代理工具（`tool_search` / `mcp_invoke`），完整 schema 经 `tool_search`
//! 按需发现。检索是关键词打分（BM25 退化形态，零新依赖）——内网小模型场景
//! 目录必须含名称 + 描述，否则检索无从下手。

use serde_json::Value;

/// 延迟阈值一：MCP 工具数量上限（含）。超过即整池延迟。
pub const MAX_INLINE_TOOLS: usize = 64;
/// 延迟阈值二：MCP schema 序列化体积上限（字符，含）。超过即整池延迟。
/// 110 000 字符 ≈ 27.5k tokens 的粗估（本地无分词器，粗估即可，ADR 0010 §4A L1）。
pub const MAX_INLINE_CHARS: usize = 110_000;

/// 是否应整池延迟。任一阈值超限即延迟；都不超维持全量内联。
pub fn should_defer(count: usize, chars: usize) -> bool {
    count > MAX_INLINE_TOOLS || chars > MAX_INLINE_CHARS
}

/// 一条延迟候选：定位信息 + 目录行 + 完整定义。
#[derive(Clone)]
pub struct DeferredEntry {
    pub full_name: String,
    pub server: String,
    pub tool: String,
    /// 目录行文本（名称 + 描述截断），进每请求恒载目录。
    pub catalog_line: String,
    /// 完整 OpenAI function 定义，`tool_search` 命中时返回。
    pub definition: Value,
}

/// 从 (full_name, definition) 对构造延迟候选。`description` 取定义内文本；
/// 缺失以空串占位。
pub fn entry_for(full_name: &str, definition: &Value) -> DeferredEntry {
    let desc = definition
        .pointer("/function/description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let (server, tool) = match full_name.split_once("__") {
        Some((s, t)) => (s.to_string(), t.to_string()),
        None => (String::new(), full_name.to_string()),
    };
    DeferredEntry {
        full_name: full_name.to_string(),
        catalog_line: catalog_line(&server, &tool, desc),
        server,
        tool,
        definition: definition.clone(),
    }
}

/// 目录行：`server__tool：描述`。描述截断到 160 字符——目录是恒载成本，
/// 细节留给 `tool_search`。
fn catalog_line(server: &str, tool: &str, desc: &str) -> String {
    let desc = desc.trim();
    let desc: String = desc.chars().take(160).collect();
    if desc.is_empty() {
        format!("{server}__{tool}")
    } else {
        format!("{server}__{tool}：{desc}")
    }
}

/// 按 server 分组生成目录文本（顺序稳定，利于前缀缓存）。
/// `dir_chars` 限制总体积（ADR 0010 §4A L2：≤2k 字符量级）；超限时保留
/// server 分组头与计数、丢弃描述——**绝不**暗示工具缺失。
pub fn render_catalog(entries: &[DeferredEntry], dir_chars: usize) -> String {
    let mut servers: Vec<&str> = Vec::new();
    for e in entries {
        if !servers.contains(&e.server.as_str()) {
            servers.push(e.server.as_str());
        }
    }
    let mut lines = vec![format!(
        "（{} 个 MCP 工具已延迟披露；用 tool_search 按关键词发现完整 schema，\
         再用 mcp_invoke 调用。目录不完整不代表工具不存在。）",
        entries.len()
    )];
    let mut used = lines[0].chars().count();
    // 每个 server 的分组头与全部名字是**保底集**（名字是检索与调用的最小信息，
    // 绝不因预算丢弃）；描述是增项，预算不够就丢——绝不暗示工具缺失。
    let mut reserved = String::new();
    for s in &servers {
        let count = entries.iter().filter(|e| e.server == *s).count();
        reserved.push_str(&format!("\n[{s}]（{count} 个工具）"));
        for e in entries.iter().filter(|e| e.server == *s) {
            reserved.push_str(&format!("\n{}", e.full_name));
        }
    }
    if reserved.chars().count() > dir_chars {
        // 保底集本身就超预算：如实截断并说明，不假装完整。
        let trunc: String = reserved
            .chars()
            .take(dir_chars.saturating_sub(20))
            .collect();
        return format!(
            "{}{}\n（目录超出预算已截断；完整列表请用 tool_search 检索。）",
            lines[0], trunc
        );
    }
    for s in &servers {
        let group: Vec<&DeferredEntry> = entries.iter().filter(|e| e.server == *s).collect();
        let head = format!("[{s}]（{} 个工具）", group.len());
        let head_len = head.chars().count();
        lines.push(head);
        used += head_len + 1;
        for e in &group {
            // 描述行放得下才带描述；放不下退化为只列名字。
            let line_len = e.catalog_line.chars().count();
            let fits = used + line_len < dir_chars;
            let line = if fits {
                e.catalog_line.clone()
            } else {
                e.full_name.clone()
            };
            let line_len = line.chars().count();
            lines.push(line);
            used += line_len + 1;
        }
    }
    lines.join("\n")
}

/// 关键词检索：对 `full_name + 描述` 做词频打分，返回至多 `limit` 个命中的
/// 完整定义。空查询返回空（不兜底全量——目录已在请求里）。
/// 打分规则：查询词逐词在候选文本（小写）里计数；名称命中加权 3 倍。
pub fn search_definitions(
    entries: &[DeferredEntry],
    query: &str,
    limit: usize,
) -> Vec<(String, Value)> {
    if query.trim().is_empty() || limit == 0 {
        return Vec::new();
    }
    let terms: Vec<String> = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    let mut scored: Vec<(i64, String, Value)> = Vec::new();
    for e in entries {
        let hay = format!(
            "{} {}",
            e.full_name.to_lowercase(),
            e.definition
                .pointer("/function/description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_lowercase()
        );
        let mut score = 0i64;
        for t in &terms {
            let in_name = count_occurrences(&e.full_name.to_lowercase(), t);
            let in_hay = count_occurrences(&hay, t);
            score += (in_hay + 3 * in_name) as i64;
        }
        if score > 0 {
            scored.push((score, e.full_name.clone(), e.definition.clone()));
        }
    }
    // 分数降序；同分按名称升序保证确定性。
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, name, def)| (name, def))
        .collect()
}

/// 非重叠子串计数（小写文本）。
fn count_occurrences(hay: &str, needle: &str) -> usize {
    let mut count = 0;
    let mut rest = hay;
    while let Some(pos) = rest.find(needle) {
        count += 1;
        rest = &rest[pos + needle.len()..];
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(name: &str, desc: &str) -> DeferredEntry {
        entry_for(
            name,
            &json!({ "type": "function", "function": {
                "name": name, "description": desc,
                "parameters": {"type": "object"} } }),
        )
    }

    #[test]
    fn either_threshold_breach_defers_the_whole_pool() {
        assert!(!should_defer(64, 110_000), "恰在双阈值上不延迟");
        assert!(should_defer(65, 1), "数量超限即整池延迟");
        assert!(should_defer(1, 110_001), "体积超限即整池延迟");
        assert!(!should_defer(10, 1_000), "双阈值内维持内联");
    }

    #[test]
    fn entry_splits_server_and_tool_at_double_underscore() {
        let e = entry("playwright__navigate", "打开页面");
        assert_eq!(e.server, "playwright");
        assert_eq!(e.tool, "navigate");
        assert!(e.catalog_line.starts_with("playwright__navigate："));
    }

    #[test]
    fn catalog_groups_by_server_and_never_claims_completeness() {
        let entries = vec![
            entry("srv_a__one", "第一个"),
            entry("srv_a__two", "第二个"),
            entry("srv_b__three", "第三个"),
        ];
        let text = render_catalog(&entries, 2_000);
        assert!(text.contains("[srv_a]（2 个工具）"));
        assert!(text.contains("[srv_b]（1 个工具）"));
        assert!(text.contains("srv_a__one：第一个"));
        assert!(
            text.contains("目录不完整不代表工具不存在"),
            "目录必须显式声明不暗示缺失：{text}"
        );
    }

    #[test]
    fn catalog_degrades_to_names_when_budget_exhausted() {
        let long_desc = "描".repeat(200);
        let entries = vec![entry("srv__tool_with_long_desc", &long_desc)];
        let text = render_catalog(&entries, 80);
        assert!(text.contains("srv__tool_with_long_desc"), "名字必须保住");
        assert!(text.chars().count() <= 200, "体积须让与预算同量级");
    }

    #[test]
    fn search_scores_name_hits_above_description_hits() {
        let entries = vec![
            entry("srv__navigate", "用于浏览器导航"),
            entry("srv__screenshot", "描述里提到 navigate 动作"),
        ];
        let hits = search_definitions(&entries, "navigate", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].0, "srv__navigate", "名称命中应排前");
    }

    #[test]
    fn search_with_empty_query_returns_nothing() {
        let entries = vec![entry("srv__tool", "任意")];
        assert!(search_definitions(&entries, "  ", 10).is_empty());
    }

    #[test]
    fn search_without_match_returns_nothing() {
        let entries = vec![entry("srv__tool", "任意")];
        assert!(search_definitions(&entries, "不存在的词", 10).is_empty());
    }

    #[test]
    fn search_respects_limit_and_is_deterministic() {
        let entries: Vec<DeferredEntry> = (0..10)
            .map(|i| entry(&format!("srv__tool{i:02}"), "共享描述关键词"))
            .collect();
        let a = search_definitions(&entries, "关键词", 3);
        let b = search_definitions(&entries, "关键词", 3);
        assert_eq!(a.len(), 3);
        assert_eq!(a, b, "同分排序须确定（名称升序）");
    }
}
