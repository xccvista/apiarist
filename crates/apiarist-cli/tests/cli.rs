//! CLI 二进制级集成测试：退出码契约（B5）与参数协议冒烟。
//!
//! 退出码表：0 成功 / 1 通用失败 / 2 用法错误 / 3 结构化输出校验失败。
//! 本文件只覆盖「连内核之前就会失败」的路径（格式解析 / 参数解析 / schema
//! 加载 / clap 校验），因此不需要运行中的内核；退出码 3 依赖真实响应体，
//! 其判定锚点（STRUCTURED_OUTPUT_INVALID 前缀）由 output.rs 单测守卫。

use std::io::Write;
use std::process::{Command, Stdio};

struct Cleanup(std::path::PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            eprintln!("清理测试目录失败：{error}");
        }
    }
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "apiarist-cli-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn apiarist() -> Command {
    Command::new(env!("CARGO_BIN_EXE_apiarist"))
}

#[test]
fn unknown_output_format_exits_with_usage_code_before_touching_kernel() {
    let out = apiarist()
        .args(["rpc", "some/method", "{}", "--output-format", "yaml"])
        .output()
        .expect("CLI 二进制应能启动");
    assert_eq!(
        out.status.code(),
        Some(2),
        "非法 --output-format 应按用法错误退出码 2"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("未知 --output-format"),
        "stderr 应说明原因：{stderr}"
    );
    assert!(out.stdout.is_empty(), "用法错误时 stdout 不应有输出");
}

#[test]
fn malformed_params_json_exits_with_usage_code() {
    let out = apiarist()
        .args(["rpc", "some/method", "{not json"])
        .output()
        .expect("启动");
    assert_eq!(out.status.code(), Some(2), "非法参数 JSON 应退出码 2");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("参数不是合法 JSON"),
        "stderr 文案：{stderr}"
    );
}

#[test]
fn params_that_are_not_an_object_exit_with_usage_code() {
    let out = apiarist()
        .args(["rpc", "some/method", "[1,2]"])
        .output()
        .expect("启动");
    assert_eq!(out.status.code(), Some(2), "数组参数应退出码 2");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("参数必须是 JSON 对象"),
        "stderr 文案：{stderr}"
    );
}

#[test]
fn missing_schema_file_exits_with_usage_code_before_connecting() {
    let out = apiarist()
        .args([
            "rpc",
            "some/method",
            "{}",
            "--output-schema",
            "/nonexistent/apiarist-cli-test-schema.json",
        ])
        .output()
        .expect("启动");
    assert_eq!(
        out.status.code(),
        Some(2),
        "schema 文件缺失应退出码 2（连内核前完成）"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("读取 schema 文件"), "stderr 文案：{stderr}");
}

#[test]
fn clap_rejects_missing_required_arguments_with_usage_code() {
    // rpc 的 method 是必填位置参数；缺省直接是 clap 用法错误（退出码 2）。
    let out = apiarist().arg("rpc").output().expect("启动");
    assert_eq!(
        out.status.code(),
        Some(2),
        "缺必填参数应走 clap 用法错误退出码 2"
    );
    // 未知子命令同样拒绝。
    let out = apiarist()
        .arg("definitely-not-a-subcommand")
        .output()
        .expect("启动");
    assert_eq!(out.status.code(), Some(2), "未知子命令应退出码 2");
}

#[test]
fn help_exits_zero_and_lists_the_command_surface() {
    let out = apiarist().arg("--help").output().expect("启动");
    assert_eq!(out.status.code(), Some(0), "--help 应成功退出");
    let stdout = String::from_utf8_lossy(&out.stdout);
    for sub in ["rpc", "orch", "session", "inbox"] {
        assert!(stdout.contains(sub), "--help 应列出子命令 {sub}：{stdout}");
    }
    // 子命令级 --help 同样可用（参数协议冒烟：改名会在这里现形）。
    let out = apiarist().args(["rpc", "--help"]).output().expect("启动");
    assert_eq!(out.status.code(), Some(0), "rpc --help 应成功退出");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("--output-format") && stdout.contains("--output-schema"),
        "rpc --help 应展示结构化输出参数：{stdout}"
    );
}

#[test]
fn project_intake_publish_cancel_exits_without_connecting_to_kernel() {
    let root = temp_dir("intake-root");
    let _root_cleanup = Cleanup(root.clone());
    std::fs::write(root.join("doc"), b"hello\n").unwrap();
    let data_dir = temp_dir("intake-unused-data");
    std::fs::remove_dir_all(&data_dir).unwrap();
    let mut child = apiarist()
        .args([
            "project",
            "intake",
            "publish",
            "--root",
            root.to_str().unwrap(),
            "doc",
        ])
        .env("APIARIST_DATA_DIR", &data_dir)
        .env_remove("APIARIST_CONFIG")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("CLI 应能启动");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"\n")
        .expect("应能写入回车");
    let out = child.wait_with_output().expect("等待 CLI 退出");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert_eq!(out.status.code(), Some(0), "取消应退出 0：{stderr}");
    assert!(
        stdout.contains("已取消，未保存也未发布"),
        "stdout：{stdout}"
    );
    assert!(!data_dir.exists(), "取消路径不应连接或写入内核数据目录");
}

#[test]
fn project_intake_publish_requires_root_and_files() {
    let out = apiarist()
        .args(["project", "intake", "publish"])
        .output()
        .expect("启动");
    assert_eq!(out.status.code(), Some(2), "缺必填参数应退出码 2");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--root") || stderr.contains("required"),
        "stderr：{stderr}"
    );
}
