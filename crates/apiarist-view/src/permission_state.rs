//! 授权请求列表的纯函数：重连对齐的合并策略与面板卡片文案投影。
//!
//! 两者都不碰 GPUI，便于无头单测覆盖「跨会话请求是否可见」「卡片是否带会话标识」
//! 这类口径问题。现状与风险见
//! `docs/design/session-tab-prototype-vs-actual-r3.md` §16.6（F2 / F4 / R1 / R2）。

use crate::permission_panel::{upsert_permission, PermissionItem};
use crate::{clip, safe_text};

/// 面板卡片的三段文案，与渲染一一对应（拆出来只为可断言）。
pub(crate) struct PermissionCardText {
    pub(crate) title: String,
    pub(crate) detail: String,
    pub(crate) scope: String,
}

/// 卡片文案投影：标题 = `需要授权 [kind] · summary`，正文截断 500 字，范围原样净化。
///
/// **当前不含会话标识**：`session_id` 未参与投影，跨会话请求在界面上无法区分归属
/// （§16.6 F2 / R2）。
pub(crate) fn card_text(p: &PermissionItem) -> PermissionCardText {
    PermissionCardText {
        title: format!(
            "需要授权 [{}] · {}",
            safe_text(&p.kind),
            safe_text(&p.summary)
        ),
        detail: clip(&p.detail, 500),
        scope: safe_text(&p.scope),
    }
}

/// 重建本地授权列表：以内核返回的 pending 为准（首次连接与重连都走这里）。
///
/// 先清空再逐条 upsert：内核不再返回的 requestId 被清掉，视图不再持有僵尸卡片（§16.6 F4 / R1）。
pub(crate) fn rebuild_permissions(list: &mut Vec<PermissionItem>, incoming: Vec<PermissionItem>) {
    list.clear();
    for item in incoming {
        upsert_permission(list, item);
    }
}

#[cfg(test)]
mod tests {
    use super::{card_text, rebuild_permissions};
    use crate::permission_panel::PermissionItem;

    fn perm(request_id: &str, session_id: &str, summary: &str) -> PermissionItem {
        PermissionItem {
            request_id: request_id.into(),
            session_id: session_id.into(),
            kind: "exec".into(),
            summary: summary.into(),
            detail: "detail".into(),
            scope: "once".into(),
        }
    }

    /// 卡片文案不含任何会话标识：跨会话请求无法从界面上区分归属。
    #[test]
    fn card_text_carries_no_session_identity() {
        let text = card_text(&perm("r1", "s-other", "执行命令"));
        assert_eq!(text.title, "需要授权 [exec] · 执行命令");
        assert!(!text.title.contains("s-other"));
        assert!(!text.detail.contains("s-other"));
        assert!(!text.scope.contains("s-other"));
    }

    /// 正文按 500 字截断并给出截断提示，避免长 detail 撑爆面板。
    #[test]
    fn card_text_clips_long_detail() {
        let mut p = perm("r1", "s1", "执行命令");
        p.detail = "字".repeat(600);
        let text = card_text(&p);
        assert!(text.detail.contains("预览已截断"));
        assert!(text.detail.chars().count() < 600);
    }

    /// 重建是「就地更新」：同 requestId 仍取最新内容，位置不变。
    #[test]
    fn rebuild_updates_same_request_content() {
        let mut list = vec![perm("r1", "s1", "旧"), perm("r2", "s2", "别的")];
        rebuild_permissions(
            &mut list,
            vec![perm("r1", "s1", "新"), perm("r3", "s2", "新增")],
        );
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].request_id, "r1");
        assert_eq!(list[0].summary, "新");
        assert_eq!(list[1].request_id, "r3");
    }

    /// 内核不再返回的 requestId 会被清掉。
    #[test]
    fn rebuild_drops_entries_missing_from_kernel() {
        let mut list = vec![perm("r1", "s1", "已过期"), perm("r2", "s2", "仍在")];
        rebuild_permissions(&mut list, vec![perm("r2", "s2", "仍在")]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].request_id, "r2");
    }

    /// 跨会话请求一律进列表：合并策略不做会话过滤。
    #[test]
    fn merge_keeps_cross_session_requests() {
        let mut list = Vec::new();
        rebuild_permissions(
            &mut list,
            vec![perm("r1", "s1", "当前会话"), perm("r2", "s2", "别的会话")],
        );
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].session_id, "s2");
    }
}
