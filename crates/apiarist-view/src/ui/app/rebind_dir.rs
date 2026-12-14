//! 重绑目录：面板渲染 + 提交动作。
//!
//! 会话工作目录与项目根目录是两条不同的通道（`_apiarist/session/workspace` /
//! `project/rebind-dir`），但用户操作与失效提示完全同构，放在一处便于对照。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use std::path::PathBuf;

use crate::ui::app::dir_dialog::DirPick;
use crate::ui::app::rebind_validate::validate_work_dir;
use crate::ui::*;

impl ApiaristView {
    /// 打开「改绑工作目录」弹窗：清掉上一次的字段错误，并把**当前目录预填**进输入框
    /// （#21，原型 5123 的 `value="'+esc(s.dir)+'"`）——用户只改末段，不必整条重打。
    pub(crate) fn open_rebind_dir_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rb_error = None;
        let current = self.working_dir.clone();
        let input = self.rb_dir.clone();
        cx.update_entity(&input, |st, st_cx| {
            st.set_value(current, window, st_cx);
        });
        self.modal = Some(ModalKind::RebindDir);
        cx.notify();
    }

    /// 「改绑项目目录」弹窗：显示当前项目与目录、输入新目录、说明仅改当前项目。
    pub(crate) fn render_rebind_project_dir(&self, view: &Entity<Self>) -> AnyElement {
        let p = self.projects.iter().find(|p| p.id == self.active_project);
        let project_name = p
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "（未知项目）".to_string());
        let current_dir = p
            .and_then(|p| p.root_dir.clone())
            .unwrap_or_else(|| "（未设置）".to_string());
        let cancel_view = view.clone();
        let save_view = view.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_sm().text_color(rgb(TEXT)).child("改绑项目目录"))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(format!("当前项目：{project_name}"))),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(format!("当前目录：{current_dir}"))),
            )
            .child(self.dir_input_row(view, DirPick::RebindProject))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("保存后仅改绑当前项目的目录，历史授权记忆不迁移。"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("rebind-project-cancel")
                            .debug_selector(|| "rebind-project-cancel".to_string())
                            .px_2()
                            .py_1()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .bg(rgb(PANEL))
                            .text_color(rgb(TEXT))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(BG)))
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &cancel_view, |this, cx| {
                                    this.modal = None;
                                    cx.notify();
                                });
                            })
                            .child("取消"),
                    )
                    .child(
                        div()
                            .id("rebind-project-save")
                            .debug_selector(|| "rebind-project-save".to_string())
                            .px_2()
                            .py_1()
                            .bg(rgb(ACCENT))
                            .text_color(rgb(BG))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(ACCENT)))
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &save_view, |this, cx| {
                                    this.submit_rebind_project_dir(cx);
                                });
                            })
                            .child("保存"),
                    ),
            )
            .into_any()
    }

    /// 「改绑工作目录」弹窗：显示当前目录、输入新目录、说明历史授权记忆不迁移。
    pub(crate) fn render_rebind_dir(&self, view: &Entity<Self>) -> AnyElement {
        let current_dir = if self.working_dir.is_empty() {
            "（未绑定）".to_string()
        } else {
            self.working_dir.clone()
        };
        let cancel_view = view.clone();
        let save_view = view.clone();
        let error = self.rb_error.clone().unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_sm().text_color(rgb(TEXT)).child("改绑工作目录"))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(format!("当前目录：{current_dir}"))),
            )
            .child(div().text_xs().text_color(rgb(TEXT)).child("新目录（绝对路径）"))
            .child(self.dir_input_row(view, DirPick::RebindSession))
            .children(if error.is_empty() {
                Vec::new()
            } else {
                vec![div()
                    .text_xs()
                    .text_color(rgb(DANGER))
                    .child(SharedString::from(error))]
            })
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("目标须已存在，不得与其他会话目录（含历史自动分配目录）互相包含，不得绑定内核数据目录或其上级；改绑后「目录内免确认」的范围随之变化，历史授权记忆不迁移。"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("rebind-cancel")
                                                .debug_selector(|| "rebind-cancel".to_string())
                            .px_2()
                            .py_1()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .bg(rgb(PANEL))
                            .text_color(rgb(TEXT))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(BG)))
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &cancel_view, |this, cx| {
                                    this.modal = None;
                                    cx.notify();
                                });
                            })
                            .child("取消"),
                    )
                    .child(
                        div()
                            .id("rebind-save")
                                              .debug_selector(|| "rebind-save".to_string())
                            .px_2()
                            .py_1()
                            .bg(rgb(ACCENT))
                            .text_color(rgb(BG))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &save_view, |this, cx| {
                                    this.rebind_session_dir(cx);
                                });
                            })
                            .child("确认改绑"),
                    ),
            )
            .into_any()
    }

    /// 提交「改绑工作目录」弹窗。
    pub(crate) fn rebind_session_dir(&mut self, cx: &mut Context<Self>) {
        let Some(session_id) = self.selected.clone() else {
            self.status = "改绑工作目录失败：未选中会话".to_string();
            cx.notify();
            return;
        };
        let dir = self.rb_dir.read(cx).value().trim().to_string();
        let data_dir = apiarist_core::paths::data_dir();
        let workspaces_root = data_dir.join("workspaces");
        let mut protected = Vec::new();
        for s in &self.sessions {
            if s.id == session_id {
                continue;
            }
            if !s.working_dir.is_empty() {
                protected.push(PathBuf::from(&s.working_dir));
            }
            let legacy = workspaces_root.join(&s.id);
            if legacy.is_dir() {
                protected.push(legacy);
            }
        }
        if let Err(e) = validate_work_dir(&dir, &protected, &data_dir) {
            self.rb_error = Some(e.clone());
            self.status = format!("改绑工作目录失败：{e}");
            cx.notify();
            return;
        }
        self.rb_error = None;
        // #21：字段预填的就是当前目录，直接点保存等于原样再提交一次（白跑一趟 RPC、
        // 还留一条审计）。目录没变就说清楚，不发 RPC。
        if dir == self.working_dir.trim() {
            self.modal = None;
            self.status = "目录未变化，未提交".to_string();
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let params = serde_json::json!({
            "sessionId": session_id,
            "workingDir": dir,
        });
        cx.spawn(async move |this, cx| {
            match client.call("_apiarist/session/workspace", params).await {
                Ok(_) => {
                    let _ = this.update(cx, |this, cx| {
                        this.modal = None;
                        this.status = "工作目录已改绑".to_string();
                        this.select_session(session_id, cx);
                        cx.notify();
                    });
                }
                Err(e) => {
                    let _ = this.update(cx, |this, cx| {
                        this.status = format!("改绑工作目录失败：{e}");
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    /// 提交「改绑当前项目目录」弹窗。
    pub(crate) fn submit_rebind_project_dir(&mut self, cx: &mut Context<Self>) {
        let dir = self.pj_dir.read(cx).value().trim().to_string();
        if dir.is_empty() {
            self.status = "新目录不能为空".into();
            cx.notify();
            return;
        }
        let project_id = self.active_project.clone();
        let client = self.client.clone();
        let params = serde_json::json!({
            "projectId": project_id,
            "rootDir": dir,
        });
        cx.spawn(
            async move |this, cx| match client.call("project/rebind-dir", params).await {
                Ok(value) => {
                    let warn = value
                        .get("warn")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let _ = this.update(cx, |this, cx| {
                        this.modal = None;
                        this.status = match warn {
                            Some(warn) => format!("目录已改绑，但 .apiarist 初始化失败：{warn}"),
                            None => "项目目录已改绑".to_string(),
                        };
                        this.refresh_all_areas(cx);
                        cx.notify();
                    });
                }
                Err(e) => {
                    let _ = this.update(cx, |this, cx| {
                        this.status = format!("改绑项目目录失败：{e}");
                        cx.notify();
                    });
                }
            },
        )
        .detach();
    }
}
