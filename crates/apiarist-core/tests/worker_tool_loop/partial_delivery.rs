//! 部分交付验收（2026-12-10 编排缺陷 E4）：`run_turn` 撞上 provider 端错误
//! 不把已落盘的文件清零——有文件按部分交付返回（succeeded，交语义核对裁定
//! 真伪），零产出才上抛错误。错误注入用 [`crate::fakes`] 的 `HTTP <status>:<body>`
//! 哨兵；选 401 是因为它既不重试（A1：仅 429/5xx）也不降级（E3：仅超窗/模板拒绝），
//! 首个错误即冒泡，脚本无需铺重试链。

use apiarist_core::worker::{ExecCtx, WorkerBackend};
use serde_json::json;

use crate::fakes::tool_round;
use crate::fixtures::{scope_row, task_row};
use crate::harness::{run_worker, setup};

/// 交付文件已落盘后 provider 报 401：execute 应返回部分交付而非上抛——
/// status 仍是 succeeded，artifacts 带 delivered_files 客观清单，摘要注明部分交付。
#[tokio::test]
async fn provider_error_after_delivery_returns_partial_result() {
    let script = vec![
        tool_round(
            "call_w1",
            "write_file",
            json!({ "path": "report.md", "content": "# 交付\n正文内容" }),
        ),
        "HTTP 401:{\"error\":{\"message\":\"invalid api key\"}}".to_string(),
    ];
    let (store, provider, dir) = setup(script).await;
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
        .expect("有交付文件时应返回部分交付，不上抛错误");
    assert_eq!(
        out.result.status, "succeeded",
        "部分交付交语义核对裁定，不在此处判死"
    );
    let files_artifact = out
        .result
        .artifacts
        .iter()
        .find(|a| a["kind"] == "delivered_files")
        .expect("artifacts 应带 delivered_files 清单（落盘客观证据）");
    assert_eq!(
        files_artifact["files"][0]["name"], "report.md",
        "清单应含错误前落盘的文件：{}",
        files_artifact["files"]
    );
    assert!(
        out.result.summary.contains("部分交付"),
        "摘要应注明部分交付：{}",
        out.result.summary
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 错误发生在任何写盘之前（零产出）仍上抛——部分交付只救「已完成的活」，
/// 不制造交付。
#[tokio::test]
async fn provider_error_without_any_delivery_still_fails() {
    let (store, provider, dir) = setup(vec![
        "HTTP 401:{\"error\":{\"message\":\"invalid api key\"}}".to_string(),
    ])
    .await;
    let (worker, session) = run_worker(&store, &provider, &dir).await;

    let err = worker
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
        .expect_err("零产出时 provider 错误应上抛");
    assert!(
        err.to_string().contains("认证失败"),
        "错误文案应是 provider 端鉴权失败：{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
