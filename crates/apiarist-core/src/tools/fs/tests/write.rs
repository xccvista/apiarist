//! fs 工具测试：写文件。

use super::super::*;

/// 审计行投影：(action, path, approval, hash_before, hash_after)。
type AuditRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);
use super::common::*;
use super::*;

#[tokio::test]
async fn write_file_archives_overwritten_content() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    let target = wd.join("note.txt");
    std::fs::write(&target, "old").unwrap();

    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(4);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: "s1",
        working_dir: wd.clone(),
        sandbox: Sandbox {
            workspaces_root: root.join("workspaces"),
            session_dirs: vec![wd.clone()],
            trash_root: root.join("trash"),
        },
        broker: &broker,
        out_tx: &out_tx,
        mcp: None,
        store: &store,
        audit_only: false,
        orch_task_id: None,
        orch_scope_id: None,
    };

    let out = execute(
        &env,
        &mut cancel_rx,
        "write_file",
        &json!({"path": "note.txt", "content": "new"}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
    assert!(out.output.contains("回收区"));

    // 审计：write + overwrite_snapshot 各一条，且带前后 hash / auto 批准。
    let conn = rusqlite::Connection::open(root.join("state").join("apiarist.db")).unwrap();
    let rows: Vec<AuditRow> = conn
        .prepare("SELECT action, path, approval, hash_before, hash_after FROM audit_events ORDER BY at, id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(rows.iter().any(|(a, p, ap, before, _)| {
        a == "overwrite_snapshot"
            && p.as_deref() == Some(target.to_string_lossy().as_ref())
            && ap.as_deref() == Some("auto")
            && before.as_deref() == Some(sha256_hex(b"old").as_str())
    }));
    assert!(rows.iter().any(|(a, p, ap, before, after)| {
        a == "write"
            && p.as_deref() == Some(target.to_string_lossy().as_ref())
            && ap.as_deref() == Some("auto")
            && before.as_deref() == Some(sha256_hex(b"old").as_str())
            && after.as_deref() == Some(sha256_hex(b"new").as_str())
    }));
    drop(conn);

    let trash_dir = root.join("trash").join("s1");
    let items: Vec<_> = std::fs::read_dir(&trash_dir).unwrap().collect();
    assert_eq!(items.len(), 1, "应只产生一个快照");
    let snapshot = items[0].as_ref().unwrap().path();
    assert_eq!(std::fs::read_to_string(snapshot).unwrap(), "old");

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn write_file_requires_content_but_allows_explicit_empty() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    let target = wd.join("note.txt");
    std::fs::write(&target, "old").unwrap();

    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(4);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: "s1",
        working_dir: wd.clone(),
        sandbox: Sandbox {
            workspaces_root: root.join("workspaces"),
            session_dirs: vec![wd.clone()],
            trash_root: root.join("trash"),
        },
        broker: &broker,
        out_tx: &out_tx,
        mcp: None,
        store: &store,
        audit_only: false,
        orch_task_id: None,
        orch_scope_id: None,
    };

    // 缺字段 → 报错且不碰原文件。
    let out = execute(
        &env,
        &mut cancel_rx,
        "write_file",
        &json!({"path": "note.txt"}),
    )
    .await;
    assert!(!out.ok);
    assert!(out.output.contains("缺少 content"), "{}", out.output);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");

    // 显式空串 → 允许清空。
    let out = execute(
        &env,
        &mut cancel_rx,
        "write_file",
        &json!({"path": "note.txt", "content": ""}),
    )
    .await;
    assert!(out.ok, "{}", out.output);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "");

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn write_file_same_content_makes_no_snapshot() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    std::fs::write(wd.join("note.txt"), "same").unwrap();

    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(4);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: "s1",
        working_dir: wd.clone(),
        sandbox: Sandbox {
            workspaces_root: root.join("workspaces"),
            session_dirs: vec![wd.clone()],
            trash_root: root.join("trash"),
        },
        broker: &broker,
        out_tx: &out_tx,
        mcp: None,
        store: &store,
        audit_only: false,
        orch_task_id: None,
        orch_scope_id: None,
    };

    let out = execute(
        &env,
        &mut cancel_rx,
        "write_file",
        &json!({"path": "note.txt", "content": "same"}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert!(!root.join("trash").exists(), "内容未变不应产生回收区写入");

    std::fs::remove_dir_all(&root).ok();
}

/// 共享路径被其他会话持有写意图时，write_file 必须拒绝且不碰文件。
#[tokio::test]
async fn write_file_rejects_shared_path_held_by_other_session() {
    let root = std::fs::canonicalize(temp_root()).unwrap();
    let wd = root.join("wd");
    let shared = root.join("shared");
    std::fs::create_dir_all(&wd).unwrap();
    std::fs::create_dir_all(&shared).unwrap();
    let target = shared.join("report.md");
    std::fs::write(&target, "old").unwrap();

    let broker = Broker::new();
    let store = temp_store(&root);
    let held = store
        .claim_write_intent("s2", target.to_str().unwrap(), None, None)
        .unwrap();
    assert!(matches!(held, WriteIntentClaim::Granted(_)));

    let (out_tx, mut out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: "s1",
        working_dir: wd.clone(),
        sandbox: Sandbox {
            workspaces_root: root.join("workspaces"),
            session_dirs: vec![wd.clone()],
            trash_root: root.join("trash"),
        },
        broker: &broker,
        out_tx: &out_tx,
        mcp: None,
        store: &store,
        audit_only: false,
        orch_task_id: None,
        orch_scope_id: None,
    };

    let args = json!({"path": target.to_str().unwrap(), "content": "new"});
    let fut = execute(&env, &mut cancel_rx, "write_file", &args);
    tokio::pin!(fut);
    // 目录外写入先请求授权；批准后进入写意图仲裁。
    let frame = tokio::select! {
        out = &mut fut => panic!("应先发起授权请求：{}", out.output),
        f = out_rx.recv() => f.expect("应收到 permission/request"),
    };
    let v: Value = serde_json::from_str(&frame).unwrap();
    broker
        .reply(
            v["params"]["requestId"].as_str().unwrap(),
            Decision::AllowOnce,
        )
        .unwrap();
    let out = fut.await;

    assert!(!out.ok, "冲突写入应失败");
    assert!(out.output.contains("写入冲突"), "{}", out.output);
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "old",
        "冲突时不得覆盖"
    );
    assert!(
        store
            .list_write_intents(Some(target.to_str().unwrap()), Some("pending"), 10)
            .unwrap()
            .iter()
            .all(|r| r.session_id == "s2"),
        "不应为 s1 留下 pending 意图"
    );

    std::fs::remove_dir_all(&root).ok();
}
