use crate::ui::*;
use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::json;

impl ApiaristView {
    pub(super) fn push_ind_project_card(
        &self,
        view: &Entity<Self>,
        cards: &mut Vec<AnyElement>,
        p: &ProjectItem,
    ) {
        let view = view.clone();
        let active = p.id == self.active_project;
        let pid = p.id.clone();
        let pv = view.clone();
        cards.push(
            div()
                .id(format!("ind-project-{}", p.id))
                .debug_selector(|| format!("ind-project-{}", p.id))
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(rgb(if active { ACCENT } else { BORDER }))
                .bg(rgb(if active { USER_BUBBLE } else { PANEL }))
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
                                .child(SharedString::from(p.name.clone())),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from(if active {
                                    "当前项目".to_string()
                                } else {
                                    "切换到此项目".to_string()
                                })),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(format!(
                            "行业 {} · rev {} · 目录 {}",
                            p.industry.as_deref().unwrap_or("未绑定行业包"),
                            p.industry_rev
                                .map(|n| n.to_string())
                                .unwrap_or_else(|| "—".into()),
                            p.root_dir.as_deref().unwrap_or("（未设置）"),
                        ))),
                )
                .child({
                    if self.ind_scaffold_ok.contains(&p.id) {
                        div()
                            .text_xs()
                            .text_color(rgb(OK))
                            .child(SharedString::from(".apiarist 已就绪"))
                            .into_any()
                    } else {
                        let sv = view.clone();
                        let sid = p.id.clone();
                        div()
                            .id(format!("ind-proj-scaffold-{}", p.id))
                            .debug_selector(|| format!("ind-proj-scaffold-{}", p.id))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &sv, |this, cx| {
                                    let client = this.client.clone();
                                    let pid = sid.clone();
                                    cx.spawn(async move |this, cx| {
                                        let r = client
                                            .call(
                                                "project/scaffold",
                                                json!({ "projectId": pid.clone() }),
                                            )
                                            .await;
                                        this.update(cx, |this, cx| {
                                            match r {
                                                Ok(v) => {
                                                    let ok = v
                                                        .get("ok")
                                                        .and_then(|v| v.as_bool())
                                                        .unwrap_or(false);
                                                    if ok {
                                                        this.ind_scaffold_ok.insert(pid.clone());
                                                        let dir = v
                                                            .get("dir")
                                                            .and_then(|v| v.as_str())
                                                            .unwrap_or("未知目录");
                                                        this.status =
                                                            format!("已初始化目录：{}", dir);
                                                    } else {
                                                        let err = v
                                                            .get("error")
                                                            .and_then(|v| v.as_str())
                                                            .unwrap_or("初始化失败");
                                                        this.status =
                                                            format!("初始化失败：{}", err);
                                                    }
                                                }
                                                Err(e) => {
                                                    this.status = format!("初始化失败：{}", e);
                                                }
                                            }
                                            cx.notify();
                                        })
                                        .ok();
                                    })
                                    .detach();
                                });
                            })
                            .child(SharedString::from("初始化目录"))
                            .into_any()
                    }
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(format!(
                            "{} 会话 · {} 资产 · {} 需求",
                            p.session_count, p.asset_count, p.spec_count
                        ))),
                )
                .child({
                    let rv = view.clone();
                    let rid = p.id.clone();
                    let av = view.clone();
                    let aid = p.id.clone();
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            div()
                                .id(format!("ind-proj-rename-{}", p.id))
                                .debug_selector(|| format!("ind-proj-rename-{}", p.id))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(BORDER))
                                .text_xs()
                                .text_color(rgb(ACCENT))
                                .cursor_pointer()
                                .on_click(move |_, window, cx| {
                                    AppContext::update_entity(cx, &rv, |this, cx| {
                                        this.start_rename_project(rid.clone(), window, cx);
                                    });
                                })
                                .child(SharedString::from("重命名")),
                        )
                        .child(
                            div()
                                .id(format!("ind-proj-archive-{}", p.id))
                                .debug_selector(|| format!("ind-proj-archive-{}", p.id))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(ACCENT))
                                .text_xs()
                                .text_color(rgb(ACCENT))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &av, |this, cx| {
                                        this.request_archive_project(aid.clone(), cx);
                                    });
                                })
                                .child(SharedString::from("归档申请")),
                        )
                })
                .children(if self.ind_rename_id.as_deref() == Some(p.id.as_str()) {
                    let save_view = view.clone();
                    let cancel_view = view.clone();
                    let save_pid = p.id.clone();
                    vec![div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().child(Input::new(&self.ind_rename_name)))
                        .child(
                            div()
                                .id(format!("ind-proj-rename-save-{}", p.id))
                                .debug_selector(|| format!("ind-proj-rename-save-{}", p.id))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(rgb(ACCENT))
                                .text_xs()
                                .text_color(rgb(BG))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let pid = save_pid.clone();
                                    AppContext::update_entity(cx, &save_view, |this, cx| {
                                        this.rename_project(pid.clone(), cx);
                                    });
                                })
                                .child(SharedString::from("保存")),
                        )
                        .child(
                            div()
                                .id(format!("ind-proj-rename-cancel-{}", p.id))
                                .debug_selector(|| format!("ind-proj-rename-cancel-{}", p.id))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(BORDER))
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &cancel_view, |this, cx| {
                                        this.cancel_rename_project(cx);
                                    });
                                })
                                .child(SharedString::from("取消")),
                        )
                        .into_any()]
                } else {
                    Vec::new()
                })
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &pv, |this, cx| {
                        this.select_project(pid.clone(), cx);
                    });
                })
                .into_any(),
        );
    }
}
