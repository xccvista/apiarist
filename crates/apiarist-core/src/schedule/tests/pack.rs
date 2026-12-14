//! schedule 测试：pack。

use super::super::*;
use crate::state::{ScheduleInput, Store};
use serde_json::json;

#[test]
fn create_rejects_cross_industry_and_fixes_revision() {
    let dir = crate::testkit::temp_dir("sch-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    let project = store.ensure_default_project().unwrap();
    let pack = json!({
        "id": "software",
        "name": "软件交付",
        "version": "1.0.0",
        "flows": [["迭代", "每日常态", "计划", "交付物"], ["每日", "每日常态", "巡检", "报告"]],
    });
    let registered = crate::industry::register(&store, &pack, "test", None).unwrap();
    crate::industry::bind(&store, &project.id, "software", "test").unwrap();

    // 流程在包内声明：创建时固定为当前修订号。
    let row = create(
        &store,
        &project.id,
        "software",
        "迭代",
        "每日研报",
        "0 9 * * *",
        None,
        None,
        "test",
    )
    .unwrap();
    assert_eq!(row.pack_rev, registered.rev.to_string());

    // 包内未声明的流程：拒绝。
    let err = create(
        &store,
        &project.id,
        "software",
        "不存在的流程",
        "x",
        "0 9 * * *",
        None,
        None,
        "test",
    )
    .unwrap_err();
    assert!(err.to_string().contains("不属于行业包"), "{err}");

    // 跨行业：项目绑定 software，却选择 trading。
    let err = create(
        &store,
        &project.id,
        "trading",
        "迭代",
        "x",
        "0 9 * * *",
        None,
        None,
        "test",
    )
    .unwrap_err();
    assert!(err.to_string().contains("其他行业"), "{err}");
}

#[test]
fn update_recomputes_next_and_keeps_fixed_revision() {
    let dir = crate::testkit::temp_dir("sch-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    let project = store.ensure_default_project().unwrap();
    let pack = json!({
        "id": "software",
        "name": "软件交付",
        "version": "1.0.0",
        "flows": [["迭代", "每日常态", "计划", "交付物"], ["每日", "每日常态", "巡检", "报告"]],
    });
    let registered = crate::industry::register(&store, &pack, "test", None).unwrap();
    crate::industry::bind(&store, &project.id, "software", "test").unwrap();
    let row = create(
        &store,
        &project.id,
        "software",
        "迭代",
        "每日研报",
        "0 9 * * *",
        Some("old.md"),
        None,
        "test",
    )
    .unwrap();

    let updated = update(
        &store,
        &row.id,
        "新研报",
        "每日",
        "*/30 * * * *",
        Some("new.md"),
        "test",
    )
    .unwrap();
    assert_eq!(updated.name, "新研报");
    assert_eq!(updated.flow, "每日");
    assert_eq!(updated.cron, "*/30 * * * *");
    assert_eq!(updated.output.as_deref(), Some("new.md"));
    assert_eq!(updated.pack_rev, registered.rev.to_string());
    assert_eq!(updated.pack_id.as_deref(), Some("software"));
    assert!(updated.next_run_at.is_some());

    // 流程不在固定修订内：拒绝。
    let err = update(
        &store,
        &row.id,
        "新研报",
        "不存在的流程",
        "*/30 * * * *",
        None,
        "test",
    )
    .unwrap_err();
    assert!(err.to_string().contains("不属于行业包"), "{err}");

    // 清空产出。
    let cleared = update(
        &store,
        &row.id,
        "新研报",
        "每日",
        "*/30 * * * *",
        None,
        "test",
    )
    .unwrap();
    assert!(cleared.output.is_none());
}

#[test]
fn run_now_creates_scope_and_task_without_advancing() {
    let dir = crate::testkit::temp_dir("sch-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    let project = store.ensure_default_project().unwrap();
    let next = now_ms() + 3_600_000;
    let sched = store
        .create_schedule(ScheduleInput {
            project_id: &project.id,
            pack_id: "software",
            flow: "迭代",
            name: "每日研报",
            cron: "0 9 * * *",
            output: Some("周报.md"),
            next_run_at: Some(next),
            notify_session: None,
        })
        .unwrap();

    let scope_id = run_now(&store, &sched.id, "test").unwrap();
    let scope = store.get_scope(&scope_id).unwrap().unwrap();
    assert_eq!(scope.source, "schedule");
    let tasks = store.list_tasks(&project.id, Some(&scope_id)).unwrap();
    assert_eq!(tasks.len(), 1);
    assert!(tasks[0].title.contains("周报.md"));

    // 立即运行不推进定时。
    let after = store.get_schedule(&sched.id).unwrap().unwrap();
    assert_eq!(after.next_run_at, Some(next));
}
