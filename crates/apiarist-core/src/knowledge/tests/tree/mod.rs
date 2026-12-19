//! K03 真实 Store 夹具。独立登记证据文件，预期值只在断言侧读取。
use super::*;
use crate::knowledge::tree::*;
use serde_json::json;
mod boundaries;
mod delivery;
mod dependencies;
mod export;
mod intake;
mod publication;
mod reader;
mod recovery;
mod replay;
mod resume;
mod sharing;

use crate::knowledge::publication::{Authority, Phase, Publications, Right};
struct LocalUser;
impl Authority for LocalUser {
    fn subject(&self) -> &str {
        "user"
    }
    fn actor(&self) -> Actor {
        Actor::User
    }
    fn allows(&self, project: &str, _: &str, _: Right<'_>) -> bool {
        project == "default"
    }
}
fn releases<'a>(store: &'a Store, spec: &'a str) -> Publications<'a> {
    Publications {
        store,
        project: "default",
        spec,
        authority: &LocalUser,
    }
}
impl Case {
    fn publications(&self) -> Publications<'_> {
        releases(&self.store, &self.spec)
    }
    fn directory(&self) -> std::path::PathBuf {
        self.dir
            .join("knowledge-releases")
            .join(crate::state::sha256_hex(b"default"))
    }
}

struct Case {
    automatic: bool,
    store: Store,
    dir: crate::testkit::TempDir,
    spec: String,
    root: String,
}
impl Case {
    fn new() -> Self {
        let (dir, store, spec) = setup();
        let mut f = Self {
            automatic: false,
            store,
            dir,
            spec,
            root: String::new(),
        };
        f.root = f.submit(Change::Create {
            parent: None,
            title: "订单导出".into(),
            environment: "main".into(),
        });
        f
    }
    fn view(&self) -> Preview {
        preview(&self.store, "default", &self.spec).unwrap()
    }
    fn request(&self, change: Change) -> Request {
        Request {
            actor: Actor::User,
            baseline: self.view().revision,
            change,
        }
    }
    fn send(&self, key: &str, r: Request) -> anyhow::Result<Receipt> {
        if self.automatic {
            if let Change::Propose(p) = &r.change {
                return self.extract(p, r.baseline);
            }
        }
        change(&self.store, "default", &self.spec, key, r)
    }
    fn submit(&self, action: Change) -> String {
        self.send(&uuid::Uuid::new_v4().to_string(), self.request(action))
            .unwrap()
            .id
    }
    fn node(&self, title: &str) -> String {
        self.submit(Change::Create {
            parent: Some(self.root.clone()),
            title: title.into(),
            environment: "main".into(),
        })
    }
    fn revise(&self, id: &str, parent: &str, title: &str, env: &str) -> Change {
        Change::Revise {
            node: id.into(),
            parent: Some(parent.into()),
            title: title.into(),
            environment: env.into(),
        }
    }
    fn freeze(&self) -> (String, serde_json::Value, String) {
        let source = self
            .store
            .create_kn_source(
                "default",
                &self.spec,
                &uuid::Uuid::new_v4().to_string(),
                None,
                "导出订单",
            )
            .unwrap();
        let snap = self
            .store
            .lock_knowledge_snapshot("default", &self.spec, "user", None, true)
            .unwrap();
        (
            snap.id,
            json!({"kind":"snapshot_doc","refId":source.id,"docHash":source.content_hash,"quoteText":"导出订单","quoteOffset":0}),
            source.id,
        )
    }
    fn evidence(&self, name: &str, body: &str) -> String {
        let path = self.dir.join(name);
        std::fs::write(&path, body).unwrap();
        crate::assets::register(
            &self.store,
            "default",
            None,
            path.to_str().unwrap(),
            None,
            None,
            true,
        )
        .unwrap()
        .id
    }
    fn proven(&self, node: &str, text: &str, name: &str) -> Proposal {
        let (snap, anchor, _) = self.freeze();
        let asset = self.evidence(name, text);
        self.fact(node, text, &snap, &anchor, &asset)
    }
    fn fact(
        &self,
        node: &str,
        text: &str,
        snap: &str,
        anchor: &serde_json::Value,
        asset: &str,
    ) -> Proposal {
        let card = add_card(&self.store, snap, "观察", text, "finalized", Some(anchor)).unwrap();
        decide_verdict(&self.store, &card.id, "confirmed", Some(asset), None, None).unwrap();
        proposal(
            node,
            text,
            Kind::Observation {
                card: Some(card.id),
                environment: "main".into(),
            },
        )
    }
    fn adopt(&self, p: Proposal) -> String {
        let id = self.submit(Change::Propose(p));
        self.submit(Change::Adopt(id.clone()));
        id
    }
}
fn proposal(node: &str, text: &str, kind: Kind) -> Proposal {
    Proposal {
        node: node.into(),
        text: text.into(),
        value: text.into(),
        aspect: "default".into(),
        limits: "仅有权的匹配订单".into(),
        kind,
        draft: false,
        replaces: None,
        required: vec![],
        alternatives: vec![],
        trace: vec![],
    }
}
fn card(p: &Proposal) -> &str {
    match &p.kind {
        Kind::Observation { card: Some(id), .. } => id,
        _ => panic!("夹具需要卡片"),
    }
}
