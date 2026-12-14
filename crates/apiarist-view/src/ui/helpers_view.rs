//! 会话分组、视图契约与常用视觉元素。

use serde_json::Value;

use crate::ui::*;

pub(crate) use crate::ui::helpers_parse::views_for_slot;
/// 键事件守卫：组合输入（IME）期间 key 可能为空或 Unidentified/Process，
/// 这些事件不应触发面板/复制等逻辑，直接放行。
pub(crate) fn is_ignored_key_str(key: &str) -> bool {
    let key = key.trim();
    key.is_empty()
        || key.eq_ignore_ascii_case("unidentified")
        || key.eq_ignore_ascii_case("process")
}

pub(crate) fn should_ignore_key(event: &KeystrokeEvent) -> bool {
    is_ignored_key_str(event.keystroke.key.as_str())
}

pub(crate) fn is_mcp_cap(cap: &Value) -> bool {
    let kind = cap["kind"].as_str().unwrap_or("");
    let scope = cap["scope"].as_str().unwrap_or("");
    let server = cap["server"].as_str().unwrap_or("");
    kind.to_ascii_lowercase().contains("mcp")
        || scope.to_ascii_lowercase().contains("mcp")
        || server.to_ascii_lowercase().contains("mcp")
}

pub(crate) fn session_matches(s: &SessionItem, query_lower: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    [&s.name, &s.model, &s.working_dir, &s.id]
        .iter()
        .any(|t| t.to_lowercase().contains(query_lower))
}

