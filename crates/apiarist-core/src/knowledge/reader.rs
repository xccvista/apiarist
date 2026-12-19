//! 仅由通过 initialize 的本机单用户连接调用。模型工具无此入口。
use super::publication::{Authority, Plan, Publications, Right, Stamp};
use super::tree::{self, Actor, Change, Decision, Request};
use crate::state::Store;
use anyhow::{ensure, Context, Result};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

struct Owner<'a>(&'a str, &'a str);
impl Authority for Owner<'_> {
    fn subject(&self) -> &str {
        "local-owner"
    }
    fn actor(&self) -> Actor {
        Actor::User
    }
    fn allows(&self, project: &str, spec: &str, right: Right<'_>) -> bool {
        project == self.0 && spec == self.1 && right != Right::Repair
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
enum Action {
    Current,
    Follow {
        node: String,
    },
    ExportPreview,
    Export {
        plan: Box<super::publication::ExportPlan>,
    },
    History {
        version: String,
    },
    Excerpt {
        stamp: Stamp,
        sentence: String,
        row: i64,
    },
    Review,
    Prepare,
    Intake {
        baseline: i64,
        selection: Box<tree::intake::Selection>,
    },
    Watch {
        baseline: i64,
        session: String,
        target: Option<tree::intake::Target>,
    },
    Change {
        key: String,
        baseline: i64,
        change: Box<Change>,
    },
    Publish {
        key: String,
        plan: Box<Plan>,
    },
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Query {
    project_id: String,
    spec_id: Option<String>,
    request: Action,
}

pub(crate) fn call(store: &Store, method: &str, params: &Value) -> Result<Value> {
    let Query {
        project_id: project,
        spec_id,
        request,
    } = serde_json::from_value(params.clone()).context("知识请求参数无效")?;
    let expected = match &request {
        Action::Export { .. }
        | Action::Intake { .. }
        | Action::Watch { .. }
        | Action::Change { .. } => "knowledge/reader/change",
        Action::Publish { .. } => "knowledge/reader/publish",
        _ => "knowledge/reader/get",
    };
    ensure!(method == expected, "知识操作与方法不符");
    let spec = match spec_id {
        Some(s) => s,
        None if matches!(request, Action::Current) => {
            let conn = store.conn();
            let id: Option<String> = conn
                .query_row(
                    "SELECT r.spec_id FROM kn_heads h JOIN kn_releases r
                 ON h.release_id=r.id AND h.project_id=r.project_id WHERE h.project_id=?1",
                    [&project],
                    |r| r.get(0),
                )
                .optional()?;
            match id {
                Some(s) => s,
                None => {
                    ensure!(
                        conn.query_row(
                            "SELECT EXISTS(SELECT 1 FROM projects WHERE id=?1 AND status='active')",
                            [&project],
                            |r| r.get::<_, bool>(0)
                        )?,
                        "知识不可用"
                    );
                    return Ok(json!({"projectId":project,"page":{"state":"empty"}}));
                }
            }
        }
        None => anyhow::bail!("请选择需求"),
    };
    let api = Publications {
        store,
        project: &project,
        spec: &spec,
        authority: &Owner(&project, &spec),
    };
    let page = match request {
        Action::ExportPreview => json!({"state":"exportPreview","plan":api.export_preview()?}),
        Action::Export { plan } => api.export(&plan)?,
        Action::Follow { node } => follow(store, &project, &spec, &node)?,
        Action::Current => match api.current(None)? {
            Some(c) => {
                json!({"state":"current","stamp":c.stamp,"previous":c.previous,"catalog":c.catalog})
            }
            None => json!({"state":"empty"}),
        },
        Action::History { version } => {
            let h = api.history(&version)?;
            json!({"state":"history","version":h.version,"previous":h.previous,"catalog":h.then,"valid":h.still_valid})
        }
        Action::Excerpt {
            stamp,
            sentence,
            row,
        } => {
            json!({"state":"excerpt","quote":api.excerpt(&stamp,&sentence,row)?,"stamp":stamp,"sentence":sentence,"row":row})
        }
        Action::Review => {
            let t = tree::preview(store, &project, &spec)?;
            let watches = tree::intake::watches(store, &project, &spec)?;
            let ignored: Vec<_> = t
                .candidates
                .iter()
                .filter(|(_, c)| c.decision == Decision::Ignored)
                .map(|(id, c)| json!({"id":id,"input":c.input,"origin":c.origin}))
                .collect();
            let items: Vec<_> = t
                .candidates
                .into_iter()
                .filter_map(|(id, c)| {
                    let action = match c.decision {
                        Decision::Pending => "Adopt",
                        Decision::Adopted => "Withdraw",
                        _ => return None,
                    };
                    Some(json!({"id":id,"action":action,"input":c.input,"origin":c.origin,"baseline":c.baseline}))
                })
                .collect();
            json!({"state":"review","watches":watches,"references":t.references,"redirects":t.redirects,"nodes":t.nodes,"revision":t.revision,"items":items,"ignored":ignored,"key":Uuid::new_v4().to_string()})
        }
        Action::Watch {
            baseline,
            session,
            target,
        } => {
            tree::intake::watch(store, &project, &spec, baseline, &session, target.as_ref())?;
            json!({"state":"watch","enabled":target.is_some()})
        }
        Action::Intake {
            baseline,
            selection,
        } => {
            let r = tree::intake::submit(store, &project, &spec, baseline, *selection)?;
            json!({"state":"changed","id":r.id,"revision":r.revision})
        }
        Action::Prepare => {
            json!({"state":"prepare","plan":api.prepare()?,"key":Uuid::new_v4().to_string()})
        }
        Action::Change {
            key,
            baseline,
            change,
        } => {
            let r = tree::change(
                store,
                &project,
                &spec,
                &key,
                Request {
                    baseline,
                    actor: Actor::User,
                    change: *change,
                },
            )?;
            json!({"state":"changed","id":r.id,"revision":r.revision})
        }
        Action::Publish { key, plan } => {
            let p = api.publish(&key, &plan)?;
            json!({"state":"published","id":p.id,"changed":p.changed})
        }
    };
    Ok(json!({"projectId":project,"specId":spec,"page":page}))
}

// 本机所有者可分别打开同项目的两份需求。引用只返回单个节点的公开句子。
fn follow(store: &Store, project: &str, spec: &str, node: &str) -> Result<Value> {
    use crate::state::knowledge_tree::Scope;
    let mut guard = store.conn();
    let tx = guard.transaction()?;
    let local = Scope {
        conn: &tx,
        project,
        spec,
    };
    local.active()?;
    let tree = local.load()?;
    let owner = tree.references.get(node).context("只读引用不可用")?;
    let remote = Scope {
        conn: &tx,
        project,
        spec: owner,
    };
    remote.active()?;
    let api = Publications {
        store,
        project,
        spec: owner,
        authority: &Owner(project, owner),
    };
    let current = api.current_on(&remote, None)?.context("来源未发布")?;
    let mut catalog = current.catalog;
    if !catalog.nodes.contains_key(node) {
        let source = remote.load()?;
        let choices = source.redirects.get(node).context("来源问题不可用")?;
        // 只返回沿旧链接可达的后继，不替用户建立新引用。
        let mut routes = std::collections::BTreeMap::new();
        let mut pending = vec![node];
        while let Some(id) = pending.pop() {
            if let Some(next) = source.redirects.get(id) {
                if routes.insert(id, next).is_none() {
                    pending.extend(next.iter().map(String::as_str));
                }
            }
        }
        return Ok(
            json!({"state":"redirect","owner":owner,"node":node,"choices":choices,"routes":routes}),
        );
    }
    catalog.nodes.retain(|id, _| id == node);
    catalog.gaps.retain(|id| id == node);
    catalog.sentences.retain(|_, s| s.node == node);
    // 依赖超出获准节点时省略整句，防止脱离限制使用。
    loop {
        let ids: std::collections::BTreeSet<_> = catalog.sentences.keys().cloned().collect();
        catalog.sentences.retain(|_, s| s.selected.is_subset(&ids));
        if ids.len() == catalog.sentences.len() {
            break;
        }
        catalog.gaps.insert(node.to_owned());
    }
    tx.commit()?;
    Ok(json!({"state":"reference","owner":owner,"stamp":current.stamp,"catalog":catalog}))
}
