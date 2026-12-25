//! grep 检索核心测试（真实 temp 目录）。

use super::super::grep::{grep, GrepOutputMode, GrepRequest};
use super::common::{temp_root, write_fixture};

fn req<'a>(root: &'a std::path::Path) -> GrepRequest<'a> {
    GrepRequest {
        pattern: "needle",
        literal: false,
        root,
        glob_filter: None,
        output_mode: GrepOutputMode::default(),
        limit: None,
        offset: 0,
        include_ignored: false,
    }
}

#[test]
fn files_with_matches_default_returns_paths_only() {
    let root = temp_root();
    write_fixture(&root);
    let out = grep(&req(&root)).unwrap();
    let paths: Vec<&str> = out.entries.iter().map(|e| e.path.as_str()).collect();
    assert!(paths.contains(&"src/app.rs"));
    assert!(paths.contains(&"src/util.rs"));
    assert!(paths.contains(&"src/crlf.rs"));
    assert!(!paths.contains(&".env"));
    assert!(!paths.contains(&"ignored.txt"));
    assert!(!paths.contains(&"node_modules/pkg/index.js"));
    assert!(out
        .entries
        .iter()
        .all(|e| e.line.is_none() && e.text.is_none()));
    assert_eq!(out.total, 3);
    assert!(out.next_offset.is_none());
    assert!(!out.no_entries_here);
}

#[test]
fn content_mode_has_line_numbers() {
    let root = temp_root();
    write_fixture(&root);
    let mut r = req(&root);
    r.output_mode = GrepOutputMode::Content;
    let out = grep(&r).unwrap();
    let app: Vec<_> = out
        .entries
        .iter()
        .filter(|e| e.path == "src/app.rs")
        .collect();
    assert_eq!(app.len(), 1);
    assert_eq!(app[0].line, Some(2));
    assert!(app[0].text.as_deref().unwrap().contains("needle here"));
    // CRLF 文件行内容不含 \r
    let crlf: Vec<_> = out
        .entries
        .iter()
        .filter(|e| e.path == "src/crlf.rs")
        .collect();
    assert_eq!(crlf[0].line, Some(2));
    assert!(!crlf[0].text.as_deref().unwrap().contains('\r'));
    assert_eq!(out.total, 3);
}

#[test]
fn count_mode_counts_per_file() {
    let root = temp_root();
    write_fixture(&root);
    let mut r = req(&root);
    r.output_mode = GrepOutputMode::Count;
    let out = grep(&r).unwrap();
    let util = out
        .entries
        .iter()
        .find(|e| e.path == "src/util.rs")
        .unwrap();
    assert_eq!(util.count, Some(1));
    assert_eq!(out.entries.len(), 3);
    assert!(out
        .entries
        .iter()
        .all(|e| e.line.is_none() && e.text.is_none()));
}

#[test]
fn literal_treats_pattern_as_plain_text() {
    let root = temp_root();
    write_fixture(&root);
    let mut r = req(&root);
    r.pattern = "needle (here|again)";
    r.literal = true;
    let out = grep(&r).unwrap();
    assert!(out.entries.is_empty());
    assert_eq!(out.total, 0);
    // 同一 pattern 非 literal 时是合法正则且命中 app.rs
    let mut r2 = req(&root);
    r2.pattern = "needle (here|again)";
    let out2 = grep(&r2).unwrap();
    assert_eq!(out2.total, 2);
}

#[test]
fn invalid_regex_reports_parse_error() {
    let root = temp_root();
    write_fixture(&root);
    let mut r = req(&root);
    r.pattern = "needle(";
    let err = grep(&r).unwrap_err().to_string();
    assert!(err.starts_with("正则无法解析："), "实际错误：{err}");
}

#[test]
fn sensitive_env_always_excluded_even_with_include_ignored() {
    let root = temp_root();
    write_fixture(&root);
    let mut r = req(&root);
    r.include_ignored = true;
    let out = grep(&r).unwrap();
    let paths: Vec<&str> = out.entries.iter().map(|e| e.path.as_str()).collect();
    assert!(!paths.contains(&".env"), ".env 必须恒排除");
    assert!(!paths.contains(&"node_modules/pkg/index.js"));
    // include_ignored 放回 .gitignore 命中项
    assert!(paths.contains(&"ignored.txt"));
}

#[test]
fn gitignore_respected_by_default_and_restored_with_include_ignored() {
    let root = temp_root();
    write_fixture(&root);
    let out = grep(&req(&root)).unwrap();
    assert!(!out.entries.iter().any(|e| e.path == "ignored.txt"));
    let mut r = req(&root);
    r.include_ignored = true;
    let out2 = grep(&r).unwrap();
    assert!(out2.entries.iter().any(|e| e.path == "ignored.txt"));
}

