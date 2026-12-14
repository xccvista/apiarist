//! provider：SSE 解析与状态归类。

use anyhow::anyhow;

/// 一个 SSE 事件块解析出的全部增量字段。
pub(crate) struct SseEvent {
    pub(crate) content: String,
    pub(crate) reasoning: String,
    pub(crate) usage: Option<serde_json::Value>,
    /// delta.tool_calls 原始条目（含 index/id/function 分片）。
    pub(crate) tool_calls: Vec<serde_json::Value>,
    pub(crate) finish_reason: Option<String>,
}

/// 解析一个 SSE 事件块；没有任何有效字段时返回 None。
pub(crate) fn parse_sse_event(raw: &str) -> Option<SseEvent> {
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut usage = None;
    let mut tool_calls = Vec::new();
    let mut finish_reason = None;
    for line in raw.lines() {
        let line = line.trim();
        let Some(payload) = line.strip_prefix("data:") else {
            continue;
        };
        let payload = payload.trim();
        if payload.is_empty() || payload == "[DONE]" {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(payload) else {
            continue;
        };
        if let Some(u) = v.get("usage") {
            if !u.is_null() {
                usage = Some(u.clone());
            }
        }
        let choice = v.get("choices").and_then(|c| c.get(0));
        if let Some(fr) = choice
            .and_then(|c| c.get("finish_reason"))
            .and_then(|f| f.as_str())
        {
            finish_reason = Some(fr.to_string());
        }
        // 少数 OpenAI 兼容实现在收尾帧用 `message` 而非 `delta` 携带完整消息
        let delta = choice
            .and_then(|c| c.get("delta"))
            .or_else(|| choice.and_then(|c| c.get("message")));
        if let Some(delta) = delta {
            if let Some(c) = delta.get("content").and_then(|c| c.as_str()) {
                content.push_str(c);
            }
            // llama.cpp 用 reasoning_content，部分网关用 reasoning
            if let Some(r) = delta
                .get("reasoning_content")
                .or_else(|| delta.get("reasoning"))
                .and_then(|c| c.as_str())
            {
                reasoning.push_str(r);
            }
            if let Some(tcs) = delta.get("tool_calls").and_then(|t| t.as_array()) {
                tool_calls.extend(tcs.iter().cloned());
            }
        }
    }
    if content.is_empty()
        && reasoning.is_empty()
        && usage.is_none()
        && tool_calls.is_empty()
        && finish_reason.is_none()
    {
        return None;
    }
    Some(SseEvent {
        content,
        reasoning,
        usage,
        tool_calls,
        finish_reason,
    })
}

/// SSE 流中的 `data: [DONE]` 终止标记（空块/注释行不算）。
pub(crate) fn is_done_marker(raw: &str) -> bool {
    raw.lines().any(|line| {
        line.trim()
            .strip_prefix("data:")
            .map(|payload| payload.trim() == "[DONE]")
            .unwrap_or(false)
    })
}

/// 「请求超过模型上下文上限」的标记类型。
///
/// 只用于控制流：超窗要触发降级重发（裁工具输出 / 压缩历史），其他 4xx 不能这么办。
/// 本仓不用 thiserror（AGENTS.md §2），因此以单标记结构体 + 类型判定代替错误枚举。
#[derive(Debug)]
pub(crate) struct ContextOverflow;

impl std::fmt::Display for ContextOverflow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "context overflow")
    }
}

impl std::error::Error for ContextOverflow {}

/// 该错误是否由超窗引起。沿错误链查找，`context()` 包过的中文文案不影响判定。
pub(crate) fn is_context_overflow(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.is::<ContextOverflow>())
}

/// 构造带超窗标记的错误：文案面向用户，标记面向控制流。
fn context_overflow(detail: &str) -> anyhow::Error {
    anyhow::Error::new(ContextOverflow)
        .context(format!("上下文超长：请求超过模型上下文上限（{detail}）"))
}

/// 「模型端 chat template 拒绝渲染本次会话」的标记类型；只用于控制流（触发降级重试），
/// 仿 [`ContextOverflow`]。根因在模型服务端 Jinja 模板，apiarist 侧只能降级留证。
#[derive(Debug)]
pub(crate) struct TemplateRefusal;

impl std::fmt::Display for TemplateRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "template refusal")
    }
}

impl std::error::Error for TemplateRefusal {}

/// 该错误是否由模型端模板拒绝引起。沿错误链查找，`context()` 包过的中文文案不影响判定。
pub(crate) fn is_template_refusal(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.is::<TemplateRefusal>())
}

/// 构造带模板拒绝标记的错误：文案面向用户，标记面向控制流。
fn template_refusal(detail: &str) -> anyhow::Error {
    anyhow::Error::new(TemplateRefusal)
        .context(format!("模型端会话模板拒绝渲染本次会话（400）：{detail}"))
}

/// 400 响应体是否在说「chat template 拒绝」。须在 model 子串判定**之前**识别（拒绝文案恰含 "the model's"）。
fn is_template_refusal_body(body: &str) -> bool {
    let b = body.to_lowercase();
    b.contains("chat template refused") || b.contains("refused this conversation")
}

/// 400 的响应体是否在说「装不下」。各引擎文案并不统一：OpenAI 系是
/// `maximum context length`，llama.cpp / Strata 是 `context size exceeded … n_prompt_tokens`。
fn is_overflow_body(body: &str) -> bool {
    let b = body.to_lowercase();
    (b.contains("context") && b.contains("length"))
        || b.contains("context size exceeded")
        || b.contains("n_prompt_tokens")
        || (b.contains("prompt") && b.contains("too long"))
}

