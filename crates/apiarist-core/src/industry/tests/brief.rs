//! industry 测试：行业包摘要注入上下文。
//!
//! 钉住的是「行业 tab 选的包真的能到达模型」这条链路：会话 → 项目 → 包修订 → system 文案。

use super::super::*;
use super::common::*;
use crate::state::Store;

/// 绑定行业包并建一个归属该项目的会话，返回会话行。
fn bound_session(store: &Store) -> crate::state::SessionRow {
    let project = store.ensure_default_project().unwrap();
    register(store, &sample("software"), "tester", None).unwrap();
    bind(store, &project.id, "software", "tester").unwrap();
    store
        .create_session("会话", None, None, None, Some(&project.id), "main")
        .unwrap()
}

#[test]
fn brief_injects_identity_summary_and_flows() {
    let (_dir, store) = setup();
    let sess = bound_session(&store);

    let out = append_industry_brief("基础 system".into(), &store, &sess);
    assert!(out.starts_with("基础 system"), "原文案必须保留在最前");
    assert!(
        out.contains("[行业 · 软件交付 v1.0.0 · 修订 1]"),
        "缺身份行：{out}"
    );
    assert!(out.contains("从需求到验收"), "缺包摘要：{out}");
    // 列标签必须在：扁平拼接会让模型把「回滚方案」读成产物（真机实测到的错位）
    assert!(
        out.contains("阶段：设计（产出：文档；进入条件：需求确认）"),
        "{out}"
    );
    // 嵌套数组要展开到叶子，否则「计划」这一步在模型眼里不存在
    assert!(
        out.contains("业务流程：迭代（节奏：每日；步骤：计划；产出：交付包）"),
        "{out}"
    );
    assert!(out.contains("阶段门：测试通过（处置：阻断）"), "{out}");
}

/// 取修订必须以**会话固定的 industry_rev** 为准，不能偷偷回退到包当前修订：
/// 会话是绑着某个修订建的，历史对话要按当时的流程走。
#[test]
fn brief_follows_the_session_pinned_revision() {
    let (_dir, store) = setup();
    let mut sess = bound_session(&store);
    store.set_session_industry_rev(&sess.id, 9).unwrap();
    sess.industry_rev = Some(9);

    let out = append_industry_brief(String::new(), &store, &sess);
    assert!(
        out.contains("[行业 · 软件交付 v1.0.0 · 修订 9]"),
        "应按会话修订取包：{out}"
    );
    assert!(
        !out.contains("业务流程"),
        "修订 9 不存在时只能给身份行，不能回退到 rev 1 的流程：{out}"
    );
}

/// 没有行业包可注入时原样返回：不能塞空段、更不能因为读不出来就中断本轮。
#[test]
fn brief_is_skipped_without_a_pack() {
    let (_dir, store) = setup();
    let project = store.ensure_default_project().unwrap();

    // 项目未绑包
    let orphan = store
        .create_session("会话", None, None, None, Some(&project.id), "main")
        .unwrap();
    assert_eq!(
        append_industry_brief("基础 system".into(), &store, &orphan),
        "基础 system"
    );
    // 会话未归属项目
    let loose = store
        .create_session("会话", None, None, None, None, "main")
        .unwrap();
    assert_eq!(
        append_industry_brief("基础 system".into(), &store, &loose),
        "基础 system"
    );
}

/// 注入正文不设长度上限（2026-12-14 用户裁定）：声明几百条流程的包也要完整到达模型。
/// 旧行为的 1200 字符截断会把多阶段包的生命周期拦腰砍断，半截声明比不注入更糟。
#[test]
fn brief_injects_full_declaration_without_truncation() {
    let (_dir, store) = setup();
    let project = store.ensure_default_project().unwrap();
    let mut data = sample("huge");
    // flows 必须写全 4 列（validate 会拦下列数不足的包），这里靠条数把它撑到大体积
    data["flows"] = serde_json::json!((0..200)
        .map(|i| vec![
            format!("第{i}步流程描述"),
            "每日常态".to_string(),
            "步骤甲".to_string(),
            "字".repeat(40),
        ])
        .collect::<Vec<_>>());
    register(&store, &data, "tester", None).unwrap();
    bind(&store, &project.id, "huge", "tester").unwrap();
    let sess = store
        .create_session("会话", None, None, None, Some(&project.id), "main")
        .unwrap();

    let out = append_industry_brief(String::new(), &store, &sess);
    // 最后一条流程必须完整到达：旧行为（1200 字符截断）下它必然被砍掉
    assert!(
        out.contains("第199步流程描述"),
        "超长声明必须完整注入，实际正文 {} 字符",
        out.chars().count()
    );
    assert!(
        out.contains(&"字".repeat(40)),
        "每条流程的最后一列也必须完整到达"
    );
}

/// 未注入的声明组与模板资产：指引行必须告诉模型去哪里按需读、读不到找谁，
/// 且不得诱导模型凭空编造声明内容。
#[test]
fn brief_points_to_pack_snapshot_for_on_demand_reading() {
    let (_dir, store) = setup();
    let sess = bound_session(&store);

    let out = append_industry_brief(String::new(), &store, &sess);
    assert!(
        out.contains(".apiarist/industry/packs/software-r*.json"),
        "指引必须给出具体包快照的路径形态：{out}"
    );
    assert!(
        out.contains("读不到时向用户确认"),
        "必须有读不到时的兜底指引：{out}"
    );
    assert!(
        out.contains("不要凭空编造声明内容"),
        "指引必须带反编造护栏：{out}"
    );
}
