//! 命令面板条目与过滤口径的单测（#99 / #96 / #100 / #103 口径锁）。

use super::{default_items, filter_items, PaletteAction, PaletteItem};
use crate::shell::View;

/// #99：「打开 Skills」条目必须真的带着 `skill` 筛选值，否则它只是个普通跳转。
#[test]
fn skills_direct_entry_carries_skill_filter() {
    assert!(default_items()
        .iter()
        .any(|it| it.action == PaletteAction::OpenCap("skill")));
}

/// #100：会话跳转条目能被关键字搜到，动作里带的是会话 id。
#[test]
fn session_jump_item_is_searchable_and_carries_id() {
    let item = PaletteItem::session(
        "跳转：重构登录",
        "重构登录 /work/apiarist id-a",
        "apiarist",
        "id-a".to_string(),
    );
    assert_eq!(item.title, "跳转：重构登录");
    assert_eq!(item.source, "apiarist");
    assert_eq!(item.action, PaletteAction::OpenSession("id-a".to_string()));
    assert_eq!(filter_items("登录", &[item]).len(), 1);
}

/// 目录末段缺失时来源退回「会话」，关键字里的 id 仍可搜到。
#[test]
fn session_jump_item_falls_back_when_dir_missing() {
    let item = PaletteItem::session("跳转：未命名", "未命名 id-b", "", "id-b".to_string());
    assert_eq!(item.source, "会话");
    assert_eq!(filter_items("id-b", &[item]).len(), 1);
}

/// #99：「打开 Spec 实施上下文」应直达知识页 Spec 页签，而不是绑定弹窗。
#[test]
fn spec_context_entry_opens_knowledge_spec_tab() {
    let items = default_items();
    let item = items
        .iter()
        .find(|it| it.title == "打开 Spec 实施上下文")
        .expect("命令面板应包含「打开 Spec 实施上下文」条目");
    assert_eq!(
        item.action,
        PaletteAction::OpenSpecContext,
        "「打开 Spec 实施上下文」应直达知识页 Spec 页签"
    );
    assert_eq!(item.source, "内置", "内置条目的来源应为「内置」");
}

/// #96：设置入口已改名为「治理设置」，且全表只保留一条指向设置页的命令。
#[test]
fn governance_settings_entry_replaces_plain_settings_label() {
    let items = default_items();
    assert!(
        !items.iter().any(|it| it.title == "设置"),
        "旧标题「设置」不应再出现在命令面板中"
    );
    let item = items
        .iter()
        .find(|it| it.title == "治理设置")
        .expect("命令面板应包含「治理设置」条目");
    assert_eq!(
        item.action,
        PaletteAction::Open(View::Settings),
        "「治理设置」应打开设置一级页"
    );
    assert_eq!(
        items
            .iter()
            .filter(|it| it.action == PaletteAction::Open(View::Settings))
            .count(),
        1,
        "指向设置页的条目应恰好只有「治理设置」一条"
    );
}

/// #99 / #96：Spec 直达与治理设置都能按关键字搜到，且不会误命中另一条 Spec 命令。
#[test]
fn spec_and_governance_entries_are_searchable() {
    let items = default_items();

    let spec_hits = filter_items("spec", &items);
    assert_eq!(spec_hits.len(), 2, "搜「spec」应命中两条 Spec 命令");
    let mut spec_titles: Vec<&str> = spec_hits.iter().map(|it| it.title.as_str()).collect();
    spec_titles.sort();
    assert_eq!(
        spec_titles,
        vec!["打开 Spec 实施上下文", "绑定 Spec 实施上下文"],
        "搜「spec」命中的标题集合应恰好是两条 Spec 命令"
    );

    let open_spec_hits = filter_items("打开 spec", &items);
    assert_eq!(open_spec_hits.len(), 1, "搜「打开 spec」应只命中直达条目");
    assert_eq!(
        open_spec_hits[0].title, "打开 Spec 实施上下文",
        "搜「打开 spec」应命中「打开 Spec 实施上下文」"
    );
    assert_eq!(
        open_spec_hits[0].action,
        PaletteAction::OpenSpecContext,
        "搜「打开 spec」命中的条目动作应为 OpenSpecContext"
    );

    let governance_hits = filter_items("治理", &items);
    assert_eq!(governance_hits.len(), 1, "搜「治理」应只命中「治理设置」");
    assert_eq!(
        governance_hits[0].title, "治理设置",
        "搜「治理」应命中「治理设置」"
    );
    assert_eq!(
        governance_hits[0].action,
        PaletteAction::Open(View::Settings),
        "搜「治理」命中的条目应打开设置页"
    );

    let settings_hits = filter_items("settings", &items);
    assert_eq!(settings_hits.len(), 1, "搜「settings」应只命中「治理设置」");
    assert_eq!(
        settings_hits[0].title, "治理设置",
        "搜「settings」应命中「治理设置」"
    );
    assert_eq!(
        settings_hits[0].action,
        PaletteAction::Open(View::Settings),
        "搜「settings」命中的条目应打开设置页"
    );
}
