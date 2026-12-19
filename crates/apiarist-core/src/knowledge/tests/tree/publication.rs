use super::*;
use serde_json::Value;
use std::cell::Cell;

pub(super) fn continue_replay(
    f: &Case,
    late: Request,
    scope: &str,
    format: &str,
    capacity: &str,
    e01: &str,
    export: &str,
) {
    let api = f.publications();
    assert!(api.current(None).unwrap().is_none());
    let (snap, anchor, _) = f.freeze();
    let evidence = |name: &str| f.evidence(name, &format!("{name}\n{export}"));
    let e13 = evidence("E13");
    let e17 = evidence("E17");
    assert_ne!(e13, e17);
    let make = |asset: &str| {
        let mut p = f.fact(scope, "all", &snap, &anchor, asset);
        if let Kind::Observation { environment, .. } = &mut p.kind {
            *environment = "fixed".into();
        }
        p
    };
    let p = make(&e13);
    let card13 = card(&p).to_owned();
    let id = f.submit(Change::Propose(p));
    let adopt = f.request(Change::Adopt(id.clone()));
    let first = f.send("adopt", adopt.clone()).unwrap();
    let plan = api.prepare().unwrap();
    let published = api.publish("publish", &plan).unwrap();
    let mut stamp = api.current(None).unwrap().unwrap().stamp;
    let row_id = plan.catalog.sentences[&id].origins[0].row;
    assert_eq!(api.excerpt(&stamp, &id, row_id).unwrap(), "导出订单");
    assert!(api.excerpt(&stamp, &id, -1).is_err());
    let fixture =
        include_str!("../../../../../../docs/design/tech/fixtures/knowledge-current-tree.jsonl");
    assert!(fixture.lines().count() >= 18);
    for (index, row) in fixture.lines().enumerate().skip(12).take(6) {
        let step = index + 1;
        match step {
            13 => assert_eq!(stamp.version, published.id),
            14 => {
                assert_eq!(f.send("adopt", adopt.clone()).unwrap(), first);
                assert_eq!(api.publish("publish", &plan).unwrap(), published);
            }
            15 => {
                decide_verdict(&f.store, &card13, "unverified", None, None, None).unwrap();
                assert!(api.current(Some(&stamp)).is_err());
                assert!(api.excerpt(&stamp, &id, row_id).is_err());
            }
            16 => assert!(f.send("late", late.clone()).is_err()),
            17 => {
                let mut p = make(&e17);
                p.replaces = Some(id.clone());
                f.adopt(p);
                assert!(!api
                    .current(None)
                    .unwrap()
                    .unwrap()
                    .catalog
                    .sentences
                    .values()
                    .any(|s| s.node == scope && s.proof.is_some()));
                let next = api.publish("second", &api.prepare().unwrap()).unwrap();
                assert_ne!(next.id, published.id);
                assert_eq!(api.publish("publish", &plan).unwrap(), published);
                assert_eq!(api.current(None).unwrap().unwrap().stamp.version, next.id);
                assert!(api.current(Some(&stamp)).is_err());
            }
            18 => {
                assert!(f.store.mark_asset_deleted(&e17, 1).unwrap());
                assert!(!f.store.mark_asset_tombstone(&e17, 2).unwrap());
            }
            _ => unreachable!(),
        }
        let current = api.current(None).unwrap().unwrap();
        if matches!(step, 15 | 18) {
            assert_eq!(current.stamp.version, stamp.version);
        }
        stamp = current.stamp;
        if matches!(step, 13 | 15 | 17 | 18) {
            reader::capture(f, step, json!({"action":"current"}), &current.catalog);
        }
        let sentences = &current.catalog.sentences;
        let get = |node: &str, goal: bool| {
            sentences
                .values()
                .find(|s| s.node == node && matches!(s.kind, Kind::Goal) == goal)
        };
        let asset = |node: &str| {
            get(node, false).map(|s| match s.proof.as_ref().unwrap().evidence.as_str() {
                e if e == e01 => "E01",
                e if e == e13 => "E13",
                e if e == e17 => "E17",
                _ => "unexpected",
            })
        };
        let value = |node: &str, goal: bool| get(node, goal).map(|s| s.value.as_str());
        if let Some(s) = get(scope, false) {
            assert_eq!(s.limits, "仅有权的匹配订单");
            assert_eq!(s.origins[0].snapshot, snap);
        }
        let actual = json!({"scope":value(scope,false).unwrap_or("unknown"),"scopeEvidence":asset(scope),"formatEvidence":asset(format),"goal":value(scope,true),"capacityGoal":value(capacity,true),"capacityVerified":get(capacity,false).is_some()});
        let expected: Value = serde_json::from_str(row).unwrap();
        assert_eq!(expected["step"], step);
        assert_eq!(actual, expected["expect"], "step {step}");
    }
    let past = api.history(&published.id).unwrap();
    assert_eq!(
        past.then.sentences[&id].proof.as_ref().unwrap().evidence,
        e13
    );
    assert!(!past.still_valid.contains(&id));
    reader::capture(
        f,
        19,
        json!({"action":"history","version":published.id}),
        &past.then,
    );
    assert_eq!(api.current(None).unwrap().unwrap().stamp, stamp);
    assert!(f.store.mark_asset_restored(&e17, "archived").unwrap());
    assert_eq!(api.current(None).unwrap().unwrap().stamp, stamp);
}

