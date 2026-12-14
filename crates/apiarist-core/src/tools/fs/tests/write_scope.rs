//! worker 写入边界：audit_only 执行态只允许写交付目录。

use super::common::*;
use super::*;
use crate::tools::auth::Authz;
use crate::tools::fs::gate_fs;

/// worker 执行态（audit_only）没有人类审批：越过交付目录的写入必须直接拒绝。
#[tokio::test]
async fn worker_write_outside_working_dir_is_denied() {
    let root = std::fs::canonicalize(temp_root()).unwrap();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    let outside = root.join("pollution.py");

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
        audit_only: true,
        orch_task_id: Some("t1"),
        orch_scope_id: Some("s1"),
    };

    let args = json!({"path": outside.to_str().unwrap(), "content": "x"});
    let out = execute(&env, &mut cancel_rx, "write_file", &args).await;

    assert!(!out.ok, "worker 越界写入必须失败");
    assert!(
        out.output.contains("只能写入本会话交付目录"),
        "{}",
        out.output
    );
    assert!(!outside.exists(), "越界路径不得落盘");

    std::fs::remove_dir_all(&root).ok();
}

/// 回归（2026-12-09 视觉走查派发实测）：worker 的交付目录就在 workspaces 根下
/// （`~/.apiarist/workspaces/<session-id>/`）。`is_other_session` 的第一分支是
/// 「落在 workspaces 根下即视为他会话」，依赖调用方先排除本会话目录——
/// audit_only 分支漏掉这一步时，worker 写自己的交付文件会被误判成越界，
/// 9 个走查任务的 write_file 全部被拒、轮次烧光。
#[tokio::test]
async fn worker_write_own_dir_under_workspaces_root_is_allowed() {
    let root = std::fs::canonicalize(temp_root()).unwrap();
    let workspaces = root.join("workspaces");
    let own = workspaces.join("s-own");
    let other = workspaces.join("s-other");
    for d in [&workspaces, &own, &other] {
        std::fs::create_dir_all(d).unwrap();
    }

    let store = temp_store(&root);
    let broker = Broker::new();
    let (out_tx, mut out_rx) = mpsc::channel::<String>(32);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: "s1",
        working_dir: own.clone(),
        sandbox: Sandbox {
            workspaces_root: workspaces.clone(),
            session_dirs: vec![own.clone(), other.clone()],
            trash_root: root.join("trash"),
        },
        broker: &broker,
        out_tx: &out_tx,
        mcp: None,
        store: &store,
        audit_only: true,
        orch_task_id: Some("t1"),
        orch_scope_id: Some("s1"),
    };

    // 写自己的交付目录（相对路径，生产形态）：必须成功落盘。
    let out = execute(
        &env,
        &mut cancel_rx,
        "write_file",
        &json!({"path": "00-scorecard.md", "content": "# 记分卡"}),
    )
    .await;
    assert!(
        out.ok,
        "worker 写自己 workspaces 根下的交付目录必须放行：{}",
        out.output
    );
    assert_eq!(
        std::fs::read_to_string(own.join("00-scorecard.md")).unwrap(),
        "# 记分卡"
    );

    // 写 workspaces 根下**其他**会话的目录：硬边界仍须拒绝。
    let auth = gate_fs(&env, &mut cancel_rx, &other.join("x.txt"), true, false)
        .await
        .unwrap();
    assert!(
        matches!(auth, Authz::Denied(_)),
        "同根下他会话目录仍是硬边界"
    );
    assert!(out_rx.try_recv().is_err(), "硬边界不得发授权请求");

    std::fs::remove_dir_all(&root).ok();
}

/// 交付目录结构化（isolation=none）：会话目录变成 `workspaces/<projectId>/<轮次目录>/`
/// 的两层嵌套。写边界判定全是前缀包含，嵌套不得破坏「本会话目录放行」。
#[tokio::test]
async fn worker_write_nested_round_dir_is_allowed() {
    let root = std::fs::canonicalize(temp_root()).unwrap();
    let workspaces = root.join("workspaces");
    let own = workspaces.join("p-1").join("20261209-133401-t001-走查");
    std::fs::create_dir_all(&own).unwrap();

    let store = temp_store(&root);
    let broker = Broker::new();
    let (out_tx, _out_rx) = mpsc::channel::<String>(32);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: "s1",
        working_dir: own.clone(),
        sandbox: Sandbox {
            workspaces_root: workspaces.clone(),
            session_dirs: vec![own.clone()],
            trash_root: root.join("trash"),
        },
        broker: &broker,
        out_tx: &out_tx,
        mcp: None,
        store: &store,
        audit_only: true,
        orch_task_id: Some("t1"),
        orch_scope_id: Some("s1"),
    };

    let out = execute(
        &env,
        &mut cancel_rx,
        "write_file",
        &json!({"path": "findings-01.md", "content": "# 发现"}),
    )
    .await;
    assert!(
        out.ok,
        "嵌套轮次目录（本会话交付目录）必须放行：{}",
        out.output
    );
    assert_eq!(
        std::fs::read_to_string(own.join("findings-01.md")).unwrap(),
        "# 发现"
    );

    std::fs::remove_dir_all(&root).ok();
}

/// 同项目**兄弟轮次目录**（上一轮/别的任务的交付）仍是硬边界：
/// 嵌套不改变「workspaces 根下非本会话目录即他会话」的判定。
#[tokio::test]
async fn worker_write_sibling_round_dir_is_denied() {
    let root = std::fs::canonicalize(temp_root()).unwrap();
    let workspaces = root.join("workspaces");
    let own = workspaces.join("p-1").join("20261209-133401-t002-走查");
    let sibling = workspaces.join("p-1").join("20261209-120000-t001-走查");
    for d in [&own, &sibling] {
        std::fs::create_dir_all(d).unwrap();
    }

    let store = temp_store(&root);
    let broker = Broker::new();
    let (out_tx, mut out_rx) = mpsc::channel::<String>(32);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: "s1",
        working_dir: own.clone(),
        sandbox: Sandbox {
            workspaces_root: workspaces.clone(),
            session_dirs: vec![own.clone(), sibling.clone()],
            trash_root: root.join("trash"),
        },
        broker: &broker,
        out_tx: &out_tx,
        mcp: None,
        store: &store,
        audit_only: true,
        orch_task_id: Some("t1"),
        orch_scope_id: Some("s1"),
    };

    let auth = gate_fs(&env, &mut cancel_rx, &sibling.join("x.txt"), true, false)
        .await
        .unwrap();
    assert!(
        matches!(auth, Authz::Denied(_)),
        "兄弟轮次目录（他会话交付）必须硬拒"
    );
    assert!(out_rx.try_recv().is_err(), "硬边界不得发授权请求");

    std::fs::remove_dir_all(&root).ok();
}
