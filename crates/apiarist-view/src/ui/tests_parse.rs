//! `helpers_parse` 的解析口径测试。

#![cfg(test)]

use crate::ui::helpers_parse::parse_messages;
use crate::ui::parse_tool::{mcp_tool_source, tool_event_payload, tool_row_payload};
use serde_json::json;

/// 已降级的 kind 即使正文是 JSON 对象，也不应再解析 payload。
#[test]
fn payload_gate_drops_retired_kinds() {
    let v = json!({
        "messages": [
            { "id": 1, "role": "assistant", "kind": "skill", "content": "{\"stage\":1}" },
            { "id": 2, "role": "assistant", "kind": "spec", "content": "{\"stage\":1}" },
            { "id": 3, "role": "assistant", "kind": "dispatch", "content": "{\"stage\":1}" },
            { "id": 4, "role": "assistant", "kind": "verify", "content": "{\"stage\":1}" },
            { "id": 5, "role": "assistant", "kind": "summary", "content": "{\"stage\":1}" }
        ]
    });
    let items = parse_messages(&v);
    assert_eq!(items.len(), 5, "应解析出 5 条已降级 kind 消息");
    for (i, kind) in ["skill", "spec", "dispatch", "verify", "summary"]
        .iter()
        .enumerate()
    {
        assert!(
            items[i].payload.is_none(),
            "kind={} 已降级，不该解析 payload",
            kind
        );
    }
}

/// 结构化 kind 与 role 兜底必须继续解析 payload，普通文本不回归。
#[test]
fn payload_gate_keeps_structured_kinds() {
    let v = json!({
        "messages": [
            { "id": 1, "role": "assistant", "kind": "approval", "content": "{\"a\":1}" },
            { "id": 2, "role": "assistant", "kind": "plan", "content": "{\"a\":1}" },
            { "id": 3, "role": "assistant", "kind": "system", "content": "{\"a\":1}" },
            { "id": 4, "role": "tool", "kind": "text", "content": "{\"a\":1}" },
            { "id": 5, "role": "assistant", "kind": "text", "content": "{\"a\":1}" }
        ]
    });
    let items = parse_messages(&v);
    assert_eq!(items.len(), 5, "应解析出 5 条消息");
    assert!(items[0].payload.is_some(), "kind=approval 应解析出 payload");
    assert!(items[1].payload.is_some(), "kind=plan 应解析出 payload");
    assert!(items[2].payload.is_some(), "kind=system 应解析出 payload");
    assert!(items[3].payload.is_some(), "role=tool 兜底应解析出 payload");
    assert!(items[4].payload.is_none(), "普通文本不应解析 payload");
}

/// `/compact` 摘要行是纯文本，payload 必须为 None，正文必须原样保留。
#[test]
fn summary_row_keeps_plain_text_verbatim() {
    let raw = "[前文摘要] 以下是本会话更早对话的压缩摘要：\n第一段\n第二段";
    let v = json!({
        "messages": [
            { "id": 1, "role": "user", "kind": "summary", "content": raw }
        ]
    });
    let items = parse_messages(&v);
    assert_eq!(items.len(), 1, "应解析出摘要行");
    assert!(items[0].payload.is_none(), "摘要行不应解析 payload");
    assert_eq!(items[0].content, raw, "摘要正文 content 应原样保留");
    assert_eq!(items[0].raw_content, raw, "摘要正文 raw_content 应原样保留");
}

/// 结构化消息的 payload 门控必须同时认 `role` 与 `kind`：
/// 内核落库形态是 `role="assistant"` + `kind="approval|plan|…"`（r3 §16.2 根因 A），
/// 只看 role 会让这些卡的 payload 恒为 None。
#[test]
fn payload_gate_accepts_kind_only() {
    let v = json!({
        "messages": [
            { "id": 1, "role": "assistant", "kind": "approval", "content": "{\"requestId\":\"r1\"}" },
            { "id": 2, "role": "assistant", "kind": "plan", "content": "{\"items\":[]}" },
            { "id": 3, "role": "assistant", "kind": "text", "content": "{\"a\":1}" }
        ]
    });
    let items = parse_messages(&v);
    assert!(items[0].payload.is_some(), "kind=approval 应解析出 payload");
    assert!(items[1].payload.is_some(), "kind=plan 应解析出 payload");
    assert!(items[2].payload.is_none(), "普通文本不应解析 payload");
}

/// role 命中白名单时仍然解析（老数据与 CLI 路径不回归）。
#[test]
fn payload_gate_still_accepts_role() {
    let v = json!({
        "messages": [{ "id": 1, "role": "tool", "content": "{\"name\":\"write_file\"}" }]
    });
    let items = parse_messages(&v);
    assert!(items[0].payload.is_some());
}

/// 内核 tool 行的 tool_json 必须投影出工具名 / 状态 / 参数 / 结果。
#[test]
fn tool_row_payload_maps_kernel_tool_json() {
    let tj = json!({
        "toolCallId": "c1",
        "name": "write_file",
        "arguments": "{\"path\":\"a.rs\"}",
        "ok": true
    });
    let p = tool_row_payload(Some(&tj), "写入了 3 行").expect("应投影出 payload");
    assert_eq!(p["tool"]["name"].as_str(), Some("write_file"));
    assert_eq!(p["tool"]["callId"].as_str(), Some("c1"));
    assert_eq!(p["status"].as_str(), Some("done"));
    assert_eq!(p["arguments"].as_str(), Some("{\"path\":\"a.rs\"}"));
    assert_eq!(p["result"].as_str(), Some("写入了 3 行"));
}

