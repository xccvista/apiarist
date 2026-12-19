//! 授权只从本次显示的版本、接收端和选中问题生成，刷新后重新选择。
use super::*;
use apiarist_core::logging::LogErr;
use std::collections::BTreeSet;

impl ApiaristView {
    pub(super) fn binding_action(&mut self, req: &Value, cx: &mut Context<Self>) {
        let Some(sid) = self.selected.clone() else {
            return;
        };
        let project = self.active_project.clone();
        if !self.connected
            || req["sid"] != sid
            || req["generation"] != self.reader.generation
            || self.reader.project != project
        {
            return;
        }
        if let Some(id) = req["toggle"].as_str() {
            let refs = &mut self.reader.binding["refs"];
            let mut selected = references(refs);
            if !selected.remove(id) {
                selected.insert(id.to_owned());
            }
            *refs = json!(selected);
            cx.notify();
            return;
        }
        let mut params = json!({"sessionId":sid,"projectId":project});
        let set = req["binding"] == "set";
        if set {
            params["baseline"] = self.reader.binding["revision"].clone();
            params["receiver"] = json!(s(&self.reader.binding["receiver"]));
            params["grant"] = req["grant"].clone();
        }
        self.reader.generation += 1;
        let generation = self.reader.generation;
        self.reader.binding = Value::Null;
        cx.notify();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let reply = async {
                if set {
                    client.call("knowledge/binding/set", params.clone()).await?;
                }
                client
                    .call(
                        "knowledge/binding/get",
                        json!({"sessionId":sid,"projectId":project}),
                    )
                    .await
            }
            .await;
            this.update(cx, |this, cx| {
                if !this.connected
                    || this.reader.generation != generation
                    || this.active_project != project
                    || this.selected.as_ref() != Some(&sid)
                {
                    return;
                }
                let mut data = match reply {
                    Ok(v) if v["revision"].is_i64() => v,
                    _ => json!({"error":true}),
                };
                data["sid"] = json!(sid);
                this.reader.binding = data;
                cx.notify();
            })
            .ignore_with_log("知识页已关闭，无法显示会话授权");
        })
        .detach();
    }
    pub(super) fn binding_rows(
        &self,
        view: &Entity<Self>,
        bar: &mut Vec<AnyElement>,
        rows: &mut Vec<AnyElement>,
    ) {
        let Some(sid) = &self.selected else { return };
        let action =
            |verb: &str| json!({"binding":verb,"sid":sid,"generation":self.reader.generation});
        bar.push(self.reader_button(view, "bind-open", "查看会话授权", action("get")));
        let b = &self.reader.binding;
        if b["sid"] != *sid {
            return;
        }
        if b["error"] == true {
            rows.push(line("bind-error", "授权状态未知，请刷新后重新查看".into()));
            return;
        }
        let p = &self.reader.page;
        let nodes = &p["catalog"]["nodes"];
        let current = &b["grant"];
        let status = if b["bound"] != true {
            "未绑定"
        } else if current.is_null()
            || current["specId"] != self.reader.spec
            || current["stamp"]["version"] != p["stamp"]["version"]
        {
            "原绑定与当前版本或接收端不符"
        } else {
            s(&nodes[s(&current["primary"])]["title"])
        };
        rows.push(line(
            "bind-status",
            format!(
                "会话 {} · 接收端 {} / {} · {}",
                s(&b["session"]),
                s(&b["endpoint"]),
                s(&b["model"]),
                status
            ),
        ));
        if b["bound"] == true {
            let mut release = action("set");
            release["grant"] = Value::Null;
            rows.push(self.reader_button(view, "bind-clear", "解除会话授权", release));
        }
        if !b["receiver"].is_string() || p["state"] != "current" {
            return;
        }
        let primary = &self.reader.expanded;
        let Some(title) = nodes[primary]["title"].as_str() else {
            rows.push(line("bind-hint", "展开一个问题作为主问题".into()));
            return;
        };
        let mut refs = references(&b["refs"]);
        refs.remove(primary);
        let mut options = vec![];
        for (id, node) in nodes
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(id, _)| *id != primary)
        {
            let mut toggle = action("toggle");
            toggle["toggle"] = json!(id);
            let mark = if refs.contains(id) {
                "取消参考"
            } else {
                "添加只读参考"
            };
            options.push(self.reader_button(
                view,
                &format!("bind-ref-{id}"),
                &format!("{mark} {}", s(&node["title"])),
                toggle,
            ));
        }
        rows.push(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(options)
                .into_any(),
        );
        let mut sentences = Vec::new();
        let mut sources = BTreeSet::new();
        for (key, item) in p["catalog"]["sentences"].as_object().into_iter().flatten() {
            if item["node"] != *primary && !refs.contains(s(&item["node"])) {
                continue;
            }
            sentences.push(key);
            if let Some(asset) = item["proof"]["evidence"].as_str() {
                sources.insert(asset);
            }
            sources.extend(
                item["origins"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|o| o["reference"].as_str()),
            );
        }
        if sentences.is_empty() {
            return;
        }
        rows.push(line("bind-scope",format!("下条消息起允许发送「{title}」和所选参考的标题、环境、目标、观察、限制与引用（{} 句，最多 8192 字节）。允许使用对应依据核验，不发送源文档。",sentences.len())));
        let mut confirm = action("set");
        confirm["grant"] = json!({"specId":self.reader.spec,"stamp":p["stamp"],"primary":primary,"references":refs,"sentences":sentences,"sources":sources,"budgetBytes":8192});
        rows.push(self.reader_button(view, "bind-confirm", "确认并替换会话授权", confirm));
    }
}
fn references(v: &Value) -> BTreeSet<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str().map(str::to_owned))
        .collect()
}
