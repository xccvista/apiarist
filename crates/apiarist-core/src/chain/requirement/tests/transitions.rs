//! 需求生命周期测试：终止归档、非法迁移、并发与只追加决定。

use super::{audit_details, decide_ok, decide_ok_result, get, new_req, revise_call, setup};
use crate::chain::requirement::*;

#[test]
fn terminate_requires_note_and_archive_requires_closed() {
    let (_dir, store) = setup();
    let r = new_req(&store, "终止");
    let r = decide_ok(&store, &r, "confirm", None);
    let r = decide_ok(&store, &r, "submit", None);
    let err = decide_ok_result(&store, &r, "terminate", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("提前终止必须填写原因"), "{err}");
    let r = decide_ok(&store, &r, "terminate", Some("范围取消"));
    assert_eq!(r.status, "closed");
    let detail = get(&store, &r.id).unwrap();
    assert_eq!(detail.rounds[0].status, "aborted", "终止不计作通过");
    let r = decide_ok(&store, &r, "archive", None);
    assert_eq!(r.status, "archived");

    let fresh = new_req(&store, "未终结归档");
    let err = decide_ok_result(&store, &fresh, "archive", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("当前状态"), "{err}");
    let terminated = decide_ok(&store, &fresh, "terminate", Some("直接取消"));
    assert_eq!(terminated.status, "closed");
    assert_eq!(
        get(&store, &terminated.id).unwrap().rounds[0].status,
        "aborted"
    );
}

#[test]
fn invalid_transitions_are_rejected_without_side_effects() {
    let (_dir, store) = setup();
    let r = new_req(&store, "非法迁移");
    for decision in ["submit", "accept", "return", "archive"] {
        let err = decide_ok_result(&store, &r, decision, Some("理由"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("当前状态"), "{decision}: {err}");
    }
    let detail = get(&store, &r.id).unwrap();
    assert_eq!(detail.requirement.status, "initiated");
    assert!(detail.decisions.is_empty());

    let r = decide_ok(&store, &r, "confirm", None);
    let err = decide_ok_result(&store, &r, "confirm", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("当前状态"), "{err}");
    let err = decide_ok_result(&store, &r, "return", Some("理由"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("当前状态"), "{err}");
    let err = decide(
        &store,
        &DecideInput {
            requirement_id: &r.id,
            decision: "revise",
            expected_revision: 1,
            expected_round: 1,
            channel: "inbox",
            note: None,
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("chain/requirement/revise"), "{err}");
    let err = decide(
        &store,
        &DecideInput {
            requirement_id: &r.id,
            decision: "submit",
            expected_revision: 1,
            expected_round: 1,
            channel: "bogus",
            note: None,
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("未知决定通道"), "{err}");
}

#[test]
fn optimistic_concurrency_reports_current_revision_round_and_status() {
    let (_dir, store) = setup();
    let r = new_req(&store, "并发");
    let r = decide_ok(&store, &r, "confirm", None);
    let before = get(&store, &r.id).unwrap().decisions.len();

    let err = decide(
        &store,
        &DecideInput {
            requirement_id: &r.id,
            decision: "submit",
            expected_revision: 9,
            expected_round: 1,
            channel: "inbox",
            note: None,
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("当前修订 1"), "{err}");
    assert!(err.contains("轮次 1"), "{err}");
    assert!(err.contains("进行中"), "{err}");
    let err = decide(
        &store,
        &DecideInput {
            requirement_id: &r.id,
            decision: "submit",
            expected_revision: 1,
            expected_round: 9,
            channel: "inbox",
            note: None,
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("轮次 1"), "{err}");
    let err = revise(
        &store,
        &ReviseInput {
            requirement_id: &r.id,
            mode: "scope_change",
            expected_revision: 9,
            expected_round: 1,
            channel: "inbox",
            goal: None,
            acceptance: Some("x"),
            note: None,
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("当前修订 1"), "{err}");

    let detail = get(&store, &r.id).unwrap();
    assert_eq!(detail.requirement.status, "in_progress");
    assert_eq!(detail.decisions.len(), before, "并发失败不追加决定");

    let r = decide_ok(&store, &r, "submit", None);
    let r = decide_ok(&store, &r, "return", Some("退回"));
    let (r2, _, _) = revise_call(&store, &r, "supplement", None).unwrap();
    assert_eq!(r2.current_round, 2);
    let err = decide(
        &store,
        &DecideInput {
            requirement_id: &r2.id,
            decision: "submit",
            expected_revision: 1,
            expected_round: 1,
            channel: "inbox",
            note: None,
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("轮次 2"), "旧轮次请求应回读最新轮次：{err}");
}

#[test]
fn decisions_are_append_only_with_actor_channel_and_payload() {
    let (_dir, store) = setup();
    let r = new_req(&store, "只追加");
    let (r, _) = decide(
        &store,
        &DecideInput {
            requirement_id: &r.id,
            decision: "confirm",
            expected_revision: 1,
            expected_round: 1,
            channel: "chat_card",
            note: Some("确认备注"),
        },
    )
    .unwrap();
    let (r, _) = decide(
        &store,
        &DecideInput {
            requirement_id: &r.id,
            decision: "submit",
            expected_revision: r.current_revision,
            expected_round: r.current_round,
            channel: "inbox",
            note: None,
        },
    )
    .unwrap();
    let detail = get(&store, &r.id).unwrap();
    assert_eq!(detail.decisions.len(), 2);
    let first = &detail.decisions[0];
    assert_eq!(first.decision, "confirm");
    assert_eq!(first.actor, "user");
    assert_eq!(first.actor_source, "default");
    assert_eq!(first.channel, "chat_card");
    assert_eq!(first.revision, 1);
    assert_eq!(first.round, 1);
    assert_eq!(first.payload.as_ref().unwrap()["note"], "确认备注");
    let second = &detail.decisions[1];
    assert_eq!(second.decision, "submit");
    assert_eq!(second.channel, "inbox");
    assert!(second.payload.is_none());
    assert_eq!(audit_details(&store, "chain.requirement.decide").len(), 2);
}
