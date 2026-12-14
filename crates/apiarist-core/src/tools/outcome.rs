//! 工具执行结果与图像块（从 `tools/mod.rs` 拆出：行数门禁）。
//!
//! 大小收口（超限 → 落盘归档 + 首尾预览 + 字节数 + 归档路径，A3）在
//! `tools::execute` 唯一漏斗统一做（见 `super::archive`）：本文件的构造器**不截断**，
//! 绕过漏斗直接构造的结果不受收口——当前全部工具结果（含 MCP 兜底）都经漏斗。

pub struct ToolOutcome {
    pub ok: bool,
    /// 工具输出原文（构造时不截断；超限收口在 `tools::execute` 漏斗统一做）。
    pub output: String,
    pub cancelled: bool,
    /// C16：工具结果附带的图像（已降采样、base64 形态）；空 = 纯文本结果。
    pub images: Vec<ToolImage>,
}

/// 一张可回传模型、可落库的工具结果图像。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolImage {
    /// base64（不含 `data:` 前缀）。
    pub data: String,
    /// 例如 `image/png`。
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    /// 编码后字节数（成本日志用）。
    pub bytes: usize,
}

impl ToolOutcome {
    pub fn ok(output: impl Into<String>) -> Self {
        Self {
            ok: true,
            output: output.into(),
            cancelled: false,
            images: Vec::new(),
        }
    }
    pub fn err(output: impl Into<String>) -> Self {
        Self {
            ok: false,
            output: output.into(),
            cancelled: false,
            images: Vec::new(),
        }
    }
    pub fn cancelled() -> Self {
        Self {
            ok: false,
            output: String::new(),
            cancelled: true,
            images: Vec::new(),
        }
    }
    /// 附加图像块（工具结果的文本正文保持不变，图像另走 parts）。
    pub fn with_images(mut self, images: Vec<ToolImage>) -> Self {
        self.images = images;
        self
    }
}
