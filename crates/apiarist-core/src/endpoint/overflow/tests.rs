use super::*;
use crate::provider::ToolCall;
use std::path::PathBuf;

fn msg(role: &str, content: &str, calls: Vec<ToolCall>) -> provider::ChatMessage {
    provider::ChatMessage {
        role: role.into(),
        content: content.into(),
        tool_calls: (!calls.is_empty()).then_some(calls),
        ..Default::default()
    }
}

fn call(id: &str) -> ToolCall {
    ToolCall {
        id: id.into(),
        call_type: "function".into(),
        function: crate::provider::FunctionCall {
            name: "read_file".into(),
            arguments: "{}".into(),
        },
    }
}

/// 一轮工具调用的完整形状：assistant(带 tool_calls) + tool(结果)。
fn tool_turn(id: &str, out: &str) -> Vec<provider::ChatMessage> {
    vec![
        msg("assistant", "", vec![call(id)]),
        msg("tool", out, vec![]),
    ]
}

fn temp_root(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("apiarist-overflow-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 读出 root 下全部归档内容（排序）——断言「裁后可回取」用。
fn archive_contents(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    v.sort();
    v
}

#[test]
fn trims_history_but_keeps_the_latest_tool_results() {
    let root = temp_root("trim");
    let mut msgs = vec![msg("system", "你是助手", vec![])];
    msgs.extend(tool_turn("c1", "第一轮的文件内容"));
    msgs.extend(tool_turn("c2", "第二轮的文件内容"));
    // 最后一组：模型刚拿到的结果，裁了它会让它再调一次
    msgs.extend(tool_turn("c3", "第三轮的文件内容"));

    assert_eq!(
        trim_history_tool_outputs(&mut msgs, &root),
        2,
        "只裁前两轮的 2 条"
    );
    for idx in [2, 4] {
        assert!(
            msgs[idx].content.starts_with(TRIMMED_PREFIX),
            "占位携带省略哨兵：{}",
            msgs[idx].content
        );
        assert!(
            msgs[idx].content.contains("已归档至"),
            "占位携带归档路径（裁后可回取）：{}",
            msgs[idx].content
        );
    }
    assert_eq!(
        archive_contents(&root),
        vec![
            "第一轮的文件内容".to_string(),
            "第二轮的文件内容".to_string()
        ],
        "归档内容与原输出一致（排序后）"
    );
    assert_eq!(msgs[6].content, "第三轮的文件内容");
    assert_eq!(msgs[0].content, "你是助手", "system 不在裁剪范围");
}

/// 裁的是正文，不是结构：tool_call_id / name / tool_calls 必须原样留着，
/// 否则服务端会判协议违规（悬空 tool_call），比超窗更难查。
#[test]
fn trim_keeps_tool_protocol_structure() {
    let root = temp_root("struct");
    let mut msgs = tool_turn("c1", "很长的文件内容");
    msgs[1].tool_call_id = Some("c1".into());
    msgs[1].name = Some("read_file".into());
    trim_history_tool_outputs(&mut msgs, &root);
    assert_eq!(msgs.len(), 2, "消息条数不能变");
    assert_eq!(msgs[1].tool_call_id.as_deref(), Some("c1"));
    assert_eq!(msgs[1].name.as_deref(), Some("read_file"));
    assert_eq!(msgs[0].tool_calls.as_ref().unwrap()[0].id, "c1");
}

#[test]
fn trim_is_idempotent_and_empty_when_nothing_to_trim() {
    let root = temp_root("idem");
    let mut msgs = tool_turn("c1", "结果");
    assert_eq!(
        trim_history_tool_outputs(&mut msgs, &root),
        0,
        "只有一组时全留着"
    );

    let mut msgs = vec![msg("user", "问", vec![])];
    msgs.extend(tool_turn("c1", "结果"));
    msgs.extend(tool_turn("c2", "结果"));
    assert_eq!(trim_history_tool_outputs(&mut msgs, &root), 1);
    let trimmed = msgs[2].content.clone();
    assert_eq!(
        trim_history_tool_outputs(&mut msgs, &root),
        0,
        "再裁一次没有新目标"
    );
    assert_eq!(msgs[2].content, trimmed, "已裁内容不被二次覆盖");
    assert_eq!(archive_contents(&root).len(), 1, "不重复归档");
}

/// 归档失败（根路径被文件占位）退回原纯占位——降级透明，裁剪计数不受影响。
#[test]
fn trim_falls_back_to_plain_placeholder_when_archive_fails() {
    let root = temp_root("fail");
    let blocker = root.join("blocker");
    std::fs::write(&blocker, "x").unwrap();

    let mut msgs = tool_turn("c1", "很长的文件内容");
    msgs.extend(tool_turn("c2", "第二轮"));
    assert_eq!(
        trim_history_tool_outputs(&mut msgs, &blocker),
        1,
        "归档失败不影响裁剪计数"
    );
    assert_eq!(msgs[1].content, TRIMMED, "归档失败退回原占位文案");
}

/// 降级链入口判定：超窗与模板拒绝放行，限流/鉴权不能进（会白压历史）。
#[test]
fn degradable_accepts_overflow_and_template_refusal_only() {
    assert!(degradable(&provider::classify_status(413, "too large")));
    assert!(degradable(&provider::classify_status(
        400,
        "chat template refused"
    )));
    assert!(!degradable(&provider::classify_status(429, "rate limit")));
}
