use super::*;
use serde_json::Value;

#[test]
fn current_knowledge_survives_twenty_two_steps_and_restart() {
    replay(false);
}
#[test]
fn automatic_intake_survives_twenty_two_steps_and_restart() {
    replay(true);
}
fn replay(automatic: bool) {
    let mut f = Case::new();
    f.automatic = automatic;
    let scope = f.node("范围");
    let format = f.node("格式");
    let capacity = f.node("容量");
    let (snap, anchor, source) = f.freeze();
    let rows = [
        ("第一页", 1, true, true),
        ("第一页", 2, false, true),
        ("第二页", 3, true, true),
        ("第二页", 4, false, true),
        ("第二页", 5, true, false),
    ];
    let export = |all: bool| {
        rows.iter()
            .filter(|(page, _, allowed, matched)| {
                (*page == "第一页" || all) && *allowed && *matched
            })
            .map(|(_, id, _, _)| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    };
    let csv = "订单号,状态\n1,已付\n";
    let e01 = f.evidence("E01.csv", csv);
    assert_eq!(std::fs::read_to_string(f.dir.join("E01.csv")).unwrap(), csv);
    let e03 = f.evidence("E03", &export(false));
    let e10 = f.evidence("E10", &export(true));
    assert_eq!(export(false), "1");
    assert_eq!(export(true), "1,3");
    let mut page = String::new();
    let mut challenge = String::new();
    let mut fix = String::new();
    let mut original = String::new();
    let mut late = None;
    let fixture =
        include_str!("../../../../../../docs/design/tech/fixtures/knowledge-current-tree.jsonl");
    assert!(fixture.lines().count() >= 12);
    for (index, line) in fixture.lines().take(12).enumerate() {
        let row: Value = serde_json::from_str(line).unwrap();
        let step = index + 1;
        assert_eq!(row["step"], step);
        match step {
            1 => {
                f.adopt(f.fact(&format, "UTF-8 CSV", &snap, &anchor, &e01));
            }
            2 => {
                f.adopt(proposal(&scope, "all", Kind::Goal));
            }
            3 => {
                let p = f.fact(&scope, "page", &snap, &anchor, &e03);
                original = card(&p).into();
                page = f.adopt(p);
            }
            4 => {
                let id = f.submit(Change::Propose(proposal(
                    &scope,
                    "第二页漏单？",
                    Kind::Question,
                )));
                assert_eq!(f.view().candidates[&id].input.text, "第二页漏单？");
            }
            5 => {
                let mut req = f.request(Change::Propose(proposal(
                    &scope,
                    "修复",
                    Kind::Observation {
                        card: None,
                        environment: "main".into(),
                    },
                )));
                req.actor = Actor::Model;
                fix = f.send("model", req).unwrap().id;
            }
            6 => {
                f.store.update_kn_source(&source, "新方案").unwrap();
            }
            7 => {
                f.store
                    .lock_knowledge_snapshot("default", &f.spec, "user", None, true)
                    .unwrap();
            }
            8 => {
                let denied =
                    add_card(&f.store, &snap, "修复", "修复", "finalized", Some(&anchor)).unwrap();
                decide_verdict(&f.store, &denied.id, "rejected", Some(&e03), None, None).unwrap();
                f.submit(Change::Reject(fix.clone()));
                assert_eq!(
                    f.store.get_kn_verdict(&denied.id).unwrap().unwrap().status,
                    "rejected"
                );
            }
            9 => {
                let mut p = f.fact(&scope, "all", &snap, &anchor, &e10);
                if let Kind::Observation { environment, .. } = &mut p.kind {
                    *environment = "branch".into();
                }
                let id = f.submit(Change::Propose(p));
                assert!(f.send("branch", f.request(Change::Adopt(id))).is_err());
                late = Some(f.request(Change::Propose(proposal(&scope, "late", Kind::Goal))));
            }
            10 => {
                challenge = f.submit(Change::Propose(f.fact(&scope, "all", &snap, &anchor, &e10)));
                assert!(f
                    .send("conflict", f.request(Change::Adopt(challenge.clone())))
                    .is_err());
                f.submit(Change::Challenge(challenge.clone()));
            }
            11 => {
                f.submit(Change::CorrectEnvironment {
                    candidate: challenge.clone(),
                    environment: "experimental".into(),
                });
                assert_eq!(
                    f.store.get_kn_verdict(&original).unwrap().unwrap().status,
                    "confirmed"
                );
            }
            12 => {
                f.submit(f.revise(&scope, &f.root, "范围", "fixed"));
            }
            _ => unreachable!(),
        }
        let v = f.view();
        let fact = |node: &str| {
            v.facts
                .iter()
                .find(|id| v.candidates[*id].input.node == node)
                .map(|id| &v.candidates[id])
        };
        let evidence = |node: &str| {
            fact(node).map(|c| match c.proof.as_ref().unwrap().evidence.as_str() {
                e if e == e01 => "E01",
                e if e == e03 => "E03",
                _ => "unexpected",
            })
        };
        let status = if v.disputed.contains(&page) {
            "disputed"
        } else {
            fact(&scope).map_or("unknown", |c| c.input.value.as_str())
        };
        let goal = |node: &str| {
            v.goals
                .iter()
                .find(|id| v.candidates[*id].input.node == node)
                .map(|id| &v.candidates[id].input.value)
        };
        assert_eq!(
            json!({"scope":status,"scopeEvidence":evidence(&scope),"goal":goal(&scope),"formatEvidence":evidence(&format),"capacityGoal":goal(&capacity),"capacityVerified":fact(&capacity).is_some()}),
            row["expect"],
            "步骤 {step}"
        );
        assert_eq!(v.summaries[&f.root].contains(&page), status == "page");
        assert_eq!(
            v.unmet_goals.len(),
            usize::from(step >= 2),
            "跨页目标尚未满足"
        );
    }
    publication::continue_replay(
        &f,
        late.unwrap(),
        &scope,
        &format,
        &capacity,
        &e01,
        &export(true),
    );
    let f = super::resume::finish(f, &scope, &format, &capacity, &e01, &export(true));
    if automatic {
        let tree = f.view();
        assert_eq!(tree.candidates.len(), 11, "所有提案均走来源提取");
        assert!(tree
            .candidates
            .values()
            .all(|c| c.actor == Actor::Model && c.origin.is_some()));
    }
    f.submit(f.revise(&format, &f.root, "格式", "new encoder"));
    let v = f.view();
    assert!(v
        .facts
        .iter()
        .all(|id| v.candidates[id].input.node != format));
}
