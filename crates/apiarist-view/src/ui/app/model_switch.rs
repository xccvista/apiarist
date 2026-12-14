//! 「切换本会话模型」弹窗：按 endpoint 列出模型、在线点与当前标记。
//!
//! 原型（`apiarist-ui-prototype.html:5168`）的语义是「改本会话配置，只影响后续回合」，
//! 与底栏的全局循环切换不同：这里走 `set_config_option(sessionId, providerRef/model)`，
//! 并把选择限定在内核已登记的端点内。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::json;
use std::collections::HashMap;

use crate::dot_color;
use crate::ui::*;

/// 弹窗里的一行模型选择。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModelChoice {
    pub(crate) endpoint_id: String,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) online: Option<bool>,
    pub(crate) current: bool,
}

/// 把端点清单投影成弹窗行：当前模型带标记，未探活端点显示 `None`。
pub(crate) fn model_choices(
    endpoints: &[EndpointLite],
    checks: &HashMap<String, ModelCheckState>,
    current_endpoint: &str,
    current_model: &str,
) -> Vec<ModelChoice> {
    endpoints
        .iter()
        .flat_map(|ep| {
            let online = checks.get(&ep.id).and_then(|s| s.online);
            ep.models.iter().map(move |model| ModelChoice {
                endpoint_id: ep.id.clone(),
                provider: ep.name.clone(),
                model: model.clone(),
                online,
                current: ep.id == current_endpoint && model == current_model,
            })
        })
        .collect()
}

impl ApiaristView {
    /// 打开切换模型弹窗：先补拉端点与在线状态，列表随异步结果自动刷新。
    pub(crate) fn open_switch_model_modal(&mut self, cx: &mut Context<Self>) {
        if self.endpoints.is_empty() {
            self.refresh_models(cx);
        }
        let pending: Vec<String> = self
            .endpoints
            .iter()
            .filter(|ep| {
                self.model_checks
                    .get(&ep.id)
                    .is_none_or(|s| s.online.is_none() && !s.checking)
            })
            .map(|ep| ep.id.clone())
            .collect();
        for id in pending {
            self.check_endpoint(id, cx);
        }
        self.modal = Some(ModalKind::SwitchModel);
        cx.notify();
    }

    /// 「切换本会话模型」弹窗：模型行可点，底部说明只影响后续回合。
    pub(crate) fn render_switch_model(&self, view: &Entity<Self>) -> AnyElement {
        let choices = model_choices(
            &self.endpoints,
            &self.model_checks,
            &self.current_endpoint,
            &self.current_model,
        );
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, choice) in choices.iter().enumerate() {
            let v = view.clone();
            let endpoint_id = choice.endpoint_id.clone();
            let model = choice.model.clone();
            let label = model.clone();
            let color = match choice.online {
                Some(true) => ACCENT,
                Some(false) => DANGER,
                None => MUTED,
            };
            rows.push(
                div()
                    .id(format!("switch-model-{i}"))
                    .debug_selector(|| format!("switch-model-{i}"))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(BG)))
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &v, |this, cx| {
                            this.submit_model_switch(endpoint_id.clone(), model.clone(), cx);
                        });
                    })
                    .child(dot_color(color))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(label)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(provider_label(choice))),
                    )
                    .children(if choice.current {
                        vec![div()
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .child("当前")
                            .into_any()]
                    } else {
                        Vec::new()
                    })
                    .into_any(),
            );
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("内核尚未返回模型端点，稍后重试或到「模型」页添加。")
                    .into_any(),
            );
        }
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
                            .child("切换本会话模型"),
                    )
                    .child(
                        div()
                            .id("switch-model-close")
                            .debug_selector(|| "switch-model-close".to_string())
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
            .children(rows)
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("切换只影响后续回合；历史上下文按新模型重新裁剪，工具配对不切断。"),
            )
            .into_any()
    }

    /// 提交模型切换：只写当前会话配置，历史消息不改写。
    pub(crate) fn submit_model_switch(
        &mut self,
        endpoint_id: String,
        model: String,
        cx: &mut Context<Self>,
    ) {
        let Some(sid) = self.selected.clone() else {
            self.status = "请先选择一个会话".into();
            cx.notify();
            return;
        };
        if endpoint_id.is_empty() || model.is_empty() {
            self.status = "切换模型失败：端点或模型名为空".into();
            cx.notify();
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "set_config_option",
                    json!({
                        "sessionId": sid,
                        "value": { "providerRef": endpoint_id, "model": model },
                    }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.current_endpoint = endpoint_id.clone();
                    this.current_model = model.clone();
                    this.status = format!("本会话模型已切换为「{model}」（后续回合生效）");
                    this.close_modal(cx);
                    this.refresh_sessions(false, cx);
                    this.refresh_profile(sid.clone(), cx);
                }
                Err(e) => this.status = format!("切换模型失败：{e}"),
            })
            .ok();
        })
        .detach();
    }
}

fn provider_label(choice: &ModelChoice) -> String {
    if choice.provider.is_empty() {
        "默认端点".to_string()
    } else {
        choice.provider.clone()
    }
}

#[cfg(test)]
mod tests {
    use crate::ui::app::model_switch::model_choices;
    use crate::ui::types::{EndpointLite, ModelCheckState};
    use std::collections::HashMap;

    fn endpoint(id: &str, name: &str, models: &[&str]) -> EndpointLite {
        EndpointLite {
            id: id.into(),
            name: name.into(),
            models: models.iter().map(|m| (*m).to_string()).collect(),
            is_default: id == "default",
        }
    }

    #[test]
    fn model_choices_flatten_endpoints_and_mark_current() {
        let endpoints = vec![
            endpoint("default", "内网 vLLM", &["qwen3-32b"]),
            endpoint("cloud", "云端", &["gpt-4o", "gpt-4o-mini"]),
        ];
        let choices = model_choices(&endpoints, &HashMap::new(), "default", "qwen3-32b");
        assert_eq!(choices.len(), 3);
        assert!(choices[0].current);
        assert!(!choices[1].current);
        assert_eq!(choices[2].provider, "云端");
    }

    #[test]
    fn model_choices_use_endpoint_online_state() {
        let endpoints = vec![endpoint("default", "内网 vLLM", &["qwen3-32b"])];
        let mut checks = HashMap::new();
        checks.insert(
            "default".to_string(),
            ModelCheckState {
                checking: false,
                online: Some(true),
                latency_ms: Some(12),
            },
        );
        let choices = model_choices(&endpoints, &checks, "", "");
        assert_eq!(choices[0].online, Some(true));
        assert!(!choices[0].current);
    }

    #[test]
    fn model_choices_empty_endpoints_yields_no_rows() {
        assert!(model_choices(&[], &HashMap::new(), "", "").is_empty());
    }
}
