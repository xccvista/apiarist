//! 知识来源编辑保存与检查器页签切换。

use serde_json::json;

use crate::ui::*;

impl ApiaristView {
    /// 保存源文档：写意图 + 审计；不触发派生、不改快照。
    pub(crate) fn kn_save_source(&mut self, cx: &mut Context<Self>) {
        let Some(source_id) = self.kn_edit_source.clone() else {
            return;
        };
        let body = self.kn_edit_state.read(cx).value().to_string();
        let session = self.selected.clone();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({ "sourceId": source_id, "body": body });
            if let Some(sid) = session {
                params["sessionId"] = json!(sid);
            }
            let r = client.call("knowledge/source/update", params).await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.kn_edit_source = None;
                    this.status = "已保存工作副本（未派生改动）；快照未被修改".into();
                    this.refresh_knowledge(cx);
                }
                Err(e) => {
                    this.status = format!("保存源文档失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn set_inspector_tab(&mut self, tab: &str, cx: &mut Context<Self>) {
        if self.inspector_tab != tab {
            self.inspector_tab = tab.to_string();
            self.load_inspector_tab(tab, cx);
            cx.notify();
        }
    }
}
