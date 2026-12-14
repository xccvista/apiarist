//! 知识深链纯函数测试：确定性拼接格式与唯一性。

use super::super::*;

#[test]
fn deep_links_are_stable_and_unique() {
    let snap = snapshot_link("p1", "s1", "snap-1");
    assert_eq!(snap, snapshot_link("p1", "s1", "snap-1"));
    assert_ne!(snap, snapshot_link("p1", "s1", "snap-2"));
    assert_ne!(snap, snapshot_link("p2", "s1", "snap-1"));
    let card = card_link("p1", "s1", "snap-1", "card-1");
    assert!(card.starts_with(&snap));
    assert_ne!(card, card_link("p1", "s1", "snap-1", "card-2"));
    assert!(card.ends_with("#card-card-1"));
}
