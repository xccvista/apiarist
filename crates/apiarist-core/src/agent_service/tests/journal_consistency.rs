//! 适配层幂等日志：原子占位、哈希冲突、并发登记与完成回读。

use super::super::idempotency::{canonical_json, request_hash, Begin, Journal, JournalRecord};
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};

fn temp_dir() -> PathBuf {
    std::env::temp_dir().join(format!("apiarist-agent-journal-{}", uuid::Uuid::new_v4()))
}

fn record(hash: &str) -> JournalRecord {
    JournalRecord::new("apiarist_task_submit", "p1", hash, Some("tag".into()))
}

#[test]
fn canonical_json_ignores_object_key_order() {
    let a = json!({"b": 1, "a": {"y": 2, "x": 1}});
    let b = json!({"a": {"x": 1, "y": 2}, "b": 1});
    assert_eq!(canonical_json(&a), canonical_json(&b));
    assert_eq!(
        request_hash(&a),
        request_hash(&b),
        "键顺序不同不应视为不同请求"
    );
}

#[test]
fn request_hash_changes_when_body_changes() {
    let a = json!({"requestId": "r1", "title": "A"});
    let b = json!({"requestId": "r1", "title": "B"});
    assert_ne!(request_hash(&a), request_hash(&b));
}

#[test]
fn begin_fresh_then_done_returns_original_response() {
    let journal = Journal::new(temp_dir()).expect("创建日志目录");
    let hash = request_hash(&json!({"x": 1}));
    let mut rec = record(&hash);
    assert!(matches!(
        journal.begin("k1", rec.clone()).expect("首次登记"),
        Begin::Fresh
    ));
    let response = json!({"workflowId": "w1"});
    journal
        .complete("k1", &mut rec, response.clone())
        .expect("写入完成状态");
    let again = journal.begin("k1", record(&hash)).expect("重放登记");
    match again {
        Begin::Done(done) => {
            assert_eq!(done.response, Some(response));
            assert_eq!(done.scope_id, None);
        }
        _ => panic!("应返回已完成记录"),
    }
}

#[test]
fn same_key_with_different_hash_is_rejected() {
    let journal = Journal::new(temp_dir()).expect("创建日志目录");
    let first = request_hash(&json!({"x": 1}));
    let second = request_hash(&json!({"x": 2}));
    let mut rec = record(&first);
    journal.begin("k1", rec.clone()).expect("首次登记");
    journal.complete("k1", &mut rec, json!({})).expect("完成");
    let err = journal
        .begin("k1", record(&second))
        .expect_err("相同 requestId 不同请求体必须冲突");
    assert!(err.to_string().contains("requestId"), "{err}");
}

#[test]
fn pending_record_is_returned_until_completed() {
    let journal = Journal::new(temp_dir()).expect("创建日志目录");
    let hash = request_hash(&json!({"x": 1}));
    journal.begin("k1", record(&hash)).expect("首次登记");
    let second = journal.begin("k1", record(&hash)).expect("重复登记");
    assert!(
        matches!(second, Begin::Pending(_)),
        "未完成记录应返回 pending"
    );
}

#[test]
fn abandon_removes_pending_record() {
    let journal = Journal::new(temp_dir()).expect("创建日志目录");
    let hash = request_hash(&json!({"x": 1}));
    journal.begin("k1", record(&hash)).expect("首次登记");
    journal.abandon("k1");
    assert!(journal.record("k1").expect("读取日志").is_none());
    assert!(matches!(
        journal.begin("k1", record(&hash)).expect("重新登记"),
        Begin::Fresh
    ));
}

#[test]
fn concurrent_begin_same_key_yields_exactly_one_fresh() {
    let dir = temp_dir();
    let journal = Arc::new(Journal::new(dir).expect("创建日志目录"));
    let hash = request_hash(&json!({"x": 1}));
    let barrier = Arc::new(Barrier::new(8));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let journal = journal.clone();
        let barrier = barrier.clone();
        let hash = hash.clone();
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            journal
                .begin("same-key", record(&hash))
                .expect("并发登记不应报错")
        }));
    }
    let mut fresh = 0usize;
    let mut pending = 0usize;
    for handle in handles {
        match handle.join().expect("线程不应 panic") {
            Begin::Fresh => fresh += 1,
            Begin::Pending(_) => pending += 1,
            Begin::Done(_) => panic!("未写入 done 前不应看到 Done"),
        }
    }
    assert_eq!(fresh, 1, "并发登记只能有一个持有者");
    assert_eq!(pending, 7, "其余请求必须看到 pending");
}

