//! selector 契约守门：[`CONTRACT_FIXED`](crate::ui::test_selectors::CONTRACT_FIXED)
//! 里的每个固定 selector 必须在真实 `ApiaristView` 的默认会话视图里渲染得到。
//!
//! 它把「标签被删 / 被改名导致覆盖面悄悄缩水」变成一条明确的红，
//! 而不是散落在各用例里的「expect 突然找不到元素」。
//! 动态键（`session-*` / `msg-*` / `approval-*`）的覆盖由场景用例按场景断言。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gpui::TestAppContext;

use crate::ui::test_selectors::{CONTRACT_FIXED, DYNAMIC_PREFIXES};
use crate::ui::tests_harness::reveals::REVEALS;
use crate::ui::tests_harness::survey;
use crate::ui::tests_harness::{Scene, UiHarness};

#[gpui::test]
fn fixed_contract_selectors_are_rendered(cx: &mut TestAppContext) {
    let mut h = UiHarness::open(cx, Scene::new());
    h.redraw();
    for selector in CONTRACT_FIXED {
        assert!(
            h.bounds_of(selector).is_some(),
            "契约 selector 未在真实视图中渲染：{selector}"
        );
    }
}

/// 全量清单：`survey` 的每视图默认态 + 壳层，加 `REVEALS` 的所有触发/出现/收回键。
/// 命名与挂点核查都跑这一份，新增节点只要登记进清单就自动被管。
fn all_registry_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = survey::CHROME.to_vec();
    for key in survey::VIEW_KEYS {
        names.extend_from_slice(survey::view_selectors(key));
    }
    for rv in REVEALS {
        names.extend_from_slice(rv.pre);
        names.push(rv.trigger);
        names.extend_from_slice(rv.appears);
        names.push(rv.close);
        names.extend_from_slice(rv.gone);
    }
    names
}

fn is_dynamic(name: &str) -> bool {
    DYNAMIC_PREFIXES.iter().any(|p| name.starts_with(p))
}

fn is_kebab_ascii(name: &str) -> bool {
    !name.is_empty()
        && name.is_ascii()
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// 覆盖守门：`shell::ALL` 的每个一级视图都必须登记进 `VIEW_KEYS`。
/// `view_selectors` 对未登记的键回落空清单，新增一级视图若忘了同步，
/// 该视图会静默免检默认态 selector（测试评审报告 P3）。
#[test]
fn every_shell_view_is_covered_by_survey() {
    for view in crate::shell::ALL {
        let key = view.key();
        assert!(
            survey::VIEW_KEYS.contains(&key),
            "一级视图 key={key} 未登记进 survey::VIEW_KEYS，将静默免检默认态 selector"
        );
    }
}

/// 命名规范核查：kebab-case、纯 ASCII（禁中文文案）、无空段。
#[test]
fn registry_names_are_kebab_case_ascii() {
    let bad: Vec<&str> = all_registry_names()
        .into_iter()
        .filter(|n| !is_kebab_ascii(n))
        .collect();
    assert!(
        bad.is_empty(),
        "以下 selector 不符合 kebab-case ASCII 规范（禁止中文文案、大写、空格、连续连字符）：{bad:?}"
    );
}

/// 挂点核查：清单里每个**固定名**都必须以字符串字面量出现在生产渲染代码里。
/// 防的是「清单写了但生产漏挂 `.debug_selector()`／名字拼错」——这种失配在无头测试里
/// 表现为「节点永远不可寻址」，用例作者只会以为元素没渲染。
#[test]
fn registry_names_have_production_hooks() {
    let literals = prod_string_literals();
    let mut missing: Vec<&str> = Vec::new();
    let mut unchecked = 0usize;
    for name in all_registry_names() {
        if is_dynamic(name) {
            unchecked += 1;
            continue;
        }
        if !literals.contains(name) {
            missing.push(name);
        }
    }
    missing.sort_unstable();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "清单里这些 selector 在生产代码中没有字面量挂点（漏挂 debug_selector 或名字写错）：{missing:?}；\
         动态前缀跳过 {unchecked} 个（前缀表见 test_selectors::DYNAMIC_PREFIXES）"
    );
}

/// 同一视图内的默认态清单不得重名：`debug_bounds` 按名取盒子，一帧内重名即互相覆盖。
#[test]
fn registry_names_are_unique_within_each_view() {
    let mut dup: Vec<String> = Vec::new();
    for key in survey::VIEW_KEYS {
        let names = survey::view_selectors(key);
        let mut seen: HashSet<&str> = HashSet::new();
        for name in names {
            if !seen.insert(name) {
                dup.push(format!("{key}/{name}"));
            }
        }
    }
    assert!(
        dup.is_empty(),
        "这些视图的清单内有重名 selector（一帧内会互相覆盖，寻址不可靠）：{dup:?}"
    );
}

/// 场景 JSON 里出现的 selector 同样要能在生产代码找到挂点。
/// 场景里的**反向断言**（`present: false`）跑不出「名字写错」——名字不存在时它永远
/// 通过；这条核查专治这类静默失效。
#[test]
fn scenario_selectors_have_production_hooks() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ui/scenarios");
    let literals = prod_string_literals();
    let mut missing: Vec<String> = Vec::new();
    let mut checked = 0usize;
    let entries = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("场景目录 {} 读不了：{e}", dir.display()));
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "json") {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let Ok(file) = serde_json::from_str::<serde_json::Value>(&text) else {
                continue; // JSON 合法性由 runner 负责报错
            };
            let Some(steps) = file["steps"].as_array() else {
                continue;
            };
            for step in steps {
                let Some(name) = step["selector"].as_str() else {
                    continue;
                };
                if is_dynamic(name) {
                    continue;
                }
                checked += 1;
                if !literals.contains(name) {
                    missing.push(format!(
                        "{}:{}",
                        path.file_name().unwrap_or_default().to_string_lossy(),
                        name
                    ));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "场景 JSON 里这些 selector 在生产代码没有字面量挂点（名字写错时反向断言会假通过）：{missing:?}；\
         核查 {checked} 个固定名"
    );
}

/// 是否测试文件/测试目录：`tests_*.rs`、`ui_tests*.rs`、`tests*/` 目录。
fn is_test_path(path: &Path) -> bool {
    path.components().any(|c| match c.as_os_str().to_str() {
        Some(s) => s.starts_with("tests") || s.starts_with("ui_tests"),
        None => false,
    })
}

/// 生产源码里出现过的所有字符串字面量（跳过测试文件）。
fn prod_string_literals() -> HashSet<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = HashSet::new();
    let mut stack: Vec<PathBuf> = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            // 测试文件里的字面量不算生产挂点；`test_selectors.rs`（契约表）例外——
            // 它是挂点名字的真源，常量值要计入「已声明」。
            if is_test_path(&path) {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                collect_string_literals(&text, &mut out);
            }
        }
    }
    out
}

/// 粗粒度抽取 `"..."` 字面量：只用于「名字是否出现过」的核查，不需要处理转义。
fn collect_string_literals(text: &str, out: &mut HashSet<String>) {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'"' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut escaped = false;
        let mut end = None;
        while j < bytes.len() {
            let c = bytes[j];
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == b'"' {
                end = Some(j);
                break;
            } else if c == b'\n' {
                break; // 多行字符串（r#""# / 原始串）不参与核查
            }
            j += 1;
        }
        match end {
            Some(e) => {
                if e > i + 1 {
                    out.insert(text[i + 1..e].to_string());
                }
                i = e + 1;
            }
            None => i += 1,
        }
    }
}
