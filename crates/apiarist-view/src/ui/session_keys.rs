//! 键盘分层的纯判定：把「Esc 该关哪一层」从拦截器里抽出来，便于无头单测覆盖。

/// Esc 要关的那一层。原型 5726–5732 的完整顺序是
/// 斜杠 > 面板 > modal > 总览 > 抽屉 > 内核浮层；本视图没有总览/抽屉/内核浮层，
/// 所以三层都关不掉时就**放行**（不 `stop_propagation`），交给 gpui 的下层处理。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EscLayer {
    Slash,
    Palette,
    Modal,
}

/// 判定顺序即优先级：越靠上的浮层越先被关。
pub(crate) fn esc_layer(
    slash_open: bool,
    palette_open: bool,
    modal_open: bool,
) -> Option<EscLayer> {
    if slash_open {
        return Some(EscLayer::Slash);
    }
    if palette_open {
        return Some(EscLayer::Palette);
    }
    if modal_open {
        return Some(EscLayer::Modal);
    }
    None
}

/// 斜杠菜单打开时，方向键与 Tab/Enter 该归谁：面板或 modal 打开时**不归斜杠**。
///
/// 原型 5735 用 `e.target.id==='input'` 判定焦点在输入框；本视图的焦点判定不可靠
/// （命令面板自己的输入框也在同一层），改以「上面有没有浮层」判定，效果一致：
/// 有浮层时斜杠菜单不能抢键。
pub(crate) fn slash_keys_owned(slash_open: bool, palette_open: bool, modal_open: bool) -> bool {
    slash_open && !palette_open && !modal_open
}
