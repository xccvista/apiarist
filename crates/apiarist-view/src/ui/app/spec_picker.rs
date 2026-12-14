//! 会话绑定 Spec 实施上下文（#83）。
//!
//! 列表来自现成的 `knowledge/spec/list`（缓存 `kn_spec_list`），当前绑定来自 `chain/session_progress`
//! （`overlay.spec_bound`），写入用**已存在**的 `chain/link`（`kind="session"` + `refId=会话 id`）。
//! 内核没有解绑方法，所以只提供「绑定 / 改绑」——原型那个「解除当前绑定」按钮不做。

use serde_json::{json, Value};

use crate::ui::*;

impl ApiaristView {
    pub(crate) fn open_spec_picker_modal(&mut self, cx: &mut Context<Self>) {
        if self.kn_spec_list.is_empty() {
            self.load_kn_spec_list(cx);
        }
        self.modal = Some(ModalKind::SpecPicker);
        cx.notify();
    }

    /// 把当前选中会话绑定到 Spec：`chain/link` 幂等，重复绑定返回 `inserted=false`。
    pub(crate) fn bind_session_spec(
        &mut self,
        spec_id: String,
        spec_name: String,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.selected.clone() else {
            self.status = "先在左侧选中一个会话，再绑定 Spec".into();
            cx.notify();
            return;
        };
        let client = self.client.clone();
        let bound = spec_id.clone();
        let name = spec_name.clone();
        cx.spawn(async move |this, cx| {
            let replied = client
                .call(
                    "chain/link",
                    json!({"specId": spec_id, "kind": "session", "refId": session_id}),
                )
                .await;
            this.update(cx, |this, cx| {
                match replied {
                    Ok(v) => {
                        let inserted = v.get("inserted").and_then(Value::as_bool).unwrap_or(false);
                        this.overlay.spec_bound = bound.clone();
                        this.status = if inserted {
                            format!("已把当前会话绑定到 Spec「{name}」")
                        } else {
                            format!("当前会话本来就绑定 Spec「{name}」")
                        };
                        let sid = this.selected.clone().unwrap_or_default();
                        this.load_session_progress(sid, cx);
                    }
                    Err(e) => this.status = format!("绑定 Spec 失败：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn render_spec_picker(&self, view: &Entity<Self>) -> AnyElement {
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, spec) in self.kn_spec_list.iter().enumerate() {
            let id = spec
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let name = spec
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("（未命名需求）")
                .to_string();
            let status = spec.get("status").and_then(Value::as_str).unwrap_or("");
            let bound = !self.overlay.spec_bound.is_empty() && self.overlay.spec_bound == id;
            let v = view.clone();
            let click_id = id.clone();
            let click_name = name.clone();
            rows.push(
                div()
                    .id(format!("spec-picker-{i}"))
                    .debug_selector(|| format!("spec-picker-{i}"))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(BG)))
                    .on_click(move |_, _, cx| {
                        let (id, name) = (click_id.clone(), click_name.clone());
                        AppContext::update_entity(cx, &v, move |this, cx| {
                            this.bind_session_spec(id, name, cx);
                        });
                    })
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(name)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(status)),
                    )
                    .children(if bound {
                        vec![div()
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .child("当前绑定")
                            .into_any()]
                    } else {
                        Vec::new()
                    })
                    .into_any(),
            );
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("当前项目还没有 Spec：到「知识」页新建需求后再来绑定。")
                    .into_any(),
            );
        }
        let close_view = view.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child("绑定 Spec 实施上下文"),
                    )
                    .child(
                        div()
                            .id("spec-picker-close")
                            .debug_selector(|| "spec-picker-close".to_string())
                            .px_2()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &close_view, |this, cx| {
                                    this.close_modal(cx);
                                });
                            })
                            .child("关闭"),
                    ),
            )
            .children(rows)
            .child(div().text_xs().text_color(rgb(MUTED)).child(
                "绑定对象是当前选中的会话，只挂实施上下文、不写任务状态；改绑即指向另一个 Spec。",
            ))
            .into_any()
    }
}
