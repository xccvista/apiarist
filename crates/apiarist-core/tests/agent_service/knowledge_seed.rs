//! 知识夹具：在真实 Store 上建立已发布目录、候选与撤回场景。

use super::harness::{Kernel, KEEP_TEXT, REVOKED_TEXT};
use apiarist_core::agent_service::{ExternalSpec, KnowledgeConfig, KnowledgeGrantDef};
use apiarist_core::knowledge::publication::{Authority, Publications, Right};
use apiarist_core::knowledge::tree::{change, preview, Actor, Change, Kind, Proposal, Request};
use apiarist_core::knowledge::{add_card, decide_verdict};
use apiarist_core::state::Store;
use serde_json::json;

pub struct SeededKnowledge {
    pub spec_id: String,
    pub node_id: String,
    pub revoked_candidate: String,
    pub keep_text: String,
    pub revoked_text: String,
}

struct LocalAuthority<'a>(&'a str);
impl Authority for LocalAuthority<'_> {
    fn subject(&self) -> &str {
        "user"
    }
    fn actor(&self) -> Actor {
        Actor::User
    }
    fn allows(&self, project: &str, _: &str, _: Right<'_>) -> bool {
        project == self.0
    }
}

fn submit_change(store: &Store, project: &str, spec: &str, action: Change) -> String {
    let baseline = preview(store, project, spec)
        .expect("知识树 preview")
        .revision;
    change(
        store,
        project,
        spec,
        &uuid::Uuid::new_v4().to_string(),
        Request {
            actor: Actor::User,
            baseline,
            change: action,
        },
    )
    .expect("知识树变更")
    .id
}

fn publish(store: &Store, project: &str, spec: &str) -> String {
    let authority = LocalAuthority(project);
    let api = Publications {
        store,
        project,
        spec,
        authority: &authority,
    };
    let plan = api.prepare().expect("准备发布");
    api.publish(&uuid::Uuid::new_v4().to_string(), &plan)
        .expect("发布知识")
        .id
}

struct SentenceSeed<'a> {
    node: &'a str,
    text: &'a str,
    aspect: &'a str,
    file_name: &'a str,
}

fn adopt_sentence(
    store: &Store,
    kernel: &Kernel,
    project: &str,
    spec: &str,
    seed: SentenceSeed<'_>,
) -> String {
    let SentenceSeed {
        node,
        text,
        aspect,
        file_name,
    } = seed;
    let source = store
        .create_kn_source(project, spec, &uuid::Uuid::new_v4().to_string(), None, text)
        .expect("创建知识来源");
    let snap = store
        .lock_knowledge_snapshot(project, spec, "user", None, true)
        .expect("冻结快照");
    let evidence_path = kernel.root.join("ws-alpha").join(file_name);
    std::fs::write(&evidence_path, text).expect("写证据文件");
    let asset = apiarist_core::assets::register(
        store,
        project,
        None,
        &evidence_path.to_string_lossy(),
        None,
        None,
        true,
    )
    .expect("登记证据资产")
    .id;
    let anchor = json!({
        "kind": "snapshot_doc",
        "refId": source.id,
        "docHash": source.content_hash,
        "quoteText": text,
        "quoteOffset": 0
    });
    let card =
        add_card(store, &snap.id, "观察", text, "finalized", Some(&anchor)).expect("创建知识卡");
    decide_verdict(store, &card.id, "confirmed", Some(&asset), None, None).expect("确认知识卡");
    let proposal = Proposal {
        node: node.into(),
        aspect: aspect.into(),
        value: aspect.into(),
        text: text.into(),
        limits: "仅限已授权项目".into(),
        kind: Kind::Observation {
            card: Some(card.id),
            environment: "main".into(),
        },
        draft: false,
        replaces: None,
        required: vec![],
        alternatives: vec![],
        trace: vec![],
    };
    let candidate = submit_change(store, project, spec, Change::Propose(proposal));
    submit_change(store, project, spec, Change::Adopt(candidate.clone()));
    candidate
}

/// 建立真实已发布知识：一个保留句 + 一个已撤销句；发布 v1，撤回后发布 v2。
pub fn seed_published_knowledge(store: &Store, kernel: &Kernel, project: &str) -> SeededKnowledge {
    let spec_id = store
        .create_spec(project, "对外接口契约")
        .expect("创建需求")
        .id;
    let root = submit_change(
        store,
        project,
        &spec_id,
        Change::Create {
            parent: None,
            title: "接口契约".into(),
            environment: "main".into(),
        },
    );
    let node_id = submit_change(
        store,
        project,
        &spec_id,
        Change::Create {
            parent: Some(root),
            title: "错误码与返回格式".into(),
            environment: "main".into(),
        },
    );
    let _keep_sentence = adopt_sentence(
        store,
        kernel,
        project,
        &spec_id,
        SentenceSeed {
            node: &node_id,
            text: KEEP_TEXT,
            aspect: "format",
            file_name: "evidence-keep.txt",
        },
    );
    let revoked_candidate = adopt_sentence(
        store,
        kernel,
        project,
        &spec_id,
        SentenceSeed {
            node: &node_id,
            text: REVOKED_TEXT,
            aspect: "legacy",
            file_name: "evidence-revoked.txt",
        },
    );
    let _version = publish(store, project, &spec_id);
    SeededKnowledge {
        spec_id,
        node_id,
        revoked_candidate,
        keep_text: KEEP_TEXT.into(),
        revoked_text: REVOKED_TEXT.into(),
    }
}

/// 撤回指定候选并发布新版本（旧句子从当前目录收窄）。
pub fn revoke_and_publish(store: &Store, project: &str, seeded: &SeededKnowledge) -> String {
    submit_change(
        store,
        project,
        &seeded.spec_id,
        Change::Withdraw(seeded.revoked_candidate.clone()),
    );
    publish(store, project, &seeded.spec_id)
}

pub fn knowledge_config(project: &str, spec_id: &str, node_id: &str) -> KnowledgeConfig {
    KnowledgeConfig {
        max_bytes: 32_000,
        external_specs: vec![ExternalSpec {
            project_id: project.into(),
            spec_id: spec_id.into(),
            nodes: vec![node_id.into()],
        }],
        grants: vec![KnowledgeGrantDef {
            reference: "contract-v1".into(),
            project_id: project.into(),
            spec_id: spec_id.into(),
            primary: node_id.into(),
            references: vec![],
            budget_bytes: 4000,
        }],
    }
}
