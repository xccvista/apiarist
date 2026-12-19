//! 上下文组装：把会话历史映射成 OpenAI 兼容请求的消息序列。
//!
//! 策略：不压缩语义，只做「最近 N 条 + 首条 system」的长度控制（V0 §4.2 C-05）。
//! 工具循环落地后历史里有三类角色：`user` / `assistant`（可能带 `toolCalls`）/
//! `tool`（工具结果）。OpenAI 兼容协议要求每个 tool_call_id 都有对应的 tool 消息，
//! 因此裁剪时**不能把配对切断**：按「assistant(toolCalls) + 紧随其后的 tool 结果」
//! 组成的不可分割块做窗口裁剪。

use crate::provider::{ChatMessage, FunctionCall, ImagePart, ToolCall};
use crate::state::{MessageRow, Store};
use crate::tool_profile::EndpointCaps;
use anyhow::Result;
use std::path::Path;

pub const DEFAULT_SYSTEM_PROMPT: &str =
    "你是 apiarist 的编程助手。用简洁的中文回答；需要时给出可执行步骤。";

/// 组装本轮请求的消息列表：system 在最前，其后是最近的若干条消息（含工具配对）。
///
/// `working_dir` 会写进 system，让模型明确知道自己的免授权写面在哪。
pub fn build_messages(
    store: &Store,
    session_id: &str,
    max_messages: i64,
    system_prompt: &str,
    working_dir: &Path,
    caps: EndpointCaps,
) -> Result<Vec<ChatMessage>> {
    let all = crate::knowledge::delivery::history(store, session_id)?;
    // `kind='intent'` 是意图判定的界面投影（落库形态 role="assistant"），刻意排除：
    // 结论只在首轮/压缩那一刻有意义，留在历史里会之后每轮反复回灌。见 ADR 0018 D3。
    let kept: Vec<&MessageRow> = all
        .iter()
        .filter(|m| matches!(m.role.as_str(), "user" | "assistant" | "tool") && m.kind != "intent")
        .collect();

    // 分块：带工具调用的 assistant 与其紧随的 tool 结果必须同进同出。
    let mut blocks: Vec<Vec<&MessageRow>> = Vec::new();
    let mut i = 0;
    while i < kept.len() {
        let has_calls = kept[i].role == "assistant"
            && tool_calls_of(kept[i])
                .map(|v| !v.is_empty())
                .unwrap_or(false);
        if has_calls {
            let mut block = vec![kept[i]];
            i += 1;
            while i < kept.len() && kept[i].role == "tool" {
                block.push(kept[i]);
                i += 1;
            }
            blocks.push(block);
        } else {
            blocks.push(vec![kept[i]]);
            i += 1;
        }
    }

    // 从尾部按「消息条数」预算取块；整块加入，宁可略微超预算也不破坏配对。
    let budget = max_messages.max(1) as usize;
    let mut chosen: Vec<Vec<&MessageRow>> = Vec::new();
    let mut used = 0usize;
    for block in blocks.into_iter().rev() {
        if used >= budget && !chosen.is_empty() {
            break;
        }
        used += block.len();
        chosen.push(block);
    }
    chosen.reverse();

    // C16 成本控制：历史回灌只带**最近一条**带图工具结果的图片，
    // 更早的图一律换成文本占位（避免每轮把旧图反复计费）。
    let latest_image_id = chosen
        .iter()
        .rev()
        .flat_map(|b| b.iter().rev())
        .find(|m| m.role == "tool" && !tool_images_of(m).is_empty())
        .map(|m| m.id);

    let mut messages = Vec::with_capacity(used + 1);
    messages.push(ChatMessage {
        role: "system".into(),
        content: system_text(system_prompt, working_dir),
        ..Default::default()
    });
    for block in chosen {
        for m in block {
            messages.push(to_chat_message(m, caps, latest_image_id));
        }
    }
    Ok(messages)
}

/// system 正文：基础人设 + 工具能力与工作目录边界（让模型知道哪里免授权）。
pub fn system_text(system_prompt: &str, working_dir: &Path) -> String {
    format!(
        "{system_prompt}\n\n\
         [工具能力] 你可以调用工具读写文件、列出目录、执行 PowerShell 脚本、读取环境变量。\n\
         [会话工作目录] {} 。相对路径一律基于该目录解析。\n\
         [权限边界] 在此工作目录内读写免确认；访问目录之外需用户授权，用户可能拒绝；\
         禁止写入其他会话的工作目录。需要跑脚本时，优先把脚本写进工作目录再执行。",
        working_dir.display()
    )
}

