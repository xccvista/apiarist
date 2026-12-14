use crate::ui::*;

impl ApiaristView {
    /// 右栏「本次派生 · Provenance」：把当前快照的溯源字段摊开给人看（原型 lnProvenance）。
    pub(super) fn render_kn_provenance(&self, view: &Entity<Self>) -> AnyElement {
        // 纯展示面板：view 预留给后续交互扩展，当前未使用。
        let _ = view;

        // 优先取 locked（生效中）快照；没有则取第一条；一条都没有则整块不渲染。
        let snap = match self
            .kn_snapshots
            .iter()
            .find(|s| s["status"].as_str() == Some("locked"))
            .or_else(|| self.kn_snapshots.first())
        {
            Some(s) => s,
            None => return div().into_any(),
        };

        let is_locked = snap["status"].as_str() == Some("locked");
        let seq = snap["seq"].as_i64().unwrap_or(0);
        let hash: String = snap["content_hash"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(16)
            .collect();
        let derived_at = super::kn_time::kn_time_label(snap["created_at"].as_i64().unwrap_or(0));
        let doc_count = snap["doc_count"].as_i64().unwrap_or(0);
        let dirty_count = self.kn_summary["dirty_count"].as_i64().unwrap_or(0);
        let claim_stat = format!(
            "{} / {}",
            snap["confirmed_count"].as_i64().unwrap_or(0),
            snap["card_count"].as_i64().unwrap_or(0)
        );

        let source_value = if is_locked {
            if dirty_count > 0 {
                format!("{} 份 · {} 份已有新改动", doc_count, dirty_count)
            } else {
                format!("{} 份 · 与快照一致", doc_count)
            }
        } else {
            format!("{} 份 · 快照已撤销，工作副本可继续编辑", doc_count)
        };

        let text_value = |s: String| {
            div()
                .text_xs()
                .text_color(rgb(TEXT))
                .child(SharedString::from(s))
                .into_any()
        };

        let status_value = if is_locked {
            div()
                .text_xs()
                .text_color(rgb(OK))
                .child(SharedString::from("已锁定 · 只读"))
                .into_any()
        } else {
            div()
                .text_xs()
                .text_color(rgb(DANGER))
                .child(SharedString::from("已撤销 · 历史保留"))
                .into_any()
        };

        let kv_row = |key: &str, value: AnyElement| {
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(key)),
                )
                .child(value)
                .into_any()
        };

        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(BG))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from("本次派生 · Provenance")),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(if is_locked {
                                "生效中"
                            } else {
                                "历史"
                            })),
                    )
                    .into_any(),
            )
            .child(kv_row("水位 seq", text_value(format!("{}", seq))))
            .child(kv_row("快照 hash", text_value(hash)))
            .child(kv_row("派生时间", text_value(derived_at)))
            .child(kv_row("来源文档", text_value(source_value)))
            .child(kv_row("快照内 claim", text_value(claim_stat)))
            .child(kv_row("快照状态", status_value))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(
                                "锁定不会冻结源文档，撤销也不会删除快照。历史始终可回看，任何时刻都能继续编辑并重新派生。",
                            )),
                    )
                    .into_any(),
            )
            .into_any()
    }
}
