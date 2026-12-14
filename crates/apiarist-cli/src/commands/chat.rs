//! CLI 命令：chat。

use anyhow::{anyhow, Result};
use apiarist_core::client::Client;
use serde_json::json;

pub(crate) async fn chat(session: Option<String>, text: String) -> Result<()> {
    let mut c = Client::connect().await?;
    let session_id = match session {
        Some(s) => s,
        None => {
            let r = c.call("session/new", json!({}), |_| {}).await?;
            r["sessionId"]
                .as_str()
                .ok_or_else(|| anyhow!("新建会话失败"))?
                .to_string()
        }
    };

    let r = c
        .call_with(
            "session/prompt",
            json!({ "sessionId": session_id, "text": text }),
            |n| {
                match n["method"].as_str() {
                    Some("session/update") => {
                        if let Some(t) = n["params"]["delta"]["text"].as_str() {
                            print!("{t}");
                            use std::io::Write;
                            let _ = std::io::stdout().flush();
                        }
                    }
                    Some("tool/update") => {
                        print_tool_progress(n);
                    }
                    Some("permission/request") => return terminal_permission_reply(n),
                    _ => {}
                }
                None
            },
        )
        .await?;
    println!();
    println!(
        "[会话 {} | 结束原因 {} | 字数 {} | 工具回合 {} | 工作目录 {}]",
        session_id,
        r["stopReason"].as_str().unwrap_or("?"),
        r["chars"].as_i64().unwrap_or(0),
        r["toolRounds"].as_i64().unwrap_or(0),
        r["workingDir"].as_str().unwrap_or("-"),
    );
    Ok(())
}

/// 工具执行进度：只打印短预览，完整输出在模型上下文与状态库里。
pub(crate) fn print_tool_progress(n: &serde_json::Value) {
    use std::io::Write;
    let p = &n["params"];
    let name = p["name"].as_str().unwrap_or("?");
    match p["phase"].as_str() {
        Some("start") => {
            println!();
            println!(
                "[工具] {name} 参数 {}",
                p["arguments"].as_str().unwrap_or("")
            );
        }
        Some("result") => {
            let out = p["output"].as_str().unwrap_or("");
            let short: String = out.chars().take(600).collect();
            println!(
                "[工具结果] {name} ok={} {}",
                p["ok"].as_bool().unwrap_or(false),
                plain_text(&short)
            );
        }
        _ => {}
    }
    let _ = std::io::stdout().flush();
}

/// CLI 的授权确认：内核在工具执行前推 `permission/request`，这里读一行用户输入并回裁定。
/// 默认拒绝；不认识的输入、超时关闭 stdin 都按拒绝处理。
pub(crate) fn terminal_permission_reply(
    n: &serde_json::Value,
) -> Option<(String, serde_json::Value)> {
    use std::io::Write;
    let p = &n["params"];
    println!();
    println!("===== 需要授权 =====");
    println!("{}", plain_text(p["summary"].as_str().unwrap_or("")));
    println!("{}", plain_text(p["detail"].as_str().unwrap_or("")));
    println!("{}", plain_text(p["scope"].as_str().unwrap_or("")));
    println!("[1] 允许一次  [2] 本会话允许  [3] 拒绝（默认）");
    print!("请选择：");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    let decision = match line.trim() {
        "1" => "allow_once",
        "2" => "allow_session",
        _ => "deny",
    };
    Some((
        "permission/reply".to_string(),
        json!({
            "requestId": p["requestId"].as_str().unwrap_or(""),
            "decision": decision,
        }),
    ))
}

/// 模型生成的命令 / 路径可能含终端转义序列；展示前剥掉控制字符（安全基线 §6）。
pub(crate) fn plain_text(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            // 去掉 ESC 序列（CSI/OSC 的终结字符一并吞掉）
            if it.peek() == Some(&'[') {
                it.next();
                while let Some(&n) = it.peek() {
                    it.next();
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\r' || matches!(c, '\u{200b}'..='\u{200f}') || matches!(c, '\u{202a}'..='\u{202e}')
        {
            continue;
        }
        out.push(c);
    }
    out
}
