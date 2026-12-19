use super::*;
fn published() -> Case {
    let f = Case::new();
    f.adopt(f.proven(&f.root, "授权观察", "asset"));
    let api = f.publications();
    api.publish("publish", &api.prepare().unwrap()).unwrap();
    f
}
#[tokio::test]
async fn no_binding_permissions_or_space_means_no_disclosure() {
    let f = published();
    let mut sink = Sink::open(&f, None).await;
    for mode in ["none", "source", "budget"] {
        let mut g = grant(&f, &f.root);
        match mode {
            "source" => {
                g["sources"] = json!([]);
                sink.bind(g);
            }
            "budget" => {
                g["budgetBytes"] = json!(1);
                sink.bind(g);
            }
            _ => {}
        }
        sink.send().await.unwrap();
        let body = sink.received().to_string();
        for hidden in ["授权观察", "订单导出", "匹配订单", "当前知识"] {
            assert!(!body.contains(hidden), "{mode}");
        }
    }
}
#[tokio::test]
async fn rejects_wrong_scope_and_stale_switch_but_keeps_prior_references() {
    let f = published();
    let mut sink = Sink::open(&f, None).await;
    let request = sink.request(grant(&f, &f.root));
    let mut bad = request.clone();
    bad["projectId"] = json!("other");
    assert!(binding(&f.store, SET, &bad).is_err());
    binding(&f.store, SET, &request).unwrap();
    sink.send().await.unwrap();
    assert!(sink.received().to_string().contains("授权观察"));
    sink.bind(Value::Null);
    assert!(binding(&f.store, SET, &request).is_err());
    sink.send().await.unwrap();
    assert!(!sink.received().to_string().contains("授权观察"));
    assert_eq!(
        f.store
            .conn()
            .query_row(
                "SELECT revision FROM kn_delivery_attempts WHERE session_id=?1",
                [&sink.sid],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
}
#[tokio::test]
async fn endpoint_replacement_during_backoff_stops_second_post() {
    let f = published();
    let path = f.store.path_for_test();
    let mut sink = Sink::open(
        &f,
        Some(Box::new(move || {
            register(&Store::open(&path).unwrap(), "http://127.0.0.1:1")
        })),
    )
    .await;
    sink.bind(grant(&f, &f.root));
    assert!(sink
        .send()
        .await
        .unwrap_err()
        .to_string()
        .contains("接收端"));
    assert!(sink.received().to_string().contains("授权观察"));
    assert!(sink.rx.try_recv().is_err());
}
#[tokio::test]
async fn withdrawn_proof_during_backoff_removes_only_the_observation() {
    let f = published();
    let path = f.store.path_for_test();
    let asset = f
        .publications()
        .current(None)
        .unwrap()
        .unwrap()
        .catalog
        .sentences
        .values()
        .next()
        .unwrap()
        .proof
        .as_ref()
        .unwrap()
        .evidence
        .clone();
    let mut sink = Sink::open(
        &f,
        Some(Box::new(move || {
            assert!(Store::open(&path)
                .unwrap()
                .mark_asset_deleted(&asset, 1)
                .unwrap())
        })),
    )
    .await;
    sink.bind(grant(&f, &f.root));
    sink.send().await.unwrap();
    assert!(sink.received().to_string().contains("授权观察"));
    let retry = sink.received().to_string();
    assert!(!retry.contains("授权观察"));
    assert!(!retry.contains("匹配订单"));
}
#[test]
fn upgrading_v35_does_not_grant_existing_sessions() {
    let f = published();
    let sid = f
        .store
        .create_session("old", None, None, None, Some("default"), "main")
        .unwrap()
        .id;
    f.store.conn().execute_batch("DROP TABLE kn_delivery_attempts;DROP TABLE kn_bindings;DELETE FROM schema_version;INSERT INTO schema_version VALUES(35,'old');DELETE FROM schema_migrations WHERE version>=36;").unwrap();
    let path = f.store.path_for_test();
    drop(f.store);
    let store = Store::open(&path).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        crate::state::SCHEMA_VERSION
    );
    assert_eq!(revision(&store, &sid).unwrap(), None);
}

#[tokio::test]
async fn exact_budget_keeps_limits_but_one_byte_less_drops_everything() {
    use crate::knowledge::delivery::{BindingAtTurn, Delivery};
    let f = published();
    let sink = Sink::open(&f, None).await;
    let mut g = grant(&f, &f.root);
    let body =
        json!({"messages":[{"role":"user","content":"问"}],"max_tokens":32768,"model":"local"});
    let ep = sink.rt.models.get("sink").unwrap();
    let message_id = f.store.add_message(&sink.sid, "user", "问", None).unwrap();
    let prepare = |revision, window| {
        Delivery {
            store: &f.store,
            sid: &sink.sid,
            project: "default",
            binding: BindingAtTurn {
                revision,
                message_id,
            },
            endpoint: &ep,
            window,
        }
        .prepare(&body)
    };
    sink.bind(g.clone());
    let full = prepare(1, 131072).unwrap();
    assert!(full.to_string().contains("授权观察"));
    let bytes = full.to_string().len() - body.to_string().len();
    g["budgetBytes"] = json!(bytes);
    sink.bind(g.clone());
    assert_eq!(prepare(2, 131072).unwrap(), full);
    g["budgetBytes"] = json!(bytes - 1);
    sink.bind(g);
    assert_eq!(prepare(3, 131072).unwrap(), body);
    assert!(prepare(3, 32768).is_err());
}
#[tokio::test]
async fn missing_dependency_and_unrelated_source_cannot_grant_parent() {
    let f = Case::new();
    let child = f.node("受限分支");
    let id = f.adopt(f.proven(&child, "秘密依据", "hidden"));
    let mut top = f.proven(&f.root, "合并判断", "parent");
    top.required = vec![id];
    f.adopt(top);
    let api = f.publications();
    api.publish("p", &api.prepare().unwrap()).unwrap();
    let mut sink = Sink::open(&f, None).await;
    let mut g = grant(&f, &f.root);
    g["sources"] = json!(["foreign"]);
    assert!(binding(&f.store, SET, &sink.request(g)).is_err());
    let mut g = grant(&f, &f.root);
    let current = api.current(None).unwrap().unwrap();
    let (key, parent) = current
        .catalog
        .sentences
        .iter()
        .find(|(_, v)| v.node == f.root)
        .unwrap();
    g["sources"] = json!(std::iter::once(&parent.proof.as_ref().unwrap().evidence)
        .chain(parent.origins.iter().map(|o| &o.reference))
        .collect::<Vec<_>>());
    g["sentences"] = json!([key]);
    g["references"] = json!([]);
    sink.bind(g);
    sink.send().await.unwrap();
    let body = sink.received().to_string();
    for hidden in ["秘密依据", "受限分支", "合并判断", "当前知识"] {
        assert!(!body.contains(hidden));
    }
}
#[tokio::test]
async fn explicit_revocation_during_backoff_stops_retry() {
    let f = published();
    let path = f.store.path_for_test();
    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    let mut sink = Sink::open(
        &f,
        Some(Box::new(move || {
            binding(&Store::open(&path).unwrap(), SET, &rx.try_recv().unwrap()).unwrap();
        })),
    )
    .await;
    sink.bind(grant(&f, &f.root));
    tx.send(sink.request(Value::Null)).unwrap();
    assert!(sink
        .send()
        .await
        .unwrap_err()
        .to_string()
        .contains("绑定已变化"));
    assert!(sink.received().to_string().contains("授权观察"));
    assert!(sink.rx.try_recv().is_err());
}
#[tokio::test]
async fn switching_topics_changes_only_subsequent_requests() {
    let f = Case::new();
    let a = f.node("范围");
    let b = f.node("格式");
    f.adopt(f.proven(&a, "跨页", "a"));
    f.adopt(f.proven(&b, "格式限定", "b"));
    let api = f.publications();
    api.publish("p", &api.prepare().unwrap()).unwrap();
    let current = api.current(None).unwrap().unwrap();
    let mut sink = Sink::open(&f, None).await;
    for (node, expected, other) in [(&a, "跨页", "格式限定"), (&b, "格式限定", "跨页")]
    {
        let (key, line) = current
            .catalog
            .sentences
            .iter()
            .find(|(_, v)| &v.node == node)
            .unwrap();
        let mut g = grant(&f, node);
        g["references"] = json!([]);
        g["sentences"] = json!([key]);
        g["sources"] = json!(std::iter::once(&line.proof.as_ref().unwrap().evidence)
            .chain(line.origins.iter().map(|o| &o.reference))
            .collect::<Vec<_>>());
        sink.bind(g);
        sink.send().await.unwrap();
        let body = sink.received().to_string();
        assert!(body.contains(expected));
        assert!(!body.contains(other));
    }
    let counts:(i64,i64,i64)=f.store.conn().query_row("SELECT COUNT(DISTINCT revision),COUNT(DISTINCT message_id),COUNT(DISTINCT refs) FROM kn_delivery_attempts WHERE session_id=?1",[&sink.sid],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(counts, (2, 2, 2));
}
