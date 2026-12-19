use super::*;

struct Cleanup(std::path::PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            eprintln!("清理测试目录失败：{error}");
        }
    }
}

#[test]
fn parse_file_ids_sorts_and_rejects_bad_tokens() {
    assert_eq!(parse_file_ids("2 1", 2).unwrap(), vec![1, 2]);
    assert!(parse_file_ids("3", 2)
        .unwrap_err()
        .to_string()
        .contains("超出范围"));
    assert!(parse_file_ids("0", 2)
        .unwrap_err()
        .to_string()
        .contains("超出范围"));
    assert!(parse_file_ids("1 1", 2)
        .unwrap_err()
        .to_string()
        .contains("重复来源编号"));
    assert!(parse_file_ids("x", 2)
        .unwrap_err()
        .to_string()
        .contains("无效来源编号"));
}

#[test]
fn parse_history_ids_accepts_prefixed_and_bare_numbers() {
    assert_eq!(parse_history_ids("h2 H1 3", 3).unwrap(), vec![1, 2, 3]);
    assert!(parse_history_ids("H4", 3)
        .unwrap_err()
        .to_string()
        .contains("超出范围"));
    assert!(parse_history_ids("H1 1", 3)
        .unwrap_err()
        .to_string()
        .contains("重复历史编号"));
    assert!(parse_history_ids("Hx", 3)
        .unwrap_err()
        .to_string()
        .contains("无效历史编号"));
}

#[test]
fn claims_carry_selected_indexes_paths_and_digests() {
    let dir = std::env::temp_dir().join(format!(
        "apiarist-cli-intake-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = Cleanup(dir.clone());
    std::fs::write(dir.join("doc"), b"hello\n").unwrap();
    let preview = Preview::analyze_scope(&dir, &["doc".to_string()], false).unwrap();
    let claims = file_claims(&preview, &[1]).unwrap();
    assert_eq!(claims[0]["index"], 1);
    assert_eq!(claims[0]["path"], "doc");
    assert_eq!(claims[0]["digest"], preview.sources()[0].digest());
    assert!(file_claims(&preview, &[2]).is_err());
}
