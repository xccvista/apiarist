//! 真机冒烟（手动，默认 `#[ignore]`）：打真实的内网本地模型，补上假 provider 唯一
//! 证不了的一段——**本地模型到底能不能吐出合规的判定 JSON，以及要付多少延迟**。
//!
//! 跑法（端点与模型 id 以实时 `GET /v1/models` 为准，见 README「本地模型任务派发」）：
//!
//! ```text
//! APIARIST_SMOKE_BASE_URL=http://localhost:8000/v1 APIARIST_SMOKE_MODEL=radiance \
//!   cargo test -p apiarist-core --test intent_local_smoke -- --ignored --nocapture
//! ```
//!
//! 没设 `APIARIST_SMOKE_BASE_URL` 就跳过（打印一行、按通过处理）：门禁环境没有内网，
//! 硬失败只会让 CI 变吵。判定不合规**不判为失败**——降级本身就是设计（ADR 0018 边界 2），
//! 这里要的是把真实表现打印出来给人看；只有「链路断了」才断言失败。

// 冒烟用不到假 provider 与请求体记账，但与 `intent_bypass` 共用同一份观测基座，
// 不为省几行复制而另起一套内核启动代码。
#[allow(dead_code)]
#[path = "intent_bypass/harness.rs"]
mod harness;

use apiarist_core::state::AuditFilter;
use harness::{drive, Endpoint};
use serde_json::Value;

/// 词表取值，与 `intent::parse::INTENT_VOCAB` 同步（口径同 `intent_bypass/main.rs`）。
const VOCAB: [&str; 7] = [
    "coding-task",
    "explain",
    "file-op",
    "run-cmd",
    "scope",
    "chat",
    "NONE",
];

/// 冒烟输入：一句明确的编码诉求，理想判定是 `coding-task`。
/// 「只说改法」是为了把主轮压在纯正文里——冒烟要量的是旁路，不是工具循环。
/// 想换判据（例如看它会不会选 `coding-task`）用 `APIARIST_SMOKE_TEXT` 覆盖。
const SMOKE_TEXT: &str = "把下载命令的超时从 30 秒改到 120 秒，只说改法，不要动文件";

#[tokio::test]
#[ignore = "真机冒烟：需要内网模型端点可达，用法见文件头"]
async fn local_model_verdict_lands_and_reports_latency() {
    let Some(base_url) = std::env::var("APIARIST_SMOKE_BASE_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
    else {
        println!("SKIP 未设置 APIARIST_SMOKE_BASE_URL，跳过真机冒烟");
        return;
    };
    let model = std::env::var("APIARIST_SMOKE_MODEL").unwrap_or_else(|_| "radiance".into());
    let text = std::env::var("APIARIST_SMOKE_TEXT").unwrap_or_else(|_| SMOKE_TEXT.into());
    println!("端点 {base_url}  模型 {model}\n输入 {text}");

    let ep = Endpoint {
        base_url,
        model,
        seen: None,
    };
    let turn = drive(&ep, true, &text).await;

    // 结论落盘（真端点看不到报文，落盘与投影是仅有的可观测面）。
    let path = turn.working_dir.join(".apiarist/intent.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("链路断了：结论没落盘（{}）：{e}", path.display()));
    let outcome: Value = serde_json::from_str(&raw).expect("结论文件必须是合法 JSON");
    let label = outcome["intent"].as_str().unwrap_or_default().to_string();
    println!("结论 {}", raw.replace('\n', " "));

    // 审计行的 elapsedMs 就是旁路的真实耗时（`intent.recognize` 的 detail）。
    let filter = AuditFilter {
        session_id: Some(&turn.session_id),
        action: Some("intent"),
        query: None,
        limit: 5,
        offset: 0,
    };
    let rows = turn.store.list_audit_events(&filter).expect("读审计事件");
    let bypass_ms = rows
        .first()
        .and_then(|r| r.detail.get("elapsedMs"))
        .and_then(Value::as_u64);
    println!("耗时 旁路 {:?} ms  整轮 {} ms", bypass_ms, turn.elapsed_ms);

    let projection = turn
        .messages
        .iter()
        .find(|(kind, _)| kind == "intent")
        .map(|(_, text)| text.clone());
    println!("投影 {:?}", projection.as_deref().unwrap_or("<无>"));
    let reply = turn
        .messages
        .iter()
        .rev()
        .find(|(kind, text)| kind != "intent" && !text.trim().is_empty())
        .map(|(_, text)| text.clone())
        .unwrap_or_default();
    println!("主轮回复 {}", reply.chars().take(160).collect::<String>());

    // 链路不变量：词表内取值、有投影、有审计、主轮照常拿到回复。
    assert!(
        VOCAB.contains(&label.as_str()),
        "结论必须落在词表内，实际 {label:?}"
    );
    assert!(projection.is_some(), "必须有意图投影行（kind='intent'）");
    assert_eq!(
        rows.len(),
        1,
        "应恰好一条 intent 审计事件，实际 {}",
        rows.len()
    );
    assert!(
        !reply.trim().is_empty(),
        "主轮必须照常产出（旁路不得把本轮拖死）"
    );
    println!(
        "判定{}  词表合规：{}",
        if label == "NONE" { "降级" } else { "成功" },
        if label == "NONE" {
            "——本地模型没给出可用判定，本轮按「没有这份参考」处理"
        } else {
            "——本地模型给出了词表内取值"
        }
    );
}
