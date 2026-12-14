//! 权限：交互式询问。

use crate::logging::LogErr;
use crate::state::PermissionRequestInput;

use crate::sync_ext::MutexExt;
use anyhow::Result;

use serde_json::json;

use tokio::sync::{mpsc, oneshot, watch};

use super::*;

/// 授权等待上限：超时按拒绝处理，同时是会话流卡倒计时的**唯一**真值（#50①）。
/// 视图不复制这个秒数，只读卡片 payload 里的 `expiresAt`，两处口径不会分叉。
pub(crate) const APPROVAL_TIMEOUT_SECS: u64 = 300;

impl Broker {
    /// 发起一次授权请求并等待裁定。
    ///
    /// 超时（[`APPROVAL_TIMEOUT_SECS`]）按拒绝处理并返回 [`AskResult::Timeout`]，让工具层能如实
    /// 告诉模型「无人应答」而不是「用户拒绝」；本轮取消返回 [`AskResult::Cancelled`]。
    /// 无论哪种收尾都推 `permission/resolved` 通知并广播给其它已连窗口，
    /// 供客户端清除确认面板与会话流卡片。
    pub async fn ask(
        &self,
        req: PermissionRequest,
        need: &Need,
        out_tx: &mpsc::Sender<String>,
        cancel_rx: &mut watch::Receiver<bool>,
    ) -> AskResult {
        let grant = match need {
            // 记忆前解析最终目标，防止符号链接换根后前缀授权越界（ADR 0013 D2）。
            Need::Fs { scope, .. } => Some(Grant::PathPrefix(canonical_grant_scope(scope))),
            Need::Exec => Some(Grant::Exec),
            Need::Env => Some(Grant::Env),
            Need::Mcp { server, tool } => Some(Grant::Mcp(server.clone(), tool.clone())),
        };
        let (tx, rx) = oneshot::channel();
        let id = req.id.clone();
        // C3 轮次围栏：捕获本轮句柄，reply 到达时校验轮次仍活跃。
        let turn = crate::permission::TurnHandle::begin(&req.session_id, self);
        let turn_gen = turn.generation();
        self.pending
            .lock_recover()
            .insert(id.clone(), Pending { tx, grant, turn });

        // 截止时刻（epoch 毫秒）由内核单方面算出并写进卡片：视图只读不回算（#50①）。
        let expires_at_ms =
            chrono::Utc::now().timestamp_millis() + (APPROVAL_TIMEOUT_SECS as i64) * 1000;
        // 请求事实落库：sender 只在内存，库里保留可查询的待审批记录与 grant 草稿。
        if let Some(store) = &self.store {
            let grant_json = grant_json_str(&match need {
                Need::Fs { scope, .. } => Some(Grant::PathPrefix(canonical_grant_scope(scope))),
                Need::Exec => Some(Grant::Exec),
                Need::Env => Some(Grant::Env),
                Need::Mcp { server, tool } => Some(Grant::Mcp(server.clone(), tool.clone())),
            });
            store
                .insert_permission_request(PermissionRequestInput {
                    id: &id,
                    session_id: &req.session_id,
                    kind: req.kind,
                    summary: &req.summary,
                    detail: &req.detail,
                    scope: &req.scope,
                    grant_json: grant_json.as_deref(),
                })
                .ignore_with_log("待审批项落库（授权面板与会话流卡片会缺这一条）");
            // 会话流的持久卡片（悬浮面板的库内投影），幂等落 pending。
            req.record_card(store, expires_at_ms);
        }

        // C3：代际进诊断日志——排障「过期回调被拒」时要能对上发起轮次。
        log::debug!(
            "权限请求 {} 由轮次代际 {} 发起（会话 {}）",
            id,
            turn_gen,
            req.session_id
        );
        let frame = json!({
            "jsonrpc": "2.0",
            "method": "permission/request",
            "params": {
                "requestId": req.id,
                "sessionId": req.session_id,
                "kind": req.kind,
                "summary": req.summary,
                "detail": req.detail,
                "scope": req.scope,
            },
        });
        // 授权面板是连接级的：只推给发起本轮 prompt 的连接。发送失败说明对端已消失，
        // 请求事实已落库，重连时 `permission/requests` 会重建面板。
        let _ = out_tx.send(frame.to_string()).await;
        self.record_approval_event(&req.session_id, "permission.requested", &id);

        let timeout = tokio::time::Duration::from_secs(APPROVAL_TIMEOUT_SECS);
        let outcome = tokio::select! {
            r = rx => r.ok(),
            _ = cancel_rx.changed() => None,
            _ = tokio::time::sleep(timeout) => None,
        };

        // 收尾：清除 pending（reply 可能已先一步移除），通知客户端面板可关闭。
        let removed = self.pending.lock_recover().remove(&id);
        let decision = match outcome {
            Some(d) => d,
            None => {
                let reason = if *cancel_rx.borrow() {
                    "cancelled"
                } else {
                    "timeout"
                };
                // 会话流卡片的终态档位：超时留 `timeout`（视图显示「超时 · 按拒绝处理」），
                // 轮次取消留 `cancelled`，都不能让卡片停在「等待确认」摆着死按钮。
                // 帧里一并带上，收到通知的窗口不必再自己猜该显示哪一档（#50①）。
                let card = if reason == "cancelled" {
                    CARD_CANCELLED
                } else {
                    CARD_TIMEOUT
                };
                // 本连接走 out_tx，保证与同一请求的 `permission/request` 严格同序；
                // 发送失败即对端已消失，本轮其余收尾照常走完。
                let notify = resolved_frame(&id, reason, card);
                let _ = out_tx.send(notify.clone()).await;
                // 其它窗口只看到库里那张 pending 卡，靠广播移除（#139）。
                self.broadcast_notify(notify);
                if let Some(store) = &self.store {
                    store
                        .resolve_permission_request(&id, reason, None)
                        .ignore_with_log("审批单结果落库");
                    PermissionRequest::resolve_card_by_request_id(&id, store, card);
                }
                if reason == "cancelled" {
                    self.record_approval_event(&req.session_id, "permission.resolved", &id);
                    return AskResult::Cancelled;
                }
                // 超时无人应答：终态与卡片都已落 `timeout`，这里如实回 [`AskResult::Timeout`]，
                // 不冒充「用户拒绝」。既不写授权也不写抑制，因此同一 scope 下一轮可重新询问。
                return AskResult::Timeout;
            }
        };
        if outcome.is_some() {
            self.record_approval_event(&req.session_id, "permission.resolved", &id);
        }

        // 「本会话允许」：写入凭证（reply 路径已移除 pending，grant 从 removed 或此处补取）。
        if decision == Decision::AllowSession {
            let grant = removed.and_then(|p| p.grant).or_else(|| match need {
                Need::Fs { scope, .. } => Some(Grant::PathPrefix(canonical_grant_scope(scope))),
                Need::Exec => Some(Grant::Exec),
                Need::Env => Some(Grant::Env),
                Need::Mcp { server, tool } => Some(Grant::Mcp(server.clone(), tool.clone())),
            });
            if let Some(g) = grant {
                self.persist_grant(&req.session_id, &g, Some(&req.id));
                let mut grants = self.grants.lock_recover();
                let e = grants.entry(req.session_id.clone()).or_default();
                match g {
                    Grant::PathPrefix(p) => {
                        // 盘符根 / UNC 共享根不作为记忆前缀：批准一次「列 D:\」
                        // 不应让整个磁盘的读写在本会话内永久免问。
                        if !is_root_like(&p) && !e.paths.iter().any(|x| covers_path(&p, x)) {
                            e.paths.push(p);
                        }
                    }
                    Grant::Exec => e.exec = true,
                    Grant::Env => e.env = true,
                    Grant::Mcp(server, tool) => {
                        e.mcp.insert((server, tool));
                    }
                }
            }
        }
        AskResult::Decision(decision)
    }

