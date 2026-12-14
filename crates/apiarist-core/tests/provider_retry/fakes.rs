//! provider_retry 共用设施：脚本化假上游 + SSE/排空小工具。
//! 仿 `worker_tool_loop/fakes.rs` 的 TcpListener 形态，但应答可带状态码与
//! 响应头（重试用例要造 429/5xx），故单独一份。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use apiarist_core::provider::Delta;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

/// 脚本化应答的一步：状态行 + 附加响应头 + 响应体。
#[derive(Clone)]
pub struct Step {
    pub status: &'static str,
    pub headers: &'static [(&'static str, &'static str)],
    pub body: String,
}

/// 假上游：按脚本顺序应答并记录请求数；脚本走到最后一步后**重复最后一步**
/// （「恒 429 直到预算耗尽」用单步脚本表达）。
pub struct FakeUpstream {
    pub base_url: String,
    pub hits: Arc<AtomicUsize>,
}

impl FakeUpstream {
    pub async fn start(script: Vec<Step>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let script = Arc::new(Mutex::new(script));
        let hits_spawn = hits.clone();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                hits_spawn.fetch_add(1, Ordering::SeqCst);
                let script = script.clone();
                tokio::spawn(async move {
                    // 请求头+体必须读掉再应答，否则半边关闭可能 RST 掉响应。
                    if read_request(&mut sock).await.is_none() {
                        return;
                    }
                    let Some(step) = next_step(&script) else {
                        return;
                    };
                    let mut head = format!("HTTP/1.1 {}\r\n", step.status);
                    for (k, v) in step.headers {
                        head.push_str(&format!("{k}: {v}\r\n"));
                    }
                    head.push_str(&format!(
                        "content-length: {}\r\nconnection: close\r\n\r\n",
                        step.body.len()
                    ));
                    let _ = sock.write_all(head.as_bytes()).await;
                    let _ = sock.write_all(step.body.as_bytes()).await;
                    let _ = sock.flush().await;
                    // drop sock = 关闭连接：禁止连接池复用，保证「请求数 = 尝试数」。
                });
            }
        });
        Self {
            base_url: format!("http://{addr}/v1"),
            hits,
        }
    }

    /// 已收到的请求数（连接数）：断言「重试了几次」用。
    pub fn hit_count(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

/// 取下一步应答：脚本未耗尽时弹出首步，否则重复最后一步。
fn next_step(script: &Mutex<Vec<Step>>) -> Option<Step> {
    let mut s = script.lock().unwrap();
    if s.len() <= 1 {
        s.first().cloned()
    } else {
        Some(s.remove(0))
    }
}

/// 读一个 HTTP 请求：头部（至 \r\n\r\n）+ 按 Content-Length 读满 body。
async fn read_request(sock: &mut tokio::net::TcpStream) -> Option<()> {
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
    // 请求体可能被 TCP 分包：必须边读边追加，否则 buf 长度不变会死循环。
    while buf.len() < header_end + 4 + len {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    Some(())
}

/// 一轮正常收尾的 SSE：delta 帧 + finish_reason 帧 + [DONE]。
pub fn sse_ok(text: &str) -> String {
    format!(
        "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{text}\"}},\"finish_reason\":null}}]}}\n\n\
         data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\n\
         data: [DONE]\n\n"
    )
}

/// 排空接收端：返回（已收正文，错误文案）。Done/Err 即收尾。
pub async fn drain(
    mut rx: mpsc::Receiver<Result<Delta, anyhow::Error>>,
) -> (String, Option<String>) {
    let mut text = String::new();
    let mut err = None;
    while let Some(item) = rx.recv().await {
        match item {
            Ok(Delta::Content { text: t }) => text.push_str(&t),
            Ok(Delta::Done) => break,
            Err(e) => {
                err = Some(e.to_string());
                break;
            }
            _ => {}
        }
    }
    (text, err)
}
