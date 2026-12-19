//! 输出投影：知识目录裁剪、事件裁剪与内部字段剔除。
//!
//! 所有预算都以**最终响应对象的序列化体积**为准：先量骨架，再逐项装填；早期实现
//! 只量句子数组或事件数组，外层字段、数组逗号与 `returnedBytes` 自己都没算进去。
//! JSON 里 `true` 是 4 字节、`false` 是 5 字节，所以探测一律用更长的 `false` 占位，
//! 最终再按真实布尔值复验一次，避免「预算内装下、写回 false 就超 1 字节」。

use serde_json::{json, Map, Value};

/// 知识投影：只保留外部可见节点、公开句子字段，剔除 origin / proof / materials / 哈希。
pub(super) fn project_catalog(
    wrapper: &Value,
    project_id: &str,
    spec_id: &str,
    allowed_nodes: &[String],
    max_bytes: usize,
) -> Value {
    let max_bytes = max_bytes.max(1);
    let page = &wrapper["page"];
    let state = page["state"].as_str().unwrap_or("empty");
    let build = |nodes: Vec<Value>, sentences: Vec<Value>, gaps: Vec<String>, truncated: bool| {
        with_returned_bytes(json!({
            "projectId": project_id,
            "specId": spec_id,
            "state": state,
            "nodes": nodes,
            "sentences": sentences,
            "gaps": gaps,
            "truncated": truncated,
            "returnedBytes": 0,
            "maxBytes": max_bytes,
        }))
    };
    let fits = |value: &Value| size_of(value) <= max_bytes;
    if state != "current" {
        let full = build(Vec::new(), Vec::new(), Vec::new(), false);
        if fits(&full) {
            return full;
        }
        return fallback_catalog(state, max_bytes);
    }
    let catalog = &page["catalog"];
    let allowed = |id: &str| allowed_nodes.iter().any(|n| n == id);
    let mut nodes = Vec::new();
    if let Some(map) = catalog["nodes"].as_object() {
        for (id, node) in map {
            if allowed(id) {
                nodes.push(json!({ "id": id, "title": node["title"].as_str().unwrap_or("") }));
            }
        }
    }
    nodes.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    let mut sentences = Vec::new();
    if let Some(map) = catalog["sentences"].as_object() {
        for (id, s) in map {
            let node = s["node"].as_str().unwrap_or("");
            if !allowed(node) {
                continue;
            }
            sentences.push(json!({
                "id": id,
                "node": node,
                "aspect": s["aspect"].as_str().unwrap_or(""),
                "value": s["value"].as_str().unwrap_or(""),
                "text": s["text"].as_str().unwrap_or(""),
                "limits": s["limits"].as_str().unwrap_or(""),
                "kind": s["kind"],
            }));
        }
    }
    sentences.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    let mut gaps: Vec<String> = catalog["gaps"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|g| g.as_str())
                .filter(|id| allowed(id))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    gaps.sort();

    // 所有探测都用 `truncated=false`（更长的占位）计量；任何删除都记到 `truncated`。
    // 去掉条目后体积单调不增：每层用二分找最大可装下的前缀，避免逐条重复组装+序列化。
    let gap_total = gaps.len();
    let node_total = nodes.len();
    let sentence_total = sentences.len();
    let gap_keep = largest_fitting(gap_total, |g| {
        fits(&build(nodes.clone(), Vec::new(), gaps[..g].to_vec(), false))
    });
    gaps.truncate(gap_keep);
    let node_keep = largest_fitting(node_total, |n| {
        fits(&build(nodes[..n].to_vec(), Vec::new(), gaps.clone(), false))
    });
    nodes.truncate(node_keep);
    let mut truncated = gap_keep < gap_total || node_keep < node_total;
    if !fits(&build(nodes.clone(), Vec::new(), gaps.clone(), false)) {
        if !nodes.is_empty() || !gaps.is_empty() {
            truncated = true;
        }
        nodes.clear();
        gaps.clear();
    }
    let sentence_keep = largest_fitting(sentence_total, |k| {
        fits(&build(
            nodes.clone(),
            sentences[..k].to_vec(),
            gaps.clone(),
            false,
        ))
    });
    if sentence_keep < sentence_total {
        truncated = true;
    }
    let kept = sentences[..sentence_keep].to_vec();
    let out = build(nodes, kept, gaps, truncated);
    if fits(&out) {
        return out;
    }
    fallback_catalog(state, max_bytes)
}

