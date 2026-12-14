use crate::ui::*;
use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::Value;

impl ApiaristView {
    pub(super) fn render_ind_pack_actions(
        &self,
        view: &Entity<Self>,
        p: &Value,
        active_pack: Option<&str>,
    ) -> Vec<AnyElement> {
        let view = view.clone();
        let id = p["id"].as_str().unwrap_or("").to_string();
        let deleted = p["deleted"].as_bool().unwrap_or(false);
        let draft_rev = p["draft_rev"].as_i64();
        let bound_here = active_pack == Some(id.as_str());
        let project_count = p["project_count"].as_i64().unwrap_or(0);
        let _pv = view.clone();
        let _sid = id.clone();
        let mut actions: Vec<AnyElement> = Vec::new();
        if let Some(rev) = draft_rev {
            let av = view.clone();
            let aid = id.clone();
            actions.push(
                div()
                    .id(format!("ind-publish-{id}"))
                    .debug_selector(|| format!("ind-publish-{id}"))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(ACCENT))
                    .text_xs()
                    .text_color(rgb(BG))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        let aid = aid.clone();
                        AppContext::update_entity(cx, &av, |this, cx| {
                            this.ind_action(aid.clone(), "publish", cx);
                        });
                    })
                    .child(SharedString::from(format!("发布 rev {rev}")))
                    .into_any(),
            );
            let dv = view.clone();
            let did = id.clone();
            actions.push(
                div()
                    .id(format!("ind-discard-{id}"))
                    .debug_selector(|| format!("ind-discard-{id}"))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        let did = did.clone();
                        AppContext::update_entity(cx, &dv, |this, cx| {
                            this.ind_action(did.clone(), "discard", cx);
                        });
                    })
                    .child(SharedString::from("放弃草稿"))
                    .into_any(),
            );
        }
        if deleted {
            let rv = view.clone();
            let rid = id.clone();
            actions.push(
                div()
                    .id(format!("ind-restore-{id}"))
                    .debug_selector(|| format!("ind-restore-{id}"))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        let rid = rid.clone();
                        AppContext::update_entity(cx, &rv, |this, cx| {
                            this.ind_action(rid.clone(), "restore", cx);
                        });
                    })
                    .child(SharedString::from("恢复"))
                    .into_any(),
            );
        } else {
            if bound_here {
                let uv = view.clone();
                actions.push(
                    div()
                        .id(format!("ind-unbind-{id}"))
                        .debug_selector(|| format!("ind-unbind-{id}"))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(BORDER))
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &uv, |this, cx| {
                                this.ind_unbind(cx);
                            });
                        })
                        .child(SharedString::from("解绑当前项目"))
                        .into_any(),
                );
            } else {
                let bv = view.clone();
                let bid = id.clone();
                actions.push(
                    div()
                        .id(format!("ind-bind-{id}"))
                        .debug_selector(|| format!("ind-bind-{id}"))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(ACCENT))
                        .text_xs()
                        .text_color(rgb(ACCENT))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            let bid = bid.clone();
                            AppContext::update_entity(cx, &bv, |this, cx| {
                                this.ind_bind(bid.clone(), cx);
                            });
                        })
                        .child(SharedString::from("绑定当前项目"))
                        .into_any(),
                );
            }
            if project_count == 0 {
                let del = view.clone();
                let did = id.clone();
                actions.push(
                    div()
                        .id(format!("ind-delete-{id}"))
                        .debug_selector(|| format!("ind-delete-{id}"))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(BORDER))
                        .text_xs()
                        .text_color(rgb(WARN))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            let did = did.clone();
                            AppContext::update_entity(cx, &del, |this, cx| {
                                this.ind_action(did.clone(), "delete", cx);
                            });
                        })
                        .child(SharedString::from("删除"))
                        .into_any(),
                );
            }
        }
        actions
    }

    pub(super) fn render_ind_pack_editor(&self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        let editor: AnyElement = match self.ind_selected_pack.clone() {
            Some(pid) => {
                let ev = view.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .child(SharedString::from("字段编辑（写入草稿）")),
                    )
                    .child(Input::new(&self.ind_field_pointer).w_full())
                    .child(Input::new(&self.ind_field_value).w_full())
                    .child(
                        div()
                            .id("ind-field-save")
                            .debug_selector(|| "ind-field-save".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(BG))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                let pid = pid.clone();
                                AppContext::update_entity(cx, &ev, |this, cx| {
                                    this.ind_patch_field(pid.clone(), cx);
                                });
                            })
                            .child(SharedString::from("保存到草稿")),
                    )
                    .into_any()
            }
            None => div().into_any(),
        };
        editor
    }
}
