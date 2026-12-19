use super::*;
use crate::knowledge::reader::call;
use serde_json::Value;

fn other_project(f: &Case) {
    let project = f.store.create_project("B", None).unwrap();
    let spec = f.store.create_spec(&project.id, "需求 A").unwrap();
    f.store
        .settings_set("ui.activeProject", &json!(project.id))
        .unwrap();
    change(
        &f.store,
        &project.id,
        &spec.id,
        "foreign",
        Request {
            baseline: 0,
            actor: Actor::User,
            change: Change::Create {
                parent: None,
                title: "订单导出".into(),
                environment: "B_ONLY_74".into(),
            },
        },
    )
    .unwrap();
    let read = |method: &str, req: Value| {
        call(
            &f.store,
            method,
            &json!({"projectId":project.id,"specId":spec.id,"request":req}),
        )
        .unwrap()
    };
    let preview = read("knowledge/reader/get", json!({"action":"prepare"}));
    read(
        "knowledge/reader/publish",
        json!({"action":"publish","key":preview["page"]["key"],"plan":preview["page"]["plan"]}),
    );
    let foreign = read("knowledge/reader/get", json!({"action":"current"}));
    assert!(foreign.to_string().contains("B_ONLY_74"));
    f.store
        .settings_set("ui.activeProject", &json!("default"))
        .unwrap();
    assert!(call(
        &f.store,
        "knowledge/reader/get",
        &json!({"projectId":"default","specId":spec.id,"request":{"action":"current"}})
    )
    .is_err());
}

pub(super) fn finish(
    mut f: Case,
    scope: &str,
    format: &str,
    capacity: &str,
    e01: &str,
    export: &str,
) -> Case {
    let fixture =
        include_str!("../../../../../../docs/design/tech/fixtures/knowledge-current-tree.jsonl");
    assert_eq!(fixture.lines().count(), 22);
    let mut e22 = String::new();
    for (index, line) in fixture.lines().enumerate().skip(18) {
        let step = index + 1;
        match step {
            19 => {} // publication::continue_replay 已回读第 13 步及其今日有效性
            20 => other_project(&f),
            21 => {
                f.adopt(proposal(capacity, "100000", Kind::Goal));
                let api = f.publications();
                api.publish("capacity", &api.prepare().unwrap()).unwrap();
            }
            22 => {
                let (snap, anchor, _) = f.freeze();
                e22 = f.evidence("E22", &format!("E22\n{export}"));
                let mut p = f.fact(scope, "all", &snap, &anchor, &e22);
                if let Kind::Observation { environment, .. } = &mut p.kind {
                    *environment = "fixed".into();
                }
                let v = f.view();
                p.replaces=v.candidates.iter().find(|(_,c)|c.input.node==scope && matches!(&c.input.kind,Kind::Observation{environment,..} if environment=="fixed") && c.decision==Decision::Adopted).map(|(id,_)|id.clone());
                f.adopt(p);
                let api = f.publications();
                let saved = api.publish("verified", &api.prepare().unwrap()).unwrap();
                let path = f.store.path_for_test();
                drop(f.store);
                f.store = Store::open(&path).unwrap();
                assert_eq!(
                    f.publications()
                        .current(None)
                        .unwrap()
                        .unwrap()
                        .stamp
                        .version,
                    saved.id
                );
            }
            _ => unreachable!(),
        }
        let current = f.publications().current(None).unwrap().unwrap();
        let catalog = &current.catalog;
        assert!(!json!(catalog).to_string().contains("B_ONLY_74"));
        let get = |node: &str, goal: bool| {
            catalog
                .sentences
                .values()
                .find(|s| s.node == node && matches!(s.kind, Kind::Goal) == goal)
        };
        let asset = |node: &str| {
            get(node, false).map(|s| match s.proof.as_ref().unwrap().evidence.as_str() {
                e if e == e01 => "E01",
                e if e == e22 => "E22",
                _ => "unexpected",
            })
        };
        let actual = json!({"scope":get(scope,false).map_or("unknown",|s|s.value.as_str()),"scopeEvidence":asset(scope),"goal":get(scope,true).map(|s|&s.value),"formatEvidence":asset(format),"capacityGoal":get(capacity,true).map(|s|s.value.parse::<u32>().unwrap()),"capacityVerified":get(capacity,false).is_some()});
        let expected: Value = serde_json::from_str(line).unwrap();
        assert_eq!(expected["step"], step);
        assert_eq!(actual, expected["expect"]);
        if step != 19 {
            reader::capture(&f, step, json!({"action":"current"}), catalog);
        }
    }
    f
}
