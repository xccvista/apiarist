use super::kn_time::kn_time_label;
use crate::ui::*;
use gpui_kit::InteractiveElement;

impl ApiaristView {
    /// 打开派生动作确认弹窗。`action` 取 `lock` / `regenerate` / `revoke`；
    /// `revoke` 必须带目标快照 id，另两个按当前选中需求定位快照，id 留空。
    fn open_kn_confirm(
        &mut self,
        action: &str,
        snapshot_id: &str,
        seq: i64,
        cx: &mut Context<Self>,
    ) {
        self.overlay.kn_confirm = Some(KnConfirm {
            action: action.to_string(),
            snapshot_id: snapshot_id.to_string(),
            seq,
        });
        self.modal = Some(ModalKind::KnSnapshotAction);
        cx.notify();
    }

    pub(super) fn render_kn_snapshot_rows(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let view = view.clone();
        let mut snapshot_rows: Vec<AnyElement> = Vec::new();
        for snap in &self.kn_snapshots {
            let id = snap["id"].as_str().unwrap_or("").to_string();
            let snap_seq = snap["seq"].as_i64().unwrap_or(0);
            let status = snap["status"].as_str().unwrap_or("").to_string();
            let selected = self.kn_selected_snapshot.as_deref() == Some(id.as_str());
            let status_color = match status.as_str() {
                "locked" => OK,
                "revoked" => DANGER,
                _ => MUTED,
            };
            let status_label = match status.as_str() {
                "locked" => "当前定稿",
                "revoked" => "已撤销",
                _ => "已被替代",
            };
            let row_view = view.clone();
            let row_id = id.clone();
            let mut actions: Vec<AnyElement> = Vec::new();
            if status == "locked" {
                let rv = view.clone();
                let rid = id.clone();
                actions.push(
                    div()
                        .id(format!("kn-revoke-{id}"))
                        .debug_selector(|| format!("kn-revoke-{id}"))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(PANEL))
                        .text_xs()
                        .text_color(rgb(DANGER))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &rv, |this, cx| {
                                this.open_kn_confirm("revoke", &rid, snap_seq, cx);
                            });
                        })
                        .child(SharedString::from("撤销"))
                        .into_any(),
                );
            }
            let note = snap["note"].as_str().unwrap_or("").to_string();
            let author = snap["author"].as_str().unwrap_or("").to_string();
            let derived_at = kn_time_label(snap["created_at"].as_i64().unwrap_or(0));
            let mut meta: Vec<String> = Vec::new();
            if !note.is_empty() {
                meta.push(note);
            }
            if !derived_at.is_empty() {
                meta.push(derived_at);
            }
            if !author.is_empty() {
                meta.push(author);
            }
            let meta_line = meta.join(" · ");
            snapshot_rows.push(
                div()
                    .id(format!("kn-snapshot-{id}"))
                    .debug_selector(|| format!("kn-snapshot-{id}"))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if selected { ACCENT } else { BORDER }))
                    .bg(rgb(if selected { USER_BUBBLE } else { BG }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &row_view, |this, cx| {
                            this.select_kn_snapshot(row_id.clone(), cx);
                        });
                    })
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
                                    .child(SharedString::from(format!(
                                        "seq {}",
                                        snap["seq"].as_i64().unwrap_or(0)
                                    ))),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(status_color))
                                    .child(SharedString::from(status_label)),
                            )
                            .child(div().flex_1())
                            .child(div().flex().flex_row().gap_1().children(actions)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!(
                                "hash {} · {} 份源文档 · claim {} / {}",
                                snap["content_hash"]
                                    .as_str()
                                    .map(|h| h.chars().take(12).collect::<String>())
                                    .unwrap_or_default(),
                                snap["doc_count"].as_i64().unwrap_or(0),
                                snap["confirmed_count"].as_i64().unwrap_or(0),
                                snap["card_count"].as_i64().unwrap_or(0)
                            ))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(meta_line)),
                    )
                    .into_any(),
            );
        }
        if snapshot_rows.is_empty() {
            snapshot_rows.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("当前没有生效的快照"))
                    .into_any(),
            );
        }
        snapshot_rows
    }

    pub(super) fn render_kn_snapshot_buttons(
        &self,
        view: &Entity<Self>,
    ) -> (AnyElement, AnyElement) {
        let view = view.clone();
        let locked_count = self.kn_summary["locked_count"].as_i64().unwrap_or(0);
        let dirty_count = self.kn_summary["dirty_count"].as_i64().unwrap_or(0);
        if locked_count == 0 {
            // 态 A：没有任何生效快照 → 左槽「立即锁定」，右槽空。
            let lock_view = view.clone();
            let lock_btn = div()
                .id("kn-lock")
                .debug_selector(|| "kn-lock".to_string())
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgb(ACCENT))
                .text_xs()
                .text_color(rgb(0xffffff))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &lock_view, |this, cx| {
                        this.open_kn_confirm("lock", "", 0, cx);
                    });
                })
                .child(SharedString::from("立即锁定"))
                .into_any();
            (lock_btn, div().into_any())
        } else if dirty_count > 0 {
            // 态 B：有生效快照且有未派生改动 → 左槽空，右槽「重新派生」。
            let regen_view = view.clone();
            let locked_seq = self
                .kn_snapshots
                .iter()
                .find(|s| s["status"].as_str() == Some("locked"))
                .and_then(|s| s["seq"].as_i64())
                .unwrap_or(0);
            let regen_btn = div()
                .id("kn-regenerate")
                .debug_selector(|| "kn-regenerate".to_string())
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgb(PANEL))
                .text_xs()
                .text_color(rgb(ACCENT))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &regen_view, |this, cx| {
                        this.open_kn_confirm("regenerate", "", locked_seq, cx);
                    });
                })
                .child(SharedString::from("重新派生"))
                .into_any();
            (div().into_any(), regen_btn)
        } else {
            // 态 C：有生效快照且无未派生改动 → 左槽空，右槽「撤销锁定」。
            let unlock_view = view.clone();
            let locked_seq = self
                .kn_snapshots
                .iter()
                .find(|s| s["status"].as_str() == Some("locked"))
                .and_then(|s| s["seq"].as_i64())
                .unwrap_or(0);
            let unlock_btn = div()
                .id("kn-unlock")
                .debug_selector(|| "kn-unlock".to_string())
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgb(PANEL))
                .text_xs()
                .text_color(rgb(DANGER))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &unlock_view, |this, cx| {
                        let locked_id = this
                            .kn_snapshots
                            .iter()
                            .find(|s| s["status"].as_str() == Some("locked"))
                            .and_then(|s| s["id"].as_str())
                            .unwrap_or("")
                            .to_string();
                        if locked_id.is_empty() {
                            return;
                        }
                        this.open_kn_confirm("revoke", &locked_id, locked_seq, cx);
                    });
                })
                .child(SharedString::from("撤销锁定"))
                .into_any();
            (div().into_any(), unlock_btn)
        }
    }
}
