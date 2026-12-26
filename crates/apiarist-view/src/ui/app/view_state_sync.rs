//! 视图态持久化、草稿/待裁定请求恢复与增量事件区域刷新。

use serde_json::json;

use crate::permission_panel::PermissionItem;
use crate::permission_state::rebuild_permissions;
use crate::ui::*;

impl ApiaristView {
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
            // 页面集随视图态写入（v2）；当前项目缺省补默认工作台。
            pages: self.pages.export_pages(&self.active_project),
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
                "settings" => {
                    self.refresh_settings(cx);
                    self.refresh_roles(cx);
                }
                "permissions" => self.refresh_audit(cx),
                _ => {}
            }
        }
    }
}
