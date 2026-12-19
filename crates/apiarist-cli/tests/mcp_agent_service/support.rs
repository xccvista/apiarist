//! CLI / MCP 端到端测试辅助。

use rmcp::model::CallToolResult;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

pub struct ChildGuard(pub Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "apiarist-cli-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(dir.join("ws-alpha")).expect("创建临时目录");
    dir
}

pub fn toml_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub async fn wait_endpoint(data_dir: &Path) -> (u16, String) {
    let file = data_dir.join("endpoint.json");
    for _ in 0..200 {
        if let Ok(raw) = std::fs::read_to_string(&file) {
            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                if let (Some(port), Some(token)) = (
                    v["port"].as_u64().and_then(|p| u16::try_from(p).ok()),
                    v["token"].as_str(),
                ) {
                    return (port, token.to_string());
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("内核未在 10s 内写出 endpoint.json: {}", file.display());
}

pub fn write_config(root: &Path, project: &str) -> PathBuf {
    let cfg = root.join("agent-service.toml");
    let journal = root.join("journal");
    let text = format!(
        r#"
callerId = "cli-e2e"
journalDir = "{}"

[policy]
allowedProjects = ["{project}"]
allowTaskSubmit = true
allowTaskControl = true
allowKnowledgeQuery = true
allowKnowledgePropose = true
maxTasksPerWorkflow = 3
maxConcurrency = 2
maxOpenWorkflowsPerProject = 8

[models]
localEndpoints = ["ep-cli"]

[knowledge]
maxBytes = 32000
"#,
        toml_path(&journal)
    );
    std::fs::write(&cfg, text).expect("写策略配置");
    cfg
}

pub fn envelope_from(result: &CallToolResult) -> Value {
    let content = serde_json::to_value(&result.content).expect("序列化 content");
    let text = content[0]["text"].as_str().expect("工具结果应含 JSON 文本");
    serde_json::from_str(text).expect("工具结果文本应为 JSON 信封")
}

pub fn run_agent_cli(
    bin: &Path,
    data_dir: &Path,
    args: &[&str],
    stdin: Option<&str>,
) -> (i32, Value) {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .env("APIARIST_DATA_DIR", data_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd.spawn().expect("启动 apiarist agent");
    if let Some(input) = stdin {
        child
            .stdin
            .as_mut()
            .expect("stdin pipe")
            .write_all(input.as_bytes())
            .expect("写 stdin");
    }
    let out = child.wait_with_output().expect("等待 CLI");
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let parsed = serde_json::from_str::<Value>(&stdout).unwrap_or_else(|e| {
        panic!(
            "CLI stdout 不是单一 JSON 信封 ({e}): {stdout:?}; stderr={:?}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code().unwrap_or(-1), parsed)
}
