//! 需求生命周期测试：状态迁移、退回补证与改范围。

use super::{decide_ok, decide_ok_result, get, new_req, revise_call, setup};
use crate::chain::requirement::*;

#[test]
fn full_lifecycle_moves_through_five_states() {
    let (_dir, store) = setup();
    let r = new_req(&store, "全流程");
    assert_eq!(r.status, "initiated");

    let r = decide_ok(&store, &r, "confirm", None);
    assert_eq!(r.status, "in_progress");
    let r = decide_ok(&store, &r, "submit", None);
    assert_eq!(r.status, "pending_acceptance");
    let detail = get(&store, &r.id).unwrap();
    assert_eq!(detail.rounds[0].status, "pending_acceptance");
    assert!(detail.rounds[0].submitted_at.is_some());
    assert!(detail.rounds[0].decided_at.is_none());

    let r = decide_ok(&store, &r, "accept", None);
    assert_eq!(r.status, "closed");
    let detail = get(&store, &r.id).unwrap();
    assert_eq!(detail.rounds[0].status, "accepted");
    assert!(detail.rounds[0].decided_at.is_some());

    let r = decide_ok(&store, &r, "archive", None);
    assert_eq!(r.status, "archived");
    assert_eq!((r.current_revision, r.current_round), (1, 1));
    assert_eq!(get(&store, &r.id).unwrap().decisions.len(), 4);
}

#[test]
fn return_requires_note_and_supplement_opens_next_round() {
    let (_dir, store) = setup();
    let r = new_req(&store, "退回补证");
    let r = decide_ok(&store, &r, "confirm", None);

    let err = revise_call(&store, &r, "supplement", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("尚未退回"), "{err}");

    let r = decide_ok(&store, &r, "submit", None);
    let err = decide(
        &store,
        &DecideInput {
            requirement_id: &r.id,
            decision: "return",
            expected_revision: r.current_revision,
            expected_round: r.current_round,
            channel: "inbox",
            note: Some("  "),
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("退回必须填写理由"), "{err}");

    let r = decide_ok(&store, &r, "return", Some("验收不通过：缺样例"));
    assert_eq!(r.status, "in_progress");
    let detail = get(&store, &r.id).unwrap();
    assert_eq!(detail.rounds[0].status, "returned");
    let last = detail.decisions.last().unwrap();
    assert_eq!(last.decision, "return");
    assert_eq!(last.payload.as_ref().unwrap()["note"], "验收不通过：缺样例");

    let err = decide_ok_result(&store, &r, "submit", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("不能提交验收"), "{err}");

    let (r2, rev, round) = revise_call(&store, &r, "supplement", None).unwrap();
    assert_eq!((rev, round), (1, 2));
    assert_eq!(r2.status, "in_progress");
    assert_eq!((r2.current_revision, r2.current_round), (1, 2));
    let detail = get(&store, &r2.id).unwrap();
    assert_eq!(detail.rounds.len(), 2);
    assert_eq!(detail.rounds[1].round, 2);
    assert_eq!(detail.rounds[1].revision, 1);
    assert_eq!(detail.rounds[1].status, "open");

    let r3 = decide_ok(&store, &r2, "submit", None);
    assert_eq!(r3.status, "pending_acceptance");
    let detail = get(&store, &r3.id).unwrap();
    assert_eq!(detail.rounds[1].status, "pending_acceptance");
}

#[test]
fn scope_change_bumps_revision_and_round_together() {
    let (_dir, store) = setup();
    let r = new_req(&store, "改范围");
    let r = decide_ok(&store, &r, "confirm", None);
    let (r2, rev, round) = revise_call(&store, &r, "scope_change", Some("新验收")).unwrap();
    assert_eq!((rev, round), (2, 2));
    assert_eq!((r2.current_revision, r2.current_round), (2, 2));
    let detail = get(&store, &r2.id).unwrap();
    assert_eq!(detail.revisions.len(), 2);
    assert_eq!(detail.revisions[1].revision, 2);
    assert_eq!(detail.revisions[1].goal, "初始目标", "未提供的 goal 沿用");
    assert_eq!(detail.revisions[1].acceptance, "新验收");
    assert_eq!(detail.rounds[1].revision, 2);
    assert_eq!(detail.rounds[1].status, "open");

    let err = revise_call(&store, &r2, "scope_change", Some("新验收"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("未变化"), "{err}");

    let pending = new_req(&store, "待验收改范围");
    let pending = decide_ok(&store, &pending, "confirm", None);
    let pending = decide_ok(&store, &pending, "submit", None);
    let err = revise_call(&store, &pending, "scope_change", Some("x"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("待验收"), "{err}");
}
