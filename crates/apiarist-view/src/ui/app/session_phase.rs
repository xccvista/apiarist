//! 每会话阶段判定：原型中 `session.state` 属于会话自身，不属于当前选中项。
//!
//! 视图同一时刻只把一个会话的消息流接到主区，但**运行态**与**待裁定授权**都按
//! sessionId 归属：切走之后原会话仍可能在工作或等待裁定。这里把判定收敛成纯函数，
//! 供会话列分组、徽标、筛选与头部状态点共用，避免各处口径漂移。

use std::collections::HashSet;

use crate::permission_panel::PermissionItem;
use crate::ui::types::SessionPhase;
use crate::ApiaristView;

impl ApiaristView {
    /// 当前选中会话是否正在运行；`busy` 只是这一判断在渲染层的镜像。
    pub(crate) fn selected_running(&self) -> bool {
        self.selected
            .as_deref()
            .is_some_and(|id| self.run_sessions.contains(id))
    }
}

/// 判定单个会话当前呈现的阶段：授权请求优先于生成中（用户先要做决定）。
pub(crate) fn phase_for_session(
    session_id: &str,
    running: &HashSet<String>,
    permissions: &[PermissionItem],
) -> SessionPhase {
    if permissions.iter().any(|p| p.session_id == session_id) {
        SessionPhase::NeedsInput
    } else if running.contains(session_id) {
        SessionPhase::Working
    } else {
        SessionPhase::Idle
    }
}

#[cfg(test)]
mod tests {
    use crate::permission_panel::PermissionItem;
    use crate::ui::types::SessionPhase;
    use std::collections::HashSet;

    use super::phase_for_session;

    fn perm(session_id: &str, request_id: &str) -> PermissionItem {
        PermissionItem {
            request_id: request_id.into(),
            session_id: session_id.into(),
            kind: "exec".into(),
            summary: "summary".into(),
            detail: "detail".into(),
            scope: "once".into(),
        }
    }

    #[test]
    fn idle_without_runtime_state() {
        let running = HashSet::new();
        assert_eq!(phase_for_session("s1", &running, &[]), SessionPhase::Idle);
    }

    #[test]
    fn running_session_is_working() {
        let running = HashSet::from(["s1".to_string()]);
        assert_eq!(
            phase_for_session("s1", &running, &[]),
            SessionPhase::Working
        );
        assert_eq!(phase_for_session("s2", &running, &[]), SessionPhase::Idle);
    }

    #[test]
    fn pending_permission_wins_over_running() {
        let running = HashSet::from(["s1".to_string()]);
        let pending = vec![perm("s1", "r1")];
        assert_eq!(
            phase_for_session("s1", &running, &pending),
            SessionPhase::NeedsInput
        );
    }

    #[test]
    fn permission_of_other_session_does_not_leak() {
        let running = HashSet::new();
        let pending = vec![perm("s2", "r1")];
        assert_eq!(
            phase_for_session("s1", &running, &pending),
            SessionPhase::Idle
        );
        assert_eq!(
            phase_for_session("s2", &running, &pending),
            SessionPhase::NeedsInput
        );
    }

    #[test]
    fn multiple_sessions_can_be_in_different_phases() {
        let running = HashSet::from(["s2".to_string()]);
        let pending = vec![perm("s1", "r1")];
        assert_eq!(
            phase_for_session("s1", &running, &pending),
            SessionPhase::NeedsInput
        );
        assert_eq!(
            phase_for_session("s2", &running, &pending),
            SessionPhase::Working
        );
        assert_eq!(
            phase_for_session("s3", &running, &pending),
            SessionPhase::Idle
        );
    }
}
