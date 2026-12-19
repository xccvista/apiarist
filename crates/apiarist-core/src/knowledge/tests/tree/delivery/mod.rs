//! 真实 run_turn → HTTP → 本地 SSE；同一 Store 的 K05 回包只用于授权及断言。
use super::*;
use crate::{
    agent::{
        policy::{TurnPolicy, TurnRequest, TurnSampling},
        run_turn, AgentRuntime, ProviderOverrides,
    },
    knowledge::delivery::{binding, revision},
    mcp::McpRegistry,
    models::ModelManager,
    permission::Broker,
    state::EndpointInput,
    tool_profile::{EndpointCaps, ToolCallProfile},
};
use axum::{http::StatusCode, routing::post, Json, Router};
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::{mpsc, watch};
mod boundaries;
mod history;
mod intake;
mod worker;
const GET: &str = "knowledge/binding/get";
const SET: &str = "knowledge/binding/set";
fn register(store: &Store, url: &str) {
    store
        .upsert_endpoint(EndpointInput {
            id: "sink",
            name: "sink",
            base_url: url,
            api_kind: "openai",
            api_key_ref: None,
            models: &["local".into()],
            make_default: true,
        })
        .unwrap();
}
struct Sink {
    rt: Arc<AgentRuntime>,
    sid: String,
    rx: mpsc::UnboundedReceiver<Value>,
    server: tokio::task::JoinHandle<()>,
}
impl Drop for Sink {
    fn drop(&mut self) {
        self.server.abort();
    }
}
impl Sink {
    async fn open(f: &Case, fail: Option<Box<dyn FnOnce() + Send>>) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::unbounded_channel();
        let hook = Arc::new(std::sync::Mutex::new(fail));
        let receive = move |Json(body): Json<Value>| {
            let tx = tx.clone();
            let hook = hook.clone();
            async move {
                let review = body["messages"][0]["content"]
                    .as_str()
                    .is_some_and(|s| s.contains("独立的语义核对器"));
                tx.send(body).unwrap();
                let action = hook.lock().unwrap().take();
                if let Some(action) = action {
                    action();
                    return (StatusCode::SERVICE_UNAVAILABLE, "busy");
                }
                if review {
                    return (StatusCode::OK,"data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"verdict\\\":\\\"pass\\\"}\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n");
                }
                let reply="data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                (StatusCode::OK, reply)
            }
        };
        let router = Router::new().route("/chat/completions", post(receive));
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let store = Arc::new(Store::open(&f.store.path_for_test()).unwrap());
        register(&store, &url);
        let sid = store
            .create_session(
                "接收测试",
                Some("sink"),
                Some("local"),
                None,
                Some("default"),
                "main",
            )
            .unwrap()
            .id;
        let broker = Arc::new(Broker::with_store(store.clone()));
        let models = Arc::new(ModelManager::new(store.clone()));
        let mcp = Arc::new(McpRegistry::with_store(
            vec![],
            broker.clone(),
            Some(store.clone()),
        ));
        let mut settings = ProviderOverrides::default();
        settings.windows.insert("sink".into(), 262144);
        let rt = AgentRuntime::new(store, models, broker, mcp, settings);
        Self {
            rt,
            sid,
            rx,
            server,
        }
    }
    fn request(&self, grant: Value) -> Value {
        let p = json!({"sessionId":self.sid,"projectId":"default"});
        let v = binding(&self.rt.store, GET, &p).unwrap();
        json!({"sessionId":self.sid,"projectId":"default","baseline":v["revision"],"receiver":v["receiver"],"grant":grant})
    }
    fn bind(&self, grant: Value) {
        binding(&self.rt.store, SET, &self.request(grant)).unwrap();
    }
    async fn send(&self) -> anyhow::Result<()> {
        let rt = &self.rt;
        let sid = &self.sid;
        let session = rt.store.get_session(sid)?.unwrap();
        let ep = rt.models.get("sink")?;
        let binding_revision = revision(&rt.store, sid)?;
        let message_id = rt.store.add_message(
            sid,
            "user",
            "导出覆盖第二页吗？格式是什么？十万行验证过了吗？",
            None,
        )?;
        let (tx, _rx) = mpsc::channel(32);
        let (_cancel, mut rx) = watch::channel(false);
        let req = TurnRequest {
            session_id: sid,
            session: &session,
            endpoint: &ep,
            model: "local",
            api_key: None,
            system_prompt: "test",
            binding_revision: binding_revision.map(|revision| {
                crate::knowledge::delivery::BindingAtTurn {
                    revision,
                    message_id,
                }
            }),
            caps: EndpointCaps {
                profile: ToolCallProfile::Generic,
                vision: false,
            },
            sampling: TurnSampling {
                temperature: None,
                max_tokens: 32768,
                reasoning_effort: None,
                max_context_messages: 32,
                compact_threshold_pct: 80,
            },
            policy: TurnPolicy {
                audit_only: false,
                deny_tools: &[],
                out_tx: &tx,
                orch_task_id: None,
                orch_scope_id: None,
                max_rounds: 2,
                tools_enabled: true,
            },
        };
        let outcome = run_turn(rt, req, &mut rx).await?;
        assert_eq!(outcome.final_text, "ok");
        Ok(())
    }
    fn received(&mut self) -> Value {
        self.rx.try_recv().unwrap()
    }
}
fn grant(f: &Case, primary: &str) -> Value {
    let c = f.publications().current(None).unwrap().unwrap();
    let sentences = &c.catalog.sentences;
    let mut sources = Vec::new();
    for line in sentences.values() {
        if let Some(p) = &line.proof {
            sources.push(&p.evidence);
        }
        for o in &line.origins {
            sources.push(&o.reference);
        }
    }
    json!({"specId":f.spec,"stamp":c.stamp,"primary":primary,"references":c.catalog.nodes.keys().filter(|n|*n!=primary).collect::<Vec<_>>(),"sources":sources,"sentences":sentences.keys().collect::<Vec<_>>(),"budgetBytes":8192})
}
pub(super) fn replay(f: &Case, step: usize, page: &Value) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(replay_step(f, step, page));
}
async fn replay_step(f: &Case, step: usize, page: &Value) {
    let mut sink = Sink::open(f, None).await;
    let catalog = &page["page"]["catalog"];
    let node = |title: &str| {
        catalog["nodes"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, v)| v["title"] == title)
            .unwrap()
            .0
    };
    let mut g = grant(f, node("范围"));
    g["references"] = json!([node("格式"), node("容量")]);
    sink.bind(g);
    sink.send().await.unwrap();
    let body = sink.received();
    assert_eq!(body["max_tokens"], 32768);
    let text = body["messages"][1]["content"].as_str().unwrap();
    let rows: Vec<Value> = serde_json::from_str(&text[text.find('[').unwrap()..]).unwrap();
    assert!(rows
        .iter()
        .any(|s| s["关系"] == "只读参考" && s["正文"] == "UTF-8 CSV"));
    assert!(rows
        .iter()
        .any(|s| s["类型"] == "目标" && s["正文"] == "all"));
    assert_eq!(
        rows.iter()
            .any(|s| s["类型"] == "观察" && s["问题"] == "范围"),
        matches!(step, 13 | 17 | 22)
    );
    assert_eq!(
        rows.iter()
            .any(|r| r["问题"] == "容量" && r["类型"] == "目标" && r["正文"] == "100000"),
        step >= 21
    );
    assert!(!rows
        .iter()
        .any(|r| r["问题"] == "容量" && r["类型"] == "观察"));
    assert!(!body.to_string().contains("B_ONLY_74"));
    if step == 22 {
        worker::compare(f, &mut sink, node("范围"), &rows).await;
    }
    for row in &rows {
        let line = &catalog["sentences"][row["引用"].as_str().unwrap()];
        assert_eq!(line["text"], row["正文"]);
        assert_eq!(row["限制"], "仅有权的匹配订单");
    }
    assert_eq!(rows.len(), catalog["sentences"].as_object().unwrap().len());
    let (version, hash, refs): (String, String, String) = f
        .store
        .conn()
        .query_row(
            "SELECT version,effective_hash,refs FROM kn_delivery_attempts WHERE session_id=?1",
            [&sink.sid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        json!({"version":version,"effective_hash":hash}),
        page["page"]["stamp"]
    );
    assert!(!refs.contains("订单"));
    assert!(!text.contains("导出订单"));
    if f.automatic == std::env::var_os("APIARIST_K08_AUTO").is_some()
        && std::env::var_os("APIARIST_K05_CAPTURE").is_some()
    {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/k06-replay");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{step}.json")),json!({"version":version,"effective_hash":hash,"received":rows,"max_tokens":body["max_tokens"]}).to_string()).unwrap();
    }
}
