use super::*;
use crate::knowledge::tree::intake::{self, Selection, Source, Target};
use crate::state::sha256_hex;

impl Case {
    fn session(&self) -> String {
        self.store
            .create_session("原话", None, None, None, Some("default"), "main")
            .unwrap()
            .id
    }
    fn target(&self) -> Target {
        Target {
            node: self.root.clone(),
            aspect: "范围".into(),
            limits: "仅授权".into(),
        }
    }
    fn message(&self, session: &str, text: &str) -> Selection {
        let id = self.store.add_message(session, "user", text, None).unwrap();
        Selection {
            target: self.target(),
            source: Source::Message {
                session: session.into(),
                id,
            },
            hash: sha256_hex(text.as_bytes()),
            truncated: false,
        }
    }
    fn take(&self, s: Selection) -> anyhow::Result<Receipt> {
        intake::submit(&self.store, "default", &self.spec, self.view().revision, s)
    }
    pub(super) fn extract(&self, p: &Proposal, baseline: i64) -> anyhow::Result<Receipt> {
        // 只生成合成来源。不给内核提供结论类型、取值、取代关系或预期结果。
        let source = match &p.kind {
            Kind::Observation {
                card: Some(id),
                environment,
            } => Source::Execution {
                card: id.clone(),
                environment: environment.clone(),
            },
            Kind::Observation { card: None, .. } => {
                let material = self.store.create_kn_source(
                    "default",
                    &self.spec,
                    "代码差异",
                    None,
                    &p.text,
                )?;
                Source::Code {
                    id: material.id,
                    line: 1,
                }
            }
            _ => {
                let body = if p.kind == Kind::Goal {
                    format!("目标：{}", p.text)
                } else {
                    p.text.clone()
                };
                let mut item = self.message(&self.session(), &body);
                item.target = Target {
                    node: p.node.clone(),
                    aspect: p.aspect.clone(),
                    limits: p.limits.clone(),
                };
                return intake::submit(&self.store, "default", &self.spec, baseline, item);
            }
        };
        intake::submit(
            &self.store,
            "default",
            &self.spec,
            baseline,
            Selection {
                source,
                target: Target {
                    node: p.node.clone(),
                    aspect: p.aspect.clone(),
                    limits: p.limits.clone(),
                },
                hash: sha256_hex(p.text.as_bytes()),
                truncated: false,
            },
        )
    }
}

mod inbox;
mod permissions;

#[test]
fn watch_collects_only_new_user_text_and_shares_manual_receipts() {
    let f = Case::new();
    let sid = f.session();
    let add = |role, text| f.store.add_message(&sid, role, text, None).unwrap();
    let old = add("user", "目标：旧");
    let watch = |enabled: bool| {
        intake::watch(
            &f.store,
            "default",
            &f.spec,
            f.view().revision,
            &sid,
            enabled.then(|| f.target()).as_ref(),
        )
        .unwrap()
    };
    let collect = |id| intake::on_message(&f.store, &sid, id).unwrap();
    watch(true);
    collect(old);
    collect(add("assistant", "目标：助手"));
    let item = f.message(&sid, "目标：新");
    let Source::Message { id, .. } = item.source else {
        unreachable!()
    };
    collect(id);
    collect(id);
    let receipt = f.take(item).unwrap();
    watch(false);
    collect(add("user", "目标：关闭后"));
    let tree = f.view();
    assert_eq!(tree.candidates.len(), 1);
    assert_eq!(tree.candidates[&receipt.id].input.text, "新");
    assert!(tree.goals.is_empty());
    f.submit(Change::Reject(receipt.id.clone()));
    let retry = Selection {
        target: f.target(),
        source: Source::Message { session: sid, id },
        hash: sha256_hex("目标：新".as_bytes()),
        truncated: false,
    };
    assert_eq!(f.take(retry).unwrap(), receipt);
    assert_eq!(
        f.view().candidates[&receipt.id].decision,
        Decision::Rejected
    );
}

#[test]
fn partial_decision_preserves_ignored_and_incomplete_items() {
    let f = Case::new();
    let sid = f.session();
    let a = f.take(f.message(&sid, "目标：第一项")).unwrap().id;
    let b = f.take(f.message(&sid, "变更：第二项")).unwrap().id;
    let mut truncated = f.message(&sid, "目标：不完整");
    truncated.truncated = true;
    let c = f.take(truncated).unwrap().id;
    f.submit(Change::Ignore(a.clone()));
    f.submit(Change::Adopt(b.clone()));
    assert_eq!(f.view().candidates[&a].decision, Decision::Ignored);
    f.submit(Change::Restore(a.clone()));
    let err = f
        .send("draft", f.request(Change::Adopt(c.clone())))
        .unwrap_err();
    assert!(err.to_string().contains("完整待审"));
    let tree = f.view();
    assert_eq!(tree.goals, [b].into());
    assert_eq!(tree.candidates[&a].decision, Decision::Pending);
    assert!(tree.candidates[&c].input.draft);
    assert!(f.publications().current(None).unwrap().is_none());
}

#[test]
fn excerpts_cannot_cross_nodes_or_certify_a_fix() {
    let f = Case::new();
    let other = f.node("别处");
    let doc = f
        .store
        .create_kn_source("default", &f.spec, "研究", None, "背景\n已修好")
        .unwrap();
    let item = || Selection {
        source: Source::Research {
            id: doc.id.clone(),
            line: 2,
        },
        target: f.target(),
        hash: doc.content_hash.clone(),
        truncated: false,
    };
    let id = f.take(item()).unwrap().id;
    assert_eq!(f.view().candidates[&id].input.text, "已修好");
    let mut wrong = item();
    wrong.target.node = other;
    assert!(f.take(wrong).unwrap_err().to_string().contains("其他归属"));
    let attempt = || {
        f.send("adopt", f.request(Change::Adopt(id.clone())))
            .unwrap_err()
            .to_string()
    };
    assert!(attempt().contains("无卡"));
    f.store.update_kn_source(&doc.id, "新版").unwrap();
    assert!(attempt().contains("换版"));
    assert!(f.view().facts.is_empty());
}
