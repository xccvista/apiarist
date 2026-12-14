//! 行业包导入/导出/注册。

use serde_json::{json, Value};

use crate::ui::*;
use crate::*;

impl ApiaristView {
    /// 行业页导出：调 industry/export，把 packs 写到临时目录。
    pub(crate) fn industry_export(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call("industry/export", json!({})).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let packs = v.get("packs").cloned().unwrap_or(v);
                        let count = packs.as_array().map(|a| a.len()).unwrap_or(0);
                        let ts = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        let path =
                            std::env::temp_dir().join(format!("apiarist-industry-{ts}.json"));
                        let payload = json!({ "packs": packs });
                        match std::fs::write(
                            &path,
                            serde_json::to_string_pretty(&payload).unwrap_or_default(),
                        ) {
                            Ok(_) => {
                                this.ind_import_status =
                                    format!("已导出 {} 个包到 {}", count, path.display());
                            }
                            Err(e) => {
                                this.ind_import_status = format!("导出失败：{e}");
                            }
                        }
                    }
                    Err(e) => {
                        this.ind_import_status = format!("导出失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 行业页导入预览：confirm=false，展示 report。
    pub(crate) fn industry_import_preview(&mut self, cx: &mut Context<Self>) {
        let text = self.ind_import_state.read(cx).value().to_string();
        let packs = match parse_import_packs(&text) {
            Ok(p) => p,
            Err(e) => {
                self.ind_import_status = format!("JSON 解析失败：{e}");
                cx.notify();
                return;
            }
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "industry/import",
                    json!({ "packs": packs, "confirm": false }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.ind_import_report = Some(v);
                        this.ind_import_status = "预览完成，确认后导入".into();
                    }
                    Err(e) => {
                        this.ind_import_status = format!("预览失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 行业页确认导入：confirm=true。
    pub(crate) fn industry_import_confirm(&mut self, cx: &mut Context<Self>) {
        let text = self.ind_import_state.read(cx).value().to_string();
        let packs = match parse_import_packs(&text) {
            Ok(p) => p,
            Err(e) => {
                self.ind_import_status = format!("JSON 解析失败：{e}");
                cx.notify();
                return;
            }
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "industry/import",
                    json!({ "packs": packs, "confirm": true }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.ind_import_report = Some(v);
                        this.ind_import_status = "导入完成".into();
                    }
                    Err(e) => {
                        this.ind_import_status = format!("导入失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 行业页注册：解析为 data 后调 industry/register。
    pub(crate) fn industry_register(&mut self, cx: &mut Context<Self>) {
        let text = self.ind_import_state.read(cx).value().to_string();
        let data: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                self.ind_import_status = format!("JSON 解析失败：{e}");
                cx.notify();
                return;
            }
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("industry/register", json!({ "data": data }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(_) => {
                        this.ind_import_status = "已注册行业包".into();
                    }
                    Err(e) => {
                        this.ind_import_status = format!("注册失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