    /// 客户端回复：按 requestId 投递裁定。未知/已结束的请求返回错误。
    ///
    /// 裁定成功后广播 `permission/resolved`（`reason=resolved`）：其它已连窗口的
    /// 授权卡此前只能停在「等待确认」，是 #139 的僵尸卡片来源。
    ///
    /// C3 轮次围栏：投递前校验回调所属轮次仍活跃（[`super::fence::deliver_or_block`]）；
    /// 失效轮次（已收尾/已取消）的裁定直接拒绝，不投进已关闭的投递缝。
    pub fn reply(&self, request_id: &str, decision: Decision) -> Result<()> {
        super::fence::deliver_or_block(self, request_id, decision)
    }

    /// 该会话是否已授权过此类操作（免打扰判定）。
    pub fn covers(&self, session_id: &str, need: &Need) -> bool {
        let grants = self.grants.lock_recover();
        let Some(g) = grants.get(session_id) else {
            return false;
        };
        match need {
            Need::Fs { target, .. } => g.paths.iter().any(|p| covers_path(target, p)),
            Need::Exec => g.exec,
            Need::Env => g.env,
            Need::Mcp { server, tool } => g.mcp.iter().any(|(s, t)| s == server && t == tool),
        }
    }

    /// 授权记忆命中时返回 [`Approval::Auto`]（不打扰用户），否则 None。
    pub fn remembered(&self, session_id: &str, need: &Need) -> Option<Approval> {
        self.covers(session_id, need).then_some(Approval::Auto)
    }
}
