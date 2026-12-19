use super::*;
use gpui_kit::InteractiveElement;

impl ApiaristView {
    pub(super) fn source_button(
        &self,
        view: &Entity<Self>,
        key: String,
        label: &str,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let id = format!("source-{key}");
        let view = view.clone();
        let project = self.active_project.clone();
        let ticket = self.intake.read;
        div()
            .id(id.clone())
            .debug_selector(|| id)
            .px_2()
            .py_1()
            .rounded_md()
            .text_xs()
            .bg(rgb(USER_BUBBLE))
            .text_color(rgb(ACCENT))
            .cursor_pointer()
            .child(label.to_owned())
            .on_click(move |_, window, cx| {
                AppContext::update_entity(cx, &view, |this, cx| {
                    if this.connected
                        && !this.intake.writing
                        && this.active_project == project
                        && this.intake.read == ticket
                    {
                        action(this, window, cx);
                        cx.notify();
                    }
                });
            })
            .into_any()
    }
    fn source_decision(
        &self,
        view: &Entity<Self>,
        row: &Value,
        key: &str,
        label: &str,
        action: Value,
    ) -> AnyElement {
        let req = json!({"id":row["id"],"revision":row["revision"],"action":action});
        self.source_button(
            view,
            format!("{key}-{}", row["id"].as_str().unwrap_or_default()),
            label,
            move |this, _, cx| {
                this.write_source("chain/source/decide", req.clone(), cx);
            },
        )
    }
    pub(in crate::ui::app) fn source_list(&self, view: &Entity<Self>) -> AnyElement {
        let mut list = div()
            .flex()
            .flex_col()
            .gap_2()
            .text_sm()
            .text_color(rgb(TEXT))
            .child("需求来源 · 关联只生成待核对提议");
        if !self.connected || self.intake.writing {
            return list.into_any();
        }
        list = list.child(self.source_button(
            view,
            "refresh".into(),
            "刷新来源与目标",
            |this, _, cx| this.refresh_knowledge(cx),
        ));
        let Some(rows) = self
            .intake
            .rows
            .as_ref()
            .filter(|_| self.intake.project == self.active_project)
        else {
            return list.child("暂无可核验列表").into_any();
        };
        if rows.is_empty() {
            return list.child("可在会话中手动标记用户原话").into_any();
        }
        for row in rows {
            let (Some(id), Some(quote)) = (row["id"].as_str(), row["quote"].as_str()) else {
                continue;
            };
            let (state, key, label) = match row["state"].as_str() {
                Some("pending") => ("待确认", "ignore", "忽略"),
                Some("ignored") => ("已忽略", "restore", "恢复"),
                Some("proposed") => ("已提议 · 待核对", "remove", "移除提议"),
                Some("stale") => ("目标已失效", "remove", "移除提议"),
                _ => continue,
            };
            let mut card = div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .bg(rgb(PANEL))
                .rounded_md()
                .child(format!(
                    "{state} · 消息 {} · 字节 {}–{}",
                    row["messageId"], row["start"], row["end"]
                ))
                .child(div().whitespace_normal().child(quote.to_owned()))
                .child(self.source_decision(view, row, key, label, json!(key)));
            if row["state"] == "proposed" {
                let title = self
                    .ind_chain
                    .as_ref()
                    .filter(|p| {
                        p["revision"]["id"] == row["specRevisionId"]
                            && p["spec"]["project_id"] == self.active_project
                    })
                    .and_then(|p| p["requirements"].as_array())
                    .and_then(|rs| rs.iter().find(|r| r["id"] == row["requirementId"]))
                    .and_then(|r| r["title"].as_str())
                    .or_else(|| row["requirementId"].as_str());
                if let Some(title) = title {
                    card = card.child(format!("提议目标 · {title}"));
                }
            }
            if key == "ignore" {
                let source = id.to_owned();
                let open = self.intake.choosing == id;
                card = card.child(self.source_button(
                    view,
                    format!("choose-{id}"),
                    if open {
                        "收起目标"
                    } else {
                        "关联已有需求"
                    },
                    move |this, _, _| {
                        this.intake.choosing = if open { String::new() } else { source.clone() };
                    },
                ));
                if open {
                    let targets = self.source_targets(view, row);
                    if targets.is_empty() {
                        card = card.child("请先选择有需求条目的当前 Spec");
                    }
                    card = card.children(targets);
                }
            }
            list = list.child(card);
        }
        list.into_any()
    }
    fn source_targets(&self, view: &Entity<Self>, row: &Value) -> Vec<AnyElement> {
        let mut targets = Vec::new();
        let Some(p) = self.ind_chain.as_ref().filter(|p| {
            p["spec"]["id"] == self.kn_selected_spec
                && p["spec"]["project_id"] == self.active_project
        }) else {
            return targets;
        };
        let Some(rev) = p["revision"]["id"].as_str() else {
            return targets;
        };
        for r in p["requirements"].as_array().into_iter().flatten() {
            if r["spec_rev_id"] != rev {
                continue;
            }
            if let (Some(id), Some(title)) = (r["id"].as_str(), r["title"].as_str()) {
                let label = format!(
                    "提议关联 · {} · {title}",
                    r["key"].as_str().unwrap_or_default()
                );
                targets.push(self.source_decision(
                    view,
                    row,
                    &format!("target-{id}"),
                    &label,
                    json!({"associate":{"requirementId":id,"specRevisionId":rev}}),
                ));
            }
        }
        targets
    }
}
