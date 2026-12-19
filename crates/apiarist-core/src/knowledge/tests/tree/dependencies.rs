use super::*;

#[test]
fn alternatives_fall_back_then_remove_indirect_parent_summary() {
    let f = Case::new();
    let a = f.node("范围");
    let b = f.node("格式");
    let c = f.node("合并");
    let first = f.adopt(f.proven(&a, "相同范围", "one"));
    let second = f.adopt(f.proven(&a, "相同范围", "two"));
    let unrelated = f.adopt(f.proven(&b, "格式", "format"));
    let mut combined = f.proven(&c, "导出", "combined");
    combined.alternatives = vec![vec![first.clone(), unrelated.clone()]];
    assert!(f
        .send("mismatch", f.request(Change::Propose(combined.clone())))
        .is_err());
    combined.alternatives = vec![vec![first.clone(), second.clone()]];
    combined.trace = vec![unrelated.clone()];
    let middle = f.adopt(combined);
    let mut parent = f.proven(&f.root, "结果", "parent");
    parent.required = vec![middle.clone(), middle.clone()];
    let top = f.adopt(parent);
    assert_eq!(f.view().selected[&middle], [first.clone()].into());
    assert_eq!(f.view().selected[&top], [middle.clone()].into());
    f.submit(Change::Withdraw(unrelated));
    std::fs::write(f.dir.join("one"), "changed").unwrap();
    let v = f.view();
    assert_eq!(v.selected[&middle], [second.clone()].into());
    assert!(v.summaries[&f.root].contains(&top));
    f.submit(Change::Withdraw(second));
    let v = f.view();
    assert!(!v.summaries.contains_key(&f.root));
    assert!(v.gaps.contains(&middle) && v.gaps.contains(&top));
}
#[test]
fn withdrawing_adoption_never_restores_the_predecessor() {
    let f = Case::new();
    let old = f.adopt(f.proven(&f.root, "page", "old"));
    let mut new = f.proven(&f.root, "all", "new");
    new.replaces = Some(old.clone());
    let id = card(&new).to_owned();
    let active = f.adopt(new);
    assert_eq!(f.view().facts, [active.clone()].into());
    let request = f.request(Change::Withdraw(active));
    let r = f.send("withdraw", request.clone()).unwrap();
    assert_eq!(f.send("withdraw", request).unwrap(), r);
    let v = f.view();
    assert!(v.facts.is_empty());
    assert_eq!(v.candidates[&old].decision, Decision::Replaced);
    assert_eq!(
        f.store.get_kn_verdict(&id).unwrap().unwrap().status,
        "confirmed"
    );
}
#[test]
fn renewed_verdict_does_not_revive_old_adoption() {
    let f = Case::new();
    let p = f.proven(&f.root, "page", "e");
    let id = card(&p).to_owned();
    let adopted = f.adopt(p);
    let evidence = f.view().candidates[&adopted]
        .proof
        .clone()
        .unwrap()
        .evidence;
    decide_verdict(&f.store, &id, "unverified", None, None, None).unwrap();
    assert!(f.view().facts.is_empty());
    decide_verdict(&f.store, &id, "confirmed", Some(&evidence), None, None).unwrap();
    assert!(f.view().gaps.contains(&adopted));
}
