//! R14：Windows 日志文件被占用与持锁进程被强制终止的确定性故障注入。
//!
//! 子进程辅助用例默认 `#[ignore]`，只有本文件的父用例用当前测试二进制重新拉起它；
//! 通过真实进程句柄/文件共享模式制造占用，再强制终止进程验证清理与恢复。

use super::super::idempotency::{request_hash, Begin, Journal, JournalRecord};
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const CHILD_FILTER: &str = "journal_fault_injection_child_helper";

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("apiarist-journal-fault-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("创建测试日志目录");
    dir
}

fn record(hash: &str) -> JournalRecord {
    JournalRecord::new("apiarist_task_submit", "p1", hash, Some("tag".into()))
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn terminate(mut guard: ChildGuard) {
    let _ = guard.0.kill();
    let _ = guard.0.wait();
}

fn spawn_helper(
    mode: &str,
    path: Option<&std::path::Path>,
    dir: Option<&std::path::Path>,
    key: &str,
) -> ChildGuard {
    let exe = std::env::current_exe().expect("当前测试二进制路径");
    let mut command = Command::new(exe);
    command
        .args(["--ignored", "--nocapture", "--test-threads=1", CHILD_FILTER])
        .env("APIARIST_TEST_HELPER_MODE", mode)
        .env(
            "APIARIST_TEST_HELPER_PATH",
            path.unwrap_or(std::path::Path::new("")),
        )
        .env(
            "APIARIST_TEST_HELPER_DIR",
            dir.unwrap_or(std::path::Path::new("")),
        )
        .env("APIARIST_TEST_HELPER_KEY", key)
        .stdout(Stdio::piped());
    let child = command.spawn().expect("拉起子进程辅助用例");
    let mut guard = ChildGuard(child);
    let stdout = guard.0.stdout.take().expect("子进程 stdout 管道");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    loop {
        line.clear();
        let read = reader.read_line(&mut line).expect("读取子进程输出");
        assert!(read > 0, "子进程在打印 HELPER_READY 前退出");
        if line.contains("HELPER_READY") {
            break;
        }
    }
    guard
}

fn single_json_file(dir: &std::path::Path) -> PathBuf {
    std::fs::read_dir(dir)
        .expect("读日志目录")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "json"))
        .expect("应有幂等日志文件")
}

fn temp_files(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("读日志目录")
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".tmp"))
        .collect()
}

#[cfg(windows)]
#[test]
fn occupied_journal_file_fails_save_cleanly_and_recovers_after_holder_termination() {
    let dir = temp_dir();
    let journal = Journal::new(dir.clone()).expect("创建日志");
    let key = "occupied-key";
    let hash = request_hash(&json!({"x": 1}));
    let mut rec = record(&hash);
    assert!(matches!(
        journal.begin(key, rec.clone()).expect("登记"),
        Begin::Fresh
    ));
    rec.task_id = Some("old".into());
    journal.save(key, &mut rec).expect("写入旧记录");
    let target = single_json_file(&dir);

    // 子进程以 share_mode(0) 独占打开目标 JSON（不允许读写与删除共享）。
    let holder = spawn_helper("exclusive-file", Some(&target), None, "");
    let mut updated = rec.clone();
    updated.task_id = Some("new".into());
    let err = journal
        .save(key, &mut updated)
        .expect_err("目标被独占占用时 rename 必须失败");
    let kind = err
        .downcast_ref::<std::io::Error>()
        .map(std::io::Error::kind);
    assert_eq!(
        kind,
        Some(std::io::ErrorKind::PermissionDenied),
        "应保留权限错误语义: {err:#}"
    );
    assert!(
        temp_files(&dir).is_empty(),
        "保存失败后必须清理临时文件: {:?}",
        temp_files(&dir)
    );

    terminate(holder);
    let after = journal.record(key).expect("读日志").expect("旧记录仍在");
    assert_eq!(after.task_id, Some("old".into()), "失败不得破坏旧记录");
    let mut recovered = after;
    recovered.task_id = Some("new".into());
    journal
        .save(key, &mut recovered)
        .expect("占用解除后应可保存");
    let final_rec = journal.record(key).expect("读日志").expect("记录仍在");
    assert_eq!(final_rec.task_id, Some("new".into()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn killed_lock_holder_releases_os_lock_for_reclaim() {
    let dir = temp_dir();
    let journal = Journal::new(dir.clone()).expect("创建日志");
    let key = "killed-lock-holder-key";
    let holder = spawn_helper("lock", None, Some(&dir), key);
    assert!(
        journal.try_claim(key).is_none(),
        "存活子进程持锁时父进程不能抢到同一个操作系统锁"
    );
    terminate(holder);

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut reclaimed = None;
    while Instant::now() < deadline {
        if let Some(guard) = journal.try_claim(key) {
            reclaimed = Some(guard);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        reclaimed.is_some(),
        "持锁进程被强制终止后操作系统应自动释放文件锁"
    );
    drop(reclaimed);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "子进程辅助用例：由 journal_fault_injection 父用例带环境变量拉起"]
fn journal_fault_injection_child_helper() {
    let Ok(mode) = std::env::var("APIARIST_TEST_HELPER_MODE") else {
        return;
    };
    match mode.as_str() {
        "lock" => {
            let dir = PathBuf::from(std::env::var("APIARIST_TEST_HELPER_DIR").expect("helper dir"));
            let key = std::env::var("APIARIST_TEST_HELPER_KEY").expect("helper key");
            let journal = Journal::new(dir).expect("子进程打开日志目录");
            let _guard = journal.try_claim(&key).expect("子进程拿到锁");
            println!("HELPER_READY");
            let _ = std::io::stdout().flush();
            std::thread::sleep(Duration::from_secs(60));
        }
        "exclusive-file" => {
            let path =
                PathBuf::from(std::env::var("APIARIST_TEST_HELPER_PATH").expect("helper path"));
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                let _file = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .share_mode(0)
                    .open(&path)
                    .expect("子进程独占打开日志文件");
                println!("HELPER_READY");
                let _ = std::io::stdout().flush();
                std::thread::sleep(Duration::from_secs(60));
            }
            #[cfg(not(windows))]
            {
                let _ = path;
                panic!("exclusive-file 辅助模式仅用于 Windows 测试");
            }
        }
        _ => panic!("未知辅助模式: {mode}"),
    }
}