#[test]
fn save_never_leaves_a_missing_record_for_readers() {
    // 修复回归：save 曾经是「先删旧文件再 rename」，读者在窗口内会读到 None，
    // 并发 begin 可能据此重建 fresh 记录。现在改为 rename 原子替换。
    let journal = Arc::new(Journal::new(temp_dir()).expect("创建日志目录"));
    let hash = request_hash(&json!({"x": 2}));
    let mut rec = record(&hash);
    assert!(matches!(
        journal.begin("swap", rec.clone()).expect("首次登记"),
        Begin::Fresh
    ));

    let reader = {
        let journal = journal.clone();
        std::thread::spawn(move || {
            let mut missing = 0usize;
            for _ in 0..2_000 {
                if journal.record("swap").expect("读日志").is_none() {
                    missing += 1;
                }
            }
            missing
        })
    };

    for i in 0..200 {
        rec.task_id = Some(format!("task-{i}"));
        journal.save("swap", &mut rec).expect("保存记录");
    }

    assert_eq!(
        reader.join().expect("读者线程不应 panic"),
        0,
        "更新期间不得出现记录缺失"
    );
    let final_rec = journal.record("swap").expect("读日志").expect("记录仍在");
    assert_eq!(final_rec.task_id, Some("task-199".to_string()));
}

#[test]
fn ownership_requires_matching_caller_not_just_shared_journal_dir() {
    // 默认日志目录是所有调用方共享的：归属判定必须看记录里的 caller，
    // 不能只看「这个目录里有这条 workflowId」。
    let journal = Journal::new(temp_dir()).expect("创建日志目录");
    let hash = request_hash(&json!({"x": 1}));
    let mut rec = record(&hash);
    rec.caller = "caller-a".to_string();
    assert!(matches!(journal.begin("k1", rec.clone()), Ok(Begin::Fresh)));
    journal
        .complete(
            "k1",
            &mut rec,
            json!({"workflowId": "wf1", "localOnly": true}),
        )
        .expect("写完成回执");

    assert!(journal.owns_workflow("caller-a", "p1", "wf1"));
    assert!(
        !journal.owns_workflow("caller-b", "p1", "wf1"),
        "共享目录不得把别的调用方提交的编排算成本调用方所有"
    );
    assert!(
        !journal.owns_workflow("", "p1", "wf1"),
        "无法证明归属（空 caller）时一律拒绝"
    );
    assert_eq!(journal.owned_workflows("caller-b", "p1").len(), 0);
    assert_eq!(
        journal.owned_workflows("caller-a", "p1"),
        vec!["wf1".to_string()]
    );
    assert_eq!(
        journal
            .workflow_receipt("p1", "wf1")
            .and_then(|r| r["localOnly"].as_bool()),
        Some(true),
        "重试预检需要能取回提交期的 localOnly 约束"
    );
}

#[test]
fn pending_record_does_not_grant_workflow_ownership() {
    let journal = Journal::new(temp_dir()).expect("创建日志目录");
    let hash = request_hash(&json!({"x": 2}));
    let mut rec = record(&hash);
    rec.caller = "caller-a".to_string();
    assert!(matches!(journal.begin("k2", rec.clone()), Ok(Begin::Fresh)));
    assert!(
        !journal.owns_workflow("caller-a", "p1", "wf-pending"),
        "未完成的提交记录不能当作归属依据"
    );
}

#[test]
fn recovery_requires_expected_task_count() {
    use super::super::service::AgentService;
    assert!(AgentService::is_complete_scope(Some(2), 2));
    assert!(
        !AgentService::is_complete_scope(Some(2), 1),
        "半成品 scope 不得当作已受理"
    );
    assert!(!AgentService::is_complete_scope(Some(2), 3));
    assert!(
        !AgentService::is_complete_scope(None, 0),
        "旧记录没有期望数时也不能把空 scope 当已受理"
    );
    assert!(
        AgentService::is_complete_scope(None, 1),
        "旧记录只能要求「至少有任务」，并在回执里标注未校验"
    );
}
