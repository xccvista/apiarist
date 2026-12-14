//! 视图配色、档位与事件恢复常量。

// ---------------------------------------------------------------------------
// 配色
// ---------------------------------------------------------------------------
pub(crate) const BG: u32 = 0xffffff;
pub(crate) const PANEL: u32 = 0xf6f7f9;
pub(crate) const BORDER: u32 = 0xe3e6ea;
pub(crate) const TEXT: u32 = 0x1f2328;
pub(crate) const MUTED: u32 = 0x8b949e;
pub(crate) const ACCENT: u32 = 0x2563eb;
pub(crate) const USER_BUBBLE: u32 = 0xeaf1ff;
pub(crate) const BOT_BUBBLE: u32 = 0xf2f3f5;
pub(crate) const DANGER: u32 = 0xcf222e;
/// 内核连接正常 / 运行中的状态点（绿）。
pub(crate) const OK: u32 = 0x2da44e;
/// 待确认（需要人裁定）的琥珀色（rail 徽标、阶段点）。
pub(crate) const WARN: u32 = 0xb45309;
/// 重连后一次 `events/since` 拉取的事件上限；超过则继续翻页（P2-6）。
pub(crate) const EVENT_PAGE_LIMIT: i64 = 200;
/// 单次恢复最多翻多少页，避免异常事件流长期占住视图任务。
pub(crate) const EVENT_MAX_PAGES: usize = 20;

// --- 授权档位 ---
const CONFIRM_HINT: &str = "逐次确认：连工作目录内的读写也每次都问。";
const MEMORY_HINT: &str = "记忆（默认）：目录内免确认；目录外访问、脚本执行与环境变量读取首次授权后，按路径前缀或类别在本会话内免问，内核重启即失效。";
const AUTO_HINT: &str = "自动：目录内直接放行并记审计；目录外仍逐次授权，且不使用授权记忆。";

pub(crate) const AUTH_MODE_BOUNDARY: &str = "三档共用一条硬边界：写入其他会话的目录一律拒绝；授权记忆不跨会话、不持久化。这不是 OS 级沙箱。";
pub(crate) const AUTH_MODE_UNKNOWN_HINT: &str =
    "未知档位：内核只接受 confirm / memory / auto 三档。";

/// 会话授权档位（内核 `sessions.auth_mode` 的全部合法取值，默认 `memory`）：
/// `(内核档位值, 界面短名, 悬停说明)`。说明文案按内核实际门控代码核实，不是原型文案。
pub(crate) const AUTH_MODES: [(&str, &str, &str); 3] = [
    ("confirm", "确认", CONFIRM_HINT),
    ("memory", "记忆", MEMORY_HINT),
    ("auto", "自动", AUTO_HINT),
];

/// 按内核档位值取悬停说明；内核若返回三档以外的值（旧库、外部写入）返回回落文案，
/// 界面不把未知档位伪装成某个已知档位。
pub(crate) fn auth_mode_hint(mode: &str) -> &'static str {
    for (value, _label, hint) in AUTH_MODES {
        if value == mode {
            return hint;
        }
    }
    AUTH_MODE_UNKNOWN_HINT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_mode_modes_match_kernel_enum() {
        assert_eq!(AUTH_MODES[0].0, "confirm");
        assert_eq!(AUTH_MODES[1].0, "memory");
        assert_eq!(AUTH_MODES[2].0, "auto");
    }

    #[test]
    fn auth_mode_labels_are_distinct() {
        let labels = [AUTH_MODES[0].1, AUTH_MODES[1].1, AUTH_MODES[2].1];
        assert_ne!(labels[0], labels[1]);
        assert_ne!(labels[0], labels[2]);
        assert_ne!(labels[1], labels[2]);
    }

    #[test]
    fn auth_mode_hint_known_and_unknown() {
        for (value, _label, _hint) in AUTH_MODES {
            let hint = auth_mode_hint(value);
            assert!(!hint.is_empty());
            assert_ne!(hint, AUTH_MODE_UNKNOWN_HINT);
        }
        assert_eq!(auth_mode_hint("bogus"), AUTH_MODE_UNKNOWN_HINT);
    }

    #[test]
    fn auth_mode_copy_says_no_ai_judgement() {
        let copy = format!(
            "{}{}{}{}",
            AUTH_MODES[0].2, AUTH_MODES[1].2, AUTH_MODES[2].2, AUTH_MODE_BOUNDARY
        );
        assert!(!copy.contains("AI"));
        assert!(!copy.contains("判断"));
    }
}
