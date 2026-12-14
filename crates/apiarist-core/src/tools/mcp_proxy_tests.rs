//! MCP 延迟披露代理工具的测试（B1）：夹具 + 定义契约 + 参数文案 + 分发形态。

#[cfg(test)]
mod tests {
    use super::super::mcp_proxy::{definitions, mcp_invoke, tool_search};
    use super::super::ToolEnv;
    use crate::mcp::McpRegistry;
    use crate::permission::Broker;
    use crate::state::Store;
    use serde_json::{json, Value};
    use std::path::PathBuf;
    use std::sync::Arc;
    use tokio::sync::{mpsc, watch};

    /// 代理工具测试夹具：临时目录 + 状态库 + 会话 + 无 server 的注册表。
    struct PxFixture {
        dir: PathBuf,
        store: Arc<Store>,
        broker: Arc<Broker>,
        reg: Arc<McpRegistry>,
        session_id: String,
    }

    impl Drop for PxFixture {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.dir).ok();
        }
    }

    fn fixture() -> PxFixture {
        let dir = std::env::temp_dir().join(format!("apiarist-mcp-proxy-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("临时目录应可创建");
        let store = Arc::new(Store::open(&dir.join("apiarist.db")).expect("状态库应可打开"));
        store.ensure_default_project().expect("默认项目应可初始化");
        let session = store
            .create_session("代理工具测试", None, None, None, Some("default"), "main")
            .expect("会话应可创建");
        let broker = Arc::new(Broker::with_store(store.clone()));
        let reg = Arc::new(McpRegistry::with_store(
            vec![],
            broker.clone(),
            Some(store.clone()),
        ));
        PxFixture {
            dir,
            store,
            broker,
            reg,
            session_id: session.id,
        }
    }

    impl PxFixture {
        fn env<'a>(&'a self, out_tx: &'a mpsc::Sender<String>) -> ToolEnv<'a> {
            ToolEnv {
                session_id: &self.session_id,
                working_dir: self.dir.clone(),
                sandbox: crate::tools::Sandbox {
                    workspaces_root: self.dir.join("ws"),
                    session_dirs: vec![self.dir.clone()],
                    trash_root: self.dir.join("trash"),
                },
                broker: &self.broker,
                out_tx,
                mcp: Some(self.reg.as_ref()),
                store: &self.store,
                audit_only: true,
                orch_task_id: None,
                orch_scope_id: None,
            }
        }
    }

    #[test]
    fn deferred_form_pairs_builtins_with_proxy_tools_only() {
        // B1 装配契约（与 turn.rs 的延迟分支同构）：延迟形态 = 内建全集 +
        // 代理工具，绝不含完整 MCP schema；代理工具名稳定可被分发命中。
        let mut all = crate::tools::definitions();
        all.extend(definitions());
        let names: Vec<String> = all
            .iter()
            .filter_map(|d| {
                d.pointer("/function/name")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect();
        assert!(names.contains(&"tool_search".to_string()));
        assert!(names.contains(&"mcp_invoke".to_string()));
        assert!(
            !names.iter().any(|n| n.contains("__")),
            "延迟形态不得含完整 MCP 工具：{names:?}"
        );
    }

    #[test]
    fn proxy_definitions_are_registered_with_stable_names() {
        let names: Vec<String> = definitions()
            .iter()
            .filter_map(|d| {
                d.pointer("/function/name")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect();
        assert_eq!(names, vec!["tool_search", "mcp_invoke"]);
    }

    #[test]
    fn invoke_definition_requires_tool_name_and_documents_schema_flow() {
        let defs = definitions();
        let invoke = &defs[1];
        let required = invoke
            .pointer("/function/parameters/required")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!(required.iter().any(|v| v == "tool"), "tool 必须是必填参数");
        let desc = invoke
            .pointer("/function/description")
            .and_then(Value::as_str)
            .unwrap_or("");
        assert!(desc.contains("tool_search"), "描述要引导先检索再调用");
    }

    #[tokio::test]
    async fn tool_search_on_empty_pool_reports_no_hits() {
        let fx = fixture();
        let (out_tx, _out_rx) = mpsc::channel(8);
        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        let _ = cancel_tx;
        let env = fx.env(&out_tx);
        let out = tool_search(&env, &mut cancel_rx, &json!({"query": "anything"}))
            .await
            .expect("测试内应成功");
        assert!(out.ok);
        assert!(
            out.output.contains("没有命中"),
            "空池检索要给明确文案：{}",
            out.output
        );
    }

    #[tokio::test]
    async fn invoke_without_tool_name_gets_actionable_error() {
        let fx = fixture();
        let (out_tx, _out_rx) = mpsc::channel(8);
        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        let _ = cancel_tx;
        let env = fx.env(&out_tx);
        let out = mcp_invoke(&env, &mut cancel_rx, &json!({}))
            .await
            .expect("测试内应成功");
        assert!(!out.ok);
        assert!(
            out.output.contains("tool_search"),
            "错误文案要引导下一步：{}",
            out.output
        );
    }

    #[tokio::test]
    async fn invoke_rejects_non_object_arguments() {
        let fx = fixture();
        let (out_tx, _out_rx) = mpsc::channel(8);
        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        let _ = cancel_tx;
        let env = fx.env(&out_tx);
        let out = mcp_invoke(
            &env,
            &mut cancel_rx,
            &json!({"tool": "a__b", "arguments": "x"}),
        )
        .await
        .expect("测试内应成功");
        assert!(!out.ok);
        assert!(out.output.contains("JSON 对象"));
    }

    #[tokio::test]
    async fn invoke_of_unknown_tool_reports_unknown_without_side_effects() {
        let fx = fixture();
        let (out_tx, _out_rx) = mpsc::channel(8);
        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        let _ = cancel_tx;
        let env = fx.env(&out_tx);
        // 未注册工具走 mcp_call 的 Err 分支（「未知工具」），execute 层会翻成失败结果。
        let res = mcp_invoke(&env, &mut cancel_rx, &json!({"tool": "nope__nope"})).await;
        let err = res.err().expect("未注册工具应走 Err 分支");
        assert!(
            err.to_string().contains("未知工具"),
            "未注册工具要给未知文案：{err}"
        );
    }
}
