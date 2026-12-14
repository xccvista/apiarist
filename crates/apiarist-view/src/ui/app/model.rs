//! 动作方法：model（第 1/1 片）。

use serde_json::json;

use crate::ui::*;
use crate::*;

impl ApiaristView {
    /// 拉取模型端点清单（底部配置栏数据源），并设当前默认端点/模型。
    pub(crate) fn refresh_endpoints(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call("_apiarist/model/list", json!({})).await;
            this.update(cx, |this, _cx| {
                if let Ok(v) = r {
                    this.endpoints = parse_endpoints(&v);
                    this.model_endpoints = v
                        .get("endpoints")
                        .and_then(|e| e.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if this.current_endpoint.is_empty() {
                        if let Some(ep) = this
                            .endpoints
                            .iter()
                            .find(|e| e.is_default)
                            .or_else(|| this.endpoints.first())
                        {
                            this.current_endpoint = ep.id.clone();
                            if this.current_model.is_empty() {
                                // 清单为空（端点不可达/尚未拉取）时回退到 "default"，
                                // 与内核 pick_model_cached 一致：只要存在默认端点就不算
                                // 「未配置」，具体模型由服务端裁决。
                                this.current_model = ep
                                    .models
                                    .first()
                                    .cloned()
                                    .unwrap_or_else(|| "default".to_string());
                            }
                        }
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// 模型页：拉取端点清单（复用底部配置栏的数据源）。
    pub(crate) fn refresh_models(&mut self, cx: &mut Context<Self>) {
        self.refresh_endpoints(cx);
    }

    /// 当前使用的端点 id：优先底栏当前端点，其次默认端点。
    pub(crate) fn active_endpoint_id(&self) -> Option<&str> {
        if !self.current_endpoint.is_empty() {
            return Some(self.current_endpoint.as_str());
        }
        self.endpoints
            .iter()
            .find(|e| e.is_default)
            .or_else(|| self.endpoints.first())
            .map(|e| e.id.as_str())
    }

    /// 当前端点是否在线：None = 尚未探活 / 没有端点。
    pub(crate) fn current_endpoint_online(&self) -> Option<bool> {
        let id = self.active_endpoint_id()?;
        self.model_checks.get(id).and_then(|s| s.online)
    }

    /// 模型页：探活单个端点。
    pub(crate) fn check_endpoint(&mut self, endpoint_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            this.update(cx, |this, cx| {
                this.model_checks
                    .entry(endpoint_id.clone())
                    .or_default()
                    .checking = true;
                cx.notify();
            })
            .ok();
            let r = client
                .call(
                    "_apiarist/model/check",
                    json!({ "endpointId": endpoint_id }),
                )
                .await;
            this.update(cx, |this, cx| {
                let st = this.model_checks.entry(endpoint_id.clone()).or_default();
                st.checking = false;
                match r {
                    Ok(v) => {
                        st.online = v
                            .get("online")
                            .and_then(|x| x.as_bool())
                            .or_else(|| v.get("reachable").and_then(|x| x.as_bool()));
                        st.latency_ms = v
                            .get("latencyMs")
                            .or_else(|| v.get("latency_ms"))
                            .or_else(|| v.get("latency"))
                            .and_then(|x| x.as_i64());
                    }
                    Err(_) => {
                        st.online = Some(false);
                        st.latency_ms = None;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 命令面板「检查全部模型」：切到模型页，再对**每个**端点各发一次探活。
    ///
    /// 复用单端点探活的 `check_endpoint`（`_apiarist/model/check`），不新增 RPC 方法名。
    pub(crate) fn check_all_models(&mut self, cx: &mut Context<Self>) {
        self.set_view(crate::shell::View::Models, cx);
        let ids: Vec<String> = self.endpoints.iter().map(|e| e.id.clone()).collect();
        if ids.is_empty() {
            self.status = "还没有配置模型端点，先在「模型」页添加后再检查".into();
            cx.notify();
            return;
        }
        self.status = format!("已对 {} 个端点发起探活", ids.len());
        for id in ids {
            self.check_endpoint(id, cx);
        }
        cx.notify();
    }

    // -- 行业页（需求 §8：基座契约 / 行业包 / 项目实例 / 需求链路） ----------

    /// 沙箱预检：sandbox/status（FR-IND-28 要求试跑前先确认环境可用）。
    pub(crate) fn check_sandbox(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call("sandbox/status", json!({})).await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    let active = v["active"].as_bool().unwrap_or(false);
                    this.status = if active {
                        "沙箱已启用".to_string()
                    } else {
                        format!("沙箱未启用：{}", v["note"].as_str().unwrap_or(""))
                    };
                    this.sandbox_status = Some(v);
                    cx.notify();
                }
                Err(e) => {
                    this.status = format!("沙箱预检失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 拉取当前端点的工具调用契约档位与**实际生效**的思考强度。
    ///
    /// 档位可能改写用户的原始选择（如把「默认」注入为 low、把非法取值归一化），
    /// 界面必须显示实际生效值，否则就是在骗用户。
    pub(crate) fn refresh_profile(&mut self, session_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("session/profile", json!({ "sessionId": session_id }))
                .await;
            this.update(cx, |this, cx| {
                if let Ok(v) = r {
                    if let Some(p) = v.get("profile").and_then(|x| x.as_str()) {
                        this.profile_label = p.to_string();
                    }
                    this.effort_effective = v
                        .get("effortEffective")
                        .and_then(|x| x.as_str())
                        .map(String::from);
                    this.max_tokens = v
                        .get("maxTokens")
                        .and_then(|x| x.as_u64())
                        .or_else(|| v.get("max_tokens").and_then(|x| x.as_u64()));
                    if let Some(am) = v.get("authMode").and_then(|x| x.as_str()) {
                        this.auth_mode = am.to_string();
                    }
                    if let Some(note) = v.get("note").and_then(|x| x.as_str()) {
                        if !note.is_empty() {
                            this.status = note.to_string();
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
