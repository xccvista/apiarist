//! 结论的对外摊开：落盘内容、投影行的 kind，以及最关键的一条契约——
//! **投影行不进模型上下文**（`context::build_messages` 排除 `kind='intent'`）。

use serde_json::Value;

use super::super::mechanism::{append_mechanism, outcome_path, record_projection, write_outcome};
use super::super::parse::{parse_intent, INTENT_VOCAB};
use super::common::{setup, temp_dir};
use crate::context::build_messages;
use crate::tool_profile::ToolCallProfile;

fn outcome(raw: &str) -> super::super::parse::IntentOutcome {
    parse_intent(raw).expect("用例内的输出必须能解析")
}

#[test]
fn write_outcome_lands_a_readable_payload_and_overwrites_the_old_one() {
    let work = temp_dir("outcome");
    let first = outcome(r#"{"intent":"coding-task","confidence":0.91,"reason":"要改登录接口"}"#);
    write_outcome(&work, &first);
    let path = outcome_path(&work);
    assert!(
        path.exists(),
        "结论必须落在会话工作目录内，read_file 才能按相对路径读到"
    );

    let raw = std::fs::read_to_string(&path).unwrap();
    let v: Value = serde_json::from_str(&raw).expect("落盘的必须是可解析 JSON");
    assert_eq!(v["intent"], "coding-task");
    assert_eq!(v["confidence"], 0.91);
    assert_eq!(v["reason"], "要改登录接口");
    assert_eq!(
        v["vocab"].as_array().map(|a| a.len()),
        Some(INTENT_VOCAB.len())
    );
    assert!(v["note"].as_str().unwrap().contains("不作为授权"));

    // 覆盖写：压缩后重新判定不能留下上一份结论。
    let second = outcome(r#"{"intent":"explain","confidence":0.4,"reason":""}"#);
    write_outcome(&work, &second);
    let v2: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v2["intent"], "explain");
    assert_eq!(v2["confidence"], 0.4);
    assert_eq!(v2["reason"], "（未给出理由）");
    std::fs::remove_dir_all(&work).ok();
}

#[test]
fn projection_row_stays_out_of_the_model_context() {
    let (store, _dir) = setup();
    let work = temp_dir("work");
    let sess = store
        .create_session("s", None, None, None, None, "main")
        .unwrap();
    store
        .add_message(&sess.id, "user", "解释一下这个模块的分层", None)
        .unwrap();

    let note =
        outcome(r#"{"intent":"explain","confidence":0.9,"reason":"只要解释"}"#).as_context_note();
    record_projection(&store, &sess.id, &note);
    // 既有系统注记（如「模型调用失败」）行为不变：仍然回灌上下文。
    store
        .add_message_typed(crate::state::MessageInput {
            session_id: &sess.id,
            role: "assistant",
            content: "上一次模型调用失败",
            usage: None,
            reasoning: None,
            tool_json: None,
            kind: "system",
            dedup_key: None,
        })
        .unwrap();

    let rows = store.list_messages(&sess.id, None).unwrap();
    assert!(
        rows.iter().any(|m| m.kind == "intent"),
        "投影行必须落库，界面上才看得见"
    );

    let msgs = build_messages(
        &store,
        &sess.id,
        40,
        "你是 apiarist",
        &work,
        crate::tool_profile::EndpointCaps {
            profile: ToolCallProfile::Generic,
            vision: false,
        },
    )
    .unwrap();
    let fed: Vec<&str> = msgs.iter().map(|m| m.content.as_str()).collect();
    assert!(
        !fed.contains(&note.as_str()),
        "意图投影不该进模型上下文：{:?}",
        fed
    );
    assert!(
        fed.contains(&"上一次模型调用失败"),
        "既有 kind='system' 注记的行为不得被顺带改掉"
    );
    std::fs::remove_dir_all(&work).ok();
}

#[test]
fn mechanism_text_is_a_plain_suffix_and_never_leaks_the_vocab() {
    let got = append_mechanism("BASE".to_string());
    assert!(
        got.starts_with("BASE\n\n"),
        "机制段只做后缀，不得改写既有 system"
    );
    assert_eq!(
        append_mechanism("BASE".to_string()),
        got,
        "机制段必须是固定文案（每轮字节相同才谈得上缓存友好）"
    );
    for word in INTENT_VOCAB {
        assert!(
            !got.contains(word),
            "机制段里出现了词表取值 {word}——机制段与结论必须彻底分离"
        );
    }
}
