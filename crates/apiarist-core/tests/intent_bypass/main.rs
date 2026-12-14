//! 第一方「意图识别」的集成级探针（ADR 0018）：**假 provider + 真内核 WS**。
//!
//! 模块内单测证得了字符串层面「system 里没有词表」，证不了**发出去的 HTTP 请求体**——
//! 那才是模型实际看到的东西。基座在 [`harness`]：每个 `/chat/completions` 请求体都被
//! 记账，本文件钉住四条裁定：
//! 1. 会话首轮多发一次旁路判定，且该请求**不带 tools**（判定不需要工具）；
//! 2. 主轮 system 只有常驻机制段（含 `.apiarist/intent.json`），**不含任何词表取值**，
//!    也不含判定正文——结论只落盘，靠模型自主 `read_file`；
//! 3. 结论落 `<会话工作目录>/.apiarist/intent.json`，并投影一条 `kind='intent'`；
//! 4. 能力**开与关，主轮请求的 `tools` 必须逐字节相同**——旁路没有任何判定权。

mod harness;

use apiarist_core::state::AuditFilter;
use harness::{drive, fake_endpoint, FIRST_TEXT};
use serde_json::{json, Value};

/// 词表取值，与 `intent::parse::INTENT_VOCAB` 同步。测试**故意抄一份**而不是引用内部
/// 常量：要断言的是「发出去的请求体里不该出现它们」，引用内部常量反而会被重构绕过。
const VOCAB: [&str; 7] = [
    "coding-task",
    "explain",
    "file-op",
    "run-cmd",
    "scope",
    "chat",
    "NONE",
];

#[tokio::test]
async fn first_turn_runs_bypass_and_keeps_verdict_out_of_prompt() {
    let ep = fake_endpoint().await;
    let turn = drive(&ep, true, FIRST_TEXT).await;
    assert_eq!(turn.bodies.len(), 2, "首轮应多发一次旁路判定");
    let (bypass, main) = (&turn.bodies[0], &turn.bodies[1]);

    // 旁路：不带工具，system 是判定提示词，user 是本轮原文。
    assert!(
        bypass.get("tools").is_none(),
        "判定请求不得带 tools：{}",
        bypass["tools"]
    );
    assert_eq!(bypass["messages"][0]["role"], json!("system"));
    assert!(
        bypass["messages"][0]["content"]
            .as_str()
            .unwrap_or_default()
            .contains("意图判定器"),
        "判定请求的 system 应是判定提示词，实际：{}",
        bypass["messages"][0]["content"]
    );
    assert_eq!(bypass["messages"][1]["content"], json!(FIRST_TEXT));

    // 主轮：只有机制段，没有词表取值，也没有判定正文。
    let system = main["messages"][0]["content"].as_str().unwrap_or_default();
    assert!(
        system.contains(".apiarist/intent.json"),
        "主轮 system 应常驻机制段（告诉模型结论文件在哪）"
    );
    for word in VOCAB {
        assert!(
            !system.contains(word),
            "机制段不得出现词表取值 {word}——那等于把结论塞回提示词"
        );
    }
    let main_json = main.to_string();
    assert!(
        !main_json.contains("要改代码"),
        "判定正文不得进主轮上下文（结论只落盘，模型不读就什么都不发生）"
    );
    assert!(main_json.contains(FIRST_TEXT), "用户原文仍应正常进上下文");
    assert!(
        main["tools"].as_array().is_some_and(|a| !a.is_empty()),
        "主轮必须照常带工具定义"
    );

    // 结论落盘 + 会话流投影（`kind='intent'` 只进界面，不进模型上下文）。
    let raw = std::fs::read_to_string(turn.working_dir.join(".apiarist/intent.json"))
        .expect("结论应落在会话工作目录");
    let outcome: Value = serde_json::from_str(&raw).expect("结论应为合法 JSON");
    assert_eq!(outcome["intent"], json!("coding-task"));
    assert_eq!(outcome["confidence"], json!(0.81));
    assert!(
        turn.messages.iter().any(|(k, _)| k == "intent"),
        "会话里应有一条意图投影，kind 序列：{:?}",
        turn.messages
            .iter()
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>()
    );

    // 审计支路：判定值与真实耗时都要留痕，事后能回答「当时判成了什么、花了多久」。
    let audit = intent_audit(&turn);
    assert_eq!(audit.len(), 1, "应恰好一条 intent 审计事件");
    assert_eq!(audit[0].detail["intent"], json!("coding-task"));
    assert!(
        audit[0].detail["elapsedMs"].is_u64(),
        "审计应带旁路耗时：{}",
        audit[0].detail
    );
}

/// 该会话的 intent 审计行（`action` 按前缀匹配，命中 `intent.recognize`）。
fn intent_audit(turn: &harness::Turn) -> Vec<apiarist_core::state::AuditRow> {
    turn.store
        .list_audit_events(&AuditFilter {
            session_id: Some(&turn.session_id),
            action: Some("intent"),
            query: None,
            limit: 5,
            offset: 0,
        })
        .expect("读审计事件")
}

#[tokio::test]
async fn tools_are_byte_identical_whether_intent_is_on_or_off() {
    // 两次各起一个 provider：请求体记账按 provider 隔离，否则开的那次会串进关的那次。
    let on = drive(&fake_endpoint().await, true, FIRST_TEXT).await;
    let off = drive(&fake_endpoint().await, false, FIRST_TEXT).await;
    assert_eq!(on.bodies.len(), 2, "开启时应有旁路 + 主轮两次调用");
    assert_eq!(off.bodies.len(), 1, "关闭时不得再发判定调用");

    let (main_on, main_off) = (&on.bodies[1]["tools"], &off.bodies[0]["tools"]);
    assert!(
        main_on.as_array().is_some_and(|a| !a.is_empty()),
        "主轮应带工具定义，实际：{main_on}"
    );
    assert_eq!(
        serde_json::to_string(main_on).expect("序列化工具定义"),
        serde_json::to_string(main_off).expect("序列化工具定义"),
        "意图旁路不得改变主轮的工具子集（一期它没有任何判定权）"
    );

    let off_system = off.bodies[0]["messages"][0]["content"]
        .as_str()
        .unwrap_or_default();
    assert!(
        !off_system.contains(".apiarist/intent.json"),
        "关闭时不得宣传机制段——提示词里说谎比没有更糟"
    );
    assert!(
        !off.working_dir.join(".apiarist/intent.json").exists(),
        "关闭时不得落盘"
    );
    assert!(
        !off.messages.iter().any(|(k, _)| k == "intent"),
        "关闭时不得投影，kind 序列 {:?}",
        off.messages
            .iter()
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>()
    );
    assert!(
        intent_audit(&off).is_empty(),
        "关闭时不得留下 intent 审计事件"
    );
}
