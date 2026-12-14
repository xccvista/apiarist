//! 端点能力自动探测（`/props`）。
//!
//! 从 `tool_profile/mod.rs` 搬出的职责拆分（行门禁）。探测语义不变：
//! 404 / 超时 / 非 JSON 一律安静降级为 `EndpointCaps::default()`。

use std::time::Duration;

use serde_json::Value;

use super::ToolCallProfile;

/// 一次探测得到的两项能力：工具契约档位 + 是否支持视觉输入。
///
/// 两项都来自同一个 `/props` 请求（llama.cpp / Strata 自述端点），避免为
/// C16 的视觉判定多发一次探测。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EndpointCaps {
    pub profile: ToolCallProfile,
    /// `modalities.vision == true`（或 `chat_template_caps.supports_vision`）。
    /// 探测失败一律 `false` —— 无视觉模型走显式降级，不把图片塞给不认识的端点。
    pub vision: bool,
}

/// 自动探测端点档位：GET `{root}/props`（llama.cpp / Strata 系自述端点）。
///
/// 这不是 OpenAI 标准端点：404 / 超时 / 非 JSON 一律安静降级为
/// `EndpointCaps::default()`，绝不因探测失败影响正常对话。调用方应对结果做缓存，
/// 避免每轮都发一次探测。
///
/// `model` 用于多模型部署：radiance 等网关在请求未带 `model` 时直接 400，
/// 有了它才能拿到对应模型的 `props`；单模型端点带上也无副作用。
pub async fn detect(base_url: &str, api_key: Option<&str>, model: Option<&str>) -> EndpointCaps {
    let trimmed = base_url.trim_end_matches('/');
    let root = trimmed.strip_suffix("/v1").unwrap_or(trimmed);
    let url = format!("{root}/props");
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
    {
        Ok(c) => c,
        Err(_) => return EndpointCaps::default(),
    };
    let mut req = client.get(&url);
    if let Some(m) = model.filter(|s| !s.trim().is_empty()) {
        req = req.query(&[("model", m.trim())]);
    }
    if let Some(k) = api_key.filter(|s| !s.is_empty()) {
        req = req.bearer_auth(k);
    }
    let resp = match tokio::time::timeout(Duration::from_secs(2), req.send()).await {
        Ok(Ok(r)) if r.status().is_success() => r,
        _ => return EndpointCaps::default(),
    };
    let v: Value = match resp.json::<Value>().await {
        Ok(v) => v,
        Err(_) => return EndpointCaps::default(),
    };
    let supports_tools = v
        .pointer("/chat_template_caps/supports_tool_calls")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let text_of = |key: &str| {
        v.get(key)
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_ascii_lowercase()
    };
    let model_path = text_of("model_path");
    // radiance 多模型网关的 model_path 常为空，但会把请求模型名回显在 model_alias。
    let alias = text_of("model_alias");
    let build = text_of("build_info");
    let vision = v
        .pointer("/modalities/vision")
        .and_then(Value::as_bool)
        .or_else(|| {
            v.pointer("/chat_template_caps/supports_vision")
                .and_then(Value::as_bool)
        })
        .unwrap_or(false);
    let is_qwen3 = is_qwen3_model(&model_path, &alias, &build);
    let profile = if supports_tools && is_qwen3 {
        ToolCallProfile::Qwen3Strata
    } else {
        ToolCallProfile::Generic
    };
    EndpointCaps { profile, vision }
}

/// Qwen3 系判定：`model_path`（单模型部署）或 `model_alias`（radiance 等网关
/// 回显请求模型名）含 `qwen3`，或构建号含 `strata`。
fn is_qwen3_model(model_path: &str, alias: &str, build: &str) -> bool {
    model_path.contains("qwen3") || alias.contains("qwen3") || build.contains("strata")
}

#[cfg(test)]
mod tests {
    use super::is_qwen3_model;

    #[test]
    fn qwen3_by_alias_model_path_or_build() {
        assert!(is_qwen3_model("", "qwen3.8-27b", "radiance 2.6.0"));
        assert!(is_qwen3_model("/models/qwen3-8b.gguf", "", ""));
        assert!(is_qwen3_model("", "", "strata 0.1.58"));
        assert!(!is_qwen3_model("", "llama-3.1-8b", "radiance 2.6.0"));
    }
}
