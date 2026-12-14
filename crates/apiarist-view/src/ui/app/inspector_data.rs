//! 检查器页签的数据源：每个页签按需懒加载，避免渲染期发 RPC。
//!
//! 原型把检查器当成「可操作的会话治理面板」，五个页签各有独立数据：
//! 装配 / 资产 / 改动 / 授权 / 能力。这里只负责取数与纯投影，渲染在
//! `inspector_*_page.rs`；两者都不在 render 阶段发请求。

use serde_json::{json, Value};
use std::collections::HashSet;

use crate::ui::*;

/// 检查器页签的键（与原型 `S.inspTab` 一致）。
pub(crate) const INSPECTOR_TABS: [(&str, &str); 5] = [
    ("assembly", "装配"),
    ("assets", "资产"),
    ("changes", "改动"),
    ("grants", "授权"),
    ("caps", "能力"),
];

#[derive(Default)]
pub(crate) struct InspectorData {
    /// 已经拉过数据的页签（会话切换时清空，避免显示上一个会话的数据）。
    pub(crate) loaded: HashSet<String>,
    pub(crate) assets: Vec<Value>,
    pub(crate) grants: Vec<Value>,
    pub(crate) caps: Vec<Value>,
    pub(crate) mcp: Vec<Value>,
}

impl ApiaristView {
    /// 强制重取（写操作后调用；`loaded` 会阻止普通激活重复发请求）。
    pub(crate) fn reload_inspector_tab(&mut self, tab: &str, cx: &mut Context<Self>) {
        self.inspector.loaded.remove(tab);
        self.load_inspector_tab(tab, cx);
    }

    /// 页签激活时取数；已加载过则直接返回。
    pub(crate) fn load_inspector_tab(&mut self, tab: &str, cx: &mut Context<Self>) {
        if !self.inspector.loaded.insert(tab.to_string()) {
            return;
        }
        match tab {
            "assets" => self.load_inspector_assets(cx),
            "grants" => self.load_inspector_grants(cx),
            "caps" => self.load_inspector_caps(cx),
            "changes" => self.refresh_changes(cx),
            _ => {}
        }
    }

    fn load_inspector_assets(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let session = self.selected.clone().unwrap_or_default();
        cx.spawn(async move |this, cx| {
            let mut params = json!({});
            if !session.is_empty() {
                params["sessionId"] = json!(session);
            }
            let r = client.call("asset/list", params).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.inspector.assets = v["assets"].as_array().cloned().unwrap_or_default();
                    }
                    Err(e) => this.status = format!("加载会话资产失败：{e}"),
                }
                cx.notify();
            })
            // 头部「临时资产」pill 直接数这份数据，取回来必须重绘，否则 pill 恒显 0。
            .ok();
        })
        .detach();
    }

    fn load_inspector_grants(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let session = self.selected.clone().unwrap_or_default();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("permission/list", json!({ "sessionId": session }))
                .await;
            this.update(cx, |this, _cx| match r {
                Ok(v) => {
                    this.inspector.grants = v["grants"].as_array().cloned().unwrap_or_default();
                }
                Err(e) => this.status = format!("加载授权记忆失败：{e}"),
            })
            .ok();
        })
        .detach();
    }

    fn load_inspector_caps(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let caps = client.call("capability/list", json!({})).await;
            let mcp = client.call("_apiarist/mcp/list", json!({})).await;
            this.update(cx, |this, cx| {
                match caps {
                    Ok(v) => {
                        this.inspector.caps =
                            v["capabilities"].as_array().cloned().unwrap_or_default();
                    }
                    Err(e) => this.status = format!("加载能力清单失败：{e}"),
                }
                match mcp {
                    Ok(v) => {
                        this.inspector.mcp = v["servers"].as_array().cloned().unwrap_or_default();
                    }
                    Err(e) => this.status = format!("加载 MCP 清单失败：{e}"),
                }
                // 底栏「工具」pill 直接数这份 MCP 清单，取回来必须重绘，否则 pill 恒显「未接入」。
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// 资产按状态分组：原型分成果（artifact）与临时（scratch）两栏。
pub(crate) fn split_assets(assets: &[Value]) -> (Vec<Value>, Vec<Value>) {
    let artifacts = assets
        .iter()
        .filter(|a| a.get("state").and_then(|s| s.as_str()) == Some("artifact"))
        .cloned()
        .collect();
    let scratch = assets
        .iter()
        .filter(|a| a.get("state").and_then(|s| s.as_str()) == Some("scratch"))
        .cloned()
        .collect();
    (artifacts, scratch)
}

/// 能力挂载数 = 已启用插件 + 已启用 Skill + 绑定 Spec + MCP 授权工具。
pub(crate) fn cap_mount_count(caps: &[Value], spec_bound: bool, mcp: &[Value]) -> usize {
    let enabled = caps
        .iter()
        .filter(|c| c.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false))
        .count();
    let granted = mcp
        .iter()
        .flat_map(|s| {
            s.get("tools")
                .and_then(|t| t.as_array())
                .into_iter()
                .flatten()
        })
        .filter(|t| t.get("granted").and_then(|v| v.as_bool()).unwrap_or(false))
        .count();
    enabled + granted + usize::from(spec_bound)
}

/// 授权记录的展示名：不同作用域内核字段名不同，统一投影成一行。
pub(crate) fn grant_label(g: &Value) -> String {
    let kind = g.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    let key = g
        .get("key")
        .or_else(|| g.get("path"))
        .or_else(|| g.get("scope"))
        .or_else(|| g.get("tool"))
        .and_then(|v| v.as_str())
        .unwrap_or("—");
    match kind {
        "path" => format!("目录 · {key}"),
        "mcp" => {
            let server = g.get("server").and_then(|v| v.as_str()).unwrap_or("");
            if server.is_empty() {
                format!("MCP · {key}")
            } else {
                format!("MCP · {server}__{key}")
            }
        }
        "command" | "exec" => format!("命令 · {key}"),
        "" => key.to_string(),
        other => format!("{other} · {key}"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{cap_mount_count, grant_label, split_assets};

    #[test]
    fn assets_split_by_state() {
        let assets = vec![
            json!({"id": "a", "state": "artifact"}),
            json!({"id": "s", "state": "scratch"}),
            json!({"id": "x", "state": "archived"}),
        ];
        let (arts, scratch) = split_assets(&assets);
        assert_eq!(arts.len(), 1);
        assert_eq!(arts[0]["id"], "a");
        assert_eq!(scratch.len(), 1);
        assert_eq!(scratch[0]["id"], "s");
    }

    #[test]
    fn cap_count_only_enabled_and_granted() {
        let caps = vec![
            json!({"enabled": true}),
            json!({"enabled": false}),
            json!({}),
        ];
        let mcp = vec![json!({"tools": [{"granted": true}, {"granted": false}]})];
        assert_eq!(cap_mount_count(&caps, true, &mcp), 3);
        assert_eq!(cap_mount_count(&caps, false, &[]), 1);
    }

    #[test]
    fn grant_label_falls_back_across_fields() {
        assert_eq!(
            grant_label(&json!({"kind": "path", "key": "/tmp"})),
            "目录 · /tmp"
        );
        assert_eq!(
            grant_label(&json!({"kind": "mcp", "tool": "read"})),
            "MCP · read"
        );
        assert_eq!(grant_label(&json!({"path": "cmd"})), "cmd");
    }
}