/// 把 HTTP 状态归一成分类错误（V0 §5 错误矩阵）。
pub(crate) fn classify_status(status: u16, body: &str) -> anyhow::Error {
    let detail = summarize_body(body);
    match status {
        401 | 403 => anyhow!("认证失败：密钥无效或无权限（{detail}）"),
        // 429 排在前面：限流是「过会儿再试」，绝不能被误判成超窗去裁历史。
        429 => anyhow!("被限流（429）：稍后重试（{detail}）"),
        404 => anyhow!("端点或模型不存在（404）：{detail}"),
        413 => context_overflow(&detail),
        400 => {
            if is_overflow_body(body) {
                context_overflow(&detail)
            } else if is_template_refusal_body(body) {
                // 模板拒绝文案恰含 "the model's chat template"，必须先于 model 子串判定拦住。
                template_refusal(&detail)
            } else if body.to_lowercase().contains("model") {
                anyhow!("模型不存在或不可用（400）：{detail}")
            } else {
                anyhow!("请求被拒（400）：{detail}")
            }
        }
        s if s >= 500 => anyhow!("上游错误（{s}）：{detail}"),
        s => anyhow!("请求失败（{s}）：{detail}"),
    }
}

/// 只取很短的错误摘要，避免把上游原文整段回显给用户。
pub(crate) fn summarize_body(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return "无响应体".to_string();
    }
    let mut s: String = trimmed.chars().take(160).collect();
    if trimmed.chars().count() > 160 {
        s.push('…');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn done_marker_detected() {
        assert!(is_done_marker("data: [DONE]\n\n"));
        assert!(is_done_marker("event: x\ndata:[DONE]"));
        assert!(!is_done_marker("data: {\"a\":1}\n\n"));
        assert!(!is_done_marker(": keep-alive\n\n"));
    }

    #[test]
    fn finish_reason_parsed() {
        let raw = "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n";
        assert_eq!(
            parse_sse_event(raw)
                .and_then(|e| e.finish_reason)
                .as_deref(),
            Some("stop")
        );
    }

    /// 超窗判定是降级重发的开关：判错要么白裁历史、要么直接撞死在报错上。
    #[test]
    fn overflow_is_marked_across_engines() {
        // OpenAI 兼容文案
        let o = classify_status(400, "This model's maximum context length is 8192 tokens.");
        assert!(is_context_overflow(&o), "OpenAI 文案应判为超窗");
        // llama.cpp / Strata 文案
        let l = classify_status(
            400,
            r#"{"error":{"message":"context size exceeded, try less `n_prompt_tokens`"}}"#,
        );
        assert!(is_context_overflow(&l), "llama.cpp 文案应判为超窗");
        // 413：状态码本身就够，不必再读文案
        let p = classify_status(413, "request entity too large");
        assert!(is_context_overflow(&p), "413 一律按超窗处理");
        let z = classify_status(400, "the prompt is too long for this model");
        assert!(is_context_overflow(&z), "prompt too long 应判为超窗");
    }

    /// 不该被裁历史的错误：限流、鉴权、上游炸了。把它们当超窗会白白压掉用户的历史。
    #[test]
    fn non_overflow_errors_are_not_marked() {
        for (status, body) in [
            (429u16, "rate limit exceeded: context length too long"),
            (401, "invalid api key"),
            (500, "internal error"),
            (400, "unknown model"),
        ] {
            let e = classify_status(status, body);
            assert!(!is_context_overflow(&e), "{status} {body} 不该被判为超窗");
        }
    }

    /// 标记只是控制流用的 cause，不能盖掉用户可见的中文文案
    /// （anyhow 的 `Display` 只印最外层，正是我们 `context()` 进去的那句）。
    #[test]
    fn marker_does_not_shadow_user_message() {
        let e = context_overflow("n_prompt_tokens 超出");
        assert!(is_context_overflow(&e));
        assert!(
            e.to_string().contains("上下文超长"),
            "用户可见文案被标记盖掉了：{}",
            e
        );
    }

    /// 模板拒绝与「超窗」「模型不存在」是三类：误判会把排障带偏（实测被报成「模型不存在」）。
    #[test]
    fn classify_status_flags_chat_template_refusal_with_marker() {
        let e = classify_status(
            400,
            r#"{"error":{"message":"messages: the model's chat template refused this conversation: While executing CallExpression at line 100"}}"#,
        );
        assert!(
            is_template_refusal(&e),
            "模板拒绝文案应命中 TemplateRefusal 标记"
        );
        assert!(!is_context_overflow(&e), "模板拒绝不是上下文超窗");
        assert!(
            e.to_string().contains("模板拒绝渲染"),
            "用户可见文案应指向模板拒绝：{}",
            e
        );
    }

    /// 回归守卫："unknown model" 仍归模型不存在，不被误判成模板拒绝。
    #[test]
    fn classify_status_keeps_unknown_model_as_model_unavailable() {
        let e = classify_status(400, "unknown model");
        assert!(!is_template_refusal(&e), "unknown model 不是模板拒绝");
        assert!(
            e.to_string().contains("模型不存在"),
            "unknown model 仍应判模型不存在：{}",
            e
        );
    }
}