/// 过滤 + 排序 + 按阶段分组（原型 2842–2850 的顺序：先排序，再切组）。
///
/// 纯函数：阶段由调用方传入（视图态推导），便于无头单测覆盖筛选/排序/分组逻辑。
pub(crate) fn visible_session_groups<'a>(
    sessions: &'a [SessionItem],
    filter: SessionFilter,
    query: &str,
    sort: SessionSort,
    phase_of: impl Fn(&SessionItem) -> SessionPhase,
) -> Vec<(SessionPhase, Vec<&'a SessionItem>)> {
    let query_lower = query.trim().to_lowercase();
    let mut buckets: Vec<(SessionPhase, Vec<&'a SessionItem>)> = Vec::new();
    for s in sessions {
        if !session_matches(s, &query_lower) {
            continue;
        }
        let phase = phase_of(s);
        if filter.phase().is_some_and(|p| p != phase) {
            continue;
        }
        match buckets.iter_mut().find(|(p, _)| *p == phase) {
            Some((_, list)) => list.push(s),
            None => buckets.push((phase, vec![s])),
        }
    }
    buckets.sort_by_key(|(p, _)| p.order());
    for (_, list) in buckets.iter_mut() {
        apply_session_sort(list, sort);
    }
    buckets
}

/// 已归档会话数（ended 与 archived 同口径，与归档视图的筛选一致）。
pub(crate) fn archived_session_count(sessions: &[SessionItem]) -> usize {
    sessions
        .iter()
        .filter(|s| s.status == "archived" || s.status == "ended")
        .count()
}

/// 头部目录 pill 的文案：只给目录末段；没设置工作目录时如实写「未设置目录」。
pub(crate) fn dir_pill_text(dir: &str) -> String {
    let tail = dir_tail(dir.trim());
    if tail.is_empty() {
        "未设置目录".to_string()
    } else {
        tail
    }
}

/// 头部临时资产 pill 的文案：scratch 数如实呈现，0 也写 0。
pub(crate) fn scratch_pill_text(count: usize) -> String {
    format!("临时资产 {count}")
}

/// MCP 清单统计：`(启用的 server 数, 这些 server 的工具数之和)`。
/// 只认内核 `_apiarist/mcp/list` 真实给的 `enabled` 与 `toolCount`，未启用的 server 不计。
pub(crate) fn mcp_tool_stats(servers: &[Value]) -> (usize, usize) {
    let mut online = 0usize;
    let mut tools = 0usize;
    for s in servers {
        if s.get("enabled").and_then(|v| v.as_bool()) != Some(true) {
            continue;
        }
        online += 1;
        tools += s.get("toolCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    }
    (online, tools)
}

/// composer「工具」pill 的文案：内核给不出内置工具数，只如实写 MCP 侧的数。
pub(crate) fn tool_pill_text(servers: usize, tools: usize) -> String {
    if servers == 0 {
        "工具 · MCP 未接入".to_string()
    } else {
        format!("工具 · MCP {tools}（{servers} 个 server）")
    }
}

/// 空会话的三条建议（原型 2959）：没选中会话或已有消息时不给建议。
pub(crate) fn empty_session_suggestions(has_session: bool, has_messages: bool) -> Vec<String> {
    if !has_session || has_messages {
        return Vec::new();
    }
    [
        "总结这个目录的结构",
        "写一个探查脚本并运行",
        "帮我起草一份说明文档",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect()
}

/// 工作目录末段（会话项短名）；空串与纯分隔符返回空串。
pub(crate) fn dir_tail(dir: &str) -> String {
    dir.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_string()
}

/// 会话项相对时间：内核写的是 Utc RFC3339；解析不了返回空串（宁缺不假）。
pub(crate) fn time_ago(now_utc: chrono::DateTime<chrono::Utc>, raw: &str) -> String {
    let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) else {
        return String::new();
    };
    let dur = now_utc.signed_duration_since(parsed.with_timezone(&chrono::Utc));
    if dur.num_minutes() < 1 {
        return "刚刚".to_string();
    }
    if dur.num_minutes() < 60 {
        return format!("{} 分钟前", dur.num_minutes());
    }
    if dur.num_hours() < 24 {
        return format!("{} 小时前", dur.num_hours());
    }
    if dur.num_days() < 7 {
        return format!("{} 天前", dur.num_days());
    }
    parsed.format("%m-%d").to_string()
}

/// 会话项元行：`模型 · N 条 · 目录末段 · N 资产 · 相对时间 · 阶段`；缺数据的段跳过。
pub(crate) fn session_meta_line(
    s: &SessionItem,
    phase_label: &str,
    now_utc: chrono::DateTime<chrono::Utc>,
) -> String {
    let mut parts: Vec<String> = vec![s.model.clone(), format!("{} 条", s.message_count)];
    let dir = dir_tail(&s.working_dir);
    if !dir.is_empty() {
        parts.push(dir);
    }
    parts.push(format!("{} 资产", s.asset_count));
    let ago = time_ago(now_utc, &s.updated_at);
    if !ago.is_empty() {
        parts.push(ago);
    }
    parts.push(phase_label.to_string());
    parts.join(" · ")
}

/// 会话列空态：原因 + 下一步动作（需求 §4.4：不只显示「暂无数据」）。
pub(crate) fn session_empty_hint(title: &str, hint: &str) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .px_3()
        .py_2()
        .child(
            div()
                .text_xs()
                .text_color(rgb(TEXT))
                .child(SharedString::from(title.to_string())),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(SharedString::from(hint.to_string())),
        )
        .into_any()
}

/// 会话列表的阶段分组标题（仅「全部」筛选下显示）。
pub(crate) fn session_group_header(phase: SessionPhase, n: usize) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_1()
        .pt_2()
        .child(dot_color(phase.color()))
        .child(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(SharedString::from(format!("{} · {n}", phase.label()))),
        )
        .into_any()
}

/// 11 类消息的标签（user/assistant/tool/reasoning/permission/config/error/notice/plan/progress/system）。
/// 未知类别回退 role 文本。
pub(crate) fn message_kind_label(role: &str, kind: Option<&str>) -> &'static str {
    let key = kind.unwrap_or(role);
    match key {
        "user" => "我",
        "assistant" => "apiarist",
        "tool" => "工具",
        "reasoning" => "思考",
        "permission" => "授权",
        "config" => "配置",
        "error" => "错误",
        "notice" => "提示",
        "plan" => "计划",
        "progress" => "进度",
        "system" => "系统",
        "intent" => "意图",
        _ => "消息",
    }
}

pub(crate) fn status_color(status: &str, busy: bool) -> u32 {
    if busy || status.contains("input") || status.contains("working") || status == "生成中" {
        ACCENT
    } else {
        MUTED
    }
}

pub(crate) fn dot_color(color: u32) -> AnyElement {
    div()
        .w(px(7.))
        .h(px(7.))
        .rounded_full()
        .bg(rgb(color))
        .flex_shrink_0()
        .into_any()
}

/// 检查器里的「标签 / 值」两行字段。
pub(crate) fn field_row(label: &str, value: String) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(SharedString::from(label.to_string())),
        )
        .child(
            div()
                .text_sm()
                .whitespace_normal()
                .text_color(rgb(TEXT))
                .child(SharedString::from(value)),
        )
        .into_any()
}
