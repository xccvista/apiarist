//! `tools/call` 结果 → apiarist `ToolOutcome` 的文本化。
//!
//! 规范事实：工具执行错误走 `result.isError: true`，`Clients SHOULD provide tool
//! execution errors to language models`；协议错误走 JSON-RPC `error`；`resultType`
//! 缺省按 `complete` 处理（兼容旧版）。C16 起 PNG/JPEG/GIF/WebP 的 image 内容块
//! 作为图像块回传模型，其余非文本内容仍只留一行占位。

use crate::tools::{ToolImage, ToolOutcome};
use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::Value;

pub fn to_outcome(result: CallToolResult) -> ToolOutcome {
    if let Some(rt) = &result.result_type {
        if !rt.is_complete() {
            return ToolOutcome::err(
                "该 MCP server 返回了非 complete 的 resultType（需要额外输入 / MRTR）。\
                 V1 不支持 elicitation 表单，不会伪造 inputResponses；请改用其他工具或换一个 server。",
            );
        }
    }

    let mut parts: Vec<String> = Vec::new();
    let mut images: Vec<ToolImage> = Vec::new();
    for block in &result.content {
        match block {
            ContentBlock::Text(t) => parts.push(t.text.clone()),
            ContentBlock::Image(img) if crate::multimodal::is_supported_mime(&img.mime_type) => {
                match decode_image(&img.data, &img.mime_type) {
                    Ok(t) => {
                        parts.push(format!(
                            "（图片已作为图像附加：{}×{}，约 {} tokens）",
                            t.width,
                            t.height,
                            crate::multimodal::estimate_tokens(t.width, t.height)
                        ));
                        images.push(t);
                    }
                    Err(e) => parts.push(format!("[图片内容已省略：{e}]")),
                }
            }
            other => {
                // 不把二进制 / 资源内容塞进模型上下文；只说明类型与标识。
                let v = serde_json::to_value(other).unwrap_or(Value::Null);
                let kind = v.get("type").and_then(|s| s.as_str()).unwrap_or("unknown");
                let label = v
                    .get("uri")
                    .and_then(|s| s.as_str())
                    .or_else(|| v.get("name").and_then(|s| s.as_str()))
                    .unwrap_or("");
                parts.push(format!(
                    "[非文本内容已省略：type={kind}{}]",
                    if label.is_empty() {
                        String::new()
                    } else {
                        format!("，标识={label}")
                    }
                ));
            }
        }
    }
    if let Some(sc) = &result.structured_content {
        parts.push(format!(
            "structuredContent：{}",
            serde_json::to_string(sc).unwrap_or_else(|_| "<无法序列化>".into())
        ));
    }
    if parts.is_empty() {
        parts.push("（MCP 工具未返回任何内容）".into());
    }
    let text = parts.join("\n");
    if result.is_error.unwrap_or(false) {
        // 让模型按规范 SHOULD 自行纠正，而不是把错误藏起来。
        ToolOutcome::err(format!("MCP 工具返回执行错误：\n{text}"))
    } else {
        ToolOutcome::ok(text).with_images(images)
    }
}

/// MCP 给的是 base64 + mime：解出来校验并取尺寸，再交给统一的降采样通道。
fn decode_image(data: &str, mime: &str) -> anyhow::Result<ToolImage> {
    use base64::Engine as _;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| anyhow::anyhow!("base64 解码失败：{e}"))?;
    crate::multimodal::prepare_bytes(&raw, mime)
}

/// JSON-RPC / transport 错误文本化；`-32022` 与 MRTR 给可诊断提示。
pub fn error_text(e: &impl std::fmt::Debug) -> String {
    let raw = format!("{e:?}");
    if raw.contains("InputRequired")
        || raw.contains("input_required")
        || raw.contains("INPUT_REQUIRED")
    {
        return "该 MCP server 需要额外输入（input_required / MRTR），V1 不支持 elicitation 表单；\
                请改用其他工具或在配置里换一个 server。"
            .into();
    }
    if raw.contains("32022") || raw.contains("UnsupportedProtocolVersion") {
        return format!(
            "MCP 协议版本不匹配（-32022 UnsupportedProtocolVersion），请执行 `_apiarist/mcp/reload` 重新探测：{raw}"
        );
    }
    format!("MCP 调用失败：{raw}")
}
