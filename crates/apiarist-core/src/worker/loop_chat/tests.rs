//! `round_budget` 轮次预算自适应与 `empty_delivery_reason` 空交付分类的单测。
//!
//! 裁定公式：`min(500, 8 + len(files_allow) + len(selfcheck))`（cap 2026-12-10
//! 自 24 放宽到 40，2026-12-12 再放宽到 500），卡 JSON 取自 `TaskRow.description`；
//! 非 JSON 纯文本按字符数给额度：`min(24, 8 + 字符数 / 200)`（base + 封顶 16 加成）。
//! 期望值全部按裁定公式手算（独立真值来源，见 rust-test-authoring-spec §4.2
//! 禁自证预言），不复算被测函数。端到端接线验收在 `tests/worker_tool_loop/rounds.rs`。

use serde_json::json;

use super::limits::{empty_delivery_reason, mark_tool_limit_partial, round_budget, CONTINUE_TEXT};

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

/// 不足 200 字符的纯文本（非 JSON）仍回退基线 8。
#[test]
fn short_plain_text_description_stays_at_base_rounds() {
    assert_eq!(
        round_budget(Some("把三个函数拆成目录模块，纯搬移")),
        8,
        "不足 200 字符的纯文本应保持基线"
    );
    let just_below = "a".repeat(199);
    assert_eq!(round_budget(Some(&just_below)), 8, "199 字符不触发加成");
}

/// 纯文本每 200 字符 +1 轮；计数按 Unicode 字符而非字节。
#[test]
fn plain_text_description_scales_per_200_chars() {
    // 恰在界上 +1：200 字符 → 8 + 1 = 9。
    let at_boundary = "a".repeat(200);
    assert_eq!(round_budget(Some(&at_boundary)), 9, "200 字符应 +1 轮");

    // 650 字符：650 / 200 = 3 → 8 + 3 = 11。
    let mid = "a".repeat(650);
    assert_eq!(round_budget(Some(&mid)), 11, "650 字符应 +3 轮");

    // 中文 400 字符（1200 字节）：按 chars 计 400 / 200 = 2 → 8 + 2 = 10。
    let chinese = "字".repeat(400);
    assert_eq!(
        round_budget(Some(&chinese)),
        10,
        "应按字符数计数而非 UTF-8 字节数"
    );
}

/// 纯文本轮次加成封顶 16：3199 字符 → 8 + 15 = 23，3200 字符及以上 → 24。
#[test]
fn plain_text_description_budget_is_capped_at_24() {
    let below_cap = "a".repeat(3_199);
    assert_eq!(round_budget(Some(&below_cap)), 23, "3199 字符应 +15 轮");
    let at_cap = "a".repeat(3_200);
    assert_eq!(round_budget(Some(&at_cap)), 24, "3200 字符应到封顶 24");
    let oversized = "a".repeat(10_000);
    assert_eq!(round_budget(Some(&oversized)), 24, "超长文本仍封顶 24");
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

/// 零交付 + tool_limit：已放宽为「部分交付进核对」（2026-12-26 用户裁定），
/// 不再在适配层判空交付，交由 mark_tool_limit_partial 标注后进核对。
#[test]
fn empty_delivery_after_tool_limit_is_released_to_verification() {
    assert_eq!(
        empty_delivery_reason("tool_limit", true, true),
        None,
        "tool_limit 不再判空交付，应由部分交付标注与核对裁定"
    );
}

/// tool_limit 部分交付标注（无文件）：说明达到轮次上限且未产出交付文件，原正文保留在标注之后。
#[test]
fn tool_limit_partial_marker_without_files_precedes_body() {
    let marked = mark_tool_limit_partial("已完成第一步", true);
    assert!(
        marked.contains("工具轮次上限"),
        "应说明达到工具轮次上限：{marked}"
    );
    assert!(
        marked.contains("未产出交付文件"),
        "无文件时应点明未产出交付文件：{marked}"
    );
    assert!(
        marked.ends_with("已完成第一步"),
        "原正文应保留在标注之后：{marked}"
    );
}

/// tool_limit 部分交付标注（有文件）：正文为空也返回非空标注文本，避免空 claim 进核对。
#[test]
fn tool_limit_partial_marker_with_files_is_nonempty_for_empty_body() {
    let marked = mark_tool_limit_partial("   ", false);
    assert!(!marked.trim().is_empty(), "正文为空时标注文本也必须非空");
    assert!(marked.contains("部分交付"), "应标注为部分交付：{marked}");
    assert!(
        marked.contains("含已落盘文件"),
        "有文件时应说明含已落盘文件：{marked}"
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

/// delivered_files 摘录上限 10000 字符：改动在文件尾部的常见单文件交付需完整可见。
#[test]
fn delivered_files_keeps_long_single_file_tail() {
    let dir = crate::testkit::temp_dir("worker-head");
    let body = format!("{}末尾改动标记", "x".repeat(9_000));
    std::fs::write(dir.join("long.rs"), &body).unwrap();
    let files = super::tool_run::delivered_files(&dir);
    assert_eq!(files.len(), 1, "应扫描到一个交付文件");
    let head = files[0]["head"].as_str().unwrap_or("");
    assert!(head.ends_with("末尾改动标记"), "尾部改动不得被摘录截掉");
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
