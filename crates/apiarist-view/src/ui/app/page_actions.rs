//! 项目级页面栏动作（V2-03 / O25）：打开/激活/关闭文件页与 `asset/read` 正文加载。

use serde_json::json;

use crate::ui::*;

impl ApiaristView {
    /// 从资产页「在页面中打开」：新建或定位 `file:<assetId>` 页并读取正文。
    pub(crate) fn page_open_asset(&mut self, asset_id: String, cx: &mut Context<Self>) {
        let project = self.active_project.clone();
        let _created = self.pages.open_file(&project, &asset_id);
        self.pages.close_confirm = None;
        self.persist_view_state();
        self.page_load_body(&project, &asset_id, cx);
        cx.notify();
    }

    /// 异步请求 `asset/read`；迟到回包按项目与仍存活的页面丢弃。
    pub(crate) fn page_load_body(&mut self, project: &str, asset_id: &str, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project = project.to_string();
        let asset = asset_id.to_string();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("asset/read", json!({ "assetId": asset.clone() }))
                .await;
            this.update(cx, |this, cx| {
                if this.active_project != project {
                    return;
                }
                match r {
                    Ok(v) => {
                        let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
                        let content = v.get("content").and_then(|x| x.as_str()).unwrap_or("");
                        let hash = v.get("contentHash").and_then(|x| x.as_str()).unwrap_or("");
                        let updated = v.get("updatedAt").and_then(|x| x.as_i64()).unwrap_or(0);
                        this.pages
                            .apply_read(&project, &asset, path, content, hash, updated);
                    }
                    Err(e) => this
                        .pages
                        .apply_read_error(&project, &asset, &format!("{e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 激活页面：只改内存状态并写盘视图态，不发任何保存 / 执行 / 发送 RPC。
    pub(crate) fn page_activate(&mut self, page_id: String, cx: &mut Context<Self>) {
        let project = self.active_project.clone();
        if !self.pages.activate(&project, &page_id) {
            return;
        }
        self.pages.close_confirm = None;
        self.persist_view_state();
        if let Some(asset) = page_id.strip_prefix(FILE_ID_PREFIX).map(str::to_string) {
            if self.pages.body(&project, &asset).is_none()
                && self.pages.error(&project, &asset).is_none()
            {
                self.page_load_body(&project, &asset, cx);
            }
        }
        cx.notify();
    }

    /// 关闭请求：dirty 文件页先进入确认态，其余直接关闭。
    pub(crate) fn page_request_close(&mut self, page_id: String, cx: &mut Context<Self>) {
        let project = self.active_project.clone();
        if self.pages.needs_confirm(&project, &page_id) {
            self.pages.close_confirm = Some(page_id);
            cx.notify();
            return;
        }
        self.page_close_now(&page_id, cx);
    }

    fn page_close_now(&mut self, page_id: &str, cx: &mut Context<Self>) {
        let project = self.active_project.clone();
        self.pages.close_confirm = None;
        if self.pages.close_page(&project, page_id) {
            self.persist_view_state();
        }
        cx.notify();
    }

    /// 关闭确认条「继续编辑」：保留页面并收起确认。
    pub(crate) fn page_close_confirm_keep(&mut self, cx: &mut Context<Self>) {
        self.pages.close_confirm = None;
        cx.notify();
    }

    /// 关闭确认条「放弃并关闭」：关闭待确认页并按页表回退。
    pub(crate) fn page_close_confirm_discard(&mut self, cx: &mut Context<Self>) {
        let Some(page_id) = self.pages.close_confirm.take() else {
            return;
        };
        self.page_close_now(&page_id, cx);
    }

    /// `Ctrl+S` 按键判定：只消费主修饰键 + S，交给 [`Self::page_handle_save_shortcut`]。
    pub(crate) fn page_handle_save_event(
        &mut self,
        event: &KeystrokeEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let ks = &event.keystroke;
        if !ks.key.eq_ignore_ascii_case("s") || ks.modifiers.alt || ks.modifiers.shift {
            return false;
        }
        let primary = if cfg!(target_os = "macos") {
            ks.modifiers.platform
        } else {
            ks.modifiers.control
        };
        if !primary {
            return false;
        }
        self.page_handle_save_shortcut(cx)
    }

    /// `Ctrl+S` 拦截：只读文件页只消费按键、不发 `asset/save`；非文件页放行。
    pub(crate) fn page_handle_save_shortcut(&mut self, cx: &mut Context<Self>) -> bool {
        let project = self.active_project.clone();
        if self.pages.active_file_asset(&project).is_none() {
            return false;
        }
        self.notice = Some("只读文件页：未发送保存".into());
        cx.notify();
        true
    }
}