/// 单调谓词下最大可行的前缀长度（`total` 不可行时二分；`0` 不可行返回 0）。
fn largest_fitting(total: usize, fits_at: impl Fn(usize) -> bool) -> usize {
    if fits_at(total) {
        return total;
    }
    let (mut lo, mut hi) = (0usize, total);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if fits_at(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// 连空骨架都装不下时的最小投影：保留状态与预算字段，其余全部标记截断。
fn fallback_catalog(state: &str, max_bytes: usize) -> Value {
    with_returned_bytes(json!({
        "state": state,
        "truncated": true,
        "returnedBytes": 0,
        "maxBytes": max_bytes,
    }))
}

/// 把 `returnedBytes` 校正为**包含该字段本身**的真实序列化体积（不动点迭代）。
fn with_returned_bytes(mut value: Value) -> Value {
    let mut returned = 0usize;
    for _ in 0..8 {
        value["returnedBytes"] = json!(returned);
        let actual = size_of(&value);
        if actual == returned {
            return value;
        }
        returned = actual;
    }
    value["returnedBytes"] = json!(returned);
    value
}

pub(super) fn size_of(value: &Value) -> usize {
    struct ByteCounter(usize);
    impl std::io::Write for ByteCounter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0 += buf.len();
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut counter = ByteCounter(0);
    match serde_json::to_writer(&mut counter, value) {
        Ok(()) => counter.0,
        Err(_) => usize::MAX,
    }
}

pub(super) fn strip_internal_session_fields(payload: &mut Value) {
    if let Some(map) = payload.as_object_mut() {
        remove_key_recursive(map, "workerSessionId");
    }
    if let Value::Array(items) = payload {
        for item in items {
            strip_internal_session_fields(item);
        }
    }
}

fn remove_key_recursive(map: &mut Map<String, Value>, key: &str) {
    map.remove(key);
    for value in map.values_mut() {
        strip_internal_session_fields(value);
    }
}

/// 结果内容最小化：递归移除内核内部字段（会话 id、内部端点 id），
/// 并把字符串中的本地绝对路径替换为 `<redacted-path>`。
pub(super) fn sanitize_result_content(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (key, v) in map {
                if matches!(
                    key.as_str(),
                    "workerSessionId" | "sessionId" | "parentSessionId" | "endpoint"
                ) {
                    continue;
                }
                out.insert(key.clone(), sanitize_result_content(v));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(sanitize_result_content).collect()),
        Value::String(s) => Value::String(redact_local_paths(s)),
        other => other.clone(),
    }
}

fn redact_local_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for token in text.split_inclusive(char::is_whitespace) {
        let trimmed = token.trim_end_matches(char::is_whitespace);
        if looks_like_local_path(trimmed) {
            out.push_str("<redacted-path>");
            out.push_str(&token[trimmed.len()..]);
        } else {
            out.push_str(token);
        }
    }
    out
}

fn looks_like_local_path(token: &str) -> bool {
    let t = token.trim_matches(|c: char| {
        matches!(
            c,
            '"' | '\'' | '`' | '(' | ')' | '[' | ']' | ',' | ';' | '，' | '。'
        )
    });
    let bytes = t.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    [
        "/Users/", "/home/", "/root/", "/tmp/", "/var/", "/etc/", "\\\\",
    ]
    .iter()
    .any(|p| t.starts_with(p))
}
