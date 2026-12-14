//! runtime：进程记录与残留回收的单元测试。

use super::*;

fn view_record(view_pid: u32) -> PidRecord {
    PidRecord {
        pid: 4242,
        owner: OWNER_VIEW.to_string(),
        view_pid: Some(view_pid),
        started_at: None,
    }
}

#[test]
fn classify_handles_all_residual_cases() {
    // 无记录 / 内核已死 → 无残留
    assert_eq!(classify(None, true, false), Residual::None);
    assert_eq!(classify(Some(&view_record(7)), false, true), Residual::None);

    // 视图已死且内核还活着 → 可回收
    assert_eq!(
        classify(Some(&view_record(7)), true, false),
        Residual::Reclaim
    );

    // 所属视图仍活着 → 不接管
    assert_eq!(
        classify(Some(&view_record(7)), true, true),
        Residual::Foreign
    );

    // 外部内核 → 不接管
    let external = PidRecord {
        pid: 4242,
        owner: "external".to_string(),
        view_pid: None,
        started_at: None,
    };
    assert_eq!(classify(Some(&external), true, false), Residual::Foreign);

    // 拥有者是视图但缺少 view_pid → 保守不接管
    let incomplete = PidRecord {
        pid: 4242,
        owner: OWNER_VIEW.to_string(),
        view_pid: None,
        started_at: None,
    };
    assert_eq!(classify(Some(&incomplete), true, false), Residual::Foreign);
}

#[test]
fn plan_startup_covers_port_and_residual_matrix() {
    assert_eq!(plan_startup(true, Residual::None), StartupAction::Reuse);
    assert_eq!(plan_startup(true, Residual::Foreign), StartupAction::Reuse);
    assert_eq!(
        plan_startup(true, Residual::Reclaim),
        StartupAction::Reclaim
    );
    assert_eq!(
        plan_startup(false, Residual::Reclaim),
        StartupAction::Reclaim
    );
    assert_eq!(plan_startup(false, Residual::None), StartupAction::Spawn);
    assert_eq!(
        plan_startup(false, Residual::Foreign),
        StartupAction::Refuse
    );
}

#[test]
fn pid_record_roundtrip_and_bad_json() {
    let root = crate::testkit::temp_dir("runtime");
    let path = root.join("kernel.pid");

    let record = view_record(99);
    write_to(&path, &record).unwrap();
    assert_eq!(read_from(&path), Some(record));

    std::fs::write(&path, "not json").unwrap();
    assert_eq!(read_from(&path), None);
}

#[test]
fn process_alive_for_self_and_missing_pid() {
    // 非 Linux 平台不提供进程组探测（Windows 由 Job Object 兜底）。
    assert_eq!(process_alive(std::process::id()), cfg!(target_os = "linux"));
    assert!(!process_alive(0));
    // 取一个几乎不可能存在的 pid；只断言不 panic 且能给出判定。
    let _ = process_alive(u32::MAX - 1);
}
