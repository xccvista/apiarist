//! 原生预览确认动作：仅保留历史 / 保存当前资料并发布，均经内核 RPC 按快照复核。

use apiarist_core::client::KernelClient;
use apiarist_core::logging::LogErr;
use serde_json::{json, Value};
use std::sync::Arc;

use super::{FileClaim, HistoryClaim, PendingPhase, PreviewRequest};
use crate::ui::*;

impl ApiaristView {
    pub(crate) fn retain_preview_history(&mut self, cx: &mut Context<Self>) {
        if self.preview.flow.history_selection_empty() {
            self.preview.flow.hint = "请先勾选要保留的历史，或点「跳过」".into();
            cx.notify();
            return;
        }
        let Some((ticket, request)) = self.preview.flow.take_for_retain() else {
            cx.notify();
            return;
        };
        let client = self.client.clone();
        let project = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let result = retain_on_kernel(client, project, request).await;
            this.update(cx, |this, cx| {
                this.apply_preview_retained(ticket, result, cx)
            })
            .ignore_with_log("预览保留返回时窗口已关闭");
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn apply_preview_retained(
        &mut self,
        ticket: u64,
        result: Result<usize, String>,
        cx: &mut Context<Self>,
    ) {
        let succeeded = result.is_ok();
        if !self.preview.flow.apply_retained(ticket, result) {
            return;
        }
        if succeeded {
            self.refresh_pending_if_loaded(cx);
        }
        cx.notify();
    }

    pub(crate) fn confirm_preview_publish(&mut self, cx: &mut Context<Self>) {
        if self.preview.flow.selection_empty() {
            self.preview.flow.hint = "请至少勾选一项当前资料，或点「跳过」".into();
            cx.notify();
            return;
        }
        let Some((ticket, request)) = self.preview.flow.take_for_publish() else {
            cx.notify();
            return;
        };
        let client = self.client.clone();
        let project = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let result = publish_on_kernel(client, project, request).await;
            this.update(cx, |this, cx| {
                this.apply_preview_published(ticket, result, cx)
            })
            .ignore_with_log("预览发布返回时窗口已关闭");
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn apply_preview_published(
        &mut self,
        ticket: u64,
        result: Result<(String, bool), String>,
        cx: &mut Context<Self>,
    ) {
        let succeeded = result.is_ok();
        if !self.preview.flow.apply_published(ticket, result) {
            return;
        }
        if succeeded {
            self.refresh_pending_if_loaded(cx);
        }
        cx.notify();
    }

    /// 保留或发布成功后，若用户已打开待复核面板（非 Idle），重新拉取列表，
    /// 避免面板停留在保留前的旧快照；未打开过面板时不发额外请求。
    fn refresh_pending_if_loaded(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.preview.pending.phase, PendingPhase::Idle) {
            self.load_pending_history(cx);
        }
    }
}

async fn retain_on_kernel(
    client: Arc<dyn KernelClient + Send + Sync>,
    project: String,
    request: PreviewRequest,
) -> Result<usize, String> {
    let mut params = base_params(&project, &request.root);
    params["selectedHistory"] = history_json(&request.history);
    let response = client
        .call("project/intake/retain", params)
        .await
        .map_err(|error| error.to_string())?;
    response["entries"]
        .as_array()
        .map(Vec::len)
        .ok_or_else(|| "内核未返回保留结果".to_string())
}

async fn publish_on_kernel(
    client: Arc<dyn KernelClient + Send + Sync>,
    project: String,
    request: PreviewRequest,
) -> Result<(String, bool), String> {
    let mut params = base_params(&project, &request.root);
    params["selectedFiles"] = files_json(&request.files);
    params["selectedHistory"] = history_json(&request.history);
    let response = client
        .call("project/intake/confirm", params)
        .await
        .map_err(|error| error.to_string())?;
    let published = &response["published"];
    let release = published["release"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| "内核未返回发布版本".to_string())?;
    Ok((
        release.to_owned(),
        published["changed"].as_bool().unwrap_or(true),
    ))
}

fn base_params(project: &str, root: &str) -> Value {
    let mut params = json!({ "root": root });
    if !project.trim().is_empty() {
        params["projectId"] = json!(project);
    }
    params
}

fn history_json(items: &[HistoryClaim]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| {
                json!({
                    "index": item.index,
                    "commit": item.commit,
                    "subject": item.subject,
                })
            })
            .collect(),
    )
}

fn files_json(items: &[FileClaim]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| {
                json!({
                    "index": item.index,
                    "path": item.path,
                    "digest": item.digest,
                })
            })
            .collect(),
    )
}
