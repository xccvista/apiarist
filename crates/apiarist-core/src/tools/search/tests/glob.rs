//! glob 检索核心单元测试（T2-SEARCH 验收补全）：基本匹配 / Modified 排序 /
//! 分页截断 / 敏感恒排除 / 非法模式报错。夹具复用 common.rs 的真实 temp 目录。

use super::super::glob::{glob_search, GlobRequest, GlobSort, GLOB_DEFAULT_LIMIT};
use super::common::{temp_root, write_fixture};

/// 构造请求的简写（字段多，逐个用例写太吵）。
fn req<'a>(
    pattern: &'a str,
    root: &'a std::path::Path,
    sort: GlobSort,
    limit: Option<usize>,
    offset: usize,
    include_ignored: bool,
) -> GlobRequest<'a> {
    GlobRequest {
        pattern,
        root,
        sort,
        limit,
        offset,
        include_ignored,
    }
}

#[test]
fn glob_matches_files_under_src() {
    let root = temp_root();
    write_fixture(&root);
    let out = glob_search(&req("src/*.rs", &root, GlobSort::None, None, 0, false))
        .expect("glob 检索应成功");
    assert_eq!(out.total, 3, "src 下应有 3 个 .rs 文件");
    assert!(
        out.paths.contains(&"src/app.rs".to_string()),
        "应命中 app.rs：{:?}",
        out.paths
    );
    assert!(
        out.paths.contains(&"src/crlf.rs".to_string()),
        "应命中 crlf.rs：{:?}",
        out.paths
    );
}

#[test]
fn modified_sort_returns_mtime_descending() {
    let root = temp_root();
    write_fixture(&root);
    let out = glob_search(&req("src/*.rs", &root, GlobSort::Modified, None, 0, false))
        .expect("glob 检索应成功");
    // 期望从 os metadata 独立计算：结果相邻条目 mtime 非增（平局允许稳定序）。
    let mtimes: Vec<std::time::SystemTime> = out
        .paths
        .iter()
        .map(|p| {
            std::fs::metadata(root.join(p))
                .expect("读取条目元数据失败")
                .modified()
                .expect("条目无 mtime")
        })
        .collect();
    for w in mtimes.windows(2) {
        assert!(w[0] >= w[1], "Modified 排序应 mtime 非增：{w:?}");
    }
}

#[test]
fn default_limit_caps_at_two_hundred_with_cursor() {
    let root = temp_root();
    for i in 0..205 {
        std::fs::write(root.join(format!("f{i:03}.rs")), b"x").expect("写入夹具文件失败");
    }
    assert_eq!(GLOB_DEFAULT_LIMIT, 200, "默认上限应为 200（mcode 口径）");
    let out =
        glob_search(&req("*.rs", &root, GlobSort::None, None, 0, false)).expect("glob 检索应成功");
    assert_eq!(out.total, 205, "总命中应为 205");
    assert_eq!(out.paths.len(), 200, "默认上限应截断到 200 条");
    assert_eq!(out.next_offset, Some(200), "续读游标应指向第 201 条");
    let page2 =
        glob_search(&req("*.rs", &root, GlobSort::None, None, 200, false)).expect("续读应成功");
    assert_eq!(page2.paths.len(), 5, "第二页应剩 5 条");
    assert_eq!(page2.next_offset, None, "末页不应再有游标");
}

#[test]
fn sensitive_env_and_dep_dirs_excluded_even_with_include_ignored() {
    let root = temp_root();
    write_fixture(&root);
    let out =
        glob_search(&req("**/*", &root, GlobSort::None, None, 0, true)).expect("glob 检索应成功");
    assert!(
        !out.paths
            .iter()
            .any(|p| p == ".env" || p.ends_with("/.env")),
        ".env 应恒排除（include_ignored 绕不开）：{:?}",
        out.paths
    );
    assert!(
        !out.paths.iter().any(|p| p.contains("node_modules")),
        "依赖目录应恒排除：{:?}",
        out.paths
    );
    assert!(
        out.paths.iter().any(|p| p == "ignored.txt"),
        "include_ignored=true 应放回 .gitignore 命中项：{:?}",
        out.paths
    );
}

#[test]
fn invalid_glob_pattern_reports_parse_error() {
    let root = temp_root();
    let err = glob_search(&req("[", &root, GlobSort::None, None, 0, false))
        .expect_err("非法 glob 模式应返回 Err");
    assert!(
        err.to_string().contains("glob 模式无法解析"),
        "错误文案应带解析指引，实际：{err}"
    );
}
