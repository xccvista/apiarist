//! 交付目录结构化（isolation=none）：派发把 worker 会话绑到「时间戳-编号-slug」目录。
//!
//! 背景：非代码类任务的交付目录原先是不透明的 `workspaces/<session-uuid>/`，
//! 主会话无法按轮次追溯产物；现改为 `workspaces/<projectId>/<时间>-t<NNN>-<slug>/`。
//! 这里从派发链路验证三件事：绑定生效、编号推进、command 子任务不产生交付目录。

use super::{scope, setup, FakeWorker};
use crate::orchestrator::Orchestrator;
use crate::state::TaskInput;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[tokio::test]
async fn dispatch_binds_structured_delivery_dir_and_increments_index() {
    let (store, dir) = setup();
    let engine = Orchestrator::with_backend(store.clone(), Arc::new(FakeWorker));
    let sid = scope(&store, 60_000, 60_000);

    let dispatch = |title: &str, kind: &str, command: Option<&str>| {
        store
            .create_task(TaskInput {
                scope_id: &sid,
                title,
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind,
                command,
            })
            .unwrap()
    };
    let t1 = dispatch("走查-行业页", "llm", None);
    let t2 = dispatch("写报告", "llm", None);
    let t3 = dispatch("跑脚本", "command", Some("echo hi"));

    // 等三个任务都收敛（llm 走 FakeWorker verified；command 同样被 FakeWorker 接住）。
    for _ in 0..200 {
        engine.tick().unwrap();
        let s1 = store.get_task(&t1.id).unwrap().unwrap().status;
        let s2 = store.get_task(&t2.id).unwrap().unwrap().status;
        let s3 = store.get_task(&t3.id).unwrap().unwrap().status;
        let settled = [s1, s2, s3]
            .iter()
            .all(|s| s == "verified" || s == "failed");
        if settled {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    for t in [&t1, &t2, &t3] {
        let s = store.get_task(&t.id).unwrap().unwrap().status;
        assert!(
            ["verified", "failed"].contains(&s.as_str()),
            "任务 {} 应收敛，实际 {s}",
            t.id
        );
    }

    // 两个 llm 任务各绑一个结构化交付目录：编号推进、slug 来自标题。
    let root = dir.join("workspaces").join("default");
    let wd = |title: &str| -> PathBuf {
        let s = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|s| s.name == format!("worker: {title}"))
            .unwrap_or_else(|| panic!("缺少 worker 会话：{title}"));
        PathBuf::from(s.working_dir.expect("worker 会话应绑交付目录"))
    };
    let d1 = wd("走查-行业页");
    let d2 = wd("写报告");
    assert!(d1.starts_with(&root), "{} 应在项目根下", d1.display());
    assert!(d2.starts_with(&root), "{} 应在项目根下", d2.display());
    assert!(
        d1.file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("-t001-走查-行业页"),
        "{}",
        d1.display()
    );
    assert!(
        d2.file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("-t002-写报告"),
        "{}",
        d2.display()
    );
    assert!(d1.is_dir() && d2.is_dir(), "交付目录应已落盘");

    // command 子任务不建 worker 会话，也不产生交付目录：项目根下恰有两个轮次目录。
    assert!(
        store
            .list_sessions()
            .unwrap()
            .iter()
            .all(|s| s.name != "worker: 跑脚本"),
        "command 子任务不应建 worker 会话"
    );
    let rounds = std::fs::read_dir(&root).unwrap().count();
    assert_eq!(rounds, 2, "command 子任务不得产生交付目录");

    drop(engine);
}

/// 交付目录分配失败（根目录不可写）时任务按执行失败收敛，不静默回落 uuid 目录。
#[cfg(unix)]
#[tokio::test]
async fn delivery_dir_allocation_failure_fails_task() {
    use std::os::unix::fs::PermissionsExt;

    let (store, dir) = setup();
    let engine = Orchestrator::with_backend(store.clone(), Arc::new(FakeWorker));
    let sid = scope(&store, 60_000, 60_000);
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "无根任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();

    // 预先占住项目 workspace 根并设为不可进入：create_dir_all 成功（已存在），
    // 但根下建轮次目录会因权限失败。
    let root = dir.join("workspaces").join("default");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o500)).unwrap();

    for _ in 0..100 {
        engine.tick().unwrap();
        if store.get_task(&task.id).unwrap().unwrap().status == "failed" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let t = store.get_task(&task.id).unwrap().unwrap();
    assert_eq!(t.status, "failed", "交付目录分配失败应落 failed 终态");
    assert!(
        store
            .list_sessions()
            .unwrap()
            .iter()
            .all(|s| !s.name.contains("无根任务")),
        "分配失败不得留下半成品 worker 会话"
    );

    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    drop(engine);
}
