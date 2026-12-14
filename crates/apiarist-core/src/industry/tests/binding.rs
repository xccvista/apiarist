//! industry 测试：项目绑包与定时暂停。

use super::super::*;
use super::common::*;

#[test]
fn unbind_and_switch_pause_schedules_with_notice() {
    let (_dir, store) = setup();
    let project = store.ensure_default_project().unwrap();
    register(&store, &sample("software"), "tester", None).unwrap();
    bind(&store, &project.id, "software", "tester").unwrap();
    let first = crate::schedule::create(
        &store,
        &project.id,
        "software",
        "迭代",
        "每日研报",
        "0 9 * * *",
        None,
        None,
        "tester",
    )
    .unwrap();
    assert!(first.enabled);

    // 解绑：暂停 + notice。
    unbind(&store, &project.id, "tester").unwrap();
    assert!(!store.get_schedule(&first.id).unwrap().unwrap().enabled);

    // 切包：旧包的定时同样暂停，不自动跟随新包。
    bind(&store, &project.id, "software", "tester").unwrap();
    let second = crate::schedule::create(
        &store,
        &project.id,
        "software",
        "迭代",
        "周报",
        "0 10 * * 1",
        None,
        None,
        "tester",
    )
    .unwrap();
    register(&store, &sample("trading"), "tester", None).unwrap();
    bind(&store, &project.id, "trading", "tester").unwrap();
    assert!(!store.get_schedule(&second.id).unwrap().unwrap().enabled);

    let notices = store
        .list_inbox_items(Some(&project.id), Some("pending"), Some("notice"), 20)
        .unwrap();
    assert_eq!(notices.len(), 2);
    assert!(notices.iter().all(|i| i.title.contains("定时已自动暂停")));
    let audits = store
        .list_audit_events(&crate::state::AuditFilter {
            action: Some("industry.schedule.auto_pause"),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(audits.len(), 2);
}
