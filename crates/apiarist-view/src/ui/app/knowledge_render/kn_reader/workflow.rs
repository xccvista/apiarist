//! 原生知识整理的附属操作。计划与授权均从当前页重新取得。
use super::*;
use apiarist_core::logging::LogErr;
use gpui_kit::component::input::Input;
use review::change;

impl ApiaristView {
    pub(super) fn spec_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.kn_specs
            .iter()
            .find(|v| v["id"] == id)
            .and_then(|v| v["name"].as_str())
            .unwrap_or(id)
    }
    pub(super) fn workflow_bar(&self, view: &Entity<Self>, p: &Value, bar: &mut Vec<AnyElement>) {
        if p["state"] == "current" && !self.reader.spec.is_empty() {
            bar.push(self.reader_button(
                view,
                "export-open",
                "预览导出",
                json!({"action":"exportPreview"}),
            ));
        }
        if p["state"] == "review" {
            if !self.reader.panel.is_empty() {
                bar.push(self.reader_button(view, "review-back", "返回候选", json!({"panel":""})));
            }
            bar.push(self.reader_button(
                view,
                "shape-open",
                "拆分与合并",
                json!({"panel":"shape"}),
            ));
            bar.push(self.reader_button(view, "watch-open", "会话提案", json!({"panel":"watch"})));
            bar.push(self.reader_button(
                view,
                "links-open",
                "只读引用与去向",
                json!({"panel":"links"}),
            ));
        }
    }
    pub(super) fn workflow_rows(&self, view: &Entity<Self>, p: &Value, rows: &mut Vec<AnyElement>) {
        match s(&p["state"]) {
            "review" if self.reader.panel == "watch" => self.watch_rows(view, p, rows),
            "review" if self.reader.panel == "shape" => self.shape_rows(view, p, rows),
            "review" => self.link_rows(view, p, rows),
            "redirect" => routes(&p["routes"], rows),
            "exported" => rows.push(line(
                "export-result",
                format!(
                    "文件 {} · 恢复副本 {}",
                    s(&p["destination"]),
                    s(&p["recovery"])
                ),
            )),
            "exportPreview" => {
                let plan = &p["plan"];
                rows.push(line(
                    "export-path",
                    format!("目标 {}", s(&plan["destination"])),
                ));
                rows.push(line(
                    "export-copy",
                    format!("恢复副本 {}", s(&plan["recovery"])),
                ));
                let label = match s(&plan["state"]) {
                    "create" => "确认新建快照",
                    "same" => "内容相同，核对副本",
                    _ => "",
                };
                if !label.is_empty()
                    && ["content", "digest", "destination", "recovery"]
                        .iter()
                        .all(|field| plan[*field].as_str().is_some_and(|s| !s.is_empty()))
                {
                    rows.push(self.reader_button(
                        view,
                        "export-confirm",
                        label,
                        json!({"action":"export","plan":plan}),
                    ));
                } else {
                    rows.push(line(
                        "export-conflict",
                        "目标冲突或预览不完整，已停止导出。请先另存手改内容。".into(),
                    ));
                }
                rows.push(line(
                    "export-body",
                    format!("离线快照，后续撤权不会删除文件。\n{}", s(&plan["content"])),
                ));
            }
            _ => {}
        }
    }
    fn watch_rows(&self, view: &Entity<Self>, p: &Value, rows: &mut Vec<AnyElement>) {
        let Some(sid) = &self.selected else {
            rows.push(line("watch-missing", "请先选择主会话".into()));
            return;
        };
        let Some(watches) = p["watches"].as_object() else {
            rows.push(line(
                "watch-unknown",
                "无法核对授权，请刷新或更新内核".into(),
            ));
            return;
        };
        let id = watches.get(sid).and_then(|w| w["node"].as_str());
        let status = id
            .map(|n| s(&p["nodes"][n]["title"]))
            .filter(|v| !v.is_empty())
            .unwrap_or(if id.is_some() {
                "原问题已拆并，请重新授权"
            } else {
                "本需求未开启"
            });
        rows.push(line(
            "watch-scope",
            format!(
                "会话 {sid} · {status}。仅整理授权后的新用户消息，保留原文，关闭后保留已有候选。"
            ),
        ));
        if let Some(watch) = watches.get(sid) {
            rows.push(line(
                "watch-limits",
                format!(
                    "已授权范围 {} · 限制 {}",
                    s(&watch["aspect"]),
                    s(&watch["limits"])
                ),
            ));
            rows.push(self.reader_button(
                view,
                "watch-off",
                "停止自动提案",
                json!({"action":"watch","session":sid,"baseline":p["revision"],"target":null}),
            ));
        }
        rows.push(div().child(Input::new(&self.reader.limits)).into_any());
        let Some(nodes) = p["nodes"].as_object() else {
            return;
        };
        for (node, n) in nodes {
            let label = if id.is_some() {
                "重新授权"
            } else {
                "允许提案"
            };
            let request = json!({"action":"watch","session":sid,"baseline":p["revision"],"target":{"node":node,"aspect":n["title"]}});
            rows.push(self.reader_button(
                view,
                &format!("watch-{node}"),
                &format!("{label} · {}", node_path(nodes, node)),
                request,
            ));
        }
    }
    fn link_rows(&self, view: &Entity<Self>, p: &Value, rows: &mut Vec<AnyElement>) {
        for (node, owner) in p["references"].as_object().into_iter().flatten() {
            let open = self.reader_button(
                view,
                &format!("follow-{node}"),
                &format!("查看引用 · {} · {node}", self.spec_name(s(owner))),
                json!({"action":"follow","node":node}),
            );
            let remove = self.reader_button(
                view,
                &format!("unlink-{node}"),
                "撤销引用",
                change(
                    p,
                    json!({"Reference":{"node":node,"owner":owner,"enabled":false}}),
                ),
            );
            rows.push(
                div()
                    .flex()
                    .gap_2()
                    .flex_wrap()
                    .child(open)
                    .child(remove)
                    .into_any(),
            );
        }
        routes(&p["redirects"], rows);
        rows.push(line(
            "links-hint",
            "选择同项目的来源需求，再选择已发布问题。引用不会复制事实或授予写权。".into(),
        ));
        for sp in self
            .kn_specs
            .iter()
            .filter(|sp| sp["id"] != self.kn_selected_spec)
        {
            let id = s(&sp["id"]);
            rows.push(self.reader_button(
                view,
                &format!("browse-{id}"),
                &format!("{} · {id}", self.spec_name(id)),
                json!({"browse":id}),
            ));
        }
        let picker = &self.reader.picker;
        if let Some(info) = picker["info"].as_str() {
            rows.push(line("links-info", info.into()));
        }
        if let Some(nodes) = picker["nodes"].as_object() {
            for node in nodes.keys().filter(|id| p["references"][*id].is_null()) {
                let req = change(
                    p,
                    json!({"Reference":{"node":node,"owner":picker["owner"],"enabled":true}}),
                );
                rows.push(self.reader_button(
                    view,
                    &format!("link-{node}"),
                    &format!(
                        "建立只读引用 · {} · {}",
                        self.spec_name(s(&picker["owner"])),
                        node_path(nodes, node)
                    ),
                    req,
                ));
            }
        }
    }
    pub(super) fn browse_source(&mut self, owner: &str, cx: &mut Context<Self>) {
        let owner = owner.to_owned();
        let project = self.active_project.clone();
        self.reader.generation += 1;
        let ticket = self.reader.generation;
        self.reader.picker = json!({"info":"读取来源中…"});
        cx.notify();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .call(
                    "knowledge/reader/get",
                    json!({"projectId":project,"specId":owner,"request":{"action":"current"}}),
                )
                .await;
            this.update(cx, |this, cx| {
                if !this.connected
                    || this.active_project != project
                    || this.reader.generation != ticket
                {
                    return;
                }
                this.reader.picker = match result {
                    Ok(v)
                        if v["projectId"] == project
                            && v["specId"] == owner
                            && v["page"]["state"] == "current" =>
                    {
                        json!({"owner":owner,"nodes":v["page"]["catalog"]["nodes"]})
                    }
                    _ => json!({"info":"来源未发布或不可用"}),
                };
                cx.notify();
            })
            .ignore_with_log("来源选择页已关闭");
        })
        .detach();
    }
}
fn routes(map: &Value, rows: &mut Vec<AnyElement>) {
    for (old, targets) in map.as_object().into_iter().flatten() {
        let choices = targets
            .as_array()
            .into_iter()
            .flatten()
            .map(s)
            .collect::<Vec<_>>()
            .join("、");
        rows.push(line(
            &format!("route-{old}"),
            format!("旧问题 {old} → {choices}"),
        ));
    }
}
