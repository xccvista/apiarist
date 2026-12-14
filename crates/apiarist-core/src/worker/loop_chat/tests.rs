//! `round_budget` 轮次预算自适应与 `empty_delivery_reason` 空交付分类的单测。
//!
//! 裁定公式：`min(500, 8 + len(files_allow) + len(selfcheck))`（cap 2026-12-10
//! 自 24 放宽到 40，2026-12-12 再放宽到 500），卡 JSON 取自 `TaskRow.description`；
//! 非卡 JSON 回退基线 8。
//! 期望值全部按裁定公式手算（独立真值来源，见 rust-test-authoring-spec §4.2
//! 禁自证预言），不复算被测函数。端到端接线验收在 `tests/worker_tool_loop/rounds.rs`。

use serde_json::json;

use super::{empty_delivery_reason, round_budget, CONTINUE_TEXT};

/// A8：续跑话术必须携带截断原因与续读指引——只说「继续。」模型不知道
/// 上一轮停在哪儿，容易复读已输出内容或从头再来（MC3 续跑教训）。
#[test]
fn continue_text_carries_stop_reason_and_resume_guidance() {
    assert!(
        CONTINUE_TEXT.contains("输出预算"),
        "应交代截断原因：{CONTINUE_TEXT}"
    );
    assert!(
        CONTINUE_TEXT.contains("从截断处继续"),
        "应给出续读方式：{CONTINUE_TEXT}"
    );
    assert!(
        CONTINUE_TEXT.contains("不要重复"),
        "应禁止复读已输出内容：{CONTINUE_TEXT}"
    );
}

/// T3 形卡（files_allow 2 + selfcheck 5）：8 + 2 + 5 = 15。
#[test]
fn card_with_files_and_selfcheck_scales_round_budget() {
    let card = json!({
        "id": "T3",
        "files_allow": ["crates/a.rs", "crates/b.rs"],
        "selfcheck": ["c1", "c2", "c3", "c4", "c5"],
    })
    .to_string();

    assert_eq!(round_budget(Some(&card)), 15, "裁定公式 8 + 2 + 5 = 15");
}

/// 无描述（None / 空串 / 纯空白）回退基线 8。
#[test]
fn missing_or_blank_description_uses_base_rounds() {
    assert_eq!(round_budget(None), 8, "None 应回退基线");
    assert_eq!(round_budget(Some("")), 8, "空串应回退基线");
    assert_eq!(round_budget(Some("   \n ")), 8, "纯空白应回退基线");
}

/// 人写的自由文本（非 JSON）回退基线 8。
#[test]
fn plain_text_description_falls_back_to_base_rounds() {
    assert_eq!(
        round_budget(Some("把三个函数拆成目录模块，纯搬移")),
        8,
        "非卡 JSON 应回退基线"
    );
}

/// 卡 JSON 但无规模条目（字段缺失或空数组）回退基线 8。
#[test]
fn card_without_scale_entries_uses_base_rounds() {
    let no_fields = json!({ "id": "X", "title": "无规模字段" }).to_string();
    assert_eq!(round_budget(Some(&no_fields)), 8, "字段缺失应回退基线");

    let empty_arrays = json!({ "files_allow": [], "selfcheck": [] }).to_string();
    assert_eq!(round_budget(Some(&empty_arrays)), 8, "空数组应等于基线");
}

/// 非数组的规模字段按 0 忽略：files_allow 是字符串不计，selfcheck 数组 3 条正常计
/// → 8 + 0 + 3 = 11。
#[test]
fn non_array_scale_field_is_ignored() {
    let card = json!({
        "files_allow": "crates/a.rs",
        "selfcheck": ["c1", "c2", "c3"],
    })
    .to_string();

    assert_eq!(
        round_budget(Some(&card)),
        11,
        "字符串 files_allow 不计入，selfcheck 3 条正常计"
    );
}

/// 顶层 JSON 不是对象（数组 / 数字）回退基线 8。
#[test]
fn non_object_json_falls_back_to_base_rounds() {
    assert_eq!(round_budget(Some("[1, 2, 3]")), 8, "顶层数组应回退基线");
    assert_eq!(round_budget(Some("42")), 8, "顶层数字应回退基线");
}

/// 恰在界上不裁：8 + 246 + 246 = 500。
#[test]
fn budget_exactly_at_cap_is_kept() {
    let files: Vec<String> = (0..246).map(|i| format!("f{i}.rs")).collect();
    let checks: Vec<String> = (0..246).map(|i| format!("c{i}")).collect();
    let card = json!({ "files_allow": files, "selfcheck": checks }).to_string();

    assert_eq!(
        round_budget(Some(&card)),
        500,
        "8 + 246 + 246 = 500，恰在界上不裁"
    );
}

/// 越界封顶 500：8 + 300 + 300 = 608 → 500。
#[test]
fn oversized_card_budget_is_capped() {
    let files: Vec<String> = (0..300).map(|i| format!("f{i}.rs")).collect();
    let checks: Vec<String> = (0..300).map(|i| format!("c{i}")).collect();
    let card = json!({ "files_allow": files, "selfcheck": checks }).to_string();

    assert_eq!(round_budget(Some(&card)), 500, "608 应封顶到 500");
}

/// 正文或文件有一非空即放行：有正文无文件、有文件无正文都不算空交付
/// （qwen4-35b 实测零正文但活全在文件里）。
#[test]
fn nonempty_body_or_files_is_not_empty_delivery() {
    assert_eq!(
        empty_delivery_reason("stop", false, true),
        None,
        "有正文应放行"
    );
    assert_eq!(
        empty_delivery_reason("tool_limit", true, false),
        None,
        "有交付文件应放行"
    );
}

/// 零交付 + tool_limit：指向预算耗尽，别笼统说「模型故障」（r6 教训）。
#[test]
fn empty_delivery_after_tool_limit_blames_budget() {
    assert_eq!(
        empty_delivery_reason("tool_limit", true, true),
        Some("轮次预算耗尽，模型仍在调用工具、未写出交付文件")
    );
}

/// 零交付 + empty：指向空响应且续跑后仍空。
#[test]
fn empty_delivery_after_empty_stop_reports_still_empty() {
    assert_eq!(
        empty_delivery_reason("empty", true, true),
        Some("模型返回空响应（无正文、无工具调用），续跑后仍为空")
    );
}

/// 其余停轮原因（正常收尾 / 取消等）零交付落通用文案。
#[test]
fn other_stop_reasons_get_generic_empty_delivery_cause() {
    for stop in ["stop", "cancelled", ""] {
        assert_eq!(
            empty_delivery_reason(stop, true, true),
            Some("模型未产出任何正文或交付文件"),
            "{stop} 应落通用文案"
        );
    }
}
