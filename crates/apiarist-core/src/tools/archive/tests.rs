//! 超限归档单测（用例清单 A-S1…A-S8、A-W1，见台账 §11 卡3）。
//!
//! 归档根一律用按 uuid 命名的临时目录，不碰真实数据目录、不改进程级环境变量。

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{
    archive_text, cap_outcome, cap_output, head_tail, prune_expired, MAX_OUTPUT,
    PREVIEW_HEAD_CHARS, PREVIEW_TAIL_CHARS,
};
use crate::state::Store;
use crate::tools::ToolOutcome;

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("apiarist-archive-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 54000 字符的确定性多行文本（每行 `lineNNNN\n` 共 9 字符），超限 2.25 倍。
fn oversized_text() -> String {
    (0..6000).map(|i| format!("line{i:04}\n")).collect()
}

fn archive_files(root: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

/// A-S1：未超限原样直通，且不创建归档目录。
#[test]
fn short_output_passes_through_without_archiving() {
    let root = temp_root("short");
    let out = cap_output(&root, "短输出".repeat(10));
    assert_eq!(out, "短输出".repeat(10), "未超限应原样返回");
    assert!(archive_files(&root).is_empty(), "未超限不应落盘");
}

/// A-S2：恰好等于上限不归档（边界是 `>`，不是 `>=`）。
#[test]
fn output_at_limit_is_not_archived() {
    let root = temp_root("limit");
    let text = "x".repeat(MAX_OUTPUT);
    let out = cap_output(&root, text.clone());
    assert_eq!(out, text, "恰在限上应原样返回");
    assert!(archive_files(&root).is_empty(), "恰在限上不应落盘");
}

/// A-S3 + A-S4：超限输出换成首尾预览（含字符/字节数与归档路径），
/// 归档文件内容与原文逐字符一致——「可回取引用」的证据。
#[test]
fn oversize_output_is_archived_with_head_tail_preview() {
    let root = temp_root("oversize");
    let text = oversized_text();
    let out = cap_output(&root, text.clone());

    let head: String = text.chars().take(PREVIEW_HEAD_CHARS).collect();
    let tail: String = text
        .chars()
        .rev()
        .take(PREVIEW_TAIL_CHARS)
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    assert!(out.starts_with(&head), "预览应以头段字符开始");
    assert!(out.ends_with(&tail), "预览应以尾段字符结束");
    assert!(
        out.contains("共 54000 字符 / 54000 字节"),
        "预览应携带全文字符数与字节数：{out}"
    );

    let files = archive_files(&root);
    assert_eq!(files.len(), 1, "应恰好归档一个文件");
    assert!(
        files[0].extension().is_some_and(|e| e == "txt"),
        "归档文件名应为 .txt：{}",
        files[0].display()
    );
    assert!(
        out.contains(&files[0].display().to_string()),
        "预览应携带归档路径：{out}"
    );
    assert_eq!(
        std::fs::read_to_string(&files[0]).unwrap(),
        text,
        "归档文件内容应是原文全文"
    );
}

/// A-S5：head_tail 按字符切分，多字节字符（中文、emoji）不被撕裂。
#[test]
fn head_tail_keeps_multibyte_characters_intact() {
    let s = "中文测试🌟内容结尾部分"; // 11 字符，🌟 在第 5 位
    let (h, t) = head_tail(s, 5, 2);
    assert_eq!(h, "中文测试🌟", "头段按字符取，emoji 完整保留");
    assert_eq!(t, "部分", "尾段按字符取");
}

/// A-S6：head_tail 边界——不超 head+tail 返回（全文, 空）；head=0 / tail=0 单侧取。
#[test]
fn head_tail_edge_cases() {
    let (h, t) = head_tail("短", 10, 10);
    assert_eq!(
        (h.as_str(), t.as_str()),
        ("短", ""),
        "不超上限应返回全文加空尾"
    );

    let (h, t) = head_tail("abcdef", 0, 2);
    assert_eq!((h.as_str(), t.as_str()), ("", "ef"), "head=0 只留尾段");

    let (h, t) = head_tail("abcdef", 2, 0);
    assert_eq!((h.as_str(), t.as_str()), ("ab", ""), "tail=0 只留头段");
}

/// A-S7：归档失败（根路径被文件占位）降级为首尾预览 + 显式「归档失败」标注，不 panic。
#[test]
fn archive_failure_degrades_to_head_tail_preview_without_path() {
    let root = temp_root("fail");
    let blocker = root.join("blocker");
    std::fs::write(&blocker, "x").unwrap();

    let text = oversized_text();
    let out = cap_output(&blocker, text.clone());

    let head: String = text.chars().take(PREVIEW_HEAD_CHARS).collect();
    assert!(out.starts_with(&head), "降级预览仍保头段");
    assert!(out.contains("归档失败"), "应显式标注归档失败：{out}");
    assert!(out.contains("中段内容已丢失"), "不假装可回取：{out}");
}

/// A-S8：过期清理——ttl=0 时全部清掉；正常 TTL 下刚写入的文件保留。
#[test]
fn prune_removes_expired_archives_only() {
    let root = temp_root("prune");
    let old = root.join("old.txt");
    std::fs::write(&old, "x").unwrap();
    std::thread::sleep(Duration::from_millis(2));

    prune_expired(&root, Duration::ZERO);
    assert!(!old.exists(), "ttl=0 时旧档应被清理");

    let fresh = root.join("fresh.txt");
    std::fs::write(&fresh, "y").unwrap();
    prune_expired(&root, super::ARCHIVE_TTL);
    assert!(fresh.exists(), "未超保留期的归档不应被清理");
}

/// A-W1：cap_outcome 的归档根经 Store::data_dir 派生——库开在哪，归档落哪。
#[test]
fn cap_outcome_archives_under_store_data_dir() {
    let dir = temp_root("store");
    let store = Store::open(&dir.join("state.db")).unwrap();
    let text = oversized_text();

    let out = cap_outcome(&store, ToolOutcome::ok(text.clone()));

    assert_ne!(out.output, text, "超限输出应被收口");
    assert!(out
        .output
        .starts_with(&text.chars().take(PREVIEW_HEAD_CHARS).collect::<String>()));
    let archived = archive_files(&dir.join("tool-archive"));
    assert_eq!(archived.len(), 1, "归档应落在 <库目录>/tool-archive 下");
    assert_eq!(
        std::fs::read_to_string(&archived[0]).unwrap(),
        text,
        "归档内容应是原文全文"
    );
}

/// archive_text 直接落盘：文件名带时标与 uuid，目录被收紧到 0700（unix）。
#[test]
fn archive_text_writes_unique_files_and_tightens_dir() {
    let root = temp_root("direct");
    let p1 = archive_text(&root, "第一段").unwrap();
    let p2 = archive_text(&root, "第二段").unwrap();
    assert_ne!(p1, p2, "同微秒并发写入也不重名");
    assert_eq!(std::fs::read_to_string(&p1).unwrap(), "第一段");
    assert_eq!(std::fs::read_to_string(&p2).unwrap(), "第二段");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&root).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "归档目录应只允许当前用户进入");
        let fmode = std::fs::metadata(&p1).unwrap().permissions().mode() & 0o777;
        assert_eq!(fmode, 0o600, "归档文件应只允许当前用户读写");
    }
}
