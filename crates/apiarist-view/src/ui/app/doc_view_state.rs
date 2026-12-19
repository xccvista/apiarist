//! 文档区渲染（tabs/body）与视图状态的保存/恢复。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::json;

use crate::permission_panel::PermissionItem;
use crate::permission_state::rebuild_permissions;
use crate::ui::app::doc_lines::{doc_line_rows, DOC_BODY_MAX_LINES};
use crate::ui::*;

impl ApiaristView {
    /// 渲染文档 tab 栏（会话区顶部）。
    pub(crate) fn render_doc_tabs(
        &mut self,
        view: &Entity<Self>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.doc.tabs.is_empty() {
            return div().into_any();
        }
        let mut nodes: Vec<AnyElement> = Vec::new();
        for id in self.doc.tabs.clone() {
            let active = self.doc.active.as_deref() == Some(id.as_str());
            let asset = self
                .assets
                .iter()
                .find(|a| a.get("id").and_then(|v| v.as_str()) == Some(id.as_str()));
            let label = asset
                .and_then(|a| a.get("name").or_else(|| a.get("title")))
                .and_then(|v| v.as_str())
                .unwrap_or(id.as_str())
                .to_string();
            let tv = view.clone();
            let close_id = id.clone();
            let close_view = view.clone();
            let tab_id = id.clone();
            nodes.push(
                div()
                    .id(format!("doc-tab-{id}"))
                    .debug_selector(|| format!("doc-tab-{id}"))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &tv, |this, cx| {
                            this.activate_doc_tab(&tab_id, cx);
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(if active { ACCENT } else { MUTED }))
                            .child(SharedString::from(label)),
                    )
                    .child(
                        div()
                            .id(format!("doc-tab-close-{id}"))
                            .debug_selector(|| format!("doc-tab-close-{id}"))
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &close_view, |this, cx| {
                                    this.close_doc_tab(&close_id, cx);
                                });
                            })
                            .child("×"),
                    )
                    .into_any(),
            );
        }
        div()
            .flex()
            .flex_row()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .children(nodes)
            .into_any()
    }

    /// 渲染当前激活文档 tab 的正文：文本预览或「文件已不存在」。
    pub(crate) fn render_doc_body(&mut self, _cx: &mut Context<Self>) -> AnyElement {
        let Some(id) = self.doc.active.clone() else {
            return div().into_any();
        };
        let asset = self
            .assets
            .iter()
            .find(|a| a.get("id").and_then(|v| v.as_str()) == Some(id.as_str()));
        let path = asset
            .and_then(|a| a.get("path").or_else(|| a.get("filePath")))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let exists = !path.is_empty() && std::path::Path::new(&path).exists();
        if !exists {
            return div()
                .p_4()
                .text_sm()
                .text_color(rgb(DANGER))
                .child("文件已不存在")
                .into_any();
        }
        let content = std::fs::read_to_string(&path).unwrap_or_else(|_| "（无法读取文件）".into());
        // #91：逐行渲染 + 行号（原型 4625 的 `no` / `lc` 两列）。文档可能很大，行数封顶
        // 后在末尾写清还剩多少行——截断必须看得见，不能悄悄少给。
        let (rows, truncated) = doc_line_rows(&content, DOC_BODY_MAX_LINES);
        let mut body = div().flex().flex_col().text_xs();
        for (no, text) in rows {
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        div()
                            .w(px(44.))
                            .text_right()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(no.to_string())),
                    )
                    .child(
                        div()
                            .text_color(rgb(TEXT))
                            // 空行也要占一行高，否则整篇的行距会错位。
                            .child(SharedString::from(if text.is_empty() {
                                " ".to_string()
                            } else {
                                text
                            })),
                    ),
            );
        }
        if truncated {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(format!(
                        "…已截断，仅显示前 {DOC_BODY_MAX_LINES} 行（共 {} 行）",
                        content.lines().count()
                    ))),
            );
        }
        div()
            .id("doc-body-scroll")
            .debug_selector(|| "doc-body-scroll".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .p_4()
            .child(body)
            .into_any()
    }

    /// 切换一级视图：只改内存状态，各视图自己的选中 / 滚动 / 草稿都保留。
    pub(crate) fn set_view(&mut self, view: shell::View, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.overlay.nav_more_open) {
            cx.notify();
        }
        if self.view != view {
            self.overlay.narrow_sessions_open = false;
            self.intake.reset();
            self.leave_preview_for(view);
            self.view = view;
            // 清掉上一视图残留的状态，目标视图随后按需覆写。
            self.status = "已切换视图".into();
            match view {
                shell::View::Orchestration => self.refresh_projects(cx),
                shell::View::Assets => self.refresh_assets(cx),
                shell::View::Knowledge => self.refresh_knowledge(cx),
                shell::View::Industry if self.ind_tab == "chain" => self.refresh_knowledge(cx),
                shell::View::Industry => self.refresh_industry(cx),
                shell::View::Inbox => self.refresh_inbox(cx),
                shell::View::Audit => self.refresh_audit(cx),
                shell::View::Capabilities => self.refresh_capabilities(cx),
                shell::View::Settings => self.refresh_settings(cx),
                // A10：模型页进页面不刷新会显示上一次（甚至启动时）的探活状态。
                shell::View::Models => self.refresh_models(cx),
                // 归档页的数据源就是内存里的 self.sessions（没有 refresh_archive）。
                shell::View::Archive => self.refresh_sessions(false, cx),
                _ => {}
            }
            cx.notify();
        }
    }

    /// 把当前 tab 列表 / 激活项 / 主窗口几何写入 `data_dir/view-state.json`。
    ///
    /// 与内核会话列表对齐之前只写「上次读到的 tab + 当前几何」：既不会用启动瞬间的
    /// 空 tabs 覆盖上次的视图态，又能让内核不可达时窗口几何照常保留（R9 判据 1）。
    /// 几何在写盘前再校验一次，避免把拖动过程中的瞬时坏值落成下次启动的几何。
    /// 写失败只打 stderr（见 `view_state::save`），不影响界面。
    pub(crate) fn persist_view_state(&self) {
        // 无头测试夹具关闭写盘（`view_state_writable`），避免碰开发者的真实数据目录。
        if !self.view_state_writable {
            return;
        }
        let (tabs, active) = if self.view_state_applied {
            (self.tabs.clone(), self.selected.clone())
        } else {
            match &self.pending_view_state {
                Some(saved) => (saved.tabs.clone(), saved.active.clone()),
                None => (Vec::new(), None),
            }
        };
        view_state::save(&view_state::ViewState {
            tabs,
            active,
            window: self.window_rect.and_then(view_state::sanitize_window),
            event_cursor: self.event_cursor.max(0),
            inspector_collapsed: self.overlay.insp_collapsed,
            session_list_collapsed: self.overlay.sess_col_collapsed,
            session_sort: self.sess_list.sort.key().to_string(),
        });
    }

    /// 从内核库恢复草稿与仍待裁定的请求（v15：这些事实不再只活在视图内存）。
    /// 内核重启后遗留的 pending 已被标记 timeout，不会作为可操作卡片恢复。
    pub(crate) fn load_persisted_state(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let drafts = client.call("draft/list", json!({})).await;
            let requests = client
                .call("permission/requests", json!({ "state": "pending" }))
                .await;
            this.update(cx, |this, cx| {
                if let Ok(v) = drafts {
                    if let Some(map) = v.get("drafts").and_then(|d| d.as_object()) {
                        this.drafts = map
                            .iter()
                            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                            .collect();
                    }
                }
                if let Ok(v) = requests {
                    let incoming: Vec<PermissionItem> = v
                        .get("requests")
                        .and_then(|r| r.as_array())
                        .map(|list| list.iter().map(PermissionItem::from_params).collect())
                        .unwrap_or_default();
                    // 以内核返回为准重建：内核已过期的卡片在这里消失，不再留僵尸卡片（r3 §16.6 F4 / R1）。
                    rebuild_permissions(&mut this.permissions, incoming);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 把增量事件映射成对应页面的快照刷新；不保存任何批准状态。
    pub(crate) fn apply_recovery_areas(&mut self, areas: &[String], cx: &mut Context<Self>) {
        for area in areas {
            match area.as_str() {
                "sessions" => {
                    self.refresh_sessions(false, cx);
                    self.refresh_projects(cx);
                    if self.session_tab == "changes" && self.selected.is_some() {
                        self.refresh_changes(cx);
                    }
                }
                "projects" => self.refresh_projects(cx),
                "assets" => {
                    self.refresh_assets(cx);
                    if self.view == shell::View::Knowledge {
                        self.refresh_knowledge(cx);
                    }
                    self.refresh_projects(cx);
                }
                "knowledge" => self.refresh_knowledge(cx),
                "inbox" => self.refresh_inbox(cx),
                "audit" => self.refresh_audit(cx),
                "capabilities" => self.refresh_capabilities(cx),
                "industry" => self.refresh_industry(cx),
                "orchestration" => self.refresh_orchestration(cx),
                "settings" => self.refresh_settings(cx),
                "permissions" => self.refresh_audit(cx),
                _ => {}
            }
        }
    }
}
