//! 待复核历史：经内核查询与撤回；代号防迟到回包，切换项目或离开页面即作废。
//!
//! 撤回只把记录移出待复核并保留审计行，不删除记录，也不影响已发布版本。

use apiarist_core::client::KernelClient;
use apiarist_core::logging::LogErr;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::ui::*;

/// 内核返回的一条待复核历史。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingEntry {
    pub(crate) id: String,
    pub(crate) commit: String,
    pub(crate) subject: String,
    pub(crate) retained_at: i64,
}

/// 待复核列表的阶段：加载与撤回都是写读一体的短动作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PendingPhase {
    /// 尚未查询，或已切换项目/离开页面。
    Idle,
    /// 正在向内核查询待复核列表。
    Loading,
    /// 已拿到列表；可能为空。
    Ready(Vec<PendingEntry>),
    /// 正在撤回某一条。
    Retracting { id: String },
    /// 查询或撤回失败；列表作废，需重新查询。
    Failed { message: String },
}

/// 待复核列表状态：`ticket` 是防迟到回包的代号。
pub(crate) struct PendingList {
    ticket: u64,
    pub(crate) phase: PendingPhase,
    /// 当前阶段给用户看的补充提示，进入下一阶段即清空。
    pub(crate) hint: String,
    /// 提示是否为成功类（用 OK 色调）；其余提示用告警色调。
    pub(crate) hint_ok: bool,
}

impl PendingList {
    pub(crate) fn new() -> Self {
        Self {
            ticket: 0,
            phase: PendingPhase::Idle,
            hint: String::new(),
            hint_ok: false,
        }
    }

    pub(crate) fn accepts(&self, ticket: u64) -> bool {
        self.ticket == ticket
    }

    fn clear_hint(&mut self) {
        self.hint.clear();
        self.hint_ok = false;
    }

    /// 设置一条提示；非成功类提示，进入下一阶段即清空。
    pub(crate) fn set_hint(&mut self, text: impl Into<String>) {
        self.hint = text.into();
        self.hint_ok = false;
    }

    /// 丢开列表与在途回包（切换项目、离开页面）。
    pub(crate) fn reset(&mut self) {
        self.ticket += 1;
        self.clear_hint();
        self.phase = PendingPhase::Idle;
    }

    fn begin(&mut self) -> u64 {
        self.ticket += 1;
        self.clear_hint();
        self.phase = PendingPhase::Loading;
        self.ticket
    }

    /// 应用一次查询结果；代号过期则忽略并返回 false。
    pub(crate) fn apply_loaded(
        &mut self,
        ticket: u64,
        result: Result<Vec<PendingEntry>, String>,
    ) -> bool {
        if !self.accepts(ticket) {
            return false;
        }
        self.clear_hint();
        self.phase = match result {
            Ok(entries) => PendingPhase::Ready(entries),
            Err(message) => PendingPhase::Failed {
                message: format!("查询待复核历史失败：{message}"),
            },
        };
        true
    }

    /// 取出一次撤回：只在 Ready 阶段有效；加载或撤回在途时只给提示，不重入。
    pub(crate) fn take_retract(&mut self, id: &str) -> Option<(u64, String)> {
        match &self.phase {
            PendingPhase::Ready(_) => {
                self.ticket += 1;
                self.clear_hint();
                self.phase = PendingPhase::Retracting { id: id.into() };
                Some((self.ticket, id.into()))
            }
            PendingPhase::Loading => {
                self.set_hint("正在加载待复核历史，请稍候");
                None
            }
            PendingPhase::Retracting { .. } => {
                self.set_hint("正在撤回，请稍候");
                None
            }
            _ => {
                self.set_hint("请先查询待复核历史");
                None
            }
        }
    }

    /// 应用一次撤回结果；代号过期则忽略并返回 false。
    pub(crate) fn apply_retracted(
        &mut self,
        ticket: u64,
        result: Result<(usize, Vec<PendingEntry>), String>,
    ) -> bool {
        if !self.accepts(ticket) {
            return false;
        }
        self.clear_hint();
        self.phase = match result {
            Ok((count, left)) => {
                let remaining = left.len();
                self.hint = if count == 0 {
                    format!("所选记录已在此前撤回（记录保留作审计），仍有 {remaining} 条待复核")
                } else {
                    format!(
                        "已撤回 {count} 条待复核历史（记录保留作审计），仍有 {remaining} 条待复核"
                    )
                };
                self.hint_ok = true;
                PendingPhase::Ready(left)
            }
            Err(message) => PendingPhase::Failed {
                message: format!("撤回失败：{message}"),
            },
        };
        true
    }

