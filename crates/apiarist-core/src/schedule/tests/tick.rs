//! schedule 测试：tick。

use super::super::*;
use super::common::*;
use crate::state::{ScheduleInput, Store};
use serde_json::json;

#[test]
fn tick_fires_due_once_and_advances() {
    let dir = crate::testkit::temp_dir("sch-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    let project = store.ensure_default_project().unwrap();
    let past = now_ms() - 60_000;
    let sched = store
        .create_schedule(ScheduleInput {
            project_id: &project.id,
            pack_id: "software",
            flow: "迭代",
            name: "每日研报",
            cron: "0 9 * * *",
            output: None,
            next_run_at: Some(past),
            notify_session: None,
        })
        .unwrap();

    let report = tick(&store, now_ms()).unwrap();
    assert_eq!(report.due, 1);
    assert_eq!(report.triggered.len(), 1);
    assert_eq!(report.triggered[0].schedule_id, sched.id);
    assert!(report.triggered[0].next_run_at.unwrap() > now_ms());
    // 触发必须落成可执行任务，而不是留下一个空 Scope。
    let tasks = store
        .list_tasks(&project.id, Some(&report.triggered[0].scope_id))
        .unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].id, report.triggered[0].task_id);
    assert!(tasks[0].title.contains("迭代"));
    // 触发同时写入编排事件日志，视图事件区可见。
    let events = store.list_task_events(&project.id, 20).unwrap();
    assert!(events.iter().any(|e| {
        e.kind == "scheduler.fire"
            && e.scope_id.as_deref() == Some(report.triggered[0].scope_id.as_str())
    }));

    // 推进后同一时刻不再重复触发。
    assert_eq!(tick(&store, now_ms()).unwrap().due, 0);

    // 暂停：即使强制到期也不触发。
    store
        .set_schedule_enabled(&sched.id, false, Some(0))
        .unwrap();
    assert_eq!(store.due_schedules(now_ms()).unwrap().len(), 0);
    assert_eq!(tick(&store, now_ms()).unwrap().due, 0);
}

#[test]
fn auto_follow_revision_is_project_opt_in() {
    let dir = crate::testkit::temp_dir("sch-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    let project = store.ensure_default_project().unwrap();
    let pack = json!({
        "id": "software",
        "name": "软件交付",
        "version": "1.0.0",
        "flows": [["迭代", "每日常态", "计划", "交付物"], ["每日", "每日常态", "巡检", "报告"]],
    });
    crate::industry::register(&store, &pack, "test", None).unwrap();
    crate::industry::bind(&store, &project.id, "software", "test").unwrap();

    let past = now_ms() - 60_000;
    let sched = create(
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
    assert_eq!(sched.pack_rev, "1");
    store
        .set_schedule_enabled(&sched.id, true, Some(past))
        .unwrap();

    // 发布 rev2：流程集合不变。
    let mut data = store
        .get_pack_revision("software", 1)
        .unwrap()
        .unwrap()
        .data;
    data["version"] = json!("1.1.0");
    crate::industry::edit(&store, "software", &data, "test", None).unwrap();
    let rev2 = crate::industry::publish(&store, "software", "test", None).unwrap();
    assert_eq!(rev2.rev, 2);

    // 默认固定：触发仍使用创建时的 rev1。
    tick(&store, now_ms()).unwrap();
    let fixed = last_fire_payload(&store, &project.id, &sched.id);
    assert_eq!(fixed["usedRev"], "1");
    assert_eq!(fixed["fixedRev"], "1");

    // 显式开启自动跟随后，下一次触发使用项目所属包的最新修订。
    assert!(!crate::industry::auto_follow_enabled(&store, &project.id).unwrap());
    crate::industry::set_auto_follow(&store, &project.id, true, "tester").unwrap();
    assert!(crate::industry::auto_follow_enabled(&store, &project.id).unwrap());
    store
        .set_schedule_enabled(&sched.id, true, Some(now_ms() - 1))
        .unwrap();
    let current = store.get_schedule(&sched.id).unwrap().unwrap();
    assert_eq!(current.pack_id.as_deref(), Some("software"));
    assert_eq!(store.get_industry_pack("software").unwrap().unwrap().rev, 2);
    assert_eq!(used_rev(&store, &current).unwrap(), "2");
    let report = tick(&store, now_ms()).unwrap();
    assert_eq!(report.triggered.len(), 1, "{:?}", report.errors);
    let fires: Vec<_> = store
        .list_task_events(&project.id, 50)
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == "scheduler.fire")
        .collect();
    assert_eq!(fires.len(), 2, "{:?}", fires);
    let payloads: Vec<_> = fires
        .iter()
        .map(|e| e.payload.clone().unwrap_or_default())
        .collect();
    assert!(
        payloads
            .iter()
            .any(|p| p["usedRev"] == "2" && p["fixedRev"] == "1"),
        "自动跟随应留下 rev2 的触发记录：{payloads:?}"
    );

    // 解绑会安全暂停定时：不再触发，也不换包。
    crate::industry::unbind(&store, &project.id, "tester").unwrap();
    assert!(!store.get_schedule(&sched.id).unwrap().unwrap().enabled);
    assert_eq!(tick(&store, now_ms()).unwrap().due, 0);
}

/// v25（台账 D9b）：唤醒收件人在建规则时固化，触发拉起的 scope 继承该值，
/// 收敛时作为 wake_outbox 投递目标（relay 投递侧由集成测试 orch_wake_relay 覆盖）。
#[test]
fn tick_propagates_notify_session_to_scope() {
    let dir = crate::testkit::temp_dir("sch-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    let project = store.ensure_default_project().unwrap();
    let past = now_ms() - 60_000;
    store
        .create_schedule(ScheduleInput {
            project_id: &project.id,
            pack_id: "software",
            flow: "迭代",
            name: "固定收件人",
            cron: "0 9 * * *",
            output: None,
            next_run_at: Some(past),
            notify_session: Some("s1"),
        })
        .unwrap();
    let report = tick(&store, now_ms()).unwrap();
    assert_eq!(report.triggered.len(), 1, "{:?}", report.errors);
    let scope = store
        .get_scope(&report.triggered[0].scope_id)
        .unwrap()
        .unwrap();
    assert_eq!(scope.notify_session.as_deref(), Some("s1"));

    // 无收件人的旧行保持 None：收敛走收件箱 + warn 兜底，不静默丢弃。
    store
        .create_schedule(ScheduleInput {
            project_id: &project.id,
            pack_id: "software",
            flow: "迭代",
            name: "无收件人",
            cron: "0 10 * * *",
            output: None,
            next_run_at: Some(past),
            notify_session: None,
        })
        .unwrap();
    let report2 = tick(&store, now_ms()).unwrap();
    assert_eq!(report2.triggered.len(), 1, "{:?}", report2.errors);
    let bare = store
        .get_scope(&report2.triggered[0].scope_id)
        .unwrap()
        .unwrap();
    assert_eq!(bare.notify_session, None);
}
