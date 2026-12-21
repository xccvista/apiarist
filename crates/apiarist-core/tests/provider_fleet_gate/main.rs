//! 进程级并发闸门验收（ADR 0040 规则化 ADR 0035）：真 HTTP + 可控假上游。
//! 显式注册「同组互斥 + 模型并发 8」规则后，同一模型的 8 条 SSE 流可同时到达
//! 上游并各自持有 permit；第 9 条必须停在上游之外排队，直到前 8 条有一条收到
//! `[DONE]` 释放名额才发出。默认不再硬编码 8 并发。

use std::collections::HashMap;
use std::time::Duration;

use apiarist_core::provider::{
    configure_concurrency, stream_chat, ChatRequest, ConcurrencyRule, Delta,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};

const SSE_HEAD: &str =
    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
const FIRST_CHUNK: &str =
    "data: {\"choices\":[{\"delta\":{\"content\":\"一\"},\"finish_reason\":null}]}\n\n";
const REST_CHUNKS: &str = "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
data: [DONE]\n\n";

async fn read_request(sock: &mut TcpStream) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        let n = sock.read(&mut tmp).await.expect("读请求头");
        assert!(n > 0, "请求未读完连接即关闭");
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_lowercase();
    let len: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    while buf.len() < header_end + 4 + len {
        let n = sock.read(&mut tmp).await.expect("读请求体");
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
}

async fn drain(mut rx: mpsc::Receiver<anyhow::Result<Delta>>) -> String {
    let mut text = String::new();
    while let Some(item) = rx.recv().await {
        match item.expect("流内不应报错") {
            Delta::Content { text: t } => text.push_str(&t),
            Delta::Done => break,
            _ => {}
        }
    }
    text
}

#[tokio::test]
async fn same_model_streams_share_eight_fleet_slots() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("绑定端口");
    let addr = listener.local_addr().expect("读端口");
    let (conn_tx, mut conn_rx) = mpsc::unbounded_channel::<usize>();
    let (release_tx, _release_rx) = watch::channel(0usize);
    let server_release = release_tx.clone();
    tokio::spawn(async move {
        let mut seq = 0usize;
        while let Ok((mut sock, _)) = listener.accept().await {
            seq += 1;
            let seq_now = seq;
            let _ = conn_tx.send(seq_now);
            let mut release_rx = server_release.subscribe();
            tokio::spawn(async move {
                read_request(&mut sock).await;
                let _ = sock.write_all(SSE_HEAD.as_bytes()).await;
                let _ = sock.write_all(FIRST_CHUNK.as_bytes()).await;
                let _ = sock.flush().await;
                loop {
                    let released = *release_rx.borrow();
                    if released >= seq_now {
                        break;
                    }
                    if release_rx.changed().await.is_err() {
                        break;
                    }
                }
                let _ = sock.write_all(REST_CHUNKS.as_bytes()).await;
                let _ = sock.flush().await;
            });
        }
    });

    let base_url = format!("http://{addr}/v1");
    configure_concurrency(
        &base_url,
        ConcurrencyRule {
            group: format!("gate-test-{addr}"),
            exclusive_model: true,
            default_max_concurrency: 8,
            model_limits: HashMap::new(),
        },
    );
    let mut held = Vec::new();
    for index in 1..=8 {
        let mut rx = tokio::time::timeout(
            Duration::from_secs(5),
            stream_chat(&base_url, None, &ChatRequest::default()),
        )
        .await
        .expect("同模型前 8 条流不应排队超时")
        .expect("同模型前 8 条流应建立");
        let first_frame = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("首帧不应超时")
            .expect("首帧通道不应关闭")
            .expect("首帧不应报错");
        match first_frame {
            Delta::Content { text } => assert_eq!(text, "一", "第 {index} 条流首帧正文应已收到"),
            other => panic!("第 {index} 条流应已开始吐正文，实际：{other:?}"),
        }
        held.push(rx);
    }
    for expected in 1..=8 {
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(5), conn_rx.recv())
                .await
                .expect("等待上游连接不应超时"),
            Some(expected),
            "前 8 条同模型流应各占一个 fleet 并发槽位"
        );
    }

    let ninth_url = base_url.clone();
    let ninth = tokio::spawn(async move {
        let rx = stream_chat(&ninth_url, None, &ChatRequest::default())
            .await
            .expect("释放槽位后第 9 条流应成功建立");
        drain(rx).await
    });
    tokio::task::yield_now().await;
    let early = tokio::time::timeout(Duration::from_millis(120), conn_rx.recv()).await;
    assert!(
        early.is_err(),
        "8 个槽位占满时，第 9 条 chat completion 不得发到上游：{early:?}"
    );

    release_tx.send_replace(1);
    let ninth_seq = tokio::time::timeout(Duration::from_secs(5), conn_rx.recv())
        .await
        .expect("释放一个槽位后第 9 条应到达上游");
    assert_eq!(ninth_seq, Some(9), "第 9 条请求应在一条流完成后才发出");

    release_tx.send_replace(9);
    for (offset, rx) in held.into_iter().enumerate() {
        let rest = drain(rx).await;
        assert!(
            rest.is_empty(),
            "第 {} 条流收尾不应再吐出额外正文：{rest}",
            offset + 1
        );
    }
    let ninth_text = tokio::time::timeout(Duration::from_secs(5), ninth)
        .await
        .expect("第 9 条流不应超时")
        .expect("第 9 条流任务不应 panic");
    assert_eq!(ninth_text, "一", "第 9 条流应在获得名额后收到完整正文");
}