#[test]
fn no_op_conflicting_key_and_concurrent_same_base_are_distinct() {
    let f = Case::new();
    f.submit(Change::Propose(proposal(
        &f.root,
        "PRIVATE_DRAFT",
        Kind::Goal,
    )));
    let api = f.publications();
    let plan = api.prepare().unwrap();
    assert!(!serde_json::to_string(&plan)
        .unwrap()
        .contains("PRIVATE_DRAFT"));
    let other = Store::open(&f.store.path_for_test()).unwrap();
    let second = releases(&other, &f.spec);
    let result = api.publish_with("loser", &plan, |phase| {
        if phase == Phase::Staged {
            second.publish("winner", &plan)?;
        }
        Ok(())
    });
    assert!(result.is_err());
    let current = api.current(None).unwrap().unwrap();
    let next = api.prepare().unwrap();
    assert!(api.publish("winner", &next).is_err());
    let noop = api.publish("same", &next).unwrap();
    assert!(!noop.changed);
    assert_eq!(noop.id, current.stamp.version);
    let count: i64 = f
        .store
        .conn()
        .query_row("SELECT count(*) FROM kn_releases", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
}

struct Gate {
    actor: Actor,
    allowed: Cell<bool>,
}
impl Authority for Gate {
    fn subject(&self) -> &str {
        "user"
    }
    fn actor(&self) -> Actor {
        self.actor
    }
    fn allows(&self, _: &str, _: &str, right: Right<'_>) -> bool {
        !matches!(right, Right::Asset(_)) || self.allowed.get()
    }
}
#[test]
fn rechecks_permission_before_commit_receipt_and_history() {
    let f = Case::new();
    f.adopt(f.proven(&f.root, "all", "e"));
    let gate = Gate {
        actor: Actor::User,
        allowed: Cell::new(true),
    };
    let api = Publications {
        authority: &gate,
        ..f.publications()
    };
    let plan = api.prepare().unwrap();
    let result = api.publish_with("p", &plan, |phase| {
        if phase == Phase::Staged {
            gate.allowed.set(false);
        }
        Ok(())
    });
    assert!(result.is_err());
    assert!(api.current(None).unwrap().is_none());
    gate.allowed.set(true);
    let r = api.publish("p", &plan).unwrap();
    gate.allowed.set(false);
    assert!(api.current(None).is_err());
    assert!(api.history(&r.id).is_err());
    assert!(api.publish("p", &plan).is_err());
    let model = Gate {
        actor: Actor::Model,
        allowed: Cell::new(true),
    };
    assert!(Publications {
        authority: &model,
        ..f.publications()
    }
    .publish("p", &plan)
    .is_err());
    assert!(Publications {
        project: "other",
        ..f.publications()
    }
    .history(&r.id)
    .is_err());
}
#[test]
fn evidence_changed_during_staging_blocks_commit_and_same_value_does_not_revive() {
    let f = Case::new();
    let proposal = f.proven(&f.root, "all", "e");
    let card_id = card(&proposal).to_string();
    let id = f.adopt(proposal);
    let api = f.publications();
    let plan = api.prepare().unwrap();
    let evidence = &plan.catalog.sentences[&id].proof.as_ref().unwrap().evidence;
    let r = api.publish("first", &plan).unwrap();
    f.node("child");
    let next = api.prepare().unwrap();
    let result = api.publish_with("second", &next, |phase| {
        if phase == Phase::Staged {
            decide_verdict(&f.store, &card_id, "unverified", None, None, None)?;
        }
        Ok(())
    });
    assert!(result.is_err());
    decide_verdict(&f.store, &card_id, "confirmed", Some(evidence), None, None).unwrap();
    let v = api.current(None).unwrap().unwrap();
    assert_eq!(v.stamp.version, r.id);
    assert!(v.catalog.sentences.is_empty());
}
