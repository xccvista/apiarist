//! 授权确认面板（ADR 0014 D6 / R12）。
//!
//! 归属**主窗口**：待裁定的权限列表挂在主窗口的视图实体上，面板由主窗口在
//! **窗口级位置**渲染（不进任何 tab 内容区 / 滚动容器），所以滚动消息、
//! 切换会话都不会把它带走。多窗口接入时由主窗口独占渲染，其余窗口只提示
//! 「请到主窗口处理」；本模块只负责单窗口（即主窗口）的列表与渲染。

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::{
    div, rgb, AnyElement, AppContext, Element, Entity, FontWeight, InteractiveElement,
    ParentElement, SharedString, Styled,
};
use serde_json::Value;

use crate::permission_state::card_text;
use crate::ui::test_selectors as sel;
use crate::{ApiaristView, MUTED, TEXT};

/// 内核推来、等待用户裁定的一次权限请求。
#[derive(Clone, Debug)]
pub struct PermissionItem {
    pub(crate) request_id: String,
    /// 内核推来的请求所属会话；每会话阶段判定据此归类，不能只看当前选中项。
    pub(crate) session_id: String,
    pub(crate) kind: String,
    pub(crate) summary: String,
    pub(crate) detail: String,
    pub(crate) scope: String,
}

impl PermissionItem {
    /// 从 `permission/request` 的 params 解析；缺字段按空串处理（内核是唯一权威）。
    pub fn from_params(params: &Value) -> Self {
        let field = |key: &str| {
            params
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        Self {
            request_id: field("requestId"),
            session_id: field("sessionId"),
            kind: field("kind"),
            summary: field("summary"),
            detail: field("detail"),
            scope: field("scope"),
        }
    }
}

/// 登记一条权限请求：同一 requestId 重复推送只更新内容，不重复出卡片。
pub fn upsert_permission(list: &mut Vec<PermissionItem>, item: PermissionItem) {
    if let Some(slot) = list.iter_mut().find(|p| p.request_id == item.request_id) {
        *slot = item;
    } else {
        list.push(item);
    }
}

/// 撤销一条权限请求（内核 `permission/resolved` 或本地已回复）：只移除对应 requestId。
pub fn drop_permission(list: &mut Vec<PermissionItem>, request_id: &str) {
    list.retain(|p| p.request_id != request_id);
}

/// 渲染窗口级授权面板：每条请求一张卡片，三档裁定。没有请求时是零高度空层。
pub fn render(view: &Entity<ApiaristView>, items: &[PermissionItem]) -> AnyElement {
    let mut rows: Vec<AnyElement> = Vec::with_capacity(items.len());
    for p in items {
        let rid = p.request_id.clone();
        let once_view = view.clone();
        let session_view = view.clone();
        let deny_view = view.clone();
        let r_once = rid.clone();
        let r_session = rid.clone();
        let r_deny = rid.clone();
        // 文案投影抽到 permission_state：卡片当前不带会话标识（r3 §16.6 F2 / R2）。
        let text = card_text(p);
        rows.push(
            div()
                .debug_selector(|| format!("{}{}", sel::APPROVAL_CARD_PREFIX, rid))
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .border_t_1()
                .border_color(rgb(0xf0c36d))
                .bg(rgb(0xfffaf0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(TEXT))
                        .child(SharedString::from(text.title)),
                )
                .child(
                    div()
                        .text_xs()
                        .whitespace_normal()
                        .text_color(rgb(TEXT))
                        .child(SharedString::from(text.detail)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(text.scope)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .justify_end()
                        .child(
                            Button::new(format!("perm-once-{rid}"))
                                .debug_selector(|| format!("{}{}", sel::APPROVAL_ONCE_PREFIX, rid))
                                .label("允许一次")
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &once_view, |this, cx| {
                                        this.reply_permission(r_once.clone(), "allow_once", cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new(format!("perm-session-{rid}"))
                                .debug_selector(|| {
                                    format!("{}{}", sel::APPROVAL_SESSION_PREFIX, rid)
                                })
                                .label("本会话允许")
                                .primary()
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &session_view, |this, cx| {
                                        this.reply_permission(
                                            r_session.clone(),
                                            "allow_session",
                                            cx,
                                        );
                                    });
                                }),
                        )
                        .child(
                            Button::new(format!("perm-deny-{rid}"))
                                .debug_selector(|| format!("{}{}", sel::APPROVAL_DENY_PREFIX, rid))
                                .label("拒绝")
                                .danger()
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &deny_view, |this, cx| {
                                        this.reply_permission(r_deny.clone(), "deny", cx);
                                    });
                                }),
                        ),
                )
                .into_any(),
        );
    }
    div().flex().flex_col().children(rows).into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn perm(id: &str, summary: &str) -> PermissionItem {
        PermissionItem {
            request_id: id.into(),
            session_id: "s1".into(),
            kind: "exec".into(),
            summary: summary.into(),
            detail: "detail".into(),
            scope: "once".into(),
        }
    }

    /// 同一 requestId 重复推送（重连 / 重放）只保留一张卡片，内容取最新。
    #[test]
    fn permission_request_upsert_deduplicates() {
        let mut list = Vec::new();
        upsert_permission(&mut list, perm("r1", "旧"));
        upsert_permission(&mut list, perm("r2", "别的"));
        upsert_permission(&mut list, perm("r1", "新"));
        // 去重是「就地更新」：位置不变，内容取最新，不追加到末尾
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].request_id, "r1");
        assert_eq!(list[0].summary, "新");
        assert_eq!(list[1].request_id, "r2");
    }

    /// permission/resolved 只清除对应请求，其余授权请求保持不动。
    #[test]
    fn permission_resolved_removes_only_matching_request() {
        let mut list = vec![perm("r1", "a"), perm("r2", "b")];
        drop_permission(&mut list, "r1");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].request_id, "r2");
        // 未知 id 是幂等的
        drop_permission(&mut list, "nope");
        assert_eq!(list.len(), 1);
    }

    /// 缺字段 / 非字符串一律落空串，不 panic、不臆造。
    #[test]
    fn from_params_tolerates_missing_and_wrong_types() {
        let p = PermissionItem::from_params(&json!({
            "requestId": "r9",
            "sessionId": "s9",
            "kind": "exec",
            "summary": 42,
        }));
        assert_eq!(p.request_id, "r9");
        assert_eq!(p.session_id, "s9");
        assert_eq!(p.kind, "exec");
        assert_eq!(p.summary, "");
        assert_eq!(p.detail, "");
        assert_eq!(p.scope, "");

        let empty = PermissionItem::from_params(&json!({}));
        assert!(empty.request_id.is_empty());
        assert!(empty.session_id.is_empty());
    }
}
