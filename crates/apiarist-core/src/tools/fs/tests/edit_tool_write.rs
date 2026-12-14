//! edit_file 工具主体测试（写路径与边界）：读档拒绝（非 UTF-8 / 文件不存在）、
//! worker 授权边界、回收区快照与审计链、CRLF 写回风格保留。
//! 匹配与参数容错面见 `edit_tool.rs`。

use super::super::*;
use super::common::ToolFixture;
use super::*;

/// 审计行投影：(action, path, hash_before, hash_after)。
type AuditRow = (String, Option<String>, Option<String>, Option<String>);

#[tokio::test]
async fn edit_file_rejects_non_utf8_file() {
    let fx = ToolFixture::new();
    let target = fx.wd.join("note.bin");
    let bytes = vec![0x6f, 0x6b, 0xff, 0xfe];
    std::fs::write(&target, &bytes).unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.bin", "edits": [{"old_string": "ok", "new_string": "OK"}]}),
    )
    .await;

    assert!(!out.ok);
    assert!(out.output.contains("不是合法 UTF-8"), "{}", out.output);
    assert_eq!(std::fs::read(&target).unwrap(), bytes, "拒绝时不得碰原文件");
}

#[tokio::test]
async fn edit_file_missing_file_points_to_write_file() {
    let fx = ToolFixture::new();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "ghost.txt", "edits": [{"old_string": "a", "new_string": "b"}]}),
    )
    .await;

    assert!(!out.ok);
    assert!(out.output.contains("文件不存在"), "{}", out.output);
    assert!(
        out.output.contains("write_file"),
        "edit 只改已有文件，要给新建文件的出路：{}",
        out.output
    );
}

#[tokio::test]
async fn edit_file_worker_rejects_outside_delivery_dir() {
    let fx = ToolFixture::new();
    let outside = fx.root.join("outside.txt");
    std::fs::write(&outside, "keep\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    // worker 执行态（audit_only）：交付目录外硬拒（§5.6，与 write_file 同边界）。
    let out = execute(
        &fx.env(true),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "../outside.txt",
                "edits": [{"old_string": "keep", "new_string": "gone"}]}),
    )
    .await;

    assert!(!out.ok);
    assert!(out.output.contains("worker 只能编辑"), "{}", out.output);
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep\n");
}

#[tokio::test]
async fn edit_file_worker_succeeds_inside_delivery_dir() {
    let fx = ToolFixture::new();
    let target = fx.wd.join("note.txt");
    std::fs::write(&target, "hello\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    // worker 交付主路径：audit_only + 目录内 → 免审批正常编辑。
    let out = execute(
        &fx.env(true),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt", "edits": [{"old_string": "hello", "new_string": "hi"}]}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "hi\n");
}

#[tokio::test]
async fn edit_file_snapshots_old_content_and_audits_hashes() {
    let fx = ToolFixture::new();
    let target = fx.wd.join("note.txt");
    std::fs::write(&target, "old\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt", "edits": [{"old_string": "old", "new_string": "new"}]}),
    )
    .await;
    assert!(out.ok, "{}", out.output);
    assert!(out.output.contains("回收区"), "{}", out.output);

    // 回收区：旧内容快照一份（ADR 0013 D3）。
    let trash_dir = fx.root.join("trash").join("s1");
    let items: Vec<_> = std::fs::read_dir(&trash_dir).unwrap().collect();
    assert_eq!(items.len(), 1, "应只产生一个快照");
    let snapshot = items[0].as_ref().unwrap().path();
    assert_eq!(std::fs::read_to_string(snapshot).unwrap(), "old\n");

    // 审计：edit 事件带前后 hash，overwrite_snapshot 并列（§5.5 第 2/4 条）。
    let conn = rusqlite::Connection::open(fx.root.join("state").join("apiarist.db")).unwrap();
    let rows: Vec<AuditRow> = conn
        .prepare("SELECT action, path, hash_before, hash_after FROM audit_events ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    drop(conn);
    let target_str = target.to_string_lossy().to_string();
    assert!(
        rows.iter().any(|(a, p, before, after)| {
            a == "edit"
                && p.as_deref() == Some(target_str.as_str())
                && before.as_deref() == Some(sha256_hex(b"old\n").as_str())
                && after.as_deref() == Some(sha256_hex(b"new\n").as_str())
        }),
        "应有带前后 hash 的 edit 审计行：{rows:?}"
    );
    assert!(
        rows.iter().any(|(a, ..)| a == "overwrite_snapshot"),
        "覆盖快照审计必须与 edit 并列"
    );
}

#[tokio::test]
async fn edit_file_preserves_crlf_style_on_fuzzy_match() {
    let fx = ToolFixture::new();
    let target = fx.wd.join("note.txt");
    std::fs::write(&target, "line one\r\nold here\r\nline three\r\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    // old_string 用 LF 形态（精确不中、模糊命中 CRLF 文件）；写回必须保留原风格（§5.2）。
    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt", "edits": [
            {"old_string": "line one\nold here", "new_string": "line one\nreplaced here"}
        ]}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert_eq!(
        std::fs::read(&target).unwrap(),
        b"line one\r\nreplaced here\r\nline three\r\n",
        "CRLF 风格必须保留"
    );
}
