//! grep / glob 工具接线测试：走真实 `execute()` 分发 + 真实 temp 目录。
//! 检索核心语义（三态 / 分页 / 排除规则）已由 tests/grep.rs、tests/glob.rs 覆盖，
//! 这里只测接线：gate_fs 读档、参数透传、文案渲染（含分页尾注与越界标注）。

use super::common::{temp_root, temp_store, tool_env, write_fixture};
use crate::permission::{Broker, Decision};
use crate::tools::execute;
use serde_json::{json, Value};
use std::time::{Duration, UNIX_EPOCH};
use tokio::sync::{mpsc, watch};

#[tokio::test]
async fn grep_tool_renders_paths_and_total() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    write_fixture(&wd);
    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = tool_env(&root, &wd, &broker, &out_tx, &store, false);

    let out = execute(&env, &mut cancel_rx, "grep", &json!({"pattern": "needle"})).await;

    assert!(out.ok, "{}", out.output);
    for expected in ["src/app.rs", "src/util.rs", "src/crlf.rs"] {
        assert!(
            out.output.contains(expected),
            "应列出 {expected}：{}",
            out.output
        );
    }
    assert!(out.output.contains("共 3 条"), "{}", out.output);
}

#[tokio::test]
async fn grep_tool_content_mode_has_line_numbers() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    write_fixture(&wd);
    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = tool_env(&root, &wd, &broker, &out_tx, &store, false);

    let out = execute(
        &env,
        &mut cancel_rx,
        "grep",
        &json!({"pattern": "needle", "output_mode": "content"}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert!(
        out.output.contains("src/app.rs:2:"),
        "content 模式应带 1 起行号（路径:行号: 内容）：{}",
        out.output
    );
    assert!(out.output.contains("needle here"), "{}", out.output);
}

#[tokio::test]
async fn grep_tool_pagination_footer_carries_next_offset() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    write_fixture(&wd);
    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = tool_env(&root, &wd, &broker, &out_tx, &store, false);

    let out = execute(
        &env,
        &mut cancel_rx,
        "grep",
        &json!({"pattern": "needle", "limit": 2}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert!(out.output.contains("本页 2 条"), "{}", out.output);
    assert!(
        out.output.contains("续读传 offset=2"),
        "有剩余条目必须给续读游标：{}",
        out.output
    );
    assert!(
        out.output.contains("保留其余搜索参数"),
        "续读语义要强调保留参数（§5.7）：{}",
        out.output
    );
}

#[tokio::test]
async fn grep_tool_offset_beyond_total_says_no_entries_here() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    write_fixture(&wd);
    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = tool_env(&root, &wd, &broker, &out_tx, &store, false);

    let out = execute(
        &env,
        &mut cancel_rx,
        "grep",
        &json!({"pattern": "needle", "offset": 99}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert!(
        out.output.contains("此处没有条目"),
        "越界 offset 不得静默空结果（§5.7）：{}",
        out.output
    );
    assert!(out.output.contains("不是全局无匹配"), "{}", out.output);
}

#[tokio::test]
async fn grep_tool_sensitive_files_stay_excluded_with_include_ignored() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    write_fixture(&wd);
    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = tool_env(&root, &wd, &broker, &out_tx, &store, false);

    let out = execute(
        &env,
        &mut cancel_rx,
        "grep",
        &json!({"pattern": "needle", "include_ignored": true}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert!(
        !out.output.contains(".env"),
        "敏感文件恒排除，include_ignored 也绕不开（Q3）：{}",
        out.output
    );
    assert!(
        out.output.contains("ignored.txt"),
        "include_ignored 应放回 .gitignore 命中项：{}",
        out.output
    );
}

#[tokio::test]
async fn glob_tool_modified_sort_puts_newest_first() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    let a = wd.join("a.txt");
    let b = wd.join("b.txt");
    std::fs::write(&a, "a\n").unwrap();
    std::fs::write(&b, "b\n").unwrap();
    // mtime 显式固定（不用当前时间，避免 flaky）：b 比 a 新。
    std::fs::File::open(&a)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(100))
        .unwrap();
    std::fs::File::open(&b)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(200))
        .unwrap();
    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = tool_env(&root, &wd, &broker, &out_tx, &store, false);

    let out = execute(
        &env,
        &mut cancel_rx,
        "glob",
        &json!({"pattern": "*.txt", "sort": "modified"}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    let pb = out.output.find("b.txt").expect("应列出 b.txt");
    let pa = out.output.find("a.txt").expect("应列出 a.txt");
    assert!(
        pb < pa,
        "sort=modified 应把最近修改的 b.txt 排在前面：{}",
        out.output
    );
}

#[tokio::test]
async fn grep_tool_outside_dir_honors_denied_approval() {
    let root = temp_root();
    let wd = root.join("wd");
    let outside = root.join("outside");
    std::fs::create_dir_all(&wd).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("x.txt"), "needle\n").unwrap();
    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, mut out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = tool_env(&root, &wd, &broker, &out_tx, &store, false);

    // 目录外检索先走 gate_fs 读档（§5.7 授权），用户判否即拒绝。
    let args = json!({"pattern": "needle", "path": "../outside"});
    let fut = execute(&env, &mut cancel_rx, "grep", &args);
    tokio::pin!(fut);
    let frame = tokio::select! {
        out = &mut fut => panic!("应先发起授权请求：{}", out.output),
        f = out_rx.recv() => f.expect("应收到 permission/request"),
    };
    let v: Value = serde_json::from_str(&frame).unwrap();
    broker
        .reply(v["params"]["requestId"].as_str().unwrap(), Decision::Deny)
        .unwrap();
    let out = fut.await;

    assert!(!out.ok, "判否后不得执行检索");
    assert!(out.output.contains("用户拒绝"), "{}", out.output);
}
