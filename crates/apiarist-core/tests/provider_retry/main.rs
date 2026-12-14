//! A1 统一重试预算的集成验收：真 HTTP + 脚本化假服务端（走 stream_chat /
//! list_models 公开入口）。等待指示一律 `retry-after: 0` 免真实退避；只有
//! 连接抖动用例走真实退避（~3s），是全文件唯一慢例。
//! 单元层（判定纯函数）见 `src/provider/retry/tests.rs`；假服务端见 [`fakes`]。

mod fakes;

use apiarist_core::provider::{list_models, stream_chat, ChatRequest};
use fakes::{drain, sse_ok, FakeUpstream, Step};
use tokio::net::TcpListener;

/// I1：429 后重试成功——正文完整收到，服务端恰收 2 个请求。
#[tokio::test]
async fn stream_chat_retries_on_rate_limit_then_succeeds() {
    let up = FakeUpstream::start(vec![
        Step {
            status: "429 Too Many Requests",
            headers: &[("retry-after", "0")],
            body: "rate limited".into(),
        },
        Step {
            status: "200 OK",
            headers: &[("content-type", "text/event-stream")],
            body: sse_ok("好"),
        },
    ])
    .await;

    let rx = stream_chat(&up.base_url, None, &ChatRequest::default())
        .await
        .expect("429 重试后应最终成功");
    let (text, err) = drain(rx).await;

    assert_eq!(text, "好", "重试后应收到完整正文");
    assert!(err.is_none(), "不应有错误：{err:?}");
    assert_eq!(up.hit_count(), 2, "一次 429 + 一次成功 = 2 个请求");
}

/// I2：5xx 抖动后重试成功（与 429 同预算、同路径）。
#[tokio::test]
async fn stream_chat_retries_on_server_error_then_succeeds() {
    let up = FakeUpstream::start(vec![
        Step {
            status: "503 Service Unavailable",
            headers: &[("retry-after", "0")],
            body: "upstream restarting".into(),
        },
        Step {
            status: "200 OK",
            headers: &[("content-type", "text/event-stream")],
            body: sse_ok("续上了"),
        },
    ])
    .await;

    let rx = stream_chat(&up.base_url, None, &ChatRequest::default())
        .await
        .expect("5xx 重试后应最终成功");
    let (text, err) = drain(rx).await;

    assert_eq!(text, "续上了", "重试后应收到完整正文");
    assert!(err.is_none(), "不应有错误：{err:?}");
    assert_eq!(up.hit_count(), 2, "一次 503 + 一次成功 = 2 个请求");
}

/// I3：预算耗尽——恒 429 时恰发 3 个请求（首次 + MAX_RETRIES=2 次重试），
/// 错误保留 429 分类文案并带上重试次数。
#[tokio::test]
async fn stream_chat_surfaces_error_after_retry_budget() {
    let up = FakeUpstream::start(vec![Step {
        status: "429 Too Many Requests",
        headers: &[("retry-after", "0")],
        body: "slow down".into(),
    }])
    .await;

    let e = stream_chat(&up.base_url, None, &ChatRequest::default())
        .await
        .expect_err("预算耗尽应报错");
    let msg = e.to_string();

    assert!(msg.contains("被限流"), "应保留 429 分类文案：{msg}");
    assert!(
        msg.contains("已自动重试 2 次"),
        "应带上重试次数供用户判断：{msg}"
    );
    assert_eq!(up.hit_count(), 3, "首次 + 2 次重试 = 恰 3 个请求");
}

/// I4：客户端错误不重试——401 一次就抛，重发只会撞同一堵墙。
#[tokio::test]
async fn stream_chat_does_not_retry_client_errors() {
    let up = FakeUpstream::start(vec![Step {
        status: "401 Unauthorized",
        headers: &[],
        body: "invalid api key".into(),
    }])
    .await;

    let e = stream_chat(&up.base_url, None, &ChatRequest::default())
        .await
        .expect_err("401 应直接报错");

    assert!(e.to_string().contains("认证失败"), "文案：{e}");
    assert_eq!(up.hit_count(), 1, "4xx 不进重试分支");
}

/// I5：响应已开始就不重试——200 建立但空流即断（无 [DONE]/finish_reason），
/// 钉死「首 token 前才可重试」：即便一个 token 都没收到也不重发 POST。
#[tokio::test]
async fn stream_chat_never_retries_once_response_started() {
    let up = FakeUpstream::start(vec![Step {
        status: "200 OK",
        headers: &[("content-type", "text/event-stream")],
        body: String::new(),
    }])
    .await;

    let rx = stream_chat(&up.base_url, None, &ChatRequest::default())
        .await
        .expect("2xx 应返回接收端");
    let (text, err) = drain(rx).await;

    assert!(text.is_empty(), "空流不应有正文");
    let err = err.expect("应显式报流未正常结束（A2 裁定）");
    assert!(err.contains("未正常结束"), "文案：{err}");
    assert_eq!(up.hit_count(), 1, "响应已开始，不再重发");
}

/// I6：连接抖动重试——端口无人监听（连接拒绝）按退避重试至预算耗尽后抛
/// 「连接失败」。本文件唯一慢例：真实退避 1s + 2s。
#[tokio::test]
async fn stream_chat_retries_connection_jitter_then_fails() {
    let addr = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener); // 释放端口：此后连接必被拒绝
        addr
    };

    let e = stream_chat(&format!("http://{addr}/v1"), None, &ChatRequest::default())
        .await
        .expect_err("连接持续失败应报错");

    assert!(e.to_string().contains("连接失败"), "文案：{e}");
}

/// I7：list_models 共享同一预算——500 后重试成功，模型清单解析正确。
#[tokio::test]
async fn list_models_shares_the_retry_budget() {
    let up = FakeUpstream::start(vec![
        Step {
            status: "500 Internal Server Error",
            headers: &[("retry-after", "0")],
            body: "boom".into(),
        },
        Step {
            status: "200 OK",
            headers: &[("content-type", "application/json")],
            body: r#"{"data":[{"id":"m1"},{"id":"m2"}]}"#.into(),
        },
    ])
    .await;

    let models = list_models(&up.base_url, None)
        .await
        .expect("500 重试后应成功");

    assert_eq!(
        models,
        vec!["m1".to_string(), "m2".to_string()],
        "重试后应拿到完整模型清单"
    );
    assert_eq!(up.hit_count(), 2, "一次 500 + 一次成功 = 2 个请求");
}
