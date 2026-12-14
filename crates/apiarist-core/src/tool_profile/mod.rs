//! 模型侧「函数调用契约」能力档位。
//!
//! 背景：`OpenAI-compatible` 只统一了请求/响应的**外壳**。服务端用的 chat template
//! 对消息序列还有自己的硬约束（思考字段、思考强度取值、工具结果的呈现方式等），
//! 同一份请求体在不同部署上行为并不一致。本模块把这些差异收敛成一个可探测、
//! 可显式覆盖的档位，避免把针对某一部署的补丁散落到 `provider` / `context` 里。
//!
//! 实机依据见 `docs/research/probes/2026-11-10-strata-function-calling/`：
//! 内网 Strata 0.1.58 部署 `Qwen3.8-Flash-Next-UD-IQ4_XS`，其 chat template 是
//! Qwen3 系（Unsloth 修复版），原生工具格式为 XML（`<tool_call><function=…>`），
//! 由服务端 parser 翻译成标准 OpenAI `tool_calls` 后返回。
//!
//! **`Generic` 档必须保持与未引入本模块前完全一致的请求体**，否则会破坏其他端点
//! 与既有回归用例；所有特殊行为只在 `Qwen3Strata` 分支生效。

use serde_json::Value;

/// 工具调用契约档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolCallProfile {
    /// 标准 OpenAI 兼容：历史 assistant 不回灌思考内容、工具结果原样、
    /// `reasoning_effort` 原样透传、`max_tokens` 不做下限调整。
    #[default]
    Generic,
    /// Qwen3 / Strata（llama.cpp + Unsloth 模板）：见模块文档与各方法注释。
    Qwen3Strata,
}