    /// 已加载的列表；其他阶段为空。
    pub(crate) fn entries(&self) -> &[PendingEntry] {
        match &self.phase {
            PendingPhase::Ready(entries) => entries,
            _ => &[],
        }
    }
}

impl ApiaristView {
    /// 查询当前项目的待复核历史；未选项目时只提示，不发请求。
    pub(crate) fn load_pending_history(&mut self, cx: &mut Context<Self>) {
        let project = self.active_project.clone();
        if project.trim().is_empty() {
            self.preview.pending.set_hint("请先选择项目");
            cx.notify();
            return;
        }
        let ticket = self.preview.pending.begin();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = load_on_kernel(client, project).await;
            this.update(cx, |this, cx| this.apply_pending_loaded(ticket, result, cx))
                .ignore_with_log("待复核查询返回时窗口已关闭");
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn apply_pending_loaded(
        &mut self,
        ticket: u64,
        result: Result<Vec<PendingEntry>, String>,
        cx: &mut Context<Self>,
    ) {
        if self.preview.pending.apply_loaded(ticket, result) {
            cx.notify();
        }
    }

    /// 撤回一条待复核历史；不在 Ready 阶段或正在提交时只给提示。
    pub(crate) fn retract_pending_entry(&mut self, id: String, cx: &mut Context<Self>) {
        let project = self.active_project.clone();
        // 先校验项目再改状态：项目为空时不动阶段，避免面板卡在「正在撤回」。
        if project.trim().is_empty() {
            self.preview.pending.set_hint("请先选择项目");
            cx.notify();
            return;
        }
        let Some((ticket, id)) = self.preview.pending.take_retract(&id) else {
            cx.notify();
            return;
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = retract_on_kernel(client, project, id).await;
            this.update(cx, |this, cx| {
                this.apply_pending_retracted(ticket, result, cx)
            })
            .ignore_with_log("待复核撤回返回时窗口已关闭");
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn apply_pending_retracted(
        &mut self,
        ticket: u64,
        result: Result<(usize, Vec<PendingEntry>), String>,
        cx: &mut Context<Self>,
    ) {
        if self.preview.pending.apply_retracted(ticket, result) {
            cx.notify();
        }
    }
}

fn project_params(project: &str) -> Value {
    let mut params = json!({});
    if !project.trim().is_empty() {
        params["projectId"] = json!(project);
    }
    params
}

async fn load_on_kernel(
    client: Arc<dyn KernelClient + Send + Sync>,
    project: String,
) -> Result<Vec<PendingEntry>, String> {
    let response = client
        .call("project/intake/status", project_params(&project))
        .await
        .map_err(|error| error.to_string())?;
    parse_entries(&response)
}

async fn retract_on_kernel(
    client: Arc<dyn KernelClient + Send + Sync>,
    project: String,
    id: String,
) -> Result<(usize, Vec<PendingEntry>), String> {
    let mut params = project_params(&project);
    params["ids"] = json!([id]);
    let response = client
        .call("project/intake/retract", params)
        .await
        .map_err(|error| error.to_string())?;
    parse_retracted_response(&response)
}

/// 内核撤回契约：`retracted` 与 `pendingHistory` 都必须是数组；缺字段按坏应答处理，
/// 不能把缺字段当成「已撤回 0 条」。
pub(super) fn parse_retracted_response(
    response: &Value,
) -> Result<(usize, Vec<PendingEntry>), String> {
    let retracted = response["retracted"]
        .as_array()
        .ok_or_else(|| "内核未返回撤回结果".to_string())?;
    Ok((retracted.len(), parse_entries(response)?))
}

/// 内核契约：`pendingHistory[{id,commit,subject,retainedAt}]`；缺列表或编号即视为坏应答。
pub(super) fn parse_entries(response: &Value) -> Result<Vec<PendingEntry>, String> {
    let items = response["pendingHistory"]
        .as_array()
        .ok_or_else(|| "内核未返回待复核列表".to_string())?;
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        let id = item["id"]
            .as_str()
            .filter(|text| !text.is_empty())
            .ok_or_else(|| "内核未返回待复核记录编号".to_string())?;
        entries.push(PendingEntry {
            id: id.to_owned(),
            commit: item["commit"].as_str().unwrap_or_default().to_owned(),
            subject: item["subject"].as_str().unwrap_or_default().to_owned(),
            retained_at: item["retainedAt"].as_i64().unwrap_or(0),
        });
    }
    Ok(entries)
}
