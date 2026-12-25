//! grep 工具接线支持单文件 path 的测试（复核修复）：相对工作目录显示路径、
//! 不存在路径的指引文案、count 零匹配不误报 offset 越界。

use super::common::{temp_root, temp_store, tool_env, write_fixture};
use crate::permission::Broker;
use crate::tools::execute;
use serde_json::json;
use tokio::sync::{mpsc, watch};

#[tokio::test]
async fn grep_tool_accepts_single_file_path_and_displays_relative_path() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    write_fixture(&wd);
    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = tool_env(&root, &wd, &broker, &out_tx, &store, false);

    let args = json!({"pattern": "needle", "path": "src/app.rs", "output_mode": "content"});
    let out = execute(&env, &mut cancel_rx, "grep", &args).await;

    assert!(out.ok, "单文件 path 应可用：{}", out.output);
    assert!(
        out.output.contains("src/app.rs:2:") && out.output.contains("needle here"),
        "应显示相对工作目录路径与行号：{}",
        out.output
    );
    assert!(!out.output.contains("不是目录"), "{}", out.output);
    assert!(out.output.contains("（共 1 条）"), "{}", out.output);
}

#[tokio::test]
async fn grep_tool_missing_path_reports_not_found_with_guidance() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    write_fixture(&wd);
    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = tool_env(&root, &wd, &broker, &out_tx, &store, false);

    let args = json!({"pattern": "needle", "path": "src/missing.rs"});
    let out = execute(&env, &mut cancel_rx, "grep", &args).await;

    assert!(!out.ok, "不存在的路径应报错：{}", out.output);
    assert!(out.output.contains("搜索路径不存在"), "{}", out.output);
    assert!(
        out.output.contains("目录或单个文件"),
        "应给出 path 可传目录或文件的指引：{}",
        out.output
    );
}

#[tokio::test]
async fn grep_tool_count_zero_matches_is_plain_no_match() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    write_fixture(&wd);
    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(8);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = tool_env(&root, &wd, &broker, &out_tx, &store, false);

    let args = json!({"pattern": "zzz-no-such-token-anywhere", "output_mode": "count"});
    let out = execute(&env, &mut cancel_rx, "grep", &args).await;

    assert!(out.ok, "无匹配仍是正常结果：{}", out.output);
    assert!(
        out.output.contains("无匹配"),
        "应直说无匹配：{}",
        out.output
    );
    assert!(
        !out.output.contains("offset 越界"),
        "零匹配不得误报 offset 越界：{}",
        out.output
    );
    assert!(
        !out.output.contains("此处没有条目"),
        "零匹配不得误报此处没有条目：{}",
        out.output
    );
}
