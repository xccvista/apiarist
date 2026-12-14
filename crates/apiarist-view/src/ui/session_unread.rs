//! 会话未读徽标（#130）：内核游标算出的 `unread_count` → 会话列文案。
//!
//! 条数一律由内核算（`session/list` 的 `unread_count`），视图不自己数消息——
//! 游标是内核的 `sessions.last_read_at`，视图手里没有「上次读到哪儿」。

/// 未读徽标文案；`None` = 不显示（选中会话、无未读、脏值）。
///
/// 选中的会话永远不显示：它的界面正摆在你眼前，再亮一个数字是说谎。
/// 上限 99+ 只为止住超长徽标撑坏会话行，不改变「还有很多未读」这个语义。
pub(crate) fn unread_badge(unread: i64, active: bool) -> Option<String> {
    if active || unread <= 0 {
        return None;
    }
    Some(if unread > 99 {
        "99+ 未读".to_string()
    } else {
        format!("{unread} 未读")
    })
}