/// 从 assistant 消息的 tool_json 还原 OpenAI 形态的 tool_calls。
fn tool_calls_of(m: &MessageRow) -> Option<Vec<ToolCall>> {
    let arr = m.tool_json.as_ref()?.get("toolCalls")?.as_array()?;
    Some(
        arr.iter()
            .map(|c| ToolCall {
                id: c
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                call_type: "function".into(),
                function: FunctionCall {
                    name: c
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    arguments: c
                        .get("arguments")
                        .and_then(|v| v.as_str())
                        .unwrap_or("{}")
                        .to_string(),
                },
            })
            .collect(),
    )
}

fn to_chat_message(
    m: &MessageRow,
    caps: EndpointCaps,
    latest_image_id: Option<i64>,
) -> ChatMessage {
    let (profile, vision) = (caps.profile, caps.vision);
    let mut c = ChatMessage {
        role: m.role.clone(),
        content: m.content.clone(),
        ..Default::default()
    };
    if m.role == "assistant" {
        c.tool_calls = tool_calls_of(m).filter(|v| !v.is_empty());
        // Qwen3/Strata 模板会读 message.reasoning_content 重建 <think> 块；
        // 不回灌时历史轮次变成空思考，多轮工具循环容易丢失推理连贯性。
        // 通用档不发送该字段（其它服务端可能不认识）。
        if profile.preserves_reasoning() {
            c.reasoning_content = m.reasoning.clone().filter(|s| !s.trim().is_empty());
        }
    } else if m.role == "tool" {
        if let Some(tj) = &m.tool_json {
            c.tool_call_id = tj
                .get("toolCallId")
                .and_then(|v| v.as_str())
                .map(String::from);
            c.name = tj.get("name").and_then(|v| v.as_str()).map(String::from);
        }
        attach_images(&mut c, m, vision, latest_image_id);
    }
    c
}

/// 工具结果的行内图像元数据（`tool_json.images`，由 `multimodal::persist_all` 写入）。
fn tool_images_of(m: &MessageRow) -> Vec<&serde_json::Value> {
    m.tool_json
        .as_ref()
        .and_then(|tj| tj.get("images"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().collect())
        .unwrap_or_default()
}

/// 按 C16 策略决定这条工具结果是否携带图像：
/// - 模型无视觉 → 文本占位（显式降级，绝不把图片塞给不认识的端点）；
/// - 不是最近一条带图结果 → 文本占位（旧图不重复计费）；
/// - 是最近一条 → 从缓存重新加载（缓存丢失则降级为占位）；
/// - 单条最多带 [`crate::multimodal::MAX_IMAGES_PER_RESULT`] 张。
fn attach_images(c: &mut ChatMessage, m: &MessageRow, vision: bool, latest_image_id: Option<i64>) {
    let imgs = tool_images_of(m);
    if imgs.is_empty() {
        return;
    }
    let n = imgs.len();
    let is_latest = latest_image_id == Some(m.id);
    match crate::multimodal::replay_policy(vision, is_latest) {
        crate::multimodal::ImageReplay::OmitUnsupported => {
            c.content
                .push_str(&format!("\n（该模型不支持图片输入，已省略 {n} 张）"));
            return;
        }
        crate::multimodal::ImageReplay::OmitOld => {
            c.content
                .push_str(&format!("\n（历史图片已省略 {n} 张，仅保留最近一次结果）"));
            return;
        }
        crate::multimodal::ImageReplay::Attach => {}
    }
    let mut parts: Vec<ImagePart> = Vec::new();
    for (i, meta) in imgs.iter().enumerate() {
        if i >= crate::multimodal::MAX_IMAGES_PER_RESULT {
            c.content.push_str(&format!(
                "\n（其余 {} 张图片已省略）",
                n - crate::multimodal::MAX_IMAGES_PER_RESULT
            ));
            break;
        }
        let path = meta.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let mime = meta
            .get("mimeType")
            .and_then(|v| v.as_str())
            .unwrap_or("image/png");
        match crate::multimodal::from_cached(Path::new(path), mime) {
            Ok(img) => parts.push(ImagePart {
                data: img.data,
                mime_type: img.mime_type,
            }),
            Err(_) => c.content.push_str(&format!(
                "\n（图片缓存已丢失，已省略：{}）",
                Path::new(path)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.to_string())
            )),
        }
    }
    c.images = parts;
}

/// 会话名兜底：取第一条用户消息的前若干字符。
pub fn derive_session_name(first_user_text: &str) -> String {
    let t: String = first_user_text.trim().chars().take(24).collect();
    if t.is_empty() {
        "新会话".to_string()
    } else {
        t
    }
}

#[cfg(test)]
mod tests;
