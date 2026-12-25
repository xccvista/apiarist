//! provider：流式对话。

use anyhow::{anyhow, Result};

use futures_util::StreamExt;

use tokio::sync::mpsc;

use super::*;

/// 发起一次流式对话。返回 (接收端, 发送任务句柄)；调用方从接收端取增量。
pub async fn stream_chat(
    base_url: &str,
    api_key: Option<&str>,
    req: &ChatRequest,
) -> Result<mpsc::Receiver<Result<Delta>>> {
    stream_checked(base_url, api_key, req, None).await
}
pub(crate) trait RequestCheck: Sync {
    fn prepare(&self, body: &serde_json::Value) -> Result<serde_json::Value>;
}
impl RequestCheck for crate::knowledge::delivery::Delivery<'_> {
    fn prepare(&self, body: &serde_json::Value) -> Result<serde_json::Value> {
        self.prepare(body)
    }
}
pub(crate) async fn stream_checked(
    base_url: &str,
    api_key: Option<&str>,
    req: &ChatRequest,
    delivery: Option<&dyn RequestCheck>,
) -> Result<mpsc::Receiver<Result<Delta>>> {
    stream_checked_with_read_timeout(
        base_url,
        api_key,
        req,
        delivery,
        std::time::Duration::from_secs(UPSTREAM_READ_SECS),
    )
    .await
}

/// 指定读空闲超时的流式对话（`read_timeout` 由 reqwest 按每次读到数据重置实现）。
pub(crate) async fn stream_checked_with_read_timeout(
    base_url: &str,
    api_key: Option<&str>,
    req: &ChatRequest,
    delivery: Option<&dyn RequestCheck>,
    read_timeout: std::time::Duration,
) -> Result<mpsc::Receiver<Result<Delta>>> {
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    // 授权仅对原地址有效，禁止底层自动转发或绕过复检重发。
    let client = if delivery.is_some() {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(UPSTREAM_CONNECT_SECS))
            .read_timeout(read_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()?
    } else {
        build_client_with_read_timeout(read_timeout)?
    };
    // 消息序列先按端点档位整形（Qwen3/Strata：并行结果加标签；通用档保持原样）。
    let mut messages = serde_json::to_value(&req.messages)?;
    if let Some(arr) = messages.as_array_mut() {
        req.profile.shape_messages(arr);
        // C16：带图工具结果的 content 在整形之后换成 parts 数组
        // （Qwen3 档加的工具名前缀先落进 text part）。
        crate::provider::expand_image_parts(arr);
    }
    let mut body = serde_json::json!({
        "model": req.model,
        "messages": messages,
        "stream": true,
        "max_tokens": req.max_tokens,
        // 显式要求流式末帧回 usage：这是 OpenAI 规范的契约行为，但各家自托管引擎
        // 落实不一（llama.cpp 的「始终回 usage」PR 未合并、vLLM 默认 False）。
        // 上下文占用度量以 usage.prompt_tokens 为精确基线，不能赌服务端的客气。
        "stream_options": { "include_usage": true },
    });
    // 可选参数：未设置时干脆不发送（避免 null 被严格服务端拒绝）
    if let Some(t) = req.temperature {
        body["temperature"] = serde_json::json!(t);
    }
    // 思考强度：Qwen3/Strata 模板有硬白名单（off 会触发模板异常），
    // 且默认 xhigh 容易吃光 max_tokens 预算；由档位统一归一化/注入默认值。
    let effort = match &req.reasoning_effort {
        Some(v) => req.profile.normalize_effort(v),
        None => req.profile.default_effort().map(String::from),
    };
    if let Some(e) = effort {
        body["reasoning_effort"] = serde_json::json!(e);
    }
    if let Some(tools) = &req.tools {
        if !tools.is_empty() {
            body["tools"] = serde_json::json!(tools);
            body["tool_choice"] = serde_json::json!("auto");
        }
    }
    // 进程级 fleet 闸门（ADR 0035）：同一网关当前波次只允许一个模型在途，
    // 同模型最多 8 并发；其他模型或第 9 条请求在此排队而非报错。
    let slot = super::inference_gate::acquire(base_url, &req.model).await;
    // 请求阶段走统一重试预算（A1）：429/5xx/连接抖动在预算内重发；
    // 拿到 2xx 之后流断开不再重发（首 token 前才可重试，见 retry 模块顶裁定 1）。
    let resp = super::retry::send_checked(|| {
        let fresh = delivery.map(|d| d.prepare(&body)).transpose()?;
        let mut builder = client.post(&url).json(fresh.as_ref().unwrap_or(&body));
        if let Some(key) = api_key {
            builder = builder.bearer_auth(key);
        }
        Ok(builder)
    })
    .await?;

    let (tx, rx) = mpsc::channel(64);
    tokio::spawn(async move {
        // permit 必须随解析任务活到流结束，不能只守到响应头返回。
        let _slot = slot;
        let mut think = ThinkFilter::default();
        let mut stream = resp.bytes_stream();
        let mut buffer = String::new();
        // 正常结束的标记：收到 `data: [DONE]` 或任一帧带 finish_reason。
        // 两者都没有就断开 = 上游被掐断，不能按 end_turn 收尾（否则用户误以为写完）。
        let mut saw_terminal = false;
        while let Some(chunk) = stream.next().await {
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => {
                    let msg = if e.is_timeout() {
                        let idle_label = if read_timeout.as_millis() % 1000 == 0 {
                            format!("{}s", read_timeout.as_secs())
                        } else {
                            format!("{}ms", read_timeout.as_millis())
                        };
                        format!("上游空闲超时（{idle_label} 未读到数据）：{e}")
                    } else {
                        format!("响应流中断：{e}")
                    };
                    let _ = tx.send(Err(anyhow!(msg))).await;
                    return;
                }
            };
            buffer.push_str(&String::from_utf8_lossy(&chunk));
            // SSE 空行分隔既可能是 \n\n 也可能是 \r\n\r\n（Windows 侧服务端/代理常见）
            loop {
                let pos = [buffer.find("\r\n\r\n"), buffer.find("\n\n")]
                    .into_iter()
                    .flatten()
                    .min();
                let Some(pos) = pos else { break };
                let end = if buffer[pos..].starts_with("\r\n\r\n") {
                    pos + 4
                } else {
                    pos + 2
                };
                let raw: String = buffer.drain(..end).collect();
                if is_done_marker(&raw) {
                    saw_terminal = true;
                }
                let Some(ev) = parse_sse_event(&raw) else {
                    continue;
                };
                if ev.finish_reason.is_some() {
                    saw_terminal = true;
                }
                if !emit_event(&tx, ev, &mut think).await {
                    return;
                }
            }
        }
        // 收尾：处理没有以空行结尾的残余事件
        if is_done_marker(&buffer) {
            saw_terminal = true;
        }
        if let Some(ev) = parse_sse_event(&buffer) {
            if ev.finish_reason.is_some() {
                saw_terminal = true;
            }
            let _ = emit_event(&tx, ev, &mut think).await;
        }
        for out in think.flush() {
            let d = match out {
                ThinkOut::Reasoning(t) => Delta::Reasoning { text: t },
                ThinkOut::Content(t) => Delta::Content { text: t },
            };
            let _ = tx.send(Ok(d)).await;
        }
        if !saw_terminal {
            let _ = tx
                .send(Err(anyhow!(
                    "上游流未正常结束（缺少 [DONE] 与 finish_reason），本轮内容可能被截断"
                )))
                .await;
            return;
        }
        let _ = tx.send(Ok(Delta::Done)).await;
    });

    Ok(rx)
}

