//! worker 提示词与解析单测：执行/核对/窗口提示、claim 拆分、verdict 与结果摘要。

use super::{scope, task};
use crate::worker::{
    build_exec_messages, build_verify_messages, build_window_messages, parse_verdict,
    parse_window_summary, split_claim, ExecContext, TaskResult, WindowBatch, WindowEvent,
};
use serde_json::json;

#[test]
fn prompts_carry_task_and_claim() {
    let msgs = build_exec_messages(
        &task(),
        &scope(),
        None,
        &ExecContext {
            project_root: None,
            work_dir: None,
            upstream: "",
            ledger: "",
        },
    );
    assert!(msgs[1].content.contains("写一份验收报告"));
    assert!(msgs[1].content.contains("CLAIM:"));
    let msgs = build_verify_messages(&task(), &scope());
    assert!(msgs[1].content.contains("已生成报告"));
    assert!(msgs[1].content.contains("model_output"));
}

/// worker system 携带 obscura 摘要与主会话同口径：在场注入（同族并列一行）、
/// 缺省不注入；任务卡两种形态都恒在，摘要段位于任务卡之前。
#[test]
fn exec_system_carries_obscura_summary_only_when_connected() {
    let ctx = ExecContext {
        project_root: None,
        work_dir: None,
        upstream: "",
        ledger: "",
    };
    let base = crate::worker::exec_system(&task(), &scope(), None, &ctx, &[]);
    assert!(!base.contains("[浏览器引擎 · obscura]"), "未连接不得注入");
    let names: Vec<String> = ["browser_navigate", "browser_back"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let with = crate::worker::exec_system(&task(), &scope(), None, &ctx, &names);
    assert!(with.contains("[浏览器引擎 · obscura]"), "在场应注入");
    assert!(
        with.contains("- 导航: browser_navigate / browser_back"),
        "同族工具应并列一行：{with}"
    );
    assert!(with.contains("任务："), "任务卡仍应在场");
    let marker = with.find("[浏览器引擎 · obscura]").expect("摘要段应在场");
    let card = with.find("任务：").expect("任务卡应在场");
    assert!(marker < card, "摘要段应位于任务卡之前");
}

#[test]
fn verify_prompt_carries_artifact_body() {
    // 证据按设计只带摘要；核对器要判定「交付正文是否完整」必须看到产物正文。
    let mut t = task();
    t.artifacts = Some(json!([{
        "kind": "model_output",
        "text": "```python\ndef mean(xs):\n    return sum(xs) / len(xs)\n```"
    }]));
    let msgs = build_verify_messages(&t, &scope());
    assert!(msgs[1].content.contains("产物与落盘清单："));
    assert!(msgs[1].content.contains("def mean(xs)"));
}

#[test]
fn exec_prompt_carries_description_and_boundaries() {
    // v26：任务正文、交付目录、项目根只读边界都要进 user 消息。
    let mut t = task();
    t.description = Some("产出验收报告；验收标准：覆盖三项指标。".into());
    let ctx = ExecContext {
        project_root: Some(std::path::Path::new("/proj")),
        work_dir: Some(std::path::Path::new("/ws/t1")),
        upstream: "### 上游任务：verified\n上游声明",
        ledger: "",
    };
    let msgs = build_exec_messages(&t, &scope(), None, &ctx);
    assert!(msgs[1].content.contains("任务说明："));
    assert!(msgs[1].content.contains("覆盖三项指标"));
    assert!(msgs[1].content.contains("/ws/t1"));
    assert!(msgs[1].content.contains("/proj"));
    assert!(msgs[1].content.contains("禁止写入"));
    assert!(msgs[1].content.contains("上游任务：verified"));
}

#[test]
fn active_ledger_entries_are_injected_into_task_card() {
    // D2-T5：账本段非空时追加进任务卡，条目按「- [kind] 内容」形态在场。
    let ctx = ExecContext {
        project_root: None,
        work_dir: None,
        upstream: "",
        ledger: "- [constraint] 只用 anyhow\n- [correction] 字段名不改\n",
    };
    let msgs = build_exec_messages(&task(), &scope(), None, &ctx);
    assert!(msgs[1].content.contains("[工作态账本 · 活跃约束]"));
    assert!(msgs[1].content.contains("- [constraint] 只用 anyhow"));
    assert!(msgs[1].content.contains("- [correction] 字段名不改"));
}

#[test]
fn empty_ledger_adds_zero_bytes_to_task_card() {
    // D2-T6：账本为空串时任务卡不出现账本段，其余内容与无账本形态逐字节一致。
    let base_ctx = ExecContext {
        project_root: None,
        work_dir: None,
        upstream: "",
        ledger: "",
    };
    let with_ledger = ExecContext {
        project_root: None,
        work_dir: None,
        upstream: "",
        ledger: "   \n",
    };
    let without = build_exec_messages(&task(), &scope(), None, &base_ctx);
    let with = build_exec_messages(&task(), &scope(), None, &with_ledger);
    assert_eq!(without[1].content, with[1].content);
    assert!(!without[1].content.contains("工作态账本"));
}

#[test]
fn exec_prompt_without_description_does_not_duplicate_title() {
    // 正文缺省 / 与标题相同：不追加「任务说明」段，避免重复两遍。
    let same = ExecContext {
        project_root: None,
        work_dir: None,
        upstream: "",
        ledger: "",
    };
    let mut t = task();
    t.description = Some(task().title.clone());
    let msgs = build_exec_messages(&t, &scope(), None, &same);
    assert!(!msgs[1].content.contains("任务说明："));
}

#[test]
fn claim_line_is_extracted_and_body_kept() {
    let (claim, body) = split_claim("# 结果\n内容\nCLAIM: 完成报告与测试");
    assert_eq!(claim, "完成报告与测试");
    assert_eq!(body, "# 结果\n内容");
    let (claim, body) = split_claim("只有正文");
    assert_eq!(claim, "只有正文");
    assert_eq!(body, "只有正文");
}

#[test]
fn window_messages_carry_all_events_in_one_prompt() {
    let batch = WindowBatch {
        project_id: "default".into(),
        events: vec![
            WindowEvent {
                seq: 3,
                kind: "task.failed".into(),
                category: "terminal".into(),
                message: "核对失败".into(),
            },
            WindowEvent {
                seq: 4,
                kind: "task.suspect".into(),
                category: "suspect".into(),
                message: "租约到期".into(),
            },
        ],
    };
    let msgs = build_window_messages(&batch);
    assert_eq!(msgs.len(), 2);
    assert!(msgs[1].content.contains("task.failed"));
    assert!(msgs[1].content.contains("task.suspect"));
    assert!(msgs[1].content.contains("2 条"));
}

#[test]
fn window_summary_prefers_json_then_falls_back() {
    assert_eq!(
        parse_window_summary("{\"risk\":\"low\",\"summary\":\"一次失败，整体可接受\"}"),
        "一次失败，整体可接受"
    );
    assert_eq!(parse_window_summary("整体正常"), "整体正常");
}

#[test]
fn verdict_parser_is_strict_but_tolerates_fences() {
    assert!(
        parse_verdict("{\"verdict\":\"pass\",\"reason\":\"证据充分\"}")
            .unwrap()
            .0
    );
    let (ok, reason) =
        parse_verdict("```json\n{\"verdict\":\"fail\",\"reason\":\"缺少数据\"}\n```").unwrap();
    assert!(!ok);
    assert_eq!(reason, "缺少数据");
    assert!(parse_verdict("看起来通过了").is_err());
    assert!(parse_verdict("{\"verdict\":\"maybe\"}").is_err());
    assert!(parse_verdict("{}").is_err());
}

#[test]
fn task_result_claim_and_evidence_are_compact() {
    let result = TaskResult {
        kind: "command".into(),
        status: "succeeded".into(),
        summary: "命令成功（退出码 0）".into(),
        data: json!({ "exit_code": 0 }),
        artifacts: vec![json!({ "kind": "command_output", "text": "全文只在产物里" })],
    };
    let claim = result.claim();
    assert_eq!(claim["text"], "命令成功（退出码 0）");
    assert_eq!(claim["source"], "command");
    assert_eq!(claim["status"], "succeeded");
    assert_eq!(claim["model"], serde_json::Value::Null);
    let evidence = result.evidence();
    assert_eq!(evidence[0]["kind"], "task_result");
    assert_eq!(evidence[0]["artifact_count"], 1);
    // 大输出不进 evidence：全文只存在于 artifacts，证据只带摘要与元数据。
    assert!(!evidence.to_string().contains("全文只在产物里"));
}

/// v26：pipeline 下游任务能拿到直接上游的完成声明与产物摘录。
#[cfg(unix)]
#[test]
fn upstream_claim_and_artifacts_enter_downstream_prompt() {
    use crate::state::{ScopeInput, TaskInput};

    let (store, dir) = super::temp_store();
    let scope = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "DAG 编排",
            mode: "pipeline",
            join_semantics: "all",
            max_tasks: 2,
            concurrency: 2,
            budget: &json!({}),
            source: "manual",
            notify_session: None,
        })
        .expect("建编排");
    let mk = |title: &str| {
        store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title,
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .expect("建任务")
    };
    let up = mk("上游抽取");
    let down = mk("下游汇总");
    store
        .add_task_deps(&scope.id, &[up.id.clone(), down.id.clone()], &[(0, 1)])
        .expect("连边");
    // submit_claim 只接受 running 及之后的状态：先把上游置为执行中。
    store
        .start_task(&up.id, i64::MAX / 2, 60_000)
        .expect("上游置为执行中");
    store
        .submit_claim(
            &up.id,
            &json!({ "text": "上游已完成抽取：得到三项指标" }),
            &json!([{ "kind": "task_result" }]),
        )
        .expect("提交上游声明");

    let down = store.get_task(&down.id).expect("读任务").expect("任务存在");
    let upstream = crate::worker::collect_upstream_context(&store, &down);
    assert!(upstream.contains("上游已完成抽取：得到三项指标"));
    let msgs = build_exec_messages(
        &down,
        &scope,
        None,
        &ExecContext {
            project_root: None,
            work_dir: None,
            upstream: &upstream,
            ledger: "",
        },
    );
    assert!(
        msgs[1].content.contains("上游已完成抽取"),
        "下游 user 消息应带上游声明"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
