//! 编排初始化与重置（scope/create、reset）。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::json;

use crate::ui::*;

use super::orch_create_submit::serialize_create_tasks;

impl ApiaristView {
    /// 编排页重置：第一次点击进入确认态并显示警示，第二次点击才调用 orchestration/reset。
    pub(crate) fn run_reset_orchestration(&mut self, cx: &mut Context<Self>) {
        if !self.orch_reset_confirm {
            self.orch_reset_confirm = true;
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "orchestration/reset",
                    json!({ "projectId": project_id, "confirm": true }),
                )
                .await;
            this.update(cx, |this, cx| {
                this.orch_reset_confirm = false;
                match r {
                    Ok(_) => {
                        this.status = "编排已重置".into();
                        this.refresh_orchestration(cx);
                    }
                    Err(_) => {
                        this.status = "重置失败".into();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn cancel_reset_orchestration(&mut self, cx: &mut Context<Self>) {
        self.orch_reset_confirm = false;
        cx.notify();
    }

    /// 提交「新建编排」：带 projectId 调 orchestration/scope/create，成功后关闭面板并刷新。
    pub(crate) fn create_orchestration(&mut self, cx: &mut Context<Self>) {
        if self.active_project.is_empty() {
            self.orch_create_draft.error = Some("请先选择项目".into());
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        let name = self
            .orch_create_draft
            .name
            .read(cx)
            .value()
            .trim()
            .to_string();
        let mode = self.orch_create_draft.mode.clone();
        let join = self.orch_create_draft.join.clone();
        let max_tasks = self
            .orch_create_draft
            .max_tasks
            .read(cx)
            .value()
            .trim()
            .parse::<u64>()
            .ok();
        let concurrency = self
            .orch_create_draft
            .concurrency
            .read(cx)
            .value()
            .trim()
            .parse::<u64>()
            .ok();
        // C5b/C5c：子任务行 → tasks[]（与 orch_create 同源，内核 parse_task_specs 校验；
        // 序列化与 deps/ask 整形错误在 orch_create_submit——非法即报错中止，不发 RPC）。
        // 空标题行视为未填跳过；全空则不发字段（与无子任务时的旧行为一致）。
        let tasks = match serialize_create_tasks(&self.orch_create_draft.tasks, cx) {
            Ok(t) => t,
            Err(e) => {
                self.orch_create_draft.error = Some(e);
                cx.notify();
                return;
            }
        };
        cx.spawn(async move |this, cx| {
            let mut params = json!({
                "projectId": project_id,
                "mode": mode,
                "joinSemantics": join,
            });
            if !name.is_empty() {
                params["name"] = json!(name);
            }
            if let Some(m) = max_tasks {
                params["maxTasks"] = json!(m);
            }
            if let Some(c) = concurrency {
                params["concurrency"] = json!(c);
            }
            if !tasks.is_empty() {
                params["tasks"] = json!(tasks);
            }
            let r = client.call("orchestration/scope/create", params).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.orch_create_draft.open = false;
                        this.orch_create_draft.error = None;
                        // F-C3-01：创建成功后选中新 scope，参数坞立即有上下文；
                        // 此前从不赋值，用户建完编排还要手工再点一次卡片。
                        if let Some(sid) = v["scope"]["id"].as_str() {
                            this.orch_selected_scope = Some(sid.to_string());
                        }
                        this.refresh_orchestration(cx);
                    }
                    Err(e) => {
                        this.orch_create_draft.error = Some(e.to_string());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 检查器：只读展示会话元信息（装配 / 资产 / 改动 / 授权 / 能力属后续批次）。
    /// 编排视图：项目选择器 + Scope 卡 + Task 行 + 事件日志（审计式只读）。
    /// 项目作用域条（资产 / 知识 / 编排共用）。
    ///
    /// 内容：`行业 › 项目 · 目录 · N 会话 · M 需求` + 两个跳转（项目工作区 / 知识投影）。
    /// 原型把这段信息固定在页头；此前三个页面各缺一块，用户无法在页内确认
    /// 「我现在看的到底是哪个项目的目录」。
    pub(crate) fn project_scope_bar(
        &self,
        view: &Entity<Self>,
        current: shell::View,
    ) -> AnyElement {
        let p = self.projects.iter().find(|p| p.id == self.active_project);
        let industry = p
            .map(|p| {
                p.industry
                    .clone()
                    .unwrap_or_else(|| "未绑定行业包".to_string())
            })
            .unwrap_or_else(|| "未绑定行业包".to_string());
        let name = p
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "（未选择项目）".to_string());
        let dir = p
            .and_then(|p| p.root_dir.clone())
            .unwrap_or_else(|| "（未设置工作目录）".to_string());
        let sessions = p.map(|p| p.session_count).unwrap_or(0);
        let specs = p.map(|p| p.spec_count).unwrap_or(0);
        let assets_view = view.clone();
        let kn_view = view.clone();
        div()
            .id("scope-proj")
            .debug_selector(|| "scope-proj".to_string())
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(format!(
                        "{industry} › {name} · {dir} · {sessions} 会话 · {specs} 需求"
                    ))),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("scope-proj-assets")
                    .debug_selector(|| "scope-proj-assets".to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_xs()
                    .text_color(rgb(if current == shell::View::Assets {
                        MUTED
                    } else {
                        ACCENT
                    }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &assets_view, |this, cx| {
                            this.set_view(shell::View::Assets, cx);
                        });
                    })
                    .child("项目工作区"),
            )
            .child(
                div()
                    .id("scope-proj-knowledge")
                    .debug_selector(|| "scope-proj-knowledge".to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_xs()
                    .text_color(rgb(if current == shell::View::Knowledge {
                        MUTED
                    } else {
                        ACCENT
                    }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &kn_view, |this, cx| {
                            this.set_view(shell::View::Knowledge, cx);
                        });
                    })
                    .child("知识投影"),
            )
            .into_any()
    }
}
