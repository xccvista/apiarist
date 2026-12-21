//! 视图态 v2 `pages` 编解码与裁剪测试（V2-03 卡 T1–T3）。

#![cfg(test)]

use super::*;

#[test]
fn t1_v2_roundtrip_preserves_pages_and_legacy_fields() {
    let raw = r#"{
        "version": 2,
        "tabs": ["s1", "s2"],
        "active": "s2",
        "window": {"x": 10, "y": 20, "w": 1180, "h": 760},
        "eventCursor": 18,
        "inspectorCollapsed": true,
        "sessionListCollapsed": true,
        "sessionSort": "assets",
        "pages": {
            "p1": {
                "activePage": "file:a1",
                "pages": [
                    {"id": "workspace", "kind": "workspace"},
                    {
                        "id": "file:a1",
                        "kind": "file",
                        "assetId": "a1",
                        "path": "/abs/a.md",
                        "contentHash": "abc",
                        "updatedAt": 1790000000000,
                        "viewMode": "source",
                        "dirty": false
                    }
                ]
            }
        }
    }"#;
    let st = parse(raw).expect("v2 应解析成功");
    let encoded = encode(&st);
    let written: serde_json::Value = serde_json::from_str(&encoded).expect("编码应是合法 JSON");
    assert_eq!(written.get("version").and_then(|v| v.as_u64()), Some(2));
    assert!(written.get("pages").and_then(|v| v.as_object()).is_some());

    let back = parse(&encoded).expect("应能读回");
    assert_eq!(back, st);
    let project = st.pages.get("p1").expect("项目 p1 页面集应存在");
    assert_eq!(project.active_page, "file:a1");
    assert_eq!(project.pages.len(), 2);
    let file = &project.pages[1];
    assert_eq!(file.kind, PageKind::File);
    assert_eq!(file.asset_id.as_deref(), Some("a1"));
    assert_eq!(file.path, "/abs/a.md");
    assert_eq!(file.content_hash, "abc");
    assert_eq!(file.updated_at, 1790000000000);
    assert_eq!(file.view_mode, "source");
    assert!(!file.dirty);
    assert_eq!(st.tabs, vec!["s1".to_string(), "s2".to_string()]);
    assert_eq!(st.active.as_deref(), Some("s2"));
    assert_eq!(st.event_cursor, 18);
    assert!(st.inspector_collapsed);
    assert!(st.session_list_collapsed);
    assert_eq!(st.session_sort, "assets");
}

#[test]
fn t2_v1_compat_and_unknown_version_rejected() {
    let st = parse(r#"{"version":1,"tabs":["a"],"window":{"x":0,"y":0,"w":1180,"h":760}}"#)
        .expect("v1 应兼容恢复");
    assert_eq!(st.tabs, vec!["a".to_string()]);
    assert!(st.pages.is_empty(), "v1 无 pages，缺省即默认工作台");
    let written: serde_json::Value = serde_json::from_str(&encode(&st)).expect("编码应是合法 JSON");
    assert_eq!(written.get("version").and_then(|v| v.as_u64()), Some(2));

    assert!(parse(r#"{"version":3,"tabs":["a"]}"#).is_none());
    assert!(parse("not json").is_none());
}

#[test]
fn t3_page_list_clipping_and_defaults() {
    let raw = r#"{
        "version": 2,
        "pages": {
            "p1": {
                "activePage": "file:missing",
                "pages": [
                    {"id": "file:a1", "kind": "file"},
                    {"id": "browser:b1", "kind": "browser"},
                    {"id": "file:a2", "kind": "file", "assetId": "a2"},
                    {"id": "file:a2", "kind": "file", "assetId": "a2"},
                    {"id": "wrong", "kind": "file", "assetId": "a3"}
                ]
            },
            "p2": {"activePage": "workspace"},
            "": {"activePage": "workspace", "pages": []}
        }
    }"#;
    let st = parse(raw).expect("应解析成功");
    assert!(!st.pages.contains_key(""), "空项目 id 应丢弃");
    let p1 = st.pages.get("p1").expect("p1 应存在");
    assert_eq!(p1.active_page, "workspace", "失效 activePage 回落工作台");
    let ids: Vec<&str> = p1.pages.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["workspace", "file:a2"], "补齐工作台并去重裁剪");
    let p2 = st.pages.get("p2").expect("p2 应存在");
    assert_eq!(p2.pages.len(), 1);
    assert_eq!(p2.pages[0].kind, PageKind::Workspace);

    let empty_active = parse(r#"{"version":2,"pages":{"p":{"pages":[]}}}"#).expect("应解析成功");
    let p = empty_active.pages.get("p").expect("p 应存在");
    assert_eq!(p.active_page, "workspace");
    assert_eq!(p.pages, vec![PageState::workspace()]);
}
