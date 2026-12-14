//! 资产注册与编辑保存（register/update、批量操作）。

use serde_json::{json, Value};

use crate::ui::*;

impl ApiaristView {
    /// 文档只读预览：按 kind / 后缀判定文本资产，读取前 200KB 并净化后只读展示。
    /// 非文本或读取失败时返回 None（调用方展示元数据 +「不支持预览」）。
    pub(crate) fn asset_preview_text(asset: &Value) -> Option<String> {
        let kind = asset.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let path = asset.get("path").and_then(|v| v.as_str()).unwrap_or("");
        if path.is_empty() {
            return None;
        }
        let lower_kind = kind.to_ascii_lowercase();
        let lower_path = path.to_ascii_lowercase();
        let text_kind = lower_kind.contains("text")
            || lower_kind.contains("markdown")
            || lower_kind.contains("json")
            || lower_kind.contains("code")
            || lower_kind.contains("log");
        let text_ext = [
            "txt",
            "md",
            "markdown",
            "json",
            "jsonl",
            "yaml",
            "yml",
            "toml",
            "rs",
            "ts",
            "tsx",
            "js",
            "jsx",
            "py",
            "go",
            "c",
            "h",
            "cpp",
            "hpp",
            "java",
            "kt",
            "rb",
            "sh",
            "bash",
            "zsh",
            "ps1",
            "html",
            "css",
            "xml",
            "csv",
            "tsv",
            "sql",
            "ini",
            "cfg",
            "conf",
            "log",
            "env",
            "gitignore",
            "toml",
        ]
        .iter()
        .any(|ext| lower_path.ends_with(&format!(".{ext}")));
        if !text_kind && !text_ext {
            return None;
        }
        let raw = std::fs::read_to_string(path).ok()?;
        let truncated = if raw.len() > 200 * 1024 {
            let mut end = 200 * 1024;
            while end > 0 && !raw.is_char_boundary(end) {
                end -= 1;
            }
            format!("{}\n…（已截断，仅显示前 200KB）", &raw[..end])
        } else {
            raw
        };
        // 净化：去掉控制字符（保留换行与制表符），避免把不可见字节渲染进界面。
        let cleaned: String = truncated
            .chars()
            .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
            .collect();
        Some(cleaned)
    }

    /// 资产动作：preserve / archive / restore / delete / clear。
    /// 批量冷归档 / 删除：逐条调用，汇总成功与失败数。
    /// 资产页「登记」：asset/register（kind 由内核按后缀推断）。
    pub(crate) fn register_asset(&mut self, cx: &mut Context<Self>) {
        let path = self.asset_reg_path.read(cx).value().trim().to_string();
        if path.is_empty() {
            self.status = "请填写要登记的绝对路径".to_string();
            cx.notify();
            return;
        }
        let purpose = self.asset_reg_purpose.read(cx).value().trim().to_string();
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({ "projectId": project_id, "path": path });
            if !purpose.is_empty() {
                params["purpose"] = json!(purpose);
            }
            let r = client.call("asset/register", params).await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    let name = v["asset"]["name"].as_str().unwrap_or("").to_string();
                    this.asset_register_open = false;
                    this.status = format!("已登记资产 {name}");
                    this.load_assets(cx);
                }
                Err(e) => {
                    this.status = format!("登记失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn asset_batch(&mut self, action: &'static str, cx: &mut Context<Self>) {
        if self.asset_selected.is_empty() {
            self.status = "未选择资产".to_string();
            cx.notify();
            return;
        }
        let ids: Vec<String> = self.asset_selected.iter().cloned().collect();
        // A5：批量删除不能绕过审批——单条走 asset/request-delete 进收件箱，
        // 批量此前直连 asset/delete 会立刻物理删除，与「删除需决策」的语义冲突。
        let ep: &'static str = if action == "delete" {
            "request-delete"
        } else {
            action
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let mut ok = 0usize;
            let mut fail = 0usize;
            let mut first_err = String::new();
            for id in ids {
                match client
                    .call(&format!("asset/{ep}"), json!({ "assetId": id }))
                    .await
                {
                    Ok(_) => ok += 1,
                    Err(e) => {
                        if first_err.is_empty() {
                            first_err = e.to_string();
                        }
                        fail += 1;
                    }
                }
            }
            this.update(cx, |this, cx| {
                this.status = if fail == 0 {
                    if ep == "request-delete" {
                        format!("已提交审批 {ok} 项（批准后进回收区）")
                    } else {
                        format!("批量{action}完成：{ok} 项")
                    }
                } else {
                    format!("批量{action}：成功 {ok}，失败 {fail}（{first_err}）")
                };
                this.asset_selected.clear();
                this.load_assets(cx);
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn asset_action(
        &mut self,
        id: String,
        action: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(&format!("asset/{action}"), json!({ "assetId": id }))
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.status = if action == "request-delete" {
                        "已登记删除申请，批准后执行".to_string()
                    } else {
                        format!("资产操作完成：{action}")
                    };
                    this.load_assets(cx);
                }
                Err(e) => {
                    this.status = format!("资产操作失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // -- 知识页（需求 §9） ---------------------------------------------------

    /// 打开资产编辑器：正文只放进编辑器，保存时才走内核写意图（FR-ASSET-18）。
    pub(crate) fn asset_start_edit(
        &mut self,
        asset_id: String,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asset_edit_id = Some(asset_id);
        let state = self.asset_edit_state.clone();
        cx.update_entity(&state, |state, state_cx| {
            state.set_value(body, window, state_cx);
        });
        cx.notify();
    }

    /// 保存资产正文：asset/update → 内核 claim/commit 写意图并写审计。
    pub(crate) fn asset_save_text(&mut self, cx: &mut Context<Self>) {
        let Some(asset_id) = self.asset_edit_id.clone() else {
            return;
        };
        let body = self.asset_edit_state.read(cx).value().to_string();
        let client = self.client.clone();
        let session = self.selected.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({ "assetId": asset_id, "body": body });
            if let Some(sid) = session {
                params["sessionId"] = json!(sid);
            }
            let r = client.call("asset/update", params).await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.asset_edit_id = None;
                    this.asset_detail = None;
                    this.status = "资产正文已保存（写意图已提交）".into();
                    this.load_assets(cx);
                }
                Err(e) => {
                    this.status = format!("保存资产失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}