impl ToolCallProfile {
    /// 解析 apiarist.toml 里的显式档位；无法识别返回 None（交给自动探测）。
    pub fn from_config(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "auto" | "detect" => None,
            "generic" | "openai" => Some(Self::Generic),
            "qwen3" | "qwen3_strata" | "strata" => Some(Self::Qwen3Strata),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Generic => "generic",
            Self::Qwen3Strata => "qwen3_strata",
        }
    }

    /// 是否把历史 assistant 的思考内容回灌进 `reasoning_content`。
    ///
    /// 该模板 `chat_template_caps.supports_preserve_reasoning = true`，且模板会读取
    /// `message.reasoning_content` 重新拼 `<think>…</think>`；不回灌时历史轮次会变成
    /// 空思考块，多轮工具循环里模型容易丢失推理连贯性。
    pub fn preserves_reasoning(self) -> bool {
        matches!(self, Self::Qwen3Strata)
    }

    /// 用户未设置思考强度时注入的默认值。
    ///
    /// 2026-12-08 起 strata 档默认开最高（xhigh，用户裁定 32K 预算下能力最好）；
    /// 早期默认 `low` 是为小预算下保工具调用不截断，预算放大后已改为 xhigh。
    /// 用户仍可通过 GUI 芯片 / `/effort` 显式覆盖。
    pub fn default_effort(self) -> Option<&'static str> {
        match self {
            Self::Generic => None,
            // 2026-12-08 用户裁定：Qwen3.8-27b 在 32K 输出预算下思考能力最好，
            // 默认开到最高。发 `xhigh` 而非 `high`：radiance 2.6.0 模板白名单
            // ('xhigh','medium','low') 实测拒收 `high`（400，v7 试点）；旧 Strata
            // 模板对两者都收敛到 xhigh，直接发 xhigh 两代通吃。原 `low` 前提
            // （小预算保工具调用不截断）已随 32K 预算解除。
            Self::Qwen3Strata => Some("xhigh"),
        }
    }

    /// 归一化用户显式设置的思考强度；`None` 表示**不发送该字段**。
    ///
    /// 依据是 chat template 的**静态约束**（第 63-64 行）：
    /// `resolved_reasoning_effort not in ('xhigh','medium','low')` → `raise_exception`。
    /// 服务端会把这个异常转成 4xx/5xx。radiance 2.6.0 实测不接受 `high`
    /// （400，v7 试点），故用户选 `high`/`xhigh` 一律发 `xhigh`。
    ///
    /// 注意：apiarist 的 `/effort off` 若原样透传就会命中白名单外取值，所以必须归一化。
    /// 该模板默认开启 `<think>`，未找到可靠的「真正关闭思考」开关，故 `off` 降级为
    /// `low` 而**不伪装成已关闭**。
    ///
    /// 证据边界：白名单来自模板静态分析；因部署侧触发 429 频率限制，
    /// 「off → 4xx」**未拿到实机响应码**，详见探测证据包的说明。
    pub fn normalize_effort(self, v: &str) -> Option<String> {
        match self {
            Self::Generic => Some(v.to_string()),
            Self::Qwen3Strata => match v.trim().to_ascii_lowercase().as_str() {
                "off" | "none" | "minimal" => Some("low".into()),
                "low" | "medium" => Some(v.trim().to_ascii_lowercase()),
                "high" | "xhigh" => Some("xhigh".into()),
                // 白名单外：干脆不发，让服务端用默认值，避免模板异常
                _ => None,
            },
        }
    }

    /// `max_tokens` 下限：给思考留空间，避免 `finish_reason=length` 把工具调用截断。
    ///
    /// 2048 → 8192 → 32768（2026-12-08 实机量化 + 用户裁定）：Strata 多模型端点跑
    /// Qwen3.8-27b 写代码任务，默认思考档下 reasoning 实测吃满 2048 预算仍
    /// `finish=length`（正文与工具调用全空）；8192 下同请求一次产出完整合法
    /// tool_calls（completion 2798 tokens）。用户确认该模型在 32K 输出处能力最好，
    /// 思考强度开最高（xhigh）后推理段更长，预算按 32K 给足。
    pub fn min_max_tokens(self) -> u32 {
        match self {
            Self::Generic => 0,
            // 2026-12-08 用户裁定：Qwen3.8-27b 在 32K 输出处能力最好，
            // 最高思考档推理段实测 ~6K tokens，32K 留足余量。
            Self::Qwen3Strata => 32768,
        }
    }

    /// 按档位调整已序列化的 messages 数组。
    ///
    /// Qwen3 模板把**连续多条 `tool` 消息合并进同一个 `<|im_start|>user` 块**
    /// （渲染段：`loop.previtem.role != "tool"` 才开块、`loop.nextitem.role != "tool"`
    /// 才收块），且模板**只取 `content`**，完全忽略 `tool_call_id` / `name`。
    /// 并行调用时多个结果首尾相接、模型无法区分，故在「同一轮有 ≥2 条结果」
    /// 时给每条加上工具名前缀。
    pub fn shape_messages(self, messages: &mut [Value]) {
        if !matches!(self, Self::Qwen3Strata) {
            // 防御：通用档绝不回灌思考字段（其它服务端可能不认识它）
            for m in messages.iter_mut() {
                if let Some(o) = m.as_object_mut() {
                    o.remove("reasoning_content");
                }
            }
            return;
        }
        fn is_tool(m: &Value) -> bool {
            m.get("role").and_then(|r| r.as_str()) == Some("tool")
        }
        let mut i = 0usize;
        while i < messages.len() {
            if !is_tool(&messages[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < messages.len() && is_tool(&messages[i]) {
                i += 1;
            }
            if i - start < 2 {
                continue; // 单条结果保持原样，不污染内容
            }
            for m in &mut messages[start..i] {
                let name = m
                    .get("name")
                    .and_then(|n| n.as_str())
                    .unwrap_or("未知工具")
                    .to_string();
                let content = m
                    .get("content")
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .to_string();
                if let Some(o) = m.as_object_mut() {
                    o.insert(
                        "content".into(),
                        Value::String(format!("[工具 {name} 的结果]\n{content}")),
                    );
                }
            }
        }
    }
}

mod detect;

pub use detect::{detect, EndpointCaps};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn generic_keeps_everything_untouched() {
        let p = ToolCallProfile::Generic;
        assert_eq!(p.default_effort(), None);
        assert_eq!(p.normalize_effort("off"), Some("off".into()));
        assert_eq!(p.min_max_tokens(), 0);
        assert!(!p.preserves_reasoning());
        let mut msgs = vec![json!({"role":"tool","name":"a","content":"A"})];
        p.shape_messages(&mut msgs);
        assert_eq!(msgs[0]["content"], "A");
    }

    #[test]
    fn qwen3_normalizes_illegal_effort() {
        let p = ToolCallProfile::Qwen3Strata;
        assert_eq!(p.default_effort(), Some("xhigh"));
        assert_eq!(p.normalize_effort("off"), Some("low".into()));
        assert_eq!(p.normalize_effort("bogus"), None);
        assert_eq!(p.normalize_effort("high"), Some("xhigh".into()));
        assert_eq!(p.min_max_tokens(), 32768);
    }

    #[test]
    fn qwen3_labels_only_parallel_results() {
        let p = ToolCallProfile::Qwen3Strata;
        let mut one = vec![json!({"role":"tool","name":"a","content":"A"})];
        p.shape_messages(&mut one);
        assert_eq!(one[0]["content"], "A");

        let mut two = vec![
            json!({"role":"assistant","content":"","tool_calls":[]}),
            json!({"role":"tool","name":"read_file","content":"第一行"}),
            json!({"role":"tool","name":"get_env","content":"PATH=..."}),
        ];
        p.shape_messages(&mut two);
        assert!(two[1]["content"]
            .as_str()
            .unwrap()
            .contains("[工具 read_file 的结果]"));
        assert!(two[2]["content"]
            .as_str()
            .unwrap()
            .contains("[工具 get_env 的结果]"));
    }

    #[test]
    fn generic_strips_reasoning_content() {
        let mut msgs = vec![json!({"role":"assistant","content":"x","reasoning_content":"secret"})];
        ToolCallProfile::Generic.shape_messages(&mut msgs);
        assert!(msgs[0].get("reasoning_content").is_none());
    }
}