/// 失败的工具调用状态是 failed；没有 tool_json / 没有名字时返回 None。
#[test]
fn tool_row_payload_reports_failure_and_rejects_blank() {
    let tj = json!({ "name": "run", "ok": false });
    let p = tool_row_payload(Some(&tj), "退出码 1").expect("应投影出 payload");
    assert_eq!(p["status"].as_str(), Some("failed"));
    assert!(p.get("arguments").is_none(), "空参数不写进 payload");
    assert!(tool_row_payload(None, "x").is_none());
    assert!(tool_row_payload(Some(&json!({ "name": "" })), "x").is_none());
}

/// C16 图像元数据契约：`tool_json.images` 非空时原样透传进 payload；
/// 缺失或空数组时不得写出该键（无图工具卡形态与接入前一致）。
#[test]
fn tool_row_payload_passes_through_image_metadata() {
    let images = json!([
        { "path": "/tmp/apiarist/image_cache/s/ab.png", "mimeType": "image/png",
          "width": 800, "height": 600, "bytes": 4096 }
    ]);
    let tj = json!({
        "toolCallId": "c1", "name": "read_file", "arguments": "{}",
        "ok": true, "images": images
    });
    let p = tool_row_payload(Some(&tj), "（图片已作为图像附加）").expect("应投影出 payload");
    assert_eq!(p["images"], images, "图像元数据应原样透传");

    let no_images = json!({ "toolCallId": "c2", "name": "read_file", "ok": true });
    let p2 = tool_row_payload(Some(&no_images), "正文").expect("应投影出 payload");
    assert!(p2.get("images").is_none(), "无图工具卡不得出现 images 键");

    let empty = json!({ "toolCallId": "c3", "name": "read_file", "ok": true, "images": [] });
    let p3 = tool_row_payload(Some(&empty), "正文").expect("应投影出 payload");
    assert!(p3.get("images").is_none(), "空数组等同于无图");
}

/// C16 实时事件与历史重载同契约：`tool/update` 的 `images` 非空时透传，
/// 缺失或空数组不写键；start 阶段（无结果）同样不带。
#[test]
fn tool_event_payload_passes_through_image_metadata() {
    let images = json!([
        { "path": "/tmp/apiarist/image_cache/s/ab.png", "mimeType": "image/png",
          "width": 800, "height": 600, "bytes": 4096 }
    ]);
    let p = tool_event_payload(&json!({
        "name": "read_file", "phase": "result", "callId": "c1",
        "ok": true, "output": "（图片已作为图像附加）", "images": images
    }))
    .expect("应投影出 payload");
    assert_eq!(p["images"], images, "实时事件图像元数据应原样透传");

    let no_images = tool_event_payload(&json!({
        "name": "read_file", "phase": "start", "callId": "c2"
    }))
    .expect("应投影出 payload");
    assert!(
        no_images.get("images").is_none(),
        "start 阶段不得出现 images 键"
    );

    let empty = tool_event_payload(&json!({
        "name": "read_file", "phase": "result", "callId": "c3", "images": []
    }))
    .expect("应投影出 payload");
    assert!(empty.get("images").is_none(), "空数组等同于无图");
}

/// parse_messages 走 session/load 回包时，tool_json 要盖过正文（正文只是工具输出）。
#[test]
fn parse_messages_prefers_tool_json_over_content() {
    let v = json!({
        "messages": [{
            "id": 7,
            "role": "tool",
            "kind": "text",
            "content": "写入了 3 行",
            "tool_json": { "toolCallId": "c1", "name": "write_file", "arguments": "{}", "ok": true }
        }]
    });
    let items = parse_messages(&v);
    let p = items[0]
        .payload
        .as_ref()
        .expect("应从 tool_json 拿到 payload");
    assert_eq!(p["tool"]["name"].as_str(), Some("write_file"));
    assert_eq!(p["status"].as_str(), Some("done"));
}

/// 实时 tool/update：start 阶段状态是 running 且没有 result，结束阶段才有结果。
#[test]
fn tool_event_payload_tracks_phase() {
    let start = json!({
        "sessionId": "s1", "phase": "start", "callId": "c1",
        "name": "write_file", "arguments": "{\"path\":\"a.rs\"}",
        "ok": null, "output": null
    });
    let p = tool_event_payload(&start).expect("start 也应投影出 payload");
    assert_eq!(p["status"].as_str(), Some("running"));
    assert!(p.get("result").is_none());

    let end = json!({
        "sessionId": "s1", "phase": "end", "callId": "c1",
        "name": "write_file", "arguments": "{\"path\":\"a.rs\"}",
        "ok": false, "output": "退出码 1"
    });
    let p = tool_event_payload(&end).expect("end 应投影出 payload");
    assert_eq!(p["status"].as_str(), Some("failed"));
    assert_eq!(p["result"].as_str(), Some("退出码 1"));
}

#[test]
fn mcp_tool_source_splits_at_first_double_underscore() {
    assert_eq!(mcp_tool_source("fs__read_file"), Some(("fs", "read_file")));
    assert_eq!(mcp_tool_source("fs__a__b"), Some(("fs", "a__b")));
    assert_eq!(mcp_tool_source("read_file"), None);
    assert_eq!(mcp_tool_source("__x"), None);
    assert_eq!(mcp_tool_source("x__"), None);
    assert_eq!(mcp_tool_source(""), None);
}
