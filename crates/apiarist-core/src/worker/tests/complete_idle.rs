//! ADR 0041 D6：`complete` 无外层整轮超时、读空闲超时毫秒级可注入（VT-27 / VT-28）。

use super::{temp_store, test_runtime};
use crate::provider::ChatMessage;
use crate::worker::complete::{complete, CompleteOptions};
use serde_json::json;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// 在 127.0.0.1 临时端口起一个最小 HTTP/1.1 连接关闭式 SSE 服务。
/// 每段 `(delay, sse_text)` 先 sleep delay 再 write+flush，精确控制网络层字节间隔。
/// 返回 (base_url, JoinHandle)。
async fn spawn_sse_server(
    script: Vec<(Duration, String)>,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定本地临时端口");
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let handle = tokio::spawn(async move {
        let Ok((mut sock, _)) = listener.accept().await else {
            return;
        };
        let mut head_buf = Vec::new();
        let mut tmp = [0u8; 1024];
        loop {
            match sock.read(&mut tmp).await {
                Ok(0) | Err(_) => return,
                Ok(n) => {
                    head_buf.extend_from_slice(&tmp[..n]);
                    if head_buf.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
            }
        }
        let head =
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
        if sock.write_all(head).await.is_err() {
            return;
        }
        for (delay, frame) in script {
            tokio::time::sleep(delay).await;
            if sock.write_all(frame.as_bytes()).await.is_err() || sock.flush().await.is_err() {
                break;
            }
        }
        let _closed = sock.shutdown().await;
    });
    (base_url, handle)
}

fn content_frame(text: &str, finish: bool) -> String {
    let fr = if finish {
        json!("stop")
    } else {
        serde_json::Value::Null
    };
    format!(
        "data: {}\n\n",
        json!({
            "id": "test-sse",
            "object": "chat.completion.chunk",
            "choices": [{"index": 0, "delta": {"content": text}, "finish_reason": fr}]
        })
    )
}

fn user_msg(text: &str) -> Vec<ChatMessage> {
    vec![ChatMessage {
        role: "user".into(),
        content: text.into(),
        ..Default::default()
    }]
}

#[tokio::test]
async fn active_sse_stream_slower_than_read_timeout_finishes_without_outer_cutoff() {
    // Arrange：总时长 ~560ms，每 35ms 来一小块；读空闲超时设 200ms。
    // 若 complete 仍包外层 timeout(read_timeout) 或旧硬超时语义错误，会在 200ms 处被掐死。
    let full = "{\"reason\":\"evidence_ok\",\"verdict\":\"pass\"}";
    assert!(
        full.is_ascii(),
        "按字节切分只用 ASCII 保证不切断 UTF-8 字符"
    );
    let mut script = Vec::new();
    let step = full.len() / 16;
    for i in 0..16 {
        let start = i * step;
        let end = if i == 15 { full.len() } else { (i + 1) * step };
        let delay = if i == 0 {
            Duration::from_millis(5)
        } else {
            Duration::from_millis(35)
        };
        let piece = &full[start..end];
        script.push((delay, content_frame(piece, false)));
    }
    script.push((
        Duration::from_millis(35),
        content_frame("", true) + "data: [DONE]\n\n",
    ));
    let (base_url, server) = spawn_sse_server(script).await;
    let (_dir, store) = temp_store();
    let rt = test_runtime(&store);
    let ep = rt
        .models
        .upsert(
            "ep-sse",
            "慢流测试端点",
            &base_url,
            None,
            &["m".to_string()],
            true,
        )
        .unwrap();

    // Act
    let started = Instant::now();
    let result = complete(
        &rt.models,
        &ep,
        "m",
        user_msg("核对"),
        CompleteOptions {
            max_tokens: 32768,
            temperature: Some(0.0),
            read_timeout: Duration::from_millis(200),
        },
        None,
    )
    .await;
    let elapsed = started.elapsed();
    server.abort();

    // Assert
    let out = result.expect("持续有输出的慢流不应被读空闲超时中断");
    assert_eq!(out.text, full, "分片正文应完整拼接");
    assert!(
        elapsed >= Duration::from_millis(450),
        "总时长应明显超过 200ms 读空闲超时（实际 {elapsed:?}），证明没有被外层 timeout 掐断"
    );
}

#[tokio::test]
async fn silent_stream_aborts_via_injected_read_idle_timeout_promptly() {
    // Arrange：发一小片后静默 900ms；注入读空闲超时 200ms。
    let script = vec![
        (
            Duration::from_millis(10),
            content_frame("{\"reason\":\"par", false),
        ),
        (Duration::from_millis(900), content_frame("tial\"}", false)),
    ];
    let (base_url, server) = spawn_sse_server(script).await;
    let (_dir, store) = temp_store();
    let rt = test_runtime(&store);
    let ep = rt
        .models
        .upsert(
            "ep-silent",
            "静默测试端点",
            &base_url,
            None,
            &["m".to_string()],
            true,
        )
        .unwrap();

    // Act
    let started = Instant::now();
    let result = complete(
        &rt.models,
        &ep,
        "m",
        user_msg("核对"),
        CompleteOptions {
            max_tokens: 32768,
            temperature: Some(0.0),
            read_timeout: Duration::from_millis(200),
        },
        None,
    )
    .await;
    let elapsed = started.elapsed();
    server.abort();

    // Assert
    let err = match result {
        Ok(_) => panic!("完全无新字节超过读空闲超时必须报错"),
        Err(err) => err,
    };
    assert!(
        elapsed >= Duration::from_millis(150) && elapsed < Duration::from_millis(700),
        "应在 200ms 读空闲附近中止（远大于 150ms、远小于服务端 900ms 静默），实际 {elapsed:?}: {err}"
    );
    let msg = format!("{err:#}");
    assert!(
        msg.contains("超时") || msg.contains("中断"),
        "错误文案应为超时或流中断语义: {msg}"
    );
}
