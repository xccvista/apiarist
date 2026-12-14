//! provider：请求与增量类型。

use crate::tool_profile::ToolCallProfile;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatMessage {
    pub(crate) role: String,
    pub(crate) content: String,
    /// assistant 消息发起的工具调用（OpenAI 兼容形态）；普通消息为 None。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tool_calls: Option<Vec<ToolCall>>,
    /// tool 结果消息：对应的调用 id。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tool_call_id: Option<String>,
    /// tool 结果消息：工具名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    /// 历史 assistant 的思考内容。
    /// 仅 `supports_preserve_reasoning` 的端点（Qwen3 / Strata 模板）回灌；
    /// 通用档不生成该字段（见 [`ToolCallProfile::shape_messages`]）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reasoning_content: Option<String>,
    /// **仅 tool 结果侧**携带的图像块（C16）。序列化时由
    /// [`expand_image_parts`] 把 `content` 由字符串换成多模态 parts 数组并移除本键；
    /// 无图消息因 `skip_serializing_if` 不出现该键 —— 与旧请求体逐字节一致。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) images: Vec<ImagePart>,
}

/// 工具结果附带的一张图片（OpenAI 兼容多模态 content part 的 image 形态：
/// 只接受 base64，**没有 URL 字段**）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImagePart {
    /// base64（不含 `data:` 前缀）。
    pub data: String,
    #[serde(rename = "mimeType")]
    pub mime_type: String,
}

/// 请求体整形：把带图工具结果的 `content` 由字符串换成
/// `[{"type":"text","text":…},{"type":"image","data":…,"mimeType":…}]`。
///
/// 时机在 `shape_messages` 之后（Qwen3 档给并行工具结果加的前缀先落进 text part）。
/// 无图消息原样保留字符串形态，避免影响不认识 parts 的服务端。
pub(crate) fn expand_image_parts(messages: &mut [serde_json::Value]) {
    for m in messages.iter_mut() {
        let Some(o) = m.as_object_mut() else { continue };
        // serde 只在非空时写出 `images`；取出即视为带图消息。
        let Some(images) = o.remove("images").and_then(|v| v.as_array().cloned()) else {
            continue;
        };
        let text = o
            .get("content")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string();
        let mut parts: Vec<serde_json::Value> = Vec::with_capacity(images.len() + 1);
        if !text.is_empty() {
            parts.push(serde_json::json!({ "type": "text", "text": text }));
        }
        for img in images.iter() {
            parts.push(serde_json::json!({
                "type": "image",
                "data": img.get("data").cloned().unwrap_or_default(),
                "mimeType": img.get("mimeType").cloned().unwrap_or_default(),
            }));
        }
        o.insert("content".into(), serde_json::Value::Array(parts));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool_msg(content: &str, images: Vec<ImagePart>) -> ChatMessage {
        ChatMessage {
            role: "tool".into(),
            content: content.into(),
            images,
            ..Default::default()
        }
    }

    #[test]
    fn text_only_tool_message_stays_byte_identical() {
        let mut v = serde_json::to_value(vec![tool_msg("结果", Vec::new())]).unwrap();
        let arr = v.as_array_mut().expect("应是数组");
        let before = arr[0].clone();
        expand_image_parts(arr);
        assert_eq!(arr[0], before, "无图消息不得被整形");
        assert!(arr[0].get("images").is_none());
    }

    #[test]
    fn image_tool_message_becomes_parts_array() {
        let img = ImagePart {
            data: "QUJD".into(),
            mime_type: "image/png".into(),
        };
        let mut v = serde_json::to_value(vec![tool_msg("已附图片", vec![img])]).unwrap();
        let arr = v.as_array_mut().expect("应是数组");
        expand_image_parts(arr);
        let parts = arr[0]["content"].as_array().expect("应变成 parts 数组");
        assert_eq!(parts[0], json!({ "type": "text", "text": "已附图片" }));
        assert_eq!(parts[1]["type"], "image");
        assert_eq!(parts[1]["data"], "QUJD");
        assert_eq!(parts[1]["mimeType"], "image/png");
        assert!(arr[0].get("images").is_none(), "内部键必须清掉");
    }
}

/// 一次工具调用（请求与响应共用同一形状）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolCall {
    #[serde(default)]
    pub(crate) id: String,
    /// 固定 "function"；流式首片可能携带，累积时补齐。
    #[serde(rename = "type", default)]
    pub(crate) call_type: String,
    #[serde(default)]
    pub(crate) function: FunctionCall,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FunctionCall {
    #[serde(default)]
    pub(crate) name: String,
    /// JSON 字符串（OpenAI 形态：参数是序列化后的字符串，不是对象）。
    #[serde(default)]
    pub(crate) arguments: String,
}

#[derive(Debug, Clone, Default)]
pub struct ChatRequest {
    pub(crate) model: String,
    pub(crate) messages: Vec<ChatMessage>,
    pub(crate) max_tokens: u32,
    /// 采样温度（OpenAI 兼容字段）；None = 不发送，由服务端默认。
    pub(crate) temperature: Option<f64>,
    /// 思考强度（off/low/medium/high）；None = 不发送。
    /// 服务端不支持该字段时一般会忽略；若报错会在错误分类里显式可见。
    pub(crate) reasoning_effort: Option<String>,
    /// 工具定义（OpenAI `tools` 数组）；None/空 = 纯对话，不发送该字段。
    pub(crate) tools: Option<Vec<serde_json::Value>>,
    /// 该端点的工具调用契约档位；默认 `Generic`，请求体与未引入档位前完全一致。
    pub(crate) profile: ToolCallProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Delta {
    /// 增量正文
    Content { text: String },
    /// 推理内容（部分服务把思考过程放在 reasoning_content）
    Reasoning { text: String },
    /// 工具调用分片：按 index 累积 id/name/arguments。
    ToolCall {
        index: usize,
        id: Option<String>,
        name: Option<String>,
        arguments: String,
    },
    /// 服务端报告的结束原因（stop / tool_calls / length …）。
    FinishReason { reason: String },
    /// 用量统计
    Usage { usage: serde_json::Value },
    /// 流正常结束
    Done,
}
