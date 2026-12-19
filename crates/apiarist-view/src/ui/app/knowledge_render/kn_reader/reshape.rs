//! 在一次整理页修订内选择既有节点。最终资格与基线由内核事务复核。
use super::*;
use std::collections::BTreeSet;

impl ApiaristView {
    pub(super) fn choose_shape(&mut self, action: &str, node: &str, cx: &mut Context<Self>) {
        let choice = &mut self.reader.shape;
        match action {
            "preview" => choice.preview = true,
            "edit" => choice.preview = false,
            "from" | "to" => {
                let ids = if action == "from" {
                    &mut choice.from
                } else {
                    &mut choice.to
                };
                if !ids.remove(node) {
                    ids.insert(node.to_owned());
                }
            }
            _ => return,
        }
        self.reader.generation += 1;
        cx.notify();
    }

    pub(super) fn shape_rows(&self, view: &Entity<Self>, p: &Value, rows: &mut Vec<AnyElement>) {
        let Some(nodes) = p["nodes"].as_object() else {
            return;
        };
        let choice = &self.reader.shape;
        let parents: BTreeSet<_> = nodes
            .values()
            .filter_map(|n| n["parent"].as_str())
            .collect();
        let leaves: Vec<_> = nodes
            .keys()
            .filter(|id| {
                !parents.contains(id.as_str())
                    && nodes[*id]["parent"]
                        .as_str()
                        .is_some_and(|parent| nodes.contains_key(parent))
            })
            .collect();
        let operation = match (choice.from.len(), choice.to.len()) {
            (1, 2..) => Some("拆分"),
            (2.., 1) => Some("合并"),
            _ => None,
        };
        let path = |id: &str| {
            format!(
                "{} · {} · {id}",
                node_path(nodes, id),
                s(&nodes[id]["environment"])
            )
        };
        if let Some(op) = operation.filter(|_| choice.preview) {
            rows.push(line("shape-impact",format!("{op} · 修订 {}。确认后旧问题立即退出当前树，保留历史和去向。目标不继承旧裁决，仍需另行发布。", p["revision"])));
            for (side, label, ids) in [("from", "来源", &choice.from), ("to", "目标", &choice.to)]
            {
                for id in ids {
                    rows.push(line(
                        &format!("shape-{side}-summary-{id}"),
                        format!("{label} · {}", path(id)),
                    ));
                }
            }
            let req = review::change(p, json!({"Reshape":{"from":choice.from,"to":choice.to}}));
            rows.push(
                div()
                    .flex()
                    .gap_2()
                    .child(self.reader_button(
                        view,
                        "shape-edit",
                        "修改选择",
                        json!({"shape":"edit"}),
                    ))
                    .child(self.reader_button(view, "shape-confirm", &format!("确认{op}"), req))
                    .into_any(),
            );
            return;
        }
        rows.push(line(
            "shape-hint",
            if leaves.len() < 3 {
                "至少需要三个非根叶节点。请先返回候选，在父问题下添加子问题。".into()
            } else {
                format!(
                    "仅支持一拆多或多合一。来源 {} 项，目标 {} 项。再次点击取消选择。",
                    choice.from.len(),
                    choice.to.len()
                )
            },
        ));
        if let Some(op) = operation {
            rows.push(self.reader_button(
                view,
                "shape-preview",
                &format!("预览{op}"),
                json!({"shape":"preview"}),
            ));
        }
        for id in leaves {
            let mut row = div().flex().gap_2().items_center();
            for (side, label, ids, other) in [
                ("from", "来源", &choice.from, &choice.to),
                ("to", "目标", &choice.to, &choice.from),
            ] {
                if !other.contains(id) {
                    let text = if ids.contains(id) {
                        format!("取消{label}")
                    } else {
                        format!("选为{label}")
                    };
                    row = row.child(self.reader_button(
                        view,
                        &format!("shape-{side}-{id}"),
                        &text,
                        json!({"shape":side,"node":id}),
                    ));
                }
            }
            rows.push(
                row.child(line(&format!("shape-name-{id}"), path(id)))
                    .into_any(),
            );
        }
    }
}
