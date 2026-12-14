//! intent 的封闭词表与判定输出解析。
//!
//! 解析骨架同 `worker::parse::parse_verdict`：剥围栏 → 截大括号 → 空文本 /
//! 缺字段 / 词表外值一律 `Err`。宁可判失败也不猜测——调研里 24/24 结构合规的
//! 输出把机器字段编造出来，所以词表外的值必须硬拒。

use anyhow::{anyhow, Context as _, Result};
use serde_json::{json, Value};

/// 封闭词表。模型输出不在这里的一律按解析失败处理（不猜测、不纠偏）。
/// `pub(super)` 只为测试能逐词断言「这些词不得出现在 system / 机制段里」。
pub(super) const INTENT_VOCAB: [&str; 7] = [
    "coding-task", // 要改代码 / 修缺陷 / 加功能
    "explain",     // 只要解释、定位、评估，不动文件
    "file-op",     // 读写列目录为主
    "run-cmd",     // 跑命令 / 构建 / 测试为主
    "scope",       // 先要方案、拆分、边界
    "chat",        // 寒暄与无关内容
    "NONE",        // 判不出来，拒识
];

/// 判定理由的展示上限（注入与投影共用，防止模型啰嗦撑爆 system）。
const INTENT_REASON_MAX_CHARS: usize = 120;

/// 错误与原始输出在日志里的截断长度。
const INTENT_LOG_MAX_CHARS: usize = 160;

/// 判定结论。字段私有：外部只能取注入文本与审计字段，取不到 `intent` 去判任何事。
#[derive(Debug)]
pub(crate) struct IntentOutcome {
    intent: &'static str,
    confidence: f64,
    reason: String,
}

impl IntentOutcome {
    /// 会话流投影行的文案（**不进提示词**，ADR 0018 D3）。措辞固定带上
    /// 「不作为授权依据」，免得读的人或模型把判定当成权限结论。
    pub(super) fn as_context_note(&self) -> String {
        format!(
            "【本轮意图判定（仅参考，不作为授权或工具选择依据）】\n{}（置信 {:.2}）：{}",
            self.intent,
            self.confidence,
            self.reason_text()
        )
    }

    /// 落盘 `intent.json` 的结构化结论（模型按需 `read_file` 读，内核不注入）。
    /// 字段名是对外契约：改名等于让已经写了读取逻辑的会话读空。
    pub(super) fn as_payload(&self) -> Value {
        json!({
            "intent": self.intent,
            "confidence": (self.confidence * 100.0).round() / 100.0,
            "reason": self.reason_text(),
            "vocab": INTENT_VOCAB,
            "note": "仅供参考，不作为授权或工具选择依据；NONE 表示判不出，不要替内核猜。",
        })
    }

    /// 理由的展示形态：去空白、空值兜底。
    fn reason_text(&self) -> &str {
        let reason = self.reason.trim();
        if reason.is_empty() {
            "（未给出理由）"
        } else {
            reason
        }
    }

    /// 词表里的取值。只供日志与审计记账，**不得**用于授权或工具选择。
    pub(super) fn label(&self) -> &'static str {
        self.intent
    }

    /// 置信度（已夹到 0..=1）。只供日志与审计记账。
    pub(super) fn confidence(&self) -> f64 {
        self.confidence
    }

    /// 是否为「判不出来」（`NONE`）。一期只记日志，不追问。
    pub(super) fn is_unrecognized(&self) -> bool {
        self.intent == "NONE"
    }
}

/// 去掉模型爱加的 ```json 围栏（只处理首尾，正文原样）。
fn strip_code_fence(text: &str) -> String {
    let t = text.trim();
    let Some(rest) = t.strip_prefix("```") else {
        return t.to_string();
    };
    let body = rest.split_once("```").map_or(rest, |(b, _)| b);
    body.trim().to_string()
}

fn head(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// 严格解析判定输出：空文本 / 缺大括号 / 缺字段 / 词表外值一律 `Err`。
pub(crate) fn parse_intent(text: &str) -> Result<IntentOutcome> {
    anyhow::ensure!(!text.trim().is_empty(), "意图判定返回空内容");
    let cleaned = strip_code_fence(text);
    let start = cleaned.find('{').ok_or_else(|| {
        anyhow!(
            "意图判定未返回 JSON：{}",
            head(&cleaned, INTENT_LOG_MAX_CHARS)
        )
    })?;
    let end = cleaned.rfind('}').with_context(|| {
        format!(
            "意图判定缺少闭合括号：{}",
            head(&cleaned, INTENT_LOG_MAX_CHARS)
        )
    })?;
    anyhow::ensure!(end > start, "意图判定的 JSON 括号顺序异常");
    let parsed: Value = serde_json::from_str(&cleaned[start..=end]).with_context(|| {
        format!(
            "意图判定的 JSON 无法解析：{}",
            head(&cleaned, INTENT_LOG_MAX_CHARS)
        )
    })?;
    let raw = parsed
        .get("intent")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("意图判定缺少 intent 字段"))?;
    let intent = INTENT_VOCAB
        .iter()
        .copied()
        .find(|v| *v == raw)
        .ok_or_else(|| anyhow!("意图判定的 intent 不在词表内：{raw}"))?;
    let confidence = parsed
        .get("confidence")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let reason = parsed
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .chars()
        .take(INTENT_REASON_MAX_CHARS)
        .collect();
    Ok(IntentOutcome {
        intent,
        confidence,
        reason,
    })
}
