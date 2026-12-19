//! 编排事件日志的分类过滤：筛选档定义、命中判定、按档拉取与 chips 渲染。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::{json, Value};

use crate::ui::*;
use apiarist_core::logging::LogErr;

/// 按档拉取的条数窗口：对齐 `orchestration/status` 的事件窗口（最近 50 条），
/// 展示层仍取最近 40 行——条数上限语义保持（台账 C7b）。
const ORCH_EVENT_FETCH_LIMIT: i64 = 50;

/// 事件分类过滤档：`(category, 界面短名, selector)`。
///
/// `category` 为空串表示「全部」；其余取值必须落在内核 `EVENT_CATEGORIES` 白名单内
/// （由本文件末尾的用例守门）。selector 用稳定键，不用中文文案。
const EVENT_FILTERS: [(&str, &str, &str); 6] = [
    ("", "全部", "orch-event-filter-all"),
    ("terminal", "终态", "orch-event-filter-terminal"),
    ("control", "控制", "orch-event-filter-control"),
    ("suspect", "可疑", "orch-event-filter-suspect"),
    ("fence", "围栏", "orch-event-filter-fence"),
    ("scheduler", "调度", "orch-event-filter-scheduler"),
];

/// 一条事件是否属于当前筛选档。
pub(crate) fn orch_event_matches(e: &Value, category: &str) -> bool {
    category.is_empty() || e["category"].as_str().unwrap_or("") == category
}

impl ApiaristView {
    /// 按当前筛选档拉取事件日志（台账 C7b）：category 非空时由内核服务端过滤
    /// （`orchestration/event/list`），结果落 `orch_event_log` 供渲染读取。
    /// 「全部」档不拉取——渲染直读 `orch_events` 快照。
    pub(crate) fn reload_orch_events(&mut self, cx: &mut Context<Self>) {
        let category = self.orch_event_category.clone();
        if category.is_empty() {
            return;
        }
        let client = self.client.clone();
        let project = self.active_project.clone();
        let project_ticket = self.reader.project_request;
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "orchestration/event/list",
                    json!({
                        "projectId": project,
                        "limit": ORCH_EVENT_FETCH_LIMIT,
                        "category": category,
                    }),
                )
                .await;
            this.update(cx, |this, cx| {
                if project_ticket != this.reader.project_request || this.active_project != project {
                    return;
                }
                match r {
                    Ok(v) => {
                        this.orch_event_log = v["events"].as_array().cloned().unwrap_or_default();
                    }
                    Err(e) => this.status = format!("读取事件失败：{e}"),
                }
                cx.notify();
            })
            .ignore_with_log("项目数据返回时窗口已关闭");
        })
        .detach();
    }

    /// 事件日志头部的分类筛选 chips（选中态高亮）。点档：更新内存态并按档
    /// 服务端拉取事件日志（台账 C7b，替换原先「前端筛 50 条快照」的做法）。
    pub(crate) fn render_orch_event_filters(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let mut chips: Vec<AnyElement> = Vec::new();
        for (category, label, selector) in EVENT_FILTERS {
            let active = self.orch_event_category == category;
            let chip_view = view.clone();
            let picked = category.to_string();
            chips.push(
                div()
                    .id(selector)
                    .debug_selector(move || selector.to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .text_xs()
                    .text_color(rgb(if active { ACCENT } else { MUTED }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        let picked = picked.clone();
                        AppContext::update_entity(cx, &chip_view, |this, cx| {
                            this.orch_event_category = picked.clone();
                            this.reload_orch_events(cx);
                            cx.notify();
                        });
                    })
                    .child(SharedString::from(label))
                    .into_any(),
            );
        }
        chips
    }
}

#[cfg(test)]
mod tests {
    // 不用 `use super::*`：父模块的 `crate::ui::*` 会把 gpui 的 `test` 宏带进来，
    // 顶掉内置 `#[test]` 属性宏（递归展开到上限）。只按需引名字。
    use super::{orch_event_matches, EVENT_FILTERS};
    use serde_json::json;

    /// 过滤档的分类必须是内核认得的分类，否则点了永远筛出空列表。
    #[test]
    fn filter_categories_are_kernel_categories() {
        for (category, _, _) in EVENT_FILTERS.iter().skip(1) {
            assert!(
                apiarist_core::state::EVENT_CATEGORIES.contains(category),
                "过滤档 {category} 不在内核 EVENT_CATEGORIES 里"
            );
        }
    }

    /// 内核新增分类时这里会红：提醒把过滤档补齐，而不是让用户在「全部」里大海捞针。
    #[test]
    fn every_kernel_category_has_a_filter() {
        for category in apiarist_core::state::EVENT_CATEGORIES {
            assert!(
                EVENT_FILTERS.iter().any(|(c, _, _)| *c == *category),
                "内核分类 {category} 没有对应过滤档"
            );
        }
    }

    #[test]
    fn filter_labels_are_unique_and_non_empty() {
        let labels: Vec<&str> = EVENT_FILTERS.iter().map(|(_, l, _)| *l).collect();
        for (i, l) in labels.iter().enumerate() {
            assert!(!l.is_empty());
            assert!(!labels[i + 1..].contains(l), "过滤档短名重复：{l}");
        }
    }

    #[test]
    fn empty_filter_matches_everything() {
        let e = json!({"category": "terminal"});
        assert!(orch_event_matches(&e, ""));
        assert!(orch_event_matches(&e, "terminal"));
        assert!(!orch_event_matches(&e, "control"));
    }

    #[test]
    fn missing_category_only_passes_the_all_filter() {
        let e = json!({"seq": 1});
        assert!(orch_event_matches(&e, ""));
        assert!(!orch_event_matches(&e, "terminal"));
    }
}
