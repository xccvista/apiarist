//! 「关于」弹窗（#86）：设计依据、外部借鉴与能力边界的静态说明。
//!
//! 原型里这一项是「关于此原型」，本视图落地时改成产品口径：只写能核对的事实
//! （版本号来自 `Cargo.toml`，ADR 来自 `docs/decisions/`，剩余差距来自 gap 清单）。

use crate::ui::*;

impl ApiaristView {
    /// 一段小节：标题 + 正文。
    fn about_section(title: &'static str, body: &'static str) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(title)),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(TEXT))
                    .child(SharedString::from(body)),
            )
            .into_any()
    }

    pub(crate) fn render_about(&self, view: &Entity<Self>) -> AnyElement {
        let close_view = view.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child(format!("关于 apiarist GUI v{}", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(
                        div()
                            .id("about-close")
                                              .debug_selector(|| "about-close".to_string())
                            .px_2()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &close_view, |this, cx| {
                                    this.close_modal(cx);
                                });
                            })
                            .child("关闭"),
                    ),
            )
            .child(Self::about_section(
                "形态",
                "原生桌面视图：内核作为子进程启动并管理生命周期，视图通过本地事件通道读写，不联网、不内嵌网页。",
            ))
            .child(Self::about_section(
                "设计依据",
                "ADR 0003 原生 GUI 与参考资产边界 · 0004 会话工作区与资产治理 · 0005 UI 框架 gpui_kit · 0006 工具与分级授权 · 0007 视图内核生命周期 · 0008 工具契约档位 · 0009 视图复制与选择 · 0010 MCP 接入 · 0014 产品语义基线",
            ))
            .child(Self::about_section(
                "外部借鉴",
                "OpenCode、Codex、ChatGPT、Claude、DeepSeek、Aider —— 只借鉴交互与面板组织方式，不引入其运行时。",
            ))
            .child(Self::about_section(
                "能力边界",
                "分级授权由内核按档位判定；结束会话是冷归档，历史消息与成果资产保留。界面与原型的差距逐项记录在 docs/design/session-tab-gap-checklist.md。",
            ))
            .into_any()
    }
}
