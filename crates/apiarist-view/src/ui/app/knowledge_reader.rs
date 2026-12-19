//! 原生用户读取。每次导航撤销旧响应的展示资格，写入后重新读取。
use crate::ui::*;
use apiarist_core::logging::LogErr;
use serde_json::{json, Value};

use gpui_kit::component::input::InputState;
#[derive(Default)]
pub(super) struct ShapeChoice {
    pub(super) from: std::collections::BTreeSet<String>,
    pub(super) to: std::collections::BTreeSet<String>,
    pub(super) preview: bool,
}

pub(crate) struct Reader {
    pub(super) shape: ShapeChoice,
    pub(crate) topic: Entity<InputState>,
    pub(crate) env: Entity<InputState>,
    pub(crate) goal: Entity<InputState>,
    pub(crate) limits: Entity<InputState>,

    pub(crate) draft_scope: Option<(String, String)>,
    pub(crate) panel: String,
    pub(crate) picker: Value,
    pub(crate) binding: Value,
    pub(crate) page: Value,
    pub(crate) project: String,
    pub(crate) spec: String,
    pub(crate) expanded: String,
    pub(crate) generation: u64,
    pub(crate) selection: u64,
    pub(crate) detail: u64,
    pub(crate) project_request: u64,
}
impl Reader {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<ApiaristView>) -> Self {
        Self {
            shape: ShapeChoice::default(),
            draft_scope: None,
            panel: String::new(),
            picker: Value::Null,
            binding: Value::Null,
            page: Value::Null,
            project: String::new(),
            spec: String::new(),
            expanded: String::new(),
            generation: 0,
            selection: 0,
            detail: 0,
            project_request: 0,
            topic: cx.new(|cx| InputState::new(window, cx).placeholder("问题名称")),
            env: cx.new(|cx| InputState::new(window, cx).placeholder("适用环境")),
            goal: cx.new(|cx| InputState::new(window, cx).placeholder("目标原文")),
            limits: cx.new(|cx| InputState::new(window, cx).placeholder("适用限制")),
        }
    }
    pub(crate) fn invalidate(&mut self) {
        self.generation += 1;
        self.panel.clear();
        self.shape = ShapeChoice::default();
        self.picker = Value::Null;
        self.binding = Value::Null;
        self.page = Value::Null;
    }
    pub(crate) fn reset(&mut self) {
        self.invalidate();
        self.selection += 1;
        self.detail += 1;
        self.spec.clear();
        self.expanded.clear();
        self.project.clear();
    }
}
impl ApiaristView {
    pub(crate) fn clear_knowledge(&mut self) {
        self.intake.reset();
        self.ind_chain = None;
        self.reader.reset();
        self.kn_selected_spec.clear();
        self.kn_selected_snapshot = None;
        self.kn_detail = None;
        self.kn_sources.clear();
        self.kn_snapshots.clear();
        self.kn_pending.clear();
        self.kn_summary = Value::Null;
        self.kn_specs.clear();
        self.kn_spec_list.clear();
        self.kn_focus_card = None;
        self.kn_edit_source = None;
    }
    pub(crate) fn start_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scope = (self.active_project.clone(), self.kn_selected_spec.clone());
        if self.reader.draft_scope.as_ref() != Some(&scope) {
            for field in [
                &self.reader.topic,
                &self.reader.env,
                &self.reader.goal,
                &self.reader.limits,
            ] {
                cx.update_entity(field, |st, scx| st.set_value("", window, scx));
            }
            self.reader.draft_scope = Some(scope);
        }
        self.read_page(json!({"action":"review"}), cx);
    }
    pub(crate) fn read_current(&mut self, cx: &mut Context<Self>) {
        self.read_page(json!({"action":"current"}), cx);
    }
    pub(crate) fn read_page(&mut self, mut request: Value, cx: &mut Context<Self>) {
        if let Some(change) = request.get_mut("change") {
            if let Some(create) = change.get_mut("Create") {
                create["title"] = json!(self.reader.topic.read(cx).value().trim());
                create["environment"] = json!(self.reader.env.read(cx).value().trim());
            }
            if let Some(input) = change.get_mut("Propose") {
                input["limits"] = json!(self.reader.limits.read(cx).value().trim());
                if input["kind"] == "Goal" {
                    let text = self.reader.goal.read(cx).value();
                    input["text"] = json!(text.trim());
                    input["value"] = json!(text.trim());
                }
            }
        }
        if request["action"] == "watch" {
            if self.selected.as_deref() != request["session"].as_str() || self.selected.is_none() {
                return;
            }
            if request["target"].is_object() {
                request["target"]["limits"] = json!(self.reader.limits.read(cx).value().trim());
            }
        }
        let action = request["action"].as_str().unwrap_or("");
        let method = match action {
            "change" | "watch" | "export" => "knowledge/reader/change",
            "publish" => "knowledge/reader/publish",
            _ => "knowledge/reader/get",
        };
        let project = self.active_project.clone();
        let spec = match action {
            "current" if self.kn_selected_spec.is_empty() => None,
            "history" | "excerpt" | "exportPreview" | "export" => Some(self.reader.spec.clone()),
            _ => Some(self.kn_selected_spec.clone()),
        };
        self.reader.invalidate();
        self.reader.project = project.clone();
        cx.notify();
        if project.is_empty() && self.connected {
            self.refresh_knowledge(cx);
            return;
        }
        if !self.connected {
            return;
        }
        let generation = self.reader.generation;
        let client = self.client.clone();
        let params = json!({"projectId":project,"specId":spec,"request":request});
        cx.spawn(async move |this, cx| {
            let reply = client.call(method, params).await;
            this.update(cx, |this, cx| {
                if generation != this.reader.generation
                    || this.active_project != project
                    || !this.connected
                {
                    return;
                }
                match reply {
                    Ok(v)
                        if v["projectId"] == project
                            && spec.as_ref().is_none_or(|s| v["specId"] == *s) =>
                    {
                        this.reader.spec = v["specId"].as_str().unwrap_or_default().to_owned();
                        match v["page"]["state"].as_str() {
                            Some("changed" | "watch") => {
                                this.read_page(json!({"action":"review"}), cx)
                            }
                            Some("published") => this.read_current(cx),
                            _ => this.reader.page = v["page"].clone(),
                        }
                    }
                    Ok(_) => {
                        this.reader.page =
                            json!({"error":"内核未提供匹配的知识版本，请检查内核版本"})
                    }
                    Err(e) => {
                        this.reader.page =
                            json!({"error":format!("未刷新，请检查权限和内核版本 · {e}")})
                    }
                }
                cx.notify();
            })
            .ignore_with_log("知识页已关闭，无法投递响应");
        })
        .detach();
    }
}
