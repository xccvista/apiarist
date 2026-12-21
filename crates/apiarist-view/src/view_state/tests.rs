//! 视图态测试。

#![cfg(test)]

use super::*;

#[cfg(test)]
mod view_state_tests {
    use super::*;

    #[test]
    fn parse_reads_tabs_active_and_window() {
        let raw = r#"{"version":1,"tabs":["a","b"],"active":"b","window":{"x":10,"y":20,"w":1180,"h":760}}"#;
        let st = parse(raw).expect("应解析成功");
        assert_eq!(st.tabs, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(st.active.as_deref(), Some("b"));
        assert_eq!(
            st.window,
            Some(WindowRect {
                x: 10,
                y: 20,
                w: 1180,
                h: 760
            })
        );
    }

    #[test]
    fn narrow_window_roundtrip_keeps_independent_fold_preferences() {
        let saved = r#"{"version":1,"tabs":[],"window":{"x":0,"y":0,"w":390,"h":900},"inspectorCollapsed":true,"sessionListCollapsed":false}"#;
        let state = parse(saved).unwrap();

        let restored = parse(&encode(&state)).unwrap();

        assert_eq!(restored.window.unwrap().w, 390);
        assert!(restored.inspector_collapsed);
        assert!(!restored.session_list_collapsed);
    }

    #[test]
    fn parse_rejects_unknown_version_and_garbage() {
        assert!(parse(r#"{"version":3,"tabs":["a"]}"#).is_none());
        assert!(parse(r#"{"tabs":["a"]}"#).is_none());
        assert!(parse("not json").is_none());
    }

    #[test]
    fn parse_drops_empty_and_duplicate_tabs() {
        let st = parse(r#"{"version":1,"tabs":["a","","a"," b "],"active":null}"#).unwrap();
        assert_eq!(st.tabs, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(st.active, None);
        assert_eq!(st.window, None);
    }

    #[test]
    fn parse_rejects_bad_window_but_keeps_file() {
        let st = parse(r#"{"version":1,"tabs":["a"],"window":{"x":0,"y":0,"w":10,"h":10}}"#)
            .expect("坏窗口不应让整个文件失效");
        assert_eq!(st.window, None);
    }

    #[test]
    fn parse_reads_and_clamps_event_cursor() {
        let st = parse(r#"{"version":1,"tabs":[],"eventCursor":18}"#).expect("应解析成功");
        assert_eq!(st.event_cursor, 18);
        let old = parse(r#"{"version":1,"tabs":[]}"#).expect("老文件应兼容");
        assert_eq!(old.event_cursor, 0);
        let bad = parse(r#"{"version":1,"tabs":[],"eventCursor":-9}"#).expect("坏值不应丢弃文件");
        assert_eq!(bad.event_cursor, 0);
    }

    #[test]
    fn prune_drops_missing_sessions_and_keeps_order() {
        let tabs = vec![
            "x".to_string(),
            "a".to_string(),
            "a".to_string(),
            "b".to_string(),
        ];
        let existing = vec!["a".to_string(), "b".to_string()];
        assert_eq!(
            prune_tabs(&tabs, &existing),
            vec!["a".to_string(), "b".to_string()]
        );
        assert!(prune_tabs(&["x".to_string()], &existing).is_empty());
    }

    #[test]
    fn resolve_active_falls_back_to_first_tab() {
        let tabs = vec!["a".to_string(), "b".to_string()];
        assert_eq!(resolve_active(&tabs, Some("b")), Some("b".to_string()));
        assert_eq!(resolve_active(&tabs, Some("gone")), Some("a".to_string()));
        assert_eq!(resolve_active(&tabs, None), Some("a".to_string()));
        assert_eq!(resolve_active(&[], Some("a")), None);
    }

    #[test]
    fn sanitize_window_enforces_min_size() {
        assert!(sanitize_window(WindowRect {
            x: 0,
            y: 0,
            w: 320,
            h: 200
        })
        .is_none());
        assert!(sanitize_window(WindowRect {
            x: 0,
            y: 0,
            w: 20_000,
            h: 800
        })
        .is_none());
        let ok = WindowRect {
            x: 100,
            y: 100,
            w: 1180,
            h: 760,
        };
        assert_eq!(sanitize_window(ok), Some(ok));
        assert_eq!(sanitize_window(WindowRect { w: 389, ..ok }), None);
        for w in [390, 630] {
            let narrow = WindowRect { w, ..ok };
            assert_eq!(sanitize_window(narrow), Some(narrow));
        }
    }

    #[test]
    fn sanitize_window_clamps_position_into_virtual_desktop() {
        let far_right = sanitize_window(WindowRect {
            x: 20_000,
            y: 100,
            w: 1180,
            h: 760,
        })
        .unwrap();
        assert_eq!(far_right.x, VIRTUAL_WIDTH - MIN_VISIBLE);
        let far_left = sanitize_window(WindowRect {
            x: -20_000,
            y: -50,
            w: 1180,
            h: 760,
        })
        .unwrap();
        // 左侧至少留 MIN_VISIBLE 可见，上边不跑到桌面外
        assert_eq!(far_left.x, MIN_VISIBLE - 1180);
        assert_eq!(far_left.y, 0);
    }

    #[test]
    fn save_to_then_load_from_roundtrips_atomically() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "apiarist-view-state-{}-{unique}",
            std::process::id()
        ));
        let path = dir.join("view-state.json");
        let st = ViewState {
            tabs: vec!["s1".to_string()],
            active: Some("s1".to_string()),
            window: Some(WindowRect {
                x: 24,
                y: 48,
                w: 1024,
                h: 700,
            }),
            event_cursor: 17,
            inspector_collapsed: false,
            session_list_collapsed: false,
            // 空串 = 默认档「最近活跃」，写盘读回都应是空串
            session_sort: String::new(),
            pages: std::collections::BTreeMap::new(),
        };
        save_to(&path, &st).expect("应能写盘");
        assert_eq!(load_from(&path), Some(st));
        // tmp + rename：目录里只留最终文件，失败路径会清掉 tmp
        let names: Vec<String> = std::fs::read_dir(&dir)
            .expect("目录应存在")
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["view-state.json".to_string()]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn encode_parse_roundtrip() {
        let st = ViewState {
            tabs: vec!["s1".to_string(), "s2".to_string()],
            active: Some("s2".to_string()),
            window: Some(WindowRect {
                x: -50,
                y: 30,
                w: 1024,
                h: 700,
            }),
            event_cursor: 42,
            // 取 true 才能证明 `inspectorCollapsed` 这个键真的过了 encode/parse
            inspector_collapsed: true,
            // 同理：`sessionListCollapsed`（#12）也要取非默认值才测得到
            session_list_collapsed: true,
            // 非默认值才能证明 `inspectorCollapsed` / `sessionSort` 这两个键过了 encode/parse
            session_sort: "assets".to_string(),
            pages: std::collections::BTreeMap::new(),
        };
        let back = parse(&encode(&st)).expect("应能读回");
        assert_eq!(back, st);
    }
}
