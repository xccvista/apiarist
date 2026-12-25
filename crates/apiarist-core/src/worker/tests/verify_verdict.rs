//! worker 核对结论解析（三态 `VerifyVerdict`）单测。

use super::{scope, task};
use crate::worker::{build_verify_messages, parse_verdict, VerifyVerdict};

#[test]
fn verdict_parser_is_strict_but_tolerates_fences() {
    let (pass, _) =
        parse_verdict("{\"verdict\":\"pass\",\"reason\":\"证据充分\"}").expect("pass 应解析成功");
    assert_eq!(pass, VerifyVerdict::Pass, "pass 映射三态 Pass");
    let (fail, reason) =
        parse_verdict("```json\n{\"verdict\":\"fail\",\"reason\":\"缺少数据\"}\n```")
            .expect("围栏内 fail 可解析");
    assert_eq!(fail, VerifyVerdict::Fail, "fail 映射三态 Fail");
    assert_eq!(reason, "缺少数据");
    let (unknown, _) = parse_verdict("{\"reason\":\"关键正文未展示\",\"verdict\":\"无法确定\"}")
        .expect("unknown 中文别名应解析成功");
    assert_eq!(unknown, VerifyVerdict::Unknown, "无法确定映射 Unknown");
    let (en_unknown, _) =
        parse_verdict("{\"verdict\":\"unknown\",\"reason\":\"truncated\"}").expect("unknown 解析");
    assert_eq!(en_unknown, VerifyVerdict::Unknown, "unknown 映射 Unknown");
    assert!(parse_verdict("看起来通过了").is_err(), "非 JSON 报错");
    assert!(
        parse_verdict("{\"verdict\":\"maybe\"}").is_err(),
        "maybe 不属于三态合法值，应报错"
    );
    assert!(parse_verdict("{}").is_err(), "缺 verdict 报错");
}

#[test]
fn verdict_parser_maps_abstain_aliases_to_unknown_and_defaults_reason() {
    for raw in [
        "{\"verdict\":\"UNCERTAIN\"}",
        "{\"verdict\":\"abstain\"}",
        "{\"verdict\":\" 不确定 \"}",
    ] {
        let (v, reason) = parse_verdict(raw).expect("保留英文大写/中文别名应解析");
        assert_eq!(v, VerifyVerdict::Unknown, "别名应映射 Unknown: {raw}");
        assert_eq!(reason, "（未给出理由）", "缺省理由填占位文案而非空串");
    }
}

#[test]
fn verdict_parser_caps_reason_at_300_chars() {
    let long = "长".repeat(350);
    let raw = format!("{{\"verdict\":\"pass\",\"reason\":\"{long}\"}}");
    let (v, reason) = parse_verdict(&raw).expect("长理由仍解析成功");
    assert_eq!(v, VerifyVerdict::Pass);
    assert_eq!(reason.chars().count(), 300, "理由截断到 300 字符防撑爆事件");
}

#[test]
fn verify_prompt_reason_before_verdict_and_claim_last_deanchored() {
    // Arrange
    let mut t = task();
    t.claim = Some(serde_json::json!({"status": "succeeded", "text": "已全部完成"}));
    t.evidence = Some(serde_json::json!([{"kind": "task_result", "summary": "运行摘要"}]));

    // Act
    let msgs = build_verify_messages(&t, &scope());
    let sys = &msgs[0].content;
    let user = &msgs[1].content;

    // Assert：system 保留兼容锚点 + 三态 JSON 且 reason 在 verdict 前。
    for anchor in [
        "内核从最终正文提取",
        "缺失时取正文前 200 字符",
        "不要仅因缺少 CLAIM: 字样判 fail",
        "delivered_files",
        "作者单方自述",
    ] {
        assert!(sys.contains(anchor), "system 缺少兼容锚点 {anchor}");
    }
    let tpl = sys.find("只输出严格 JSON：").expect("含 JSON 模板段");
    let json_part = &sys[tpl..];
    let r_pos = json_part.find("\"reason\"").expect("模板含 reason");
    let v_pos = json_part.find("\"verdict\"").expect("模板含 verdict");
    assert!(r_pos < v_pos, "reason 字段必须先于 verdict 生成以降低锚定");
    assert!(json_part.contains("unknown"), "模板包含 unknown 三态值");

    // user 顺序：任务定义 → 证据 → 产物与落盘清单 → 完成声明（作者单方自述，置末）
    let p1 = user.find("任务定义：").expect("任务定义段");
    let p2 = user.find("证据：").expect("证据段");
    let p3 = user.find("产物与落盘清单：").expect("产物清单段");
    let p4 = user
        .find("完成声明（作者单方自述，仅供参考，不得单独作为通过依据）：")
        .expect("完成声明去锚标注段");
    assert!(
        p1 < p2 && p2 < p3 && p3 < p4,
        "user 段顺序应为 任务<证据<产物<声明，实际 {p1},{p2},{p3},{p4}"
    );
}
