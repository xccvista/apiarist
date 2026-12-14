//! 键事件守卫测试。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use crate::ui::helpers_view::is_ignored_key_str;
    use crate::ui::session_keys::{esc_layer, slash_keys_owned, EscLayer};

    #[test]
    fn ignores_empty_unidentified_process() {
        assert!(is_ignored_key_str(""));
        assert!(is_ignored_key_str("   "));
        assert!(is_ignored_key_str("unidentified"));
        assert!(is_ignored_key_str("Unidentified"));
        assert!(is_ignored_key_str("PROCESS"));
        assert!(!is_ignored_key_str("k"));
        assert!(!is_ignored_key_str("escape"));
    }

    // -- Esc 逐层关闭（#106） ---------------------------------------------------

    #[test]
    fn esc_closes_topmost_layer_first() {
        // 原型 5726–5732：斜杠 > 面板 > modal
        assert_eq!(
            esc_layer(true, true, true),
            Some(EscLayer::Slash),
            "三层都开着时先关最上面的斜杠菜单"
        );
        assert_eq!(esc_layer(false, true, true), Some(EscLayer::Palette));
        assert_eq!(esc_layer(false, false, true), Some(EscLayer::Modal));
    }

    #[test]
    fn esc_passes_through_when_nothing_open() {
        assert_eq!(esc_layer(false, false, false), None);
    }

    #[test]
    fn slash_does_not_steal_keys_when_overlay_above() {
        assert!(slash_keys_owned(true, false, false));
        assert!(
            !slash_keys_owned(true, true, false),
            "命令面板开着时方向键归面板"
        );
        assert!(
            !slash_keys_owned(true, false, true),
            "modal 开着时斜杠菜单在遮罩下，不能吃键"
        );
        assert!(!slash_keys_owned(false, false, false));
    }
}
