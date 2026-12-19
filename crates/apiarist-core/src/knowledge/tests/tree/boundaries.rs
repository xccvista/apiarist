use super::*;

#[test]
fn moves_keep_identity_and_reject_cycles_and_foreign_parents() {
    let f = Case::new();
    let a = f.node("范围");
    let b = f.node("格式");
    f.submit(f.revise(&a, &b, "新范围", "main"));
    let revision = f.view().revision;
    let project = f.store.create_project("B", None).unwrap();
    let spec = f.store.create_spec(&project.id, "需求 A").unwrap();
    let foreign = change(
        &f.store,
        &project.id,
        &spec.id,
        "other",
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
    for parent in [&a, &b, &foreign.id] {
        assert!(f
            .send("bad", f.request(f.revise(&b, parent, "bad", "main")))
            .is_err());
    }
    assert!(preview(&f.store, "default", &spec.id).is_err());
    let reopened = Store::open(&f.dir.join("apiarist.db")).unwrap();
    let tree = preview(&reopened, "default", &f.spec).unwrap();
    assert_eq!(tree.revision, revision);
    assert_eq!(tree.nodes[&a].revision, 2);
    assert_eq!(tree.nodes[&a].title, "新范围");
    assert_eq!(tree.nodes[&a].parent, Some(b));
    assert!(!format!("{tree:?}").contains("B_ONLY_74"));
}
#[test]
fn no_snapshot_keeps_drafts_and_only_user_can_adopt_once() {
    let f = Case::new();
    let p = proposal(&f.root, "十万行", Kind::Goal);
    let mut req = f.request(Change::Propose(p.clone()));
    req.actor = Actor::Model;
    let id = f.send("proposal", req).unwrap().id;
    let mut action = f.request(Change::Adopt(id.clone()));
    action.actor = Actor::Model;
    assert!(f.send("model", action.clone()).is_err());
    action.actor = Actor::User;
    let mut draft = p;
    draft.draft = true;
    let pending = f.submit(Change::Propose(draft));
    let untested = f.submit(Change::Propose(proposal(
        &f.root,
        "已验证",
        Kind::Observation {
            card: None,
            environment: "main".into(),
        },
    )));
    assert!(f
        .send("unproven", f.request(Change::Adopt(untested)))
        .is_err());
    assert!(f.send("late", action).is_err());
    assert!(f
        .send("draft", f.request(Change::Adopt(pending.clone())))
        .is_err());
    let action = f.request(Change::Adopt(id.clone()));
    let receipt = f.send("accept", action.clone()).unwrap();
    assert_eq!(f.send("accept", action).unwrap(), receipt);
    assert!(f
        .send("accept", f.request(Change::Withdraw(id.clone())))
        .is_err());
    let view = f.view();
    assert_eq!(view.goals, [id].into());
    assert!(view.facts.is_empty());
    assert_eq!(view.candidates[&pending].decision, Decision::Pending);
    assert!(f.store.list_kn_sources(&f.spec).unwrap().is_empty());
    assert!(list_verdicts(&f.store, "default", None).unwrap().is_empty());
}
#[test]
fn acceptance_checks_card_text_spec_finality_verdict_and_verified_origin() {
    let f = Case::new();
    let (snap, anchor, _) = f.freeze();
    let evidence = f.evidence("e", "body");
    for (status, origin, confirm) in [
        ("finalized", None, true),
        ("draft", Some(&anchor), true),
        ("finalized", Some(&anchor), false),
    ] {
        let c = add_card(&f.store, &snap, "old", "body", status, origin).unwrap();
        if confirm {
            decide_verdict(&f.store, &c.id, "confirmed", Some(&evidence), None, None).unwrap();
        }
        let p = proposal(
            &f.root,
            "body",
            Kind::Observation {
                card: Some(c.id),
                environment: "main".into(),
            },
        );
        let id = f.submit(Change::Propose(p.clone()));
        assert!(f.send("bad", f.request(Change::Adopt(id))).is_err());
        let mut bad = p;
        bad.text = "invented".into();
        assert!(f.send("wrong", f.request(Change::Propose(bad))).is_err());
    }
    let other = f.store.create_spec("default", "另一个").unwrap();
    let root = change(
        &f.store,
        "default",
        &other.id,
        "root",
        Request {
            baseline: 0,
            actor: Actor::User,
            change: Change::Create {
                parent: None,
                title: "订单导出".into(),
                environment: "main".into(),
            },
        },
    )
    .unwrap();
    let p = f.fact(&root.id, "body", &snap, &anchor, &evidence);
    assert!(change(
        &f.store,
        "default",
        &other.id,
        "alien",
        Request {
            baseline: 1,
            actor: Actor::User,
            change: Change::Propose(p)
        }
    )
    .is_err());
    assert!(f.view().facts.is_empty());
    assert_eq!(list_verdicts(&f.store, "default", None).unwrap().len(), 3);
}
#[test]
fn upgrade_from_v33_keeps_cards_and_failed_append_leaves_no_receipt() {
    let f = Case::new();
    let p = f.proven(&f.root, "旧结论", "old");
    f.store.conn().execute_batch("DROP TRIGGER kn_asset_invalidated;DROP TABLE kn_publish_receipts;DROP TABLE kn_release_assets;DROP TABLE kn_heads;DROP TABLE kn_releases;DROP TRIGGER kn_verdict_changed;DROP TABLE kn_tree_events;DROP TABLE kn_verdict_generations;DELETE FROM schema_version;INSERT INTO schema_version VALUES(33,'old');DELETE FROM schema_migrations WHERE version>=34;").unwrap();
    drop(f.store);
    let store = Store::open(&f.dir.join("apiarist.db")).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        crate::state::SCHEMA_VERSION
    );
    assert_eq!(
        store.get_kn_verdict(card(&p)).unwrap().unwrap().status,
        "confirmed"
    );
    store.conn().execute_batch("CREATE TEMP TRIGGER interrupt AFTER INSERT ON kn_tree_events BEGIN SELECT RAISE(ABORT,'interrupt'); END;").unwrap();
    let req = Request {
        baseline: 0,
        actor: Actor::User,
        change: Change::Create {
            parent: None,
            title: "根".into(),
            environment: "main".into(),
        },
    };
    assert!(change(&store, "default", &f.spec, "retry", req.clone()).is_err());
    let v = preview(&store, "default", &f.spec).unwrap();
    assert_eq!(v.revision, 0);
    assert!(v.candidates.is_empty());
    store
        .conn()
        .execute_batch("DROP TRIGGER interrupt")
        .unwrap();
    assert_eq!(
        change(&store, "default", &f.spec, "retry", req)
            .unwrap()
            .revision,
        1
    );
}