/// 把一个 SSE 事件转成 Delta 序列发出；接收端已 drop 时返回 false（调用方收尾）。
pub(crate) async fn emit_event(
    tx: &mpsc::Sender<Result<Delta>>,
    ev: SseEvent,
    think: &mut ThinkFilter,
) -> bool {
    if let Some(u) = ev.usage {
        if tx.send(Ok(Delta::Usage { usage: u })).await.is_err() {
            return false;
        }
    }
    // 服务端显式 reasoning_content 字段：直通为思考增量
    if !ev.reasoning.is_empty()
        && tx
            .send(Ok(Delta::Reasoning { text: ev.reasoning }))
            .await
            .is_err()
    {
        return false;
    }
    // content 里的 think 标签（qwen3 等模板）：剥出来路由为思考增量
    if !ev.content.is_empty() {
        for out in think.feed(&ev.content) {
            let d = match out {
                ThinkOut::Reasoning(t) => Delta::Reasoning { text: t },
                ThinkOut::Content(t) => Delta::Content { text: t },
            };
            if tx.send(Ok(d)).await.is_err() {
                return false;
            }
        }
    }
    // 工具调用分片：原样转交，由调用方按 index 累积
    for tc in ev.tool_calls {
        let index = tc.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
        let id = tc.get("id").and_then(|i| i.as_str()).map(String::from);
        let name = tc
            .pointer("/function/name")
            .or_else(|| tc.get("name"))
            .and_then(|n| n.as_str())
            .map(String::from);
        // OpenAI 规范里 arguments 是 JSON 字符串；少数服务端直接给对象，统一成字符串
        // 以免下游累积时静默丢参。
        let arguments = match tc.pointer("/function/arguments") {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(v) if !v.is_null() => v.to_string(),
            _ => String::new(),
        };
        if tx
            .send(Ok(Delta::ToolCall {
                index,
                id,
                name,
                arguments,
            }))
            .await
            .is_err()
        {
            return false;
        }
    }
    if let Some(reason) = ev.finish_reason {
        if tx.send(Ok(Delta::FinishReason { reason })).await.is_err() {
            return false;
        }
    }
    true
}
