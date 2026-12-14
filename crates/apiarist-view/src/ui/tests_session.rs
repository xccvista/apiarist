//! 会话分组测试。

#![cfg(test)]

#[cfg(test)]
mod session_view_tests {
    use crate::ui::session_sort::SessionSort;
    use crate::ui::types::session::{SessionFilter, SessionPhase};
    use crate::ui::{
        helpers_view::{
            archived_session_count, dir_pill_text, dir_tail, empty_session_suggestions,
            mcp_tool_stats, scratch_pill_text, session_meta_line, time_ago, tool_pill_text,
            visible_session_groups,
        },
        SessionItem,
    };

    fn item(id: &str, name: &str, model: &str, dir: &str) -> SessionItem {
        SessionItem {
            id: id.into(),
            name: name.into(),
            provider_ref: None,
            model: model.into(),
            status: "active".into(),
            message_count: 0,
            asset_count: 0,
            unread_count: 0,
            industry_rev: None,
            project_id: None,
            working_dir: dir.into(),
            updated_at: String::new(),
        }
    }

    fn samples() -> Vec<SessionItem> {
        vec![
            item("id-a", "重构登录", "gpt-4o", "/work/apiarist"),
            item("id-b", "写周报", "claude-sonnet", "/work/report"),
            item("id-c", "排查慢查询", "gpt-4o-mini", "/work/shop"),
        ]
    }

    fn phase_of(s: &SessionItem) -> SessionPhase {
        match s.id.as_str() {
            "id-a" => SessionPhase::Idle,
            "id-b" => SessionPhase::NeedsInput,
            _ => SessionPhase::Working,
        }
    }

    #[test]
    fn groups_are_ordered_needs_input_working_idle() {
        let sessions = samples();
        let groups = visible_session_groups(
            &sessions,
            SessionFilter::All,
            "",
            SessionSort::Active,
            phase_of,
        );
        let order: Vec<SessionPhase> = groups.iter().map(|(p, _)| *p).collect();
        assert_eq!(
            order,
            vec![
                SessionPhase::NeedsInput,
                SessionPhase::Working,
                SessionPhase::Idle
            ]
        );
        assert_eq!(groups.iter().map(|(_, l)| l.len()).sum::<usize>(), 3);
    }

