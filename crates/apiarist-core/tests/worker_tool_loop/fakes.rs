//! 假 OpenAI 兼容服务端：SSE 脚本化应答 + 请求体记录（worker_tool_loop 共用）。

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// `/props` 恒 404（档位探测安静降级 Generic）；`/chat/completions` 按脚本队列
/// 依次应答 SSE，请求体按到达顺序记入 `requests` 供断言。
///
/// 脚本哨兵 `HTTP <status>:<body>`：以该状态码与响应体应答（注入模板拒绝、
/// 鉴权失败等 provider 端错误）；其余条目按 SSE 轮次应答。
pub struct FakeProvider {
    pub base_url: String,
    pub requests: Arc<Mutex<Vec<Value>>>,
}

impl FakeProvider {
    pub async fn start(script: Vec<String>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let requests: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let script = Arc::new(Mutex::new(script));
        let reqs_spawn = requests.clone();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let script = script.clone();
                let requests = reqs_spawn.clone();
                tokio::spawn(async move {
                    let Some(req) = read_request(&mut sock).await else {
                        return;
                    };
                    let path = req["path"].as_str().unwrap_or("").to_string();
                    // 探测请求可能带 `?model=` 查询串（多模型端点），按路径前缀判定。
                    let path_only = path.split('?').next().unwrap_or("");
                    if path_only.ends_with("/props") {
                        let _ = sock
                            .write_all(b"HTTP/1.1 404 Not Found\r\nconnection: close\r\ncontent-length: 0\r\n\r\n")
                            .await;
                        return;
                    }
                    requests.lock().unwrap().push(req["body"].clone());
                    let next = {
                        let mut s = script.lock().unwrap();
                        if s.is_empty() {
                            String::new()
                        } else {
                            s.remove(0)
                        }
                    };
                    let resp = match next.strip_prefix("HTTP ") {
                        Some(spec) => {
                            let (status, body) =
                                spec.split_once(':').map_or((spec, ""), |(s, b)| (s, b));
                            format!(
                                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                                body.len()
                            )
                        }
                        None => format!(
                            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{next}"
                        ),
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.flush().await;
                    // drop sock = 关闭连接：流必须看到 EOF 才会收尾发 Done。
                });
            }
        });
        Self {
            base_url: format!("http://{addr}/v1"),
            requests,
        }
    }
}

/// 读一个 HTTP 请求：头部（至 \r\n\r\n）+ 按 Content-Length 读满 body。
async fn read_request(sock: &mut tokio::net::TcpStream) -> Option<Value> {
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 8192];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_lowercase();
    let len: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    let body_start = header_end + 4;
    while buf.len() < body_start + len {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let path = head
        .lines()
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .unwrap_or("")
        .to_string();
    let body = serde_json::from_slice::<Value>(&buf[body_start..body_start + len]).ok();
    Some(json!({ "path": path, "body": body }))
}

/// 一轮 SSE：delta 帧 + finish_reason 帧 + [DONE]。
fn sse_round(delta: Value, finish: &str) -> String {
    let frame = |d: Value, fr: Option<&str>| {
        format!(
            "data: {}\n\n",
            serde_json::to_string(&json!({ "choices": [{ "delta": d, "finish_reason": fr }] }))
                .unwrap()
        )
    };
    format!(
        "{}{}data: [DONE]\n\n",
        frame(delta, None),
        frame(json!({}), Some(finish))
    )
}

/// 注入一次工具调用的轮次（arguments 是 OpenAI 形态的 JSON 字符串）。
pub fn tool_round(call_id: &str, name: &str, args: Value) -> String {
    sse_round(
        json!({ "tool_calls": [{
            "index": 0, "id": call_id, "type": "function",
            "function": { "name": name, "arguments": args.to_string() }
        }]}),
        "tool_calls",
    )
}

/// 同 [`tool_round`]，但同一帧里带正文：用于「模型边说边调工具」的轮次。
pub fn tool_round_with_text(call_id: &str, name: &str, args: Value, text: &str) -> String {
    sse_round(
        json!({
            "content": text,
            "tool_calls": [{
                "index": 0, "id": call_id, "type": "function",
                "function": { "name": name, "arguments": args.to_string() }
            }]
        }),
        "tool_calls",
    )
}

/// 纯正文收尾轮次。
pub fn text_round(text: &str) -> String {
    text_round_with_finish(text, "stop")
}

/// 指定 `finish_reason` 的纯正文轮次：`"length"` 用来模拟被输出预算截断。
pub fn text_round_with_finish(text: &str, finish: &str) -> String {
    sse_round(json!({ "content": text }), finish)
}

/// 空响应轮次：无正文、无工具调用（r6b 实测的瞬时模型抖动形态，
/// `finish_reason` 非 length → turn 判 `empty`）。
pub fn empty_round() -> String {
    sse_round(json!({}), "stop")
}