#[test]
fn limit_offset_pagination_with_next_offset() {
    let root = temp_root();
    write_fixture(&root);
    let mut r = req(&root);
    r.output_mode = GrepOutputMode::Content;
    r.limit = Some(2);
    let page1 = grep(&r).unwrap();
    assert_eq!(page1.entries.len(), 2);
    assert_eq!(page1.next_offset, Some(2));
    assert_eq!(page1.total, 3);
    assert!(!page1.no_entries_here);
    r.offset = 2;
    let page2 = grep(&r).unwrap();
    assert_eq!(page2.entries.len(), 1);
    assert!(page2.next_offset.is_none());
    // 两页合起来覆盖全部命中
    let mut all: Vec<String> = page1.entries.iter().map(|e| e.path.clone()).collect();
    all.extend(page2.entries.iter().map(|e| e.path.clone()));
    assert_eq!(all.len(), 3);
}

#[test]
fn offset_beyond_total_marks_no_entries_here() {
    let root = temp_root();
    write_fixture(&root);
    let mut r = req(&root);
    r.offset = 99;
    let out = grep(&r).unwrap();
    assert!(out.entries.is_empty());
    assert!(
        out.no_entries_here,
        "越界 offset 必须显式标注「此处没有条目」"
    );
    assert_eq!(out.total, 3);
    assert!(out.next_offset.is_none());
}

#[test]
fn invalid_glob_filter_reports_parse_error() {
    let root = temp_root();
    write_fixture(&root);
    let mut r = req(&root);
    r.glob_filter = Some("src/[unclosed");
    let err = grep(&r).unwrap_err().to_string();
    assert!(err.starts_with("glob 模式无法解析："), "实际错误：{err}");
}

#[test]
fn glob_filter_narrows_results() {
    let root = temp_root();
    write_fixture(&root);
    let mut r = req(&root);
    r.glob_filter = Some("src/*.rs");
    let out = grep(&r).unwrap();
    let paths: Vec<&str> = out.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths.len(), 3);
    assert!(paths.iter().all(|p| p.starts_with("src/")));
}

#[test]
fn single_file_root_searches_only_that_file() {
    let root = temp_root();
    write_fixture(&root);
    let file = root.join("src/app.rs");
    let mut r = req(&file);
    r.output_mode = GrepOutputMode::Content;
    let out = grep(&r).unwrap();
    assert_eq!(out.total, 1, "单文件根只搜该文件：{:?}", out.entries);
    assert_eq!(out.entries[0].path, "app.rs", "单文件根条目路径用文件名");
    assert_eq!(out.entries[0].line, Some(2));
    assert!(out.entries[0]
        .text
        .as_deref()
        .unwrap()
        .contains("needle here"));
}

#[test]
fn single_file_root_keeps_sensitive_and_dependency_exclusions() {
    let root = temp_root();
    write_fixture(&root);
    let env_file = root.join(".env");
    let out = grep(&req(&env_file)).unwrap();
    assert!(out.entries.is_empty(), ".env 作为单文件根也必须恒排除");
    assert_eq!(out.total, 0);
    let dep_file = root.join("node_modules/pkg/index.js");
    let out2 = grep(&req(&dep_file)).unwrap();
    assert!(
        out2.entries.is_empty(),
        "依赖目录内文件作为单文件根也必须排除"
    );
}

#[test]
fn single_file_root_respects_glob_filter() {
    let root = temp_root();
    write_fixture(&root);
    let file = root.join("src/app.rs");
    let mut miss = req(&file);
    miss.glob_filter = Some("*.txt");
    assert!(
        grep(&miss).unwrap().entries.is_empty(),
        "glob 不匹配文件名时不命中"
    );
    let mut hit = req(&file);
    hit.glob_filter = Some("*.rs");
    assert_eq!(grep(&hit).unwrap().total, 1, "glob 匹配文件名时命中");
}

#[test]
fn zero_total_never_marks_no_entries_here() {
    let root = temp_root();
    write_fixture(&root);
    let mut r = req(&root);
    r.pattern = "absolutely-not-present-token";
    let out = grep(&r).unwrap();
    assert_eq!(out.total, 0, "确实无匹配");
    assert!(out.entries.is_empty());
    assert!(
        !out.no_entries_here,
        "total==0 是全局无匹配，不得标成 offset 越界"
    );
    r.offset = 5;
    let out2 = grep(&r).unwrap();
    assert!(!out2.no_entries_here, "total==0 时任何 offset 都不是越界");
}
