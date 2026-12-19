//! O21。用户操作只写引用，展示资格只来自当前项目的新查询。
mod mark;
mod render;
use crate::ui::*;
use apiarist_core::{audit::sha256_hex, logging::LogErr};
use gpui_kit::component::input::TextareaState;
use serde_json::{json, Value};

#[derive(Default)]
pub(crate) struct Intake {
    pub(super) read: u64,
    epoch: u64,
    writing: bool,
    project: String,
    rows: Option<Vec<Value>>,
    choosing: String,
    pub(crate) fragment: Option<(i64, Entity<TextareaState>)>,
}
impl Intake {
    pub(super) fn clear_rows(&mut self) {
        self.read += 1;
        self.rows = None;
        self.choosing.clear();
        self.project.clear();
    }
    pub(super) fn reset(&mut self) {
        self.clear_rows();
        self.epoch += 1;
        self.writing = false;
        self.fragment = None;
    }
    fn accept(&mut self, ticket: u64, project: &str, mut result: Value) {
        if self.read != ticket {
            return;
        }
        self.rows = None;
        if result["projectId"] == project {
            if let Value::Array(items) = result["items"].take() {
                self.project = project.to_owned();
                self.rows = Some(items);
            }
        }
    }
}
impl ApiaristView {
    pub(super) fn on_chain(&self) -> bool {
        self.view == shell::View::Industry && self.ind_tab == "chain"
    }
    pub(super) fn refresh_sources(&mut self, cx: &mut Context<Self>) -> u64 {
        self.intake.clear_rows();
        cx.notify();
        let ticket = self.intake.read;
        let project = self.active_project.clone();
        if !self.on_chain() || !self.connected || project.is_empty() || self.intake.writing {
            return ticket;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .call("chain/source/list", json!({"projectId":project}))
                .await;
            this.update(cx, |this, cx| {
                if this.on_chain() && this.active_project == project && this.intake.read == ticket {
                    this.intake
                        .accept(ticket, &project, result.unwrap_or(Value::Null));
                    if this.intake.rows.is_none() {
                        this.status = "来源读取失败，请刷新".into();
                    }
                    cx.notify();
                }
            })
            .ignore_with_log("来源列表返回时窗口已关闭");
        })
        .detach();
        ticket
    }
    fn write_source(&mut self, method: &'static str, request: Value, cx: &mut Context<Self>) {
        if self.intake.writing || !self.connected {
            return;
        }
        self.intake.clear_rows();
        self.intake.fragment = None;
        self.intake.writing = true;
        let epoch = self.intake.epoch;
        let project = self.active_project.clone();
        let key = format!("{method}-{}", sha256_hex(request.to_string().as_bytes()));
        let client = self.client.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = client
                .call(
                    method,
                    json!({"projectId":project,"key":key,"request":request}),
                )
                .await;
            // 标记留在会话页，核对可见性后只保留布尔值，不缓存其它来源。
            let confirmed = if method == "chain/source/mark" {
                let listed = client
                    .call("chain/source/list", json!({"projectId":project}))
                    .await;
                match (&result, &listed) {
                    (Ok(receipt), Ok(list)) if list["projectId"] == project => {
                        receipt["id"].is_string()
                            && list["items"].as_array().is_some_and(|rows| {
                                rows.iter().any(|row| row["id"] == receipt["id"])
                            })
                    }
                    _ => false,
                }
            } else {
                true
            };
            this.update(cx, |this, cx| {
                if this.active_project != project || !this.connected {
                    return;
                }
                // 晚到写入也可能已经落库。只允许触发新查询，不能回填旧回执。
                if epoch == this.intake.epoch {
                    this.intake.writing = false;
                    this.status = match result {
                        Ok(_) if !confirmed => "标记回执已收到，来源当前不可核验".into(),
                        Ok(_) if method == "chain/source/mark" => {
                            "已标记，可在行业 · 需求链路核对".into()
                        }
                        Ok(_) => "来源操作已提交".into(),
                        Err(_) => "来源操作未确认，请刷新并核对原文和目标".into(),
                    };
                }
                if this.on_chain() {
                    this.load_ind_chain(cx);
                }
                cx.notify();
            })
            .ignore_with_log("来源操作返回时窗口已关闭");
        })
        .detach();
    }
}
