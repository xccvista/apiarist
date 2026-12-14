//! 判定流的收集（假流，不碰网络）：四类降级路径都必须报错而不是硬等。

use std::time::{Duration, Instant};

use tokio::sync::{mpsc, watch};

use super::super::parse::parse_intent;
use super::super::recognize::collect_raw;
use crate::provider::Delta;

async fn run_collect(
    deltas: Vec<Delta>,
    timeout: Duration,
    cancel: bool,
) -> anyhow::Result<String> {
    let (tx, rx) = mpsc::channel(8);
    let (ct, mut cancel_rx) = watch::channel(false);
    for d in deltas {
        tx.try_send(Ok(d)).unwrap();
    }
    drop(tx);
    if cancel {
        ct.send(true).unwrap();
    }
    collect_raw(rx, &mut cancel_rx, timeout).await
}

#[tokio::test]
async fn collect_raw_accumulates_content_until_done() {
    let raw = run_collect(
        vec![
            Delta::Content {
                text: "{\"intent\":\"chat\",".into(),
            },
            Delta::Reasoning { text: "想".into() },
            Delta::Content {
                text: "\"confidence\":0.9}".into(),
            },
            Delta::Done,
        ],
        Duration::from_secs(5),
        false,
    )
    .await
    .unwrap();
    assert!(!parse_intent(&raw).unwrap().is_unrecognized());
}

#[tokio::test]
async fn collect_raw_degrades_on_cancel_timeout_and_broken_stream() {
    // 取消：置位后必须在超时前返回，不能熬到 deadline 才算完。
    let started = Instant::now();
    let e = run_collect(Vec::new(), Duration::from_secs(60), true)
        .await
        .expect_err("取消必须报错降级");
    assert!(started.elapsed() < Duration::from_secs(5), "取消要立即生效");
    assert!(e.to_string().contains("停止"));

    // 超时：流一直不给数据（sender 保留），到点自己收尾。
    let (tx, rx) = mpsc::channel(4);
    let (_ct, mut cancel_rx) = watch::channel(false);
    let e = collect_raw(rx, &mut cancel_rx, Duration::from_millis(30))
        .await
        .expect_err("静默流必须在超时处收尾");
    assert!(e.to_string().contains("超时"));
    drop(tx);

    // 缺 done：发送端关闭但没收到 Done。
    let e = run_collect(
        vec![Delta::Content {
            text: "半截".into(),
        }],
        Duration::from_secs(5),
        false,
    )
    .await
    .expect_err("缺 done 不能当成功");
    assert!(e.to_string().contains("done"));

    // 流内错误：原样带出，不吞。
    let (tx, rx) = mpsc::channel(4);
    let (_ct, mut cancel_rx) = watch::channel(false);
    tx.try_send(Err(anyhow::anyhow!("上游 500"))).unwrap();
    drop(tx);
    let e = collect_raw(rx, &mut cancel_rx, Duration::from_secs(5))
        .await
        .expect_err("上游错误必须冒出来");
    assert!(e.to_string().contains("上游 500"));
}
