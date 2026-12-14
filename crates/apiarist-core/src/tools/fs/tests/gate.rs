//! fs 工具测试：写路径授权门。

use super::super::*;
use super::common::*;
use super::*;

#[tokio::test]
async fn gate_fs_enforces_directory_and_session_boundaries() {
    let root = std::fs::canonicalize(temp_root()).unwrap();
    let wd = root.join("wd");
    let other = root.join("other");
    let outside = root.join("outside");
    let outside2 = root.join("outside2");
    let workspaces = root.join("workspaces");
    let auto_other = workspaces.join("s2");
    let sub = wd.join("sub");
    for d in [
        &wd,
        &other,
        &outside,
        &outside2,
        &workspaces,
        &auto_other,
        &sub,
    ] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(sub.join("a.txt"), "a").unwrap();
    std::fs::write(other.join("secret.txt"), "s").unwrap();
    std::fs::write(auto_other.join("x.txt"), "x").unwrap();
    std::fs::write(outside.join("o.txt"), "o").unwrap();

    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, mut out_rx) = mpsc::channel::<String>(32);
    let (cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: "s1",
        working_dir: wd.clone(),
        sandbox: Sandbox {
            workspaces_root: workspaces.clone(),
            session_dirs: vec![wd.clone(), other.clone()],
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

    // 1) 工作目录内：直接 Auto，不打扰用户。
    let auth = gate_fs(&env, &mut cancel_rx, &sub.join("a.txt"), true, false)
        .await
        .unwrap();
    assert!(matches!(auth, Authz::Allowed(Approval::Auto)));
    assert!(out_rx.try_recv().is_err(), "目录内不应产生授权请求");

    // 2) 读其他会话目录：不是硬边界，仍需授权；拒绝即 Denied。
    let auth = ask_fs(
        &env,
        &mut cancel_rx,
        &mut out_rx,
        &other.join("secret.txt"),
        false,
        false,
        Decision::Deny,
    )
    .await;
    assert!(matches!(auth, Authz::Denied(_)));

    // 3) 写其他会话目录：硬边界，直接 Denied 且不发请求。
    let auth = gate_fs(&env, &mut cancel_rx, &other.join("secret.txt"), true, false)
        .await
        .unwrap();
    assert!(matches!(auth, Authz::Denied(_)));
    assert!(out_rx.try_recv().is_err(), "硬边界不应发起授权请求");

    // 4) 自动分配根下的其他会话目录：同样硬拒绝。
    let auth = gate_fs(&env, &mut cancel_rx, &auto_other.join("x.txt"), true, false)
        .await
        .unwrap();
    assert!(matches!(auth, Authz::Denied(_)));
    assert!(out_rx.try_recv().is_err());

    // 5) 普通目录外读：允许本会话后记住路径前缀，再次访问直接 Auto。
    let auth = ask_fs(
        &env,
        &mut cancel_rx,
        &mut out_rx,
        &outside.join("o.txt"),
        false,
        false,
        Decision::AllowSession,
    )
    .await;
    assert!(matches!(auth, Authz::Allowed(Approval::AllowSession)));
    let auth = gate_fs(&env, &mut cancel_rx, &outside.join("o.txt"), false, false)
        .await
        .unwrap();
    assert!(matches!(auth, Authz::Allowed(Approval::Auto)));
    assert!(out_rx.try_recv().is_err(), "已记忆路径不应再次询问");

    // 6) 未记忆的另一个目录：授权等待期间取消 → Cancelled，不写记忆。
    let cancel_target = outside2.join("n.txt");
    let fut = gate_fs(&env, &mut cancel_rx, &cancel_target, true, false);
    tokio::pin!(fut);
    // gate_fs 是惰性的：必须与 out_rx 一起轮询，才会真正发出授权请求。
    let _frame = tokio::select! {
        _ = &mut fut => panic!("应在发起授权请求之前保持等待"),
        f = out_rx.recv() => f.expect("应收到授权请求"),
    };
    cancel_tx.send(true).unwrap();
    let auth = tokio::time::timeout(std::time::Duration::from_secs(3), &mut fut)
        .await
        .expect("取消未唤醒授权等待");
    assert!(matches!(auth.unwrap(), Authz::Cancelled));

    std::fs::remove_dir_all(&root).ok();
}

/// D1（决策 1）：worker 会话 fs 免审批的验收——目录外写入不发审批、直接成功，
/// 且每次工具调用落一条 `orch.worker.tool` 审计；跨会话硬边界仍生效。
#[tokio::test]
async fn audit_only_worker_skips_approval_and_records_audit() {
    let root = std::fs::canonicalize(temp_root()).unwrap();
    let wd = root.join("wd");
    let other = root.join("other");
    let outside = root.join("outside");
    for d in [&wd, &other, &outside] {
        std::fs::create_dir_all(d).unwrap();
    }

    let store = temp_store(&root);
    let session = store
        .create_session("worker: 审计测试", None, None, None, None, "worker")
        .unwrap();
    let broker = Broker::new();
    let (out_tx, mut out_rx) = mpsc::channel::<String>(32);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: session.id.as_str(),
        working_dir: wd.clone(),
        sandbox: Sandbox {
            workspaces_root: root.join("workspaces"),
            session_dirs: vec![wd.clone(), other.clone()],
            trash_root: root.join("trash"),
        },
        broker: &broker,
        out_tx: &out_tx,
        mcp: None,
        store: &store,
        audit_only: true,
        orch_task_id: Some("task-9"),
        orch_scope_id: Some("scope-9"),
    };

    // 目录外写入：默认档位要发授权请求；worker 模式直接成功且不发任何帧。
    // 目录内写入：worker 模式免审批直接成功，不发任何授权帧。
    let inside = wd.join("w.txt");
    let outcome = crate::tools::execute(
        &env,
        &mut cancel_rx,
        "write_file",
        &serde_json::json!({"path": "w.txt", "content": "worker 写入"}),
    )
    .await;
    assert!(
        outcome.ok,
        "worker 模式目录内写入应免审批：{}",
        outcome.output
    );
    assert_eq!(std::fs::read_to_string(&inside).unwrap(), "worker 写入");
    assert!(out_rx.try_recv().is_err(), "worker 模式不得发出授权请求");

    // 目录外写入：worker 没有人类审批环节，硬限制在交付目录内，直接拒绝。
    // （2026-12-08 试点实测：模型猜绝对路径会把文件写进主仓库根，必须拦。）
    let target = outside.join("w.txt");
    let outcome = crate::tools::execute(
        &env,
        &mut cancel_rx,
        "write_file",
        &serde_json::json!({"path": target.to_str().unwrap(), "content": "越界"}),
    )
    .await;
    assert!(!outcome.ok, "worker 越界写入必须拒绝");
    assert!(!target.exists(), "越界路径不得落盘");
    assert!(out_rx.try_recv().is_err(), "越界拒绝不得发授权请求");

    // 对价审计：一条 orch.worker.tool，detail 带工具/任务/scope/参数摘要/结果。
    let rows = store
        .list_audit_events(&crate::state::AuditFilter {
            session_id: Some(session.id.as_str()),
            action: Some("orch.worker.tool"),
            query: None,
            limit: 10,
            offset: 0,
        })
        .unwrap();
    assert_eq!(rows.len(), 2, "目录内成功与越界拒绝各一条 worker 工具审计");
    let ok_row = rows
        .iter()
        .find(|r| r.detail["result"] == "ok")
        .expect("目录内写入应有 ok 审计");
    assert_eq!(ok_row.detail["tool"], "write_file");
    assert_eq!(ok_row.detail["task_id"], "task-9");
    assert_eq!(ok_row.detail["scope_id"], "scope-9");
    assert!(ok_row.detail["args_excerpt"]
        .as_str()
        .unwrap()
        .contains("w.txt"));
    assert!(
        rows.iter().any(|r| r.detail["result"] == "err"),
        "越界拒绝应有一条 err 审计"
    );

    // 越界拒绝也留痕：一条 denied 审计（approval=denied，动作 write）。
    let denied_rows = store
        .list_audit_events(&crate::state::AuditFilter {
            session_id: Some(session.id.as_str()),
            action: Some("denied"),
            query: None,
            limit: 10,
            offset: 0,
        })
        .unwrap();
    assert_eq!(denied_rows.len(), 1, "越界写入应落一条 denied 审计");
    assert_eq!(denied_rows[0].detail["action"], "write");

    // 硬边界不豁免：写其他会话目录仍直接 Denied。
    let auth = gate_fs(&env, &mut cancel_rx, &other.join("x.txt"), true, false)
        .await
        .unwrap();
    assert!(matches!(auth, Authz::Denied(_)), "worker 不得越过硬边界");

    std::fs::remove_dir_all(&root).ok();
}
