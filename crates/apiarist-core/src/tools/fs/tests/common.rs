//! fs 工具测试公共设施。

use super::super::*;
use super::*;
use crate::permission::{Broker, Decision};
use crate::state::Store;
use std::path::{Path, PathBuf};
use tokio::sync::{mpsc, watch};

pub(super) fn temp_root() -> PathBuf {
    let d = std::env::temp_dir().join(format!("apiarist-tools-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub(super) fn temp_store(root: &Path) -> Store {
    Store::open(&root.join("state").join("apiarist.db")).unwrap()
}

/// 发起一次门控，并从 out_rx 取出授权请求后按指定裁定回复。
/// 工具测试专用 ToolEnv 装配（收敛各用例重复的构造样板）。
pub(super) fn tool_env<'a>(
    root: &Path,
    wd: &Path,
    broker: &'a Broker,
    out_tx: &'a mpsc::Sender<String>,
    store: &'a Store,
    audit_only: bool,
) -> ToolEnv<'a> {
    ToolEnv {
        session_id: "s1",
        working_dir: wd.to_path_buf(),
        sandbox: Sandbox {
            workspaces_root: root.join("workspaces"),
            session_dirs: vec![wd.to_path_buf()],
            trash_root: root.join("trash"),
        },
        broker,
        out_tx,
        mcp: None,
        store,
        audit_only,
        orch_task_id: None,
        orch_scope_id: None,
    }
}

/// 一次工具测试的自给自足夹具：唯一 temp 根 + 工作目录 + store/broker/通道，
/// Drop 自动清理（RAII，规范 §5.2）。只留发送端：本夹具的用例都在目录内或
/// audit_only 下跑（gate_fs 直接放行、不发授权请求）；需要触碰授权请求的用例
/// 仿 write.rs 冲突用例自行内联构造通道。
pub(super) struct ToolFixture {
    pub root: PathBuf,
    pub wd: PathBuf,
    pub store: Store,
    pub broker: Broker,
    pub out_tx: mpsc::Sender<String>,
}

impl ToolFixture {
    pub(super) fn new() -> Self {
        let root = temp_root();
        let wd = root.join("wd");
        std::fs::create_dir_all(&wd).unwrap();
        let store = temp_store(&root);
        Self {
            root,
            wd,
            store,
            broker: Broker::new(),
            out_tx: mpsc::channel::<String>(8).0,
        }
    }
    pub(super) fn env(&self, audit_only: bool) -> ToolEnv<'_> {
        tool_env(
            &self.root,
            &self.wd,
            &self.broker,
            &self.out_tx,
            &self.store,
            audit_only,
        )
    }
}

impl Drop for ToolFixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

pub(super) async fn ask_fs<'a>(
    env: &ToolEnv<'a>,
    cancel_rx: &mut watch::Receiver<bool>,
    out_rx: &mut mpsc::Receiver<String>,
    target: &Path,
    write: bool,
    dir_op: bool,
    decision: Decision,
) -> Authz {
    let fut = gate_fs(env, cancel_rx, target, write, dir_op);
    tokio::pin!(fut);
    let frame = tokio::select! {
        _ = &mut fut => panic!("应在发起授权请求之前保持等待"),
        f = out_rx.recv() => f.expect("应收到 permission/request"),
    };
    let v: Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(v["method"], "permission/request");
    assert_eq!(v["params"]["kind"], "fs");
    assert_eq!(v["params"]["sessionId"], env.session_id);
    let rid = v["params"]["requestId"].as_str().unwrap();
    env.broker.reply(rid, decision).unwrap();
    fut.await.unwrap()
}
