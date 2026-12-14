//! 工具批执行端到端用例（E1–E5）：保序、取消补位、禁用集、并行帧序。

use serde_json::{json, Value};

use crate::agent::policy::DeniedTool;
use crate::agent::tools::ToolBatch;
use crate::state::MessageRow;

use super::{call, fixture, run_batch};

/// 取按落库顺序的工具消息：(toolCallId, name, ok, content)。
fn tool_msgs(msgs: &[MessageRow]) -> Vec<(String, String, bool, String)> {
    msgs.iter()
        .filter(|m| m.role == "tool")
        .map(|m| {
            let tj = m.tool_json.as_ref().expect("工具消息应带 tool_json");
            (
                tj["toolCallId"]
                    .as_str()
                    .expect("tool_json 应带 toolCallId")
                    .to_string(),
                tj["name"]
                    .as_str()
                    .expect("tool_json 应带 name")
                    .to_string(),
                tj["ok"].as_bool().expect("tool_json 应带 ok"),
                m.content.clone(),
            )
        })
        .collect()
}

/// 取视图帧按发送顺序的 (phase, callId)。
fn frame_phases(frames: &[Value]) -> Vec<(String, String)> {
    frames
        .iter()
        .map(|f| {
            (
                f["params"]["phase"]
                    .as_str()
                    .expect("tool/update 帧应带 phase")
                    .to_string(),
                f["params"]["callId"]
                    .as_str()
                    .expect("tool/update 帧应带 callId")
                    .to_string(),
            )
        })
        .collect()
}

#[tokio::test]
async fn all_read_only_calls_commit_results_in_call_order() {
    let fx = fixture();
    std::fs::write(fx.workdir.join("a.txt"), "alpha").expect("夹具文件应可写");
    std::fs::write(fx.workdir.join("b.txt"), "beta").expect("夹具文件应可写");
    std::fs::write(fx.workdir.join("c.txt"), "gamma").expect("夹具文件应可写");
    let calls = [
        call("c1", "read_file", json!({ "path": "a.txt" })),
        call("c2", "read_file", json!({ "path": "b.txt" })),
        call("c3", "read_file", json!({ "path": "c.txt" })),
    ];

    let (batch, _frames, msgs) = run_batch(&fx, &calls, false, &[]).await;

    assert!(
        matches!(batch, ToolBatch::Done),
        "全只读批应返回 Done（而非 Cancelled）"
    );
    let got = tool_msgs(&msgs);
    assert_eq!(
        got.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(),
        vec!["c1", "c2", "c3"],
        "并行段结果应按调用顺序落库：{got:?}"
    );
    for (g, marker) in [(&got[0], "alpha"), (&got[1], "beta"), (&got[2], "gamma")] {
        assert!(
            g.3.contains(marker),
            "结果 {} 应含各自的文件内容 {marker}，实际：{}",
            g.0,
            g.3
        );
    }
}

#[tokio::test]
async fn mixed_batch_preserves_order_and_write_segment_lands_on_disk() {
    let fx = fixture();
    std::fs::write(fx.workdir.join("a.txt"), "alpha").expect("夹具文件应可写");
    let calls = [
        call("c1", "read_file", json!({ "path": "a.txt" })),
        call("c2", "list_dir", json!({ "path": "." })),
        call(
            "c3",
            "write_file",
            json!({ "path": "out.txt", "content": "written" }),
        ),
    ];

    let (batch, _frames, msgs) = run_batch(&fx, &calls, false, &[]).await;

    assert!(
        matches!(batch, ToolBatch::Done),
        "混合批应返回 Done（而非 Cancelled）"
    );
    let got = tool_msgs(&msgs);
    assert_eq!(
        got.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(),
        vec!["c1", "c2", "c3"],
        "只读并行段 + 写侧串行段整体应保持调用顺序：{got:?}"
    );
    assert!(fx.workdir.join("out.txt").is_file(), "写侧串行段应实际落盘");
    assert_eq!(
        std::fs::read_to_string(fx.workdir.join("out.txt")).expect("落盘文件应可读"),
        "written",
        "落盘内容应与写入参数一致"
    );
}

#[tokio::test]
async fn pre_cancelled_batch_pads_all_calls_without_executing_any() {
    let fx = fixture();
    let calls = [
        call("c1", "read_file", json!({ "path": "a.txt" })),
        call("c2", "list_dir", json!({ "path": "." })),
        call(
            "c3",
            "write_file",
            json!({ "path": "out.txt", "content": "written" }),
        ),
    ];

    let (batch, _frames, msgs) = run_batch(&fx, &calls, true, &[]).await;

    assert!(
        matches!(batch, ToolBatch::Cancelled),
        "预取消批应返回 Cancelled（而非 Done）"
    );
    let got = tool_msgs(&msgs);
    assert_eq!(got.len(), calls.len(), "全部调用都应有补位结果");
    for g in &got {
        assert!(!g.2, "补位结果 ok 应为 false：{g:?}");
        assert_eq!(
            g.3, "（本轮已取消，工具未执行）",
            "补位文案应为固定句式：{}",
            g.3
        );
    }
    assert!(
        !fx.workdir.join("out.txt").exists(),
        "取消后不应有任何工具实际执行"
    );
}