    #[test]
    fn filter_keeps_only_requested_phase() {
        let sessions = samples();
        let groups = visible_session_groups(
            &sessions,
            SessionFilter::NeedsInput,
            "",
            SessionSort::Active,
            phase_of,
        );
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].0, SessionPhase::NeedsInput);
        assert_eq!(groups[0].1[0].id, "id-b");
    }

    #[test]
    fn search_matches_name_model_dir_and_id_case_insensitively() {
        let sessions = samples();
        for (query, expect) in [
            ("登录", "id-a"),
            ("CLAUDE", "id-b"),
            ("/WORK/SHOP", "id-c"),
            ("ID-B", "id-b"),
        ] {
            let groups = visible_session_groups(
                &sessions,
                SessionFilter::All,
                query,
                SessionSort::Active,
                phase_of,
            );
            let hits: Vec<&str> = groups
                .iter()
                .flat_map(|(_, l)| l.iter().map(|s| s.id.as_str()))
                .collect();
            assert_eq!(hits, vec![expect], "query={query}");
        }
    }

    #[test]
    fn no_match_yields_no_groups() {
        let sessions = samples();
        let groups = visible_session_groups(
            &sessions,
            SessionFilter::All,
            "不存在的会话",
            SessionSort::Active,
            phase_of,
        );
        assert!(groups.is_empty());
    }

    #[test]
    fn archived_count_counts_ended_and_archived_only() {
        let mut sessions = samples();
        assert_eq!(archived_session_count(&sessions), 0);
        let mut x = item("id-x", "冷归档", "gpt-4o", "/x");
        x.status = "archived".into();
        sessions.push(x);
        let mut y = item("id-y", "已结束", "gpt-4o", "/y");
        y.status = "ended".into();
        sessions.push(y);
        assert_eq!(archived_session_count(&sessions), 2);
    }

    #[test]
    fn dir_tail_extracts_last_segment() {
        assert_eq!(dir_tail("/work/apiarist"), "apiarist");
        assert_eq!(dir_tail("/work/apiarist/"), "apiarist");
        assert_eq!(dir_tail("apiarist"), "apiarist");
        assert_eq!(dir_tail(""), "");
        assert_eq!(dir_tail("/"), "");
    }

    #[test]
    fn dir_pill_text_falls_back_when_dir_missing() {
        assert_eq!(dir_pill_text("/work/apiarist"), "apiarist");
        assert_eq!(dir_pill_text("/work/apiarist/"), "apiarist");
        assert_eq!(dir_pill_text(""), "未设置目录");
        assert_eq!(dir_pill_text("   "), "未设置目录");
        assert_eq!(dir_pill_text("/"), "未设置目录");
    }

    #[test]
    fn scratch_pill_text_shows_zero_as_zero() {
        assert_eq!(scratch_pill_text(0), "临时资产 0");
        assert_eq!(scratch_pill_text(7), "临时资产 7");
    }

    #[test]
    fn time_ago_buckets_and_rejects_bad_input() {
        use chrono::{TimeZone, Utc};
        let now = Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap();
        assert_eq!(time_ago(now, ""), "");
        assert_eq!(time_ago(now, "not-a-time"), "");
        assert_eq!(time_ago(now, "2026-12-04T11:59:30+00:00"), "刚刚");
        assert_eq!(time_ago(now, "2026-12-04T11:30:00+00:00"), "30 分钟前");
        assert_eq!(time_ago(now, "2026-12-04T09:00:00+00:00"), "3 小时前");
        assert_eq!(time_ago(now, "2026-12-01T12:00:00+00:00"), "3 天前");
        assert_eq!(time_ago(now, "2026-11-01T12:00:00+00:00"), "11-01");
    }

    #[test]
    fn meta_line_skips_missing_dir_and_time() {
        use chrono::{TimeZone, Utc};
        let now = Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap();
        let mut s = item("id-a", "重构登录", "gpt-4o", "/work/apiarist");
        s.asset_count = 3;
        s.updated_at = "2026-12-04T11:00:00+00:00".into();
        assert_eq!(
            session_meta_line(&s, "空闲", now),
            "gpt-4o · 0 条 · apiarist · 3 资产 · 1 小时前 · 空闲"
        );
        s.working_dir = String::new();
        s.updated_at = String::new();
        assert_eq!(
            session_meta_line(&s, "空闲", now),
            "gpt-4o · 0 条 · 3 资产 · 空闲"
        );
    }

    #[test]
    fn mcp_tool_stats_only_counts_enabled_servers() {
        use serde_json::json;
        let servers = vec![
            json!({ "name": "fs", "enabled": true, "toolCount": 4 }),
            json!({ "name": "off", "enabled": false, "toolCount": 9 }),
            json!({ "name": "nocount", "enabled": true }),
        ];
        assert_eq!(mcp_tool_stats(&servers), (2, 4));
        assert_eq!(mcp_tool_stats(&[]), (0, 0));
    }

    #[test]
    fn tool_pill_text_says_unavailable_when_no_server() {
        assert_eq!(tool_pill_text(0, 0), "工具 · MCP 未接入");
        assert_eq!(tool_pill_text(1, 0), "工具 · MCP 0（1 个 server）");
        assert_eq!(tool_pill_text(2, 7), "工具 · MCP 7（2 个 server）");
    }

    #[test]
    fn empty_session_suggestions_gated_by_session_and_messages() {
        let three = empty_session_suggestions(true, false);
        assert_eq!(three.len(), 3);
        assert_eq!(three[0], "总结这个目录的结构");
        assert!(empty_session_suggestions(false, false).is_empty());
        assert!(empty_session_suggestions(true, true).is_empty());
    }

    // -- 会话列排序（#8 / #117） ------------------------------------------------

    /// 三条同阶段（都不匹配 `phase_of` 的前两个分支 → Working）的会话，
    /// 名称与资产量**不同向**，避免「按名称排」碰巧等于「按资产量排」。
    fn sortable_samples() -> Vec<SessionItem> {
        let mut a = item("w-1", "zeta", "gpt", "/work/a");
        let mut b = item("w-2", "Alpha", "gpt", "/work/b");
        let mut c = item("w-3", "beta", "gpt", "/work/c");
        a.asset_count = 7;
        b.asset_count = 9;
        c.asset_count = 5;
        vec![a, b, c]
    }

    fn ids<'a>(groups: &[(SessionPhase, Vec<&'a SessionItem>)]) -> Vec<&'a str> {
        groups
            .iter()
            .flat_map(|(_, l)| l.iter().map(|s| s.id.as_str()))
            .collect()
    }

    #[test]
    fn sort_active_keeps_kernel_order() {
        let sessions = sortable_samples();
        let groups = visible_session_groups(
            &sessions,
            SessionFilter::All,
            "",
            SessionSort::Active,
            phase_of,
        );
        // 空操作：内核返回什么顺序就呈现什么顺序，不做二次重排
        assert_eq!(ids(&groups), vec!["w-1", "w-2", "w-3"]);
    }

    #[test]
    fn sort_name_is_case_insensitive() {
        let sessions = sortable_samples();
        let groups = visible_session_groups(
            &sessions,
            SessionFilter::All,
            "",
            SessionSort::Name,
            phase_of,
        );
        assert_eq!(ids(&groups), vec!["w-2", "w-3", "w-1"]);
    }

    #[test]
    fn sort_assets_desc_then_name() {
        let sessions = sortable_samples();
        let groups = visible_session_groups(
            &sessions,
            SessionFilter::All,
            "",
            SessionSort::Assets,
            phase_of,
        );
        // 资产量 9 > 7 > 5（同数量时再按名称收敛，见 `apply_session_sort`）
        assert_eq!(ids(&groups), vec!["w-2", "w-1", "w-3"]);
    }

    #[test]
    fn sort_key_roundtrips_and_falls_back_to_active() {
        for sort in SessionSort::ALL {
            assert_eq!(SessionSort::from_key(sort.key()), sort);
        }
        // 空串（未落盘）与脏值都回落到默认档，不因脏数据改变视图口径
        assert_eq!(SessionSort::from_key(""), SessionSort::Active);
        assert_eq!(SessionSort::from_key("nope"), SessionSort::Active);
    }
}
