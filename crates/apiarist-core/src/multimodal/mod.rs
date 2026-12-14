//! 工具结果带图（台账 C16）：图片识别、降采样、base64 编码与缓存落盘。
//!
//! 范围裁定只做「工具结果带图」最小面：用户消息体、`messages` 表结构均不动；
//! 图像由工具（`read_file` 读到图片文件 / MCP 返回 image 内容块）产出，
//! 随 `ToolOutcome.images` 进本轮请求，同时把**缓存文件路径**记进 `tool_json`，
//! 供历史回灌时按「只带最近一张」重新加载。
//!
//! 成本控制三条（apiarist 自定，无官方文档背书）：
//! 1. 历史回灌只带最近一张工具结果里的图，更早的替换为文本占位
//!    （策略在 `context::build_messages`，本模块只提供 `from_cached`）；
//! 2. 长边超过 [`MAX_EDGE`] 一律降采样后重编码为 PNG；
//! 3. 按 Anthropic 视觉口径 `⌈w/28⌉×⌈h/28⌉` 估算图 token 并写控制日志。

use base64::Engine as _;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Result};
use sha2::{Digest, Sha256};

use crate::tools::ToolImage;

/// 单边像素上限（Anthropic 视觉建议值）。
pub(crate) const MAX_EDGE: u32 = 1568;
/// 单条工具结果最多附带的图片数（超出部分只留文本说明）。
pub(crate) const MAX_IMAGES_PER_RESULT: usize = 3;

/// 按扩展名识别受支持的图片类型；未知/不支持返回 None（调用方按文本处理）。
pub(crate) fn mime_from_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// 是否是模型侧受支持的图像 MIME（PNG / JPEG / GIF / WebP）。
pub(crate) fn is_supported_mime(mime: &str) -> bool {
    matches!(
        mime.trim().to_ascii_lowercase().as_str(),
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    )
}

/// 读取图片文件 → 可回传的图像块；解码失败返回错误（调用方转成工具错误文案）。
pub(crate) fn prepare_file(path: &Path, mime: &str) -> Result<ToolImage> {
    let bytes =
        std::fs::read(path).map_err(|e| anyhow!("读取图片 {} 失败：{e}", path.display()))?;
    prepare_bytes(&bytes, mime)
}

/// 历史回灌：从缓存文件重新加载（降采样幂等；文件丢失即错误，由调用方降级为占位）。
pub(crate) fn from_cached(path: &Path, mime: &str) -> Result<ToolImage> {
    let bytes =
        std::fs::read(path).map_err(|e| anyhow!("读取图片缓存 {} 失败：{e}", path.display()))?;
    prepare_bytes(&bytes, mime)
}

/// 历史回灌策略判定（C16 成本控制第一条）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImageReplay {
    /// 携带图像块。
    Attach,
    /// 模型不支持视觉：文本占位，显式降级。
    OmitUnsupported,
    /// 不是最近一条带图结果：旧图替换为文本占位，避免重复计费。
    OmitOld,
}

/// 纯策略：先判能力（无视觉一律降级），再判新旧（只留最近一条结果）。
pub(crate) fn replay_policy(vision: bool, is_latest: bool) -> ImageReplay {
    if !vision {
        ImageReplay::OmitUnsupported
    } else if !is_latest {
        ImageReplay::OmitOld
    } else {
        ImageReplay::Attach
    }
}

/// 原始字节 → 图像块：解码取尺寸，超过长边上限则降采样并重编码 PNG。
pub(crate) fn prepare_bytes(bytes: &[u8], mime: &str) -> Result<ToolImage> {
    let decoded = image::load_from_memory(bytes)
        .map_err(|e| anyhow!("图片解码失败（仅支持 PNG / JPEG / GIF / WebP）：{e}"))?;
    let (w, h) = (decoded.width(), decoded.height());
    let (encoded, out_mime, ow, oh) = if w.max(h) > MAX_EDGE {
        let scaled = decoded.resize(MAX_EDGE, MAX_EDGE, image::imageops::FilterType::Triangle);
        let (ow, oh) = (scaled.width(), scaled.height());
        let mut buf = Cursor::new(Vec::new());
        scaled
            .write_to(&mut buf, image::ImageFormat::Png)
            .map_err(|e| anyhow!("图片重编码失败：{e}"))?;
        (buf.into_inner(), "image/png".to_string(), ow, oh)
    } else {
        (bytes.to_vec(), mime.to_ascii_lowercase(), w, h)
    };
    let tokens = estimate_tokens(ow, oh);
    log::info!(
        "工具结果图像：{}×{}（原 {}×{}），约 {tokens} tokens，{} 字节",
        ow,
        oh,
        w,
        h,
        encoded.len()
    );
    Ok(ToolImage {
        data: base64::engine::general_purpose::STANDARD.encode(&encoded),
        mime_type: out_mime,
        width: ow,
        height: oh,
        bytes: encoded.len(),
    })
}

/// Anthropic 视觉口径：图 token ≈ ⌈w/28⌉×⌈h/28⌉。
pub(crate) fn estimate_tokens(w: u32, h: u32) -> usize {
    let cols = (w as f64 / 28.0).ceil().max(1.0) as usize;
    let rows = (h as f64 / 28.0).ceil().max(1.0) as usize;
    cols.saturating_mul(rows)
}

/// 会话级图片缓存目录（`<data_dir>/image_cache/<session>`）。
pub(crate) fn cache_dir(session_id: &str) -> PathBuf {
    crate::paths::data_dir()
        .join("image_cache")
        .join(safe_component(session_id))
}

/// 把图像写入缓存并返回路径。按内容哈希命名，重复落盘幂等。
pub(crate) fn persist(session_id: &str, img: &ToolImage) -> Result<PathBuf> {
    persist_to(&cache_dir(session_id), img)
}

/// 落盘到指定目录（测试用，避免依赖进程级数据目录）。
fn persist_to(dir: &Path, img: &ToolImage) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)
        .map_err(|e| anyhow!("创建图片缓存目录 {} 失败：{e}", dir.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(img.data.as_bytes());
    let name = format!(
        "{}.{}",
        hex(&hasher.finalize()),
        extension_for(&img.mime_type)
    );
    let path = dir.join(name);
    if !path.is_file() {
        let raw = base64::engine::general_purpose::STANDARD
            .decode(&img.data)
            .map_err(|e| anyhow!("图片 base64 解码失败：{e}"))?;
        std::fs::write(&path, raw)
            .map_err(|e| anyhow!("写入图片缓存 {} 失败：{e}", path.display()))?;
    }
    Ok(path)
}

/// 批量落盘并返回写进 `tool_json.images` 的元数据（单张失败只告警，不阻断工具结果）。
pub(crate) fn persist_all(session_id: &str, images: &[ToolImage]) -> Vec<serde_json::Value> {
    let mut out = Vec::with_capacity(images.len());
    for img in images {
        match persist(session_id, img) {
            Ok(path) => out.push(serde_json::json!({
                "path": path.to_string_lossy(),
                "mimeType": img.mime_type,
                "width": img.width,
                "height": img.height,
                "bytes": img.bytes,
            })),
            Err(e) => log::warn!("图片缓存落盘失败（历史回灌时降级为占位）：{e}"),
        }
    }
    out
}

fn extension_for(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => "png",
    }
}

fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// 会话 id 直接作目录名不安全（可能含路径分隔符），替换成下划线。
fn safe_component(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