#[tokio::test]
async fn denied_tool_records_failure_result_in_order() {
    let fx = fixture();
    std::fs::write(fx.workdir.join("a.txt"), "alpha").expect("夹具文件应可写");
    let deny = [DeniedTool {
        name: "read_file",
        message: "read_file 在本场景被禁用",
    }];
    let calls = [
        call("c1", "read_file", json!({ "path": "a.txt" })),
        call("c2", "list_dir", json!({ "path": "." })),
    ];

    let (batch, _frames, msgs) = run_batch(&fx, &calls, false, &deny).await;

    assert!(
        matches!(batch, ToolBatch::Done),
        "禁用是失败结果而非取消，仍应返回 Done（而非 Cancelled）"
    );
    let got = tool_msgs(&msgs);
    assert_eq!(
        got.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(),
        vec!["c1", "c2"],
        "禁用命中不应打乱落库顺序：{got:?}"
    );
    assert!(!got[0].2, "被禁用调用应 ok=false");
    assert!(
        got[0].3.contains("禁用"),
        "被禁用调用应收到拒绝文案，实际：{}",
        got[0].3
    );
    assert!(got[1].2, "未被禁用的调用应仍成功");
}

#[tokio::test]
async fn parallel_segment_sends_all_start_frames_before_any_result() {
    let fx = fixture();
    for (name, body) in [("a.txt", "alpha"), ("b.txt", "beta"), ("c.txt", "gamma")] {
        std::fs::write(fx.workdir.join(name), body).expect("夹具文件应可写");
    }
    let calls = [
        call("c1", "read_file", json!({ "path": "a.txt" })),
        call("c2", "read_file", json!({ "path": "b.txt" })),
        call("c3", "read_file", json!({ "path": "c.txt" })),
    ];

    let (_batch, frames, _msgs) = run_batch(&fx, &calls, false, &[]).await;

    assert_eq!(
        frame_phases(&frames),
        vec![
            ("start".to_string(), "c1".to_string()),
            ("start".to_string(), "c2".to_string()),
            ("start".to_string(), "c3".to_string()),
            ("result".to_string(), "c1".to_string()),
            ("result".to_string(), "c2".to_string()),
            ("result".to_string(), "c3".to_string()),
        ],
        "并行段应先发全部 start 帧、再按顺序逐条发 result 帧"
    );
}

/// B2 后续项①：窗口内被移除的工具，模型仍硬调时落库结果应为专属 unavailable
/// 文案而非泛化「未知工具」——冻结快照里还列着它，注册表里已经没有它。
#[tokio::test]
async fn removed_tool_call_records_unavailable_notice() {
    let fx = fixture();
    fx.rt.window.defs_for(&fx.session_id, || {
        vec![json!({ "function": { "name": "mcp_x" } })]
    });
    fx.rt.window.changes_since_announce(&fx.session_id, &[]);
    let calls = [call("c1", "mcp_x", json!({}))];

    let (batch, frames, msgs) = run_batch(&fx, &calls, false, &[]).await;

    assert!(
        matches!(batch, ToolBatch::Done),
        "被移除工具是失败结果而非取消，应返回 Done"
    );
    let got = tool_msgs(&msgs);
    assert_eq!(got.len(), 1, "应恰有一条落库结果");
    assert!(!got[0].2, "被移除工具调用应 ok=false");
    assert!(
        got[0].3.contains("已不可用"),
        "被移除工具应得到专属 unavailable 文案，实际：{}",
        got[0].3
    );
    assert!(
        !got[0].3.contains("未知工具"),
        "专属文案应取代泛化未知工具报错，实际：{}",
        got[0].3
    );
    assert_eq!(
        frame_phases(&frames),
        vec![
            ("start".to_string(), "c1".to_string()),
            ("result".to_string(), "c1".to_string()),
        ],
        "start/result 帧契约不受文案替换影响"
    );
}

/// B2 后续项①：从未进过窗口的工具（幻觉名）仍走泛化「未知工具」报错——
/// 专属文案只给「窗口内被移除」的工具。
#[tokio::test]
async fn unknown_tool_never_in_window_keeps_generic_error() {
    let fx = fixture();
    fx.rt.window.defs_for(&fx.session_id, || {
        vec![json!({ "function": { "name": "mcp_x" } })]
    });
    fx.rt.window.changes_since_announce(&fx.session_id, &[]);
    let calls = [call("c1", "ghost_tool", json!({}))];

    let (_batch, _frames, msgs) = run_batch(&fx, &calls, false, &[]).await;

    let got = tool_msgs(&msgs);
    assert_eq!(got.len(), 1, "应恰有一条落库结果");
    assert!(
        got[0].3.contains("未知工具"),
        "幻觉工具名应保持泛化未知工具文案，实际：{}",
        got[0].3
    );
    assert!(
        !got[0].3.contains("已不可用"),
        "专属文案不得漏给从未进窗口的工具，实际：{}",
        got[0].3
    );
}
