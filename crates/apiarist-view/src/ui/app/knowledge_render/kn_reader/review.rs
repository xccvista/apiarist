use super::*;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder;
pub(super) fn change(p: &Value, value: Value) -> Value {
    json!({"action":"change","change":value,"baseline":p["revision"],"key":p["key"]})
}
impl ApiaristView {
    pub(super) fn review_rows(&self, view: &Entity<Self>, p: &Value, rows: &mut Vec<AnyElement>) {
        rows.push(
            div()
                .flex()
                .gap_2()
                .child(div().flex_1().child(Input::new(&self.reader.topic)))
                .child(div().flex_1().child(Input::new(&self.reader.env)))
                .when(p["nodes"].as_object().is_none_or(|n| n.is_empty()), |row| {
                    row.child(self.reader_button(
                        view,
                        "create",
                        "新增问题",
                        change(p, json!({"Create":{"parent":null}})),
                    ))
                })
                .into_any(),
        );
        for item in p["items"].as_array().into_iter().flatten() {
            let id = s(&item["id"]);
            let input = &item["input"];
            let node = &p["nodes"][s(&input["node"])];
            let mut items = vec![line(
                &format!("candidate-{id}"),
                format!(
                    "{} · {} · {} · 限制 {} · {}",
                    node["title"].as_str().unwrap_or("原问题已拆并"),
                    s(&input["aspect"]),
                    s(&input["text"]),
                    s(&input["limits"]),
                    if input["kind"] == "Goal" {
                        "目标".to_owned()
                    } else if let Some(o) = input["kind"].get("Observation") {
                        format!("观察 · {} · 卡 {}", s(&o["environment"]), s(&o["card"]))
                    } else {
                        "待验证问题".to_owned()
                    }
                ),
            )];
            if let Some(quote) = item["origin"]["quote"].as_str() {
                items.push(line(
                    &format!("quote-{id}"),
                    format!(
                        "原文「{quote}」 · {} · 基线 {}",
                        s(&item["origin"]["reason"]),
                        item["baseline"]
                    ),
                ));
            }
            if input["draft"] == true {
                items.push(line(&format!("draft-{id}"), "草稿 · 待核对".into()));
            }
            if item["action"] == "Withdraw" {
                items.push(self.reader_button(
                    view,
                    &format!("withdraw-{id}"),
                    "撤回",
                    change(p, json!({"Withdraw":id})),
                ));
            } else if item["action"] == "Adopt" {
                if node.is_object()
                    && input["draft"] == false
                    && (input["kind"] == "Goal" || input["kind"]["Observation"]["card"].is_string())
                {
                    items.push(self.reader_button(
                        view,
                        &format!("adopt-{id}"),
                        "采纳此项",
                        change(p, json!({"Adopt":id})),
                    ));
                }
                items.push(self.reader_button(
                    view,
                    &format!("ignore-{id}"),
                    "忽略",
                    change(p, json!({"Ignore":id})),
                ));
                items.push(self.reader_button(
                    view,
                    &format!("reject-{id}"),
                    "拒绝",
                    change(p, json!({"Reject":id})),
                ));
            }
            rows.push(div().flex().gap_2().flex_wrap().children(items).into_any());
        }
        for item in p["ignored"].as_array().into_iter().flatten() {
            let id = s(&item["id"]);
            rows.push(self.reader_button(
                view,
                &format!("restore-{id}"),
                &format!("恢复已忽略项 · {}", s(&item["input"]["text"])),
                change(p, json!({"Restore":id})),
            ));
        }
        if let Some(nodes) = p["nodes"].as_object().filter(|m| !m.is_empty()) {
            rows.push(self.reader_button(
                view,
                "prepare-open",
                "预览待发布内容",
                json!({"action":"prepare"}),
            ));
            rows.push(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.reader.goal)))
                    .child(div().flex_1().child(Input::new(&self.reader.limits)))
                    .into_any(),
            );
            for (id, n) in nodes {
                let propose = |kind: Value, text: &str| {
                    change(
                        p,
                        json!({"Propose":{"node":id,"aspect":n["title"],"kind":kind,"text":text,"value":text,"draft":false,"replaces":null,"required":[],"alternatives":[],"trace":[]}}),
                    )
                };
                let mut items = vec![
                    line(
                        &format!("topic-{id}"),
                        format!("{} · {}", s(&n["title"]), s(&n["environment"])),
                    ),
                    self.reader_button(
                        view,
                        &format!("child-{id}"),
                        "添加子问题",
                        change(p, json!({"Create":{"parent":id}})),
                    ),
                    self.reader_button(
                        view,
                        &format!("goal-add-{id}"),
                        "提出目标",
                        propose(json!("Goal"), ""),
                    ),
                ];
                for card in self
                    .kn_detail
                    .as_ref()
                    .and_then(|d| d["cards"].as_array())
                    .into_iter()
                    .flatten()
                    .filter(|c| c["status"] == "finalized")
                {
                    let key = format!("card-{id}-{}", s(&card["id"]));
                    let body = s(&card["body"]);
                    let kind =
                        json!({"Observation":{"card":card["id"],"environment":n["environment"]}});
                    items.push(self.reader_button(
                        view,
                        &key,
                        &format!("提议观察 · {body}"),
                        propose(kind, body),
                    ));
                }
                rows.push(div().flex().gap_2().flex_wrap().children(items).into_any());
            }
        }
    }
}
