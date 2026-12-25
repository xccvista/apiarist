use super::*;
use crate::{
    knowledge::delivery::scope,
    state::{ScopeInput, TaskInput},
    worker::{ExecCtx, LlmWorker, WorkerBackend},
};
const SET_SCOPE: &str = "knowledge/scope/set";
pub(super) async fn compare(f: &Case, sink: &mut Sink, primary: &str, rows: &[Value]) {
    let store = &f.store;
    let sc = store
        .create_scope(ScopeInput {
            project_id: "default",
            name: "订单",
            mode: "custom",
            join_semantics: "all",
            max_tasks: 4,
            concurrency: 1,
            budget: &json!({}),
            source: "manual",
            notify_session: None,
            isolation: "none",
        })
        .unwrap();
    let create = |title: &str| {
        store
            .create_task(TaskInput {
                scope_id: &sc.id,
                title,
                description: Some("导出覆盖第二页吗？格式是什么？十万行验证过了吗？"),
                model: Some("local"),
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap()
    };
    let upstream = create("上游");
    let full = create("继承");
    let narrow = create("仅目标");
    let start = |id: &str| {
        assert!(store
            .start_task(id, chrono::Utc::now().timestamp_millis() + 600000, 600000)
            .unwrap())
    };
    store
        .add_task_deps(
            &sc.id,
            &[upstream.id.clone(), full.id.clone(), narrow.id.clone()],
            &[(0, 1), (0, 2)],
        )
        .unwrap();
    start(&upstream.id);
    assert!(store
        .submit_claim(&upstream.id, &json!({"text":"OLD_PAGE"}), &json!([]))
        .unwrap());
    store
        .append_ledger_entry(&sc.id, "correction", "OLD_FORMAT")
        .unwrap();
    let mut q = json!({"projectId":"default","scopeId":sc.id,"endpointId":"sink","model":"local"});
    let read = scope::call(store, "knowledge/scope/get", &q).unwrap();
    assert_eq!(read["revision"], 0);
    q["baseline"] = json!(0);
    q["receiver"] = read["receiver"].clone();
    q["grant"] = grant(f, primary);
    let goal = rows
        .iter()
        .find(|r| r["问题"] == "范围" && r["类型"] == "目标")
        .unwrap();
    q["taskSentences"] = json!({(narrow.id.clone()):["unauthorized"]});
    assert!(scope::call(store, SET_SCOPE, &q).is_err());
    q["taskSentences"] = json!({(narrow.id.clone()):[goal["引用"]]});
    assert_eq!(scope::call(store, SET_SCOPE, &q).unwrap()["revision"], 1);
    assert!(scope::call(store, SET_SCOPE, &q).is_err());
    let worker = LlmWorker::new(sink.rt.clone());
    for task in [&full, &narrow] {
        start(&task.id);
        let dir = f.dir.join(&task.id);
        std::fs::create_dir(&dir).unwrap();
        let session = store
            .create_session(
                "worker",
                None,
                Some("local"),
                dir.to_str(),
                Some("default"),
                "worker",
            )
            .unwrap();
        if task.id == full.id {
            let ep = sink.rt.models.get("sink").unwrap();
            assert!(scope::inherit(store, task, &session.id, &ep, "different").is_err());
            let mut late = task.clone();
            late.epoch += 1;
            let stale = store
                .create_session(
                    "late",
                    None,
                    Some("local"),
                    dir.to_str(),
                    Some("default"),
                    "worker",
                )
                .unwrap();
            let ctx = ExecCtx {
                worker_session: Some(&stale),
                upstream: "OLD_PAGE",
                work_dir: None,
            };
            assert!(worker.execute(&late, &sc, ctx).await.is_err());
            assert!(sink.rx.try_recv().is_err());
            let missing = ExecCtx {
                worker_session: None,
                upstream: "OLD_PAGE",
                work_dir: None,
            };
            assert!(worker.execute(task, &sc, missing).await.is_err());
            assert!(sink.rx.try_recv().is_err());
        }
        let ctx = ExecCtx {
            worker_session: Some(&session),
            upstream: "OLD_PAGE",
            work_dir: None,
        };
        worker.execute(task, &sc, ctx).await.unwrap();
        let received = sink.received();
        let text = received.to_string();
        for hidden in ["B_ONLY_74", "OLD_PAGE", "OLD_FORMAT"] {
            assert!(!text.contains(hidden));
        }
        let data = received["messages"][1]["content"].as_str().unwrap();
        let got: Vec<Value> = serde_json::from_str(&data[data.find('[').unwrap()..]).unwrap();
        if task.id == full.id {
            assert_eq!(got, rows);
        } else {
            assert_eq!(got.as_slice(), std::slice::from_ref(goal));
        }
        assert_eq!(received["max_tokens"], 32768);
        if f.automatic == std::env::var_os("APIARIST_K08_AUTO").is_some()
            && std::env::var_os("APIARIST_K05_CAPTURE").is_some()
        {
            let dir =
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/k07-replay");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join(format!("{}.json", task.title)),
                json!(got).to_string(),
            )
            .unwrap();
        }
    }
    assert!(store
        .submit_claim(&full.id, &json!({"text":"prior"}), &json!([]))
        .unwrap());
    let claimed = store.get_task(&full.id).unwrap().unwrap();
    let outcome = worker.verify(&claimed, &sc).await.unwrap();
    assert_eq!(
        outcome.verdict,
        crate::worker::VerifyVerdict::Pass,
        "核对应判通过，实际理由：{}",
        outcome.reason
    );
    let check = sink.received().to_string();
    assert!(check.contains("prior"));
    assert!(!check.contains("OLD_PAGE"));
    q["baseline"] = json!(1);
    q["grant"] = Value::Null;
    q["taskSentences"] = json!({});
    scope::call(store, SET_SCOPE, &q).unwrap();
    assert!(worker.verify(&claimed, &sc).await.is_err());
    assert!(sink.rx.try_recv().is_err());
}
