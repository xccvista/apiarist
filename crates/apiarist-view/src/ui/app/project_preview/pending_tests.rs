//! 待复核列表状态机单测：撤回入口、失败提示、已撤回幂等提示与坏应答拒绝。

use super::pending::{PendingEntry, PendingList, PendingPhase};

fn entry(id: &str) -> PendingEntry {
    PendingEntry {
        id: id.into(),
        commit: "0123456789abcdef".into(),
        subject: "旧提交".into(),
        retained_at: 1,
    }
}

#[test]
fn pending_retract_requires_a_loaded_list() {
    let mut pending = PendingList::new();
    assert!(pending.take_retract("h1").is_none());
    assert_eq!(pending.hint, "请先查询待复核历史");
    assert!(pending.entries().is_empty());
}

#[test]
fn pending_retract_in_flight_is_not_reentered() {
    let mut pending = PendingList::new();
    assert!(pending.apply_loaded(0, Ok(vec![entry("h1")])));
    assert_eq!(pending.entries().len(), 1);

    let (_, id) = pending.take_retract("h1").unwrap();
    assert_eq!(id, "h1");
    assert!(matches!(pending.phase, PendingPhase::Retracting { .. }));
    assert!(pending.take_retract("h1").is_none());
    assert_eq!(pending.hint, "正在撤回，请稍候");
}

#[test]
fn pending_retract_result_replaces_the_list() {
    let mut pending = PendingList::new();
    assert!(pending.apply_loaded(0, Ok(vec![entry("h1")])));
    let (ticket, _) = pending.take_retract("h1").unwrap();

    assert!(pending.apply_retracted(ticket, Ok((1, Vec::new()))));

    assert!(pending.entries().is_empty());
    assert!(pending.hint.contains("已撤回 1 条"));
    assert!(pending.hint.contains("仍有 0 条待复核"));
    assert!(pending.hint_ok, "success hint uses the OK tone");
}

#[test]
fn pending_retract_of_already_retracted_entry_reports_it() {
    let mut pending = PendingList::new();
    assert!(pending.apply_loaded(0, Ok(vec![entry("h1"), entry("h2")])));
    let (ticket, _) = pending.take_retract("h1").unwrap();

    assert!(pending.apply_retracted(ticket, Ok((0, vec![entry("h2")]))));

    assert!(pending.hint.contains("已在此前撤回"), "{}", pending.hint);
    assert!(pending.hint.contains("仍有 1 条待复核"), "{}", pending.hint);
    assert_eq!(pending.entries(), &[entry("h2")]);
}

#[test]
fn pending_responses_missing_arrays_are_rejected() {
    use super::pending::{parse_entries, parse_retracted_response};
    use serde_json::json;

    let retract = parse_retracted_response(&json!({"pendingHistory": []})).unwrap_err();
    assert!(retract.contains("内核未返回撤回结果"), "{retract}");
    let status = parse_entries(&json!({"projectId": "a"})).unwrap_err();
    assert!(status.contains("内核未返回待复核列表"), "{status}");
}

#[test]
fn pending_retract_failure_keeps_a_clear_message() {
    let mut pending = PendingList::new();
    assert!(pending.apply_loaded(0, Ok(vec![entry("h1")])));
    let (ticket, _) = pending.take_retract("h1").unwrap();
    assert!(pending.apply_retracted(ticket, Err("网络中断".into())));
    assert!(matches!(
        pending.phase,
        PendingPhase::Failed { ref message } if message.contains("撤回失败：网络中断")
    ));
    assert!(pending.entries().is_empty());
}

#[test]
fn pending_reset_drops_inflight_result() {
    let mut pending = PendingList::new();
    assert!(pending.apply_loaded(0, Ok(vec![entry("h1")])));
    let (ticket, _) = pending.take_retract("h1").unwrap();
    pending.reset();
    assert!(!pending.apply_retracted(ticket, Ok((1, Vec::new()))));
    assert!(matches!(pending.phase, PendingPhase::Idle));
}
