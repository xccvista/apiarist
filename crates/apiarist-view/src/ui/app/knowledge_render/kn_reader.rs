//! 当前版、历史和预览共用相同的目录排版，保持三者操作隔离。
use crate::ui::*;
use gpui_kit::InteractiveElement;
use serde_json::{json, Value};
mod binding;
mod reshape;
mod review;
mod workflow;

impl ApiaristView {
    fn reader_button(
        &self,
        view: &Entity<ApiaristView>,
        key: &str,
        label: &str,
        request: Value,
    ) -> AnyElement {
        let generation = self.reader.generation;
        let view = view.clone();
        let id = format!("kn-reader-{key}");
        div()
            .id(id.clone())
            .debug_selector(|| id)
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(USER_BUBBLE))
            .text_color(rgb(ACCENT))
            .cursor_pointer()
            .child(label.to_owned())
            .on_click(move |_, window, cx| {
                AppContext::update_entity(cx, &view, |this, cx| {
                    if this.reader.generation != generation || !this.connected {
                        return;
                    }
                    if let Some(panel) = request["panel"].as_str() {
                        this.reader.shape = Default::default();
                        this.reader.panel = panel.into();
                        this.reader.generation += 1;
                        this.reader.picker = Value::Null;
                        cx.notify();
                    } else if let Some(action) = request["shape"].as_str() {
                        this.choose_shape(action, s(&request["node"]), cx);
                    } else if let Some(owner) = request["browse"].as_str() {
                        this.browse_source(owner, cx);
                    } else if request.get("binding").is_some() {
                        this.binding_action(&request, cx);
                    } else if request["action"] == "review" {
                        this.start_review(window, cx);
                    } else if request["action"] == "refresh" {
                        this.refresh_knowledge(cx);
                    } else if let Some(node) = request["expand"].as_str() {
                        if this.reader.expanded == node {
                            this.reader.expanded.clear();
                        } else {
                            this.reader.expanded = node.to_owned();
                        }
                        cx.notify();
                    } else {
                        this.read_page(request.clone(), cx);
                    }
                });
            })
            .into_any()
    }
}
fn line(key: &str, text: String) -> AnyElement {
    div()
        .debug_selector(|| format!("kn-reader-{key}"))
        .child(text)
        .into_any()
}
fn s(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn node_path(nodes: &serde_json::Map<String, Value>, id: &str) -> String {
    let mut path = Vec::new();
    let mut cursor = nodes.get(id);
    while let Some(n) = cursor {
        path.push(s(&n["title"]));
        if path.len() >= nodes.len() {
            break;
        }
        cursor = n["parent"].as_str().and_then(|parent| nodes.get(parent));
    }
    path.reverse();
    path.join(" › ")
}
impl ApiaristView {
    pub(super) fn render_reader(&self, view: &Entity<Self>) -> AnyElement {
        let p = &self.reader.page;
        let state = s(&p["state"]);
        let mut bar = vec![];
        let mut rows = vec![];
        if !self.connected {
            rows.push(line("offline", "连接已断开，当前知识未刷新".into()));
        } else if self.reader.project != self.active_project && p["error"].is_null() || p.is_null()
        {
            rows.push(line("loading", "正在读取当前知识…".into()));
        } else {
            let spec = self
                .kn_specs
                .iter()
                .find(|v| v["id"] == self.reader.spec)
                .and_then(|v| v["name"].as_str())
                .unwrap_or(&self.reader.spec);
            let title = match state {
                "current" => format!("当前能力 · {} · {}", spec, s(&p["stamp"]["version"])),
                "empty" => format!("{spec} · 尚未发布当前知识"),
                "reference" => format!("只读引用 · {}", self.spec_name(s(&p["owner"]))),
                "redirect" => format!("旧问题去向 · {}", self.spec_name(s(&p["owner"]))),
                "exportPreview" => format!("导出预览 · {spec}"),
                "exported" => format!("已导出 · {spec}"),
                "review" => format!("整理候选 · {spec} · 未发布"),
                "prepare" => format!("发布预览 · {} · 修订 {}", spec, p["plan"]["revision"]),
                "history" => format!("历史只读 · {}", s(&p["version"])),
                "excerpt" => format!("逐字原文 · {}", s(&p["quote"])),
                _ => p["error"].as_str().unwrap_or("当前知识不可用").to_owned(),
            };
            bar.push(line(if state.is_empty() { "error" } else { state }, title));
            bar.push(self.reader_button(
                view,
                "current-read",
                match state {
                    "current" | "empty" => "刷新",
                    "" => "重试",
                    _ => "返回当前",
                },
                if state.is_empty() {
                    json!({"action":"refresh"})
                } else {
                    json!({"action":"current"})
                },
            ));
            if matches!(
                state,
                "current" | "empty" | "prepare" | "reference" | "redirect"
            ) && !self.kn_selected_spec.is_empty()
            {
                bar.push(self.reader_button(
                    view,
                    "review-open",
                    &format!(
                        "整理 · {}",
                        self.kn_specs
                            .iter()
                            .find(|v| v["id"] == self.kn_selected_spec)
                            .and_then(|v| v["name"].as_str())
                            .unwrap_or("所选 Spec")
                    ),
                    json!({"action":"review"}),
                ));
            }
            self.workflow_bar(view, p, &mut bar);
            if let Some(id) = p["previous"].as_str() {
                bar.push(self.reader_button(
                    view,
                    "older",
                    "上一版",
                    json!({"action":"history","version":id}),
                ));
            }
            if matches!(state, "current" | "empty" | "") {
                self.binding_rows(view, &mut bar, &mut rows);
            }
            match state {
                "current" | "history" | "reference" => {
                    self.catalog_rows(view, p, &p["catalog"], &mut rows)
                }
                "prepare" => {
                    self.catalog_rows(view, p, &p["plan"]["catalog"], &mut rows);
                    rows.push(self.reader_button(
                        view,
                        "publish",
                        "确认发布此版",
                        json!({"action":"publish","plan":p["plan"],"key":p["key"]}),
                    ));
                }
                "review" if self.reader.panel.is_empty() => self.review_rows(view, p, &mut rows),
                "review" | "redirect" | "exportPreview" | "exported" => {
                    self.workflow_rows(view, p, &mut rows)
                }
                _ => {}
            }
        }
        div()
            .id(format!("kn-reader-scroll-{}", self.reader.generation))
            .debug_selector(|| "kn-reader-scroll".into())
            .overflow_y_scroll()
            .max_h(px(212.))
            .flex_shrink_0()
            .p_2()
            .text_xs()
            .text_color(rgb(TEXT))
            .bg(rgb(PANEL))
            .rounded_md()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .children(bar),
            )
            .children(rows)
            .into_any()
    }
    fn catalog_rows(
        &self,
        view: &Entity<Self>,
        p: &Value,
        catalog: &Value,
        rows: &mut Vec<AnyElement>,
    ) {
        let Some(nodes) = catalog["nodes"].as_object() else {
            return;
        };
        let history = p["state"] == "history";
        for id in nodes.keys() {
            let expanded = self.reader.expanded == *id || p["state"] == "prepare";
            let mut group = vec![self.reader_button(
                view,
                &format!("node-{id}"),
                &node_path(nodes, id),
                json!({"expand":id}),
            )];
            for (key, sentence) in catalog["sentences"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(_, v)| v["node"] == *id)
            {
                let (kind, label) = if sentence["kind"] == "Goal" {
                    ("goal", "已定目标")
                } else {
                    ("fact", "能力")
                };
                let invalid = history
                    && !p["valid"]
                        .as_array()
                        .is_some_and(|ids| ids.iter().any(|v| v == key));
                group.push(line(
                    &format!("{kind}-{key}"),
                    format!(
                        "{label} · {} · 限制 {}{}",
                        s(&sentence["text"]),
                        s(&sentence["limits"]),
                        if invalid { " · 今日已失效" } else { "" }
                    ),
                ));
                if expanded {
                    if let Some(asset) = sentence["proof"]["evidence"].as_str() {
                        group.push(line(
                            &format!("proof-{key}"),
                            format!("依据 {asset} · {}", s(&sentence["proof"]["hash"])),
                        ));
                    }
                    for o in sentence["origins"].as_array().into_iter().flatten() {
                        let row = &o["row"];
                        let label = format!(
                            "资料 {} · 快照 {} · {}+{}",
                            s(&o["reference"]),
                            s(&o["snapshot"]),
                            o["start"],
                            o["len"]
                        );
                        let tag = format!("origin-{key}-{row}");
                        let entry = if p["state"] == "current" {
                            let request = json!({"action":"excerpt","stamp":p["stamp"],"sentence":key,"row":row});
                            self.reader_button(view, &tag, &label, request)
                        } else {
                            line(&tag, label)
                        };
                        group.push(entry);
                    }
                }
            }
            if catalog["gaps"]
                .as_array()
                .is_some_and(|ids| ids.iter().any(|v| v == id))
            {
                group.push(line(&format!("gap-{id}"), "缺口 · 待验证".into()));
            }
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .py_1()
                    .children(group)
                    .into_any(),
            );
        }
    }
}
