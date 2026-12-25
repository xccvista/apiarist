//! worker 工具循环验收（D2，决策 1/2）：假 SSE 服务端注入 tool_calls，
//! 验证「工具被执行 → 结果回填下一轮 → orch.worker.tool 审计落库 →
//! orch_create 被中文拒绝」的端到端语义。走 `LlmWorker::execute` 公开路径，
//! 不起 App、不连真实模型。假服务端见 [`fakes`]，夹具见 [`harness`]，
//! 活性判定（循环输出）见 [`looping`]，轮次预算自适应见 [`rounds`]。

mod continue_turn;
mod fakes;
mod fixtures;
mod harness;
mod looping;
mod partial_delivery;
mod rounds;
mod summary_turn;

use crate::fakes::{text_round, tool_round};
use crate::fixtures::{scope_row, task_row};
use crate::harness::{audits, run_worker, setup};
use apiarist_core::worker::{ExecCtx, WorkerBackend};
use serde_json::json;

/// 卡验收 ①②：注入 tool_calls → read_file 被执行、结果回填下一轮、
/// 终帧产 TaskResult；audit 表逐调用有 orch.worker.tool 行；工具面排除 orch_create。
#[tokio::test]
async fn tool_loop_executes_read_file_and_records_audit() {
    let (store, provider, dir) = setup(vec![
        tool_round("call_1", "read_file", json!({ "path": "hello.txt" })),
        text_round("交付完成。\nCLAIM: 已读取目标文件并核对内容"),
    ])
    .await;
    std::fs::write(dir.join("hello.txt"), "hello-from-fake-fs").unwrap();
    let (worker, session) = run_worker(&store, &provider, &dir).await;
    let task = task_row();
    let scope = scope_row();

    let out = worker
        .execute(
            &task,
            &scope,
            ExecCtx {
                worker_session: Some(&session),
                upstream: "",
                work_dir: None,
            },
        )
        .await
        .expect("工具循环应正常收尾");
    assert_eq!(out.result.kind, "model");
    assert_eq!(out.result.status, "succeeded");
    assert!(out.result.artifacts[0]["text"]
        .as_str()
        .unwrap()
        .contains("交付完成"));

    let reqs = provider.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2, "应为「工具轮 + 收尾轮」两次模型调用");
    // 流式 usage 契约：显式要求末帧回 usage。上下文占用度量以 usage.prompt_tokens
    // 为精确基线，而各家自托管引擎是否默认回 usage 并不可靠（llama.cpp/vLLM 口径不一）。
    assert_eq!(
        reqs[0]["stream_options"]["include_usage"],
        json!(true),
        "流式请求必须显式声明 stream_options.include_usage"
    );
    // 工具面：内建全集 − orch_create + （无 MCP）。
    let tools: Vec<String> = reqs[0]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap().to_string())
        .collect();
    assert!(tools.contains(&"read_file".to_string()));
    assert!(
        tools.contains(&"orch_status".to_string()),
        "orch_status 保留给 worker"
    );
    assert!(
        !tools.iter().any(|t| t == "orch_create"),
        "决策 2：worker 工具面不得含 orch_create"
    );
    // 结果回填：第二轮请求里带 role=tool 的消息，内容与 tool_call_id 对得上。
    let msgs = reqs[1]["messages"].as_array().unwrap();
    let tool_msg = msgs
        .iter()
        .find(|m| m["role"] == "tool")
        .expect("第二轮应回填工具结果");
    assert!(tool_msg["content"]
        .as_str()
        .unwrap()
        .contains("hello-from-fake-fs"));
    assert_eq!(tool_msg["tool_call_id"], "call_1");

    // 审计：每次实际执行的工具调用一行 orch.worker.tool。
    let tool_audits: Vec<_> = audits(&store)
        .into_iter()
        .filter(|a| a.action == "orch.worker.tool")
        .collect();
    assert_eq!(tool_audits.len(), 1);
    assert_eq!(tool_audits[0].detail["tool"], "read_file");
    assert_eq!(tool_audits[0].detail["task_id"], task.id);
    assert_eq!(tool_audits[0].detail["scope_id"], scope.id);
    assert_eq!(tool_audits[0].detail["result"], "ok");

    // 会话历史落库：user → assistant(toolCalls) → tool → assistant(正文)。
    let history = store.list_messages(&session.id, None).unwrap();
    let roles: Vec<&str> = history.iter().map(|m| m.role.as_str()).collect();
    assert_eq!(roles, vec!["user", "assistant", "tool", "assistant"]);
    assert!(history[1].tool_json.as_ref().unwrap()["toolCalls"][0]["name"] == "read_file");
    assert_eq!(
        history[2].tool_json.as_ref().unwrap()["toolCallId"],
        "call_1"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 卡验收 ③：模型强调 orch_create → 工具面拦截、中文拒绝回填；
/// 拦截发生在 tools::execute 之前，不产生 orch.worker.tool 审计。
#[tokio::test]
async fn orch_create_is_refused_in_worker_session() {
    let (store, provider, dir) = setup(vec![
        tool_round(
            "call_o",
            "orch_create",
            json!({ "name": "递归编排", "tasks": [{ "title": "套娃" }] }),
        ),
        text_round("明白，worker 不建编排。\nCLAIM: 已在交付正文说明约束"),
    ])
    .await;
    let (worker, session) = run_worker(&store, &provider, &dir).await;
    let out = worker
        .execute(
            &task_row(),
            &scope_row(),
            ExecCtx {
                worker_session: Some(&session),
                upstream: "",
                work_dir: None,
            },
        )
        .await
        .expect("拒绝后循环仍应收尾");
    assert_eq!(out.result.status, "succeeded");

    let reqs = provider.requests.lock().unwrap();
    let msgs = reqs[1]["messages"].as_array().unwrap();
    let tool_msg = msgs.iter().find(|m| m["role"] == "tool").unwrap();
    let content = tool_msg["content"].as_str().unwrap();
    assert!(
        content.contains("orch_create 在 worker 会话不可用"),
        "拒绝文案必须是中文且说明来路：{content}"
    );
    assert!(content.contains("编排者"), "拒绝文案要指路编排者");
    drop(reqs);
    assert!(
        !audits(&store)
            .iter()
            .any(|a| a.action == "orch.worker.tool"),
        "被拦截的调用未执行任何工具，不应产生工具审计"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// ADR 0019 D6：worker 不得发起合并。两处都要拦——工具面不给定义（模型看不见），
/// 硬调一个没给的工具名也要中文拒绝且不执行（拦在 `tools::execute` 之前，零工具审计）。
#[tokio::test]
async fn worktree_merge_request_is_refused_in_worker_session() {
    let (store, provider, dir) = setup(vec![
        tool_round(
            "call_m",
            "worktree_request_merge",
            json!({ "worktreePath": "/tmp/whatever" }),
        ),
        text_round("明白，合并不由 worker 发起。\nCLAIM: 已说明约束"),
    ])
    .await;
    let (worker, session) = run_worker(&store, &provider, &dir).await;
    let out = worker
        .execute(
            &task_row(),
            &scope_row(),
            ExecCtx {
                worker_session: Some(&session),
                upstream: "",
                work_dir: None,
            },
        )
        .await
        .expect("拒绝后循环仍应收尾");
    assert_eq!(out.result.status, "succeeded");

    let reqs = provider.requests.lock().unwrap();
    let offered: Vec<&str> = reqs[0]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    assert!(
        !offered.contains(&"worktree_request_merge"),
        "工具面不应给出合并工具：{offered:?}"
    );
    assert!(
        !offered.contains(&"orch_create"),
        "工具面不应给出 orch_create（决策 2）：{offered:?}"
    );
    let msgs = reqs[1]["messages"].as_array().unwrap();
    let tool_msg = msgs.iter().find(|m| m["role"] == "tool").unwrap();
    let content = tool_msg["content"].as_str().unwrap();
    assert!(
        content.contains("worktree_request_merge 在 worker 会话不可用"),
        "拒绝文案必须是中文且说明来路：{content}"
    );
    assert!(
        content.contains("审批收件箱"),
        "拒绝文案要指路人工裁定通道：{content}"
    );
    drop(reqs);
    assert!(
        !audits(&store)
            .iter()
            .any(|a| a.action == "orch.worker.tool"),
        "被拦截的调用未执行任何工具，不应产生工具审计"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 复核修复：orch_cancel 不给 worker 工具定义，硬调也中文拒绝且不执行（零工具审计）。
#[tokio::test]
async fn orch_cancel_is_refused_in_worker_session() {
    let (store, provider, dir) = setup(vec![
        tool_round("call_c", "orch_cancel", json!({ "taskId": "sibling-task" })),
        text_round("明白，取消由编排者决定。\nCLAIM: 已把取消建议写进交付正文"),
    ])
    .await;
    let (worker, session) = run_worker(&store, &provider, &dir).await;
    let out = worker
        .execute(
            &task_row(),
            &scope_row(),
            ExecCtx {
                worker_session: Some(&session),
                upstream: "",
                work_dir: None,
            },
        )
        .await
        .expect("拒绝后循环仍应收尾");
    assert_eq!(out.result.status, "succeeded");

    let reqs = provider.requests.lock().unwrap();
    let offered: Vec<&str> = reqs[0]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    assert!(
        !offered.contains(&"orch_cancel"),
        "工具面不应给出 orch_cancel：{offered:?}"
    );
    let msgs = reqs[1]["messages"].as_array().unwrap();
    let tool_msg = msgs.iter().find(|m| m["role"] == "tool").unwrap();
    let content = tool_msg["content"].as_str().unwrap();
    assert!(
        content.contains("orch_cancel 在 worker 会话不可用"),
        "拒绝文案必须是中文且说明来路：{content}"
    );
    assert!(
        content.contains("编排者"),
        "拒绝文案要指路编排者：{content}"
    );
    drop(reqs);
    assert!(
        !audits(&store)
            .iter()
            .any(|a| a.action == "orch.worker.tool"),
        "被拦截的调用未执行任何工具，不应产生工具审计"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
