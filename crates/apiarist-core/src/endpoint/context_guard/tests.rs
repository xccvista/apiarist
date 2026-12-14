//! 占用度量与阈值判定的单测。要钉住的只有一件事：**分母是模型上下文窗口，不是消息条数**。
//! 同一段历史在不同窗口下必须得出相反的判定，否则实现又退化成「定死的值」。

use super::*;
use crate::state::MessageInput;
use serde_json::{json, Value};

/// 临时目录与库同生命周期（本仓惯例：uuid 目录，不引入 tempfile）。
struct TmpStore {
    _dir: std::path::PathBuf,
    store: Store,
}

fn tmp_store() -> TmpStore {
    let _dir = std::env::temp_dir().join(format!("apiarist-ctxguard-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&_dir).expect("临时目录");
    let store = Store::open(&_dir.join("apiarist.db")).expect("临时库");
    TmpStore { _dir, store }
}

fn new_session(store: &Store) -> String {
    store
        .create_session("标题", None, None, None, None, "main")
        .expect("建会话")
        .id
}

/// 落几条普通消息；`usage` 是给 provider 回报原文（只有 assistant 会带）。
fn seed(store: &Store, sid: &str, rows: &[(&str, &str, Option<Value>)]) {
    for (role, text, usage) in rows {
        store
            .add_message(sid, role, text, usage.as_ref())
            .expect("落库消息");
    }
}

#[test]
fn estimate_counts_wide_chars_as_one_token() {
    assert_eq!(estimate_tokens(""), 0);
    assert_eq!(estimate_tokens("你好世界"), 4, "中日韩文字按 1 字 1 token");
    assert_eq!(estimate_tokens("abcd"), 1, "其余 4 字符 1 token");
    assert_eq!(estimate_tokens("你好 abcd"), 4, "混合按各自口径相加");
}

#[test]
fn same_history_decides_differently_by_model_window() {
    // 同一段约 7000 token 的历史：8K 模型上必须触发压缩，256K 模型上远远没有。
    let t = tmp_store();
    let store = &t.store;
    let sid = new_session(store);
    seed(store, &sid, &[("user", &"字".repeat(7000), None)]);

    let small = measure(store, &sid, 8192, "m1", "").expect("测量");
    let big = measure(store, &sid, 262144, "m1", "").expect("测量");
    assert!(
        exceeds(&small, 80),
        "8K 窗口下 {}% 应判为需压缩",
        small.percent
    );
    assert!(
        !exceeds(&big, 80),
        "256K 窗口下 {}% 不应判为需压缩",
        big.percent
    );
}

#[test]
fn provider_usage_is_preferred_over_estimating() {
    let t = tmp_store();
    let store = &t.store;
    let sid = new_session(store);
    let usage = json!({"prompt_tokens": 9000, "completion_tokens": 20, "total_tokens": 9020,
                       "__model": "m1"});
    seed(
        store,
        &sid,
        &[
            ("user", "问", None),
            ("assistant", "答", Some(usage.clone())),
            ("tool", "结果", None),
        ],
    );

    let o = measure(store, &sid, 16384, "m1", "").expect("测量");
    assert_eq!(o.source, "用量回报", "有 usage 就不该用估算");
    // 9000 是上一次**实际发出去**的请求体大小；其后新增的 tool 行按估算补上。
    assert!(
        o.used_tokens > 9000 && o.used_tokens < 9100,
        "应为 9000 加上尾行估算，实际 {}",
        o.used_tokens
    );
}

/// v26：切换模型后旧标签的 usage 基线不可信，必须退回估算。
#[test]
fn usage_baseline_from_other_model_falls_back_to_estimate() {
    let t = tmp_store();
    let store = &t.store;
    let sid = new_session(store);
    let usage = json!({"prompt_tokens": 9000, "__model": "old-model"});
    seed(
        store,
        &sid,
        &[
            ("user", "问", None),
            ("assistant", "答", Some(usage)),
            ("tool", "结果", None),
        ],
    );
    let o = measure(store, &sid, 16384, "new-model", "").expect("测量");
    assert_eq!(o.source, "估算", "模型标签不一致时必须弃用精确基线");
}

/// v26：历史存量的 usage 没有模型标签，同样按不可信处理（与旧行为差异：
/// 旧实现会直接采信；无标签时宁可估算也不拿陌生分词器的数字比对新窗口）。
#[test]
fn usage_without_model_tag_falls_back_to_estimate() {
    let t = tmp_store();
    let store = &t.store;
    let sid = new_session(store);
    let usage = json!({"prompt_tokens": 9000});
    seed(store, &sid, &[("assistant", "答", Some(usage))]);
    let o = measure(store, &sid, 16384, "m1", "").expect("测量");
    assert_eq!(o.source, "估算");
}

#[test]
fn estimate_is_used_when_no_usage_recorded() {
    let t = tmp_store();
    let store = &t.store;
    let sid = new_session(store);
    seed(store, &sid, &[("user", "一段中文提问", None)]);
    let o = measure(store, &sid, 8192, "m1", "").expect("测量");
    assert_eq!(o.source, "估算");
    assert!(o.used_tokens > 0);
}

#[test]
fn pending_input_counts_before_it_is_stored() {
    let t = tmp_store();
    let store = &t.store;
    let sid = new_session(store);
    seed(store, &sid, &[("assistant", "答", None)]);
    let without = measure(store, &sid, 8192, "m1", "").expect("测量");
    let with = measure(store, &sid, 8192, "m1", &"字".repeat(500)).expect("测量");
    assert_eq!(with.used_tokens - without.used_tokens, 500);
}

#[test]
fn intent_projection_is_not_counted() {
    let t = tmp_store();
    let store = &t.store;
    let sid = new_session(store);
    seed(store, &sid, &[("user", "提问", None)]);
    let before = measure(store, &sid, 8192, "m1", "").expect("测量");

    store
        .add_message_typed(MessageInput {
            session_id: &sid,
            role: "assistant",
            content: &"投影".repeat(5000),
            usage: None,
            reasoning: None,
            tool_json: None,
            kind: "intent",
            dedup_key: None,
        })
        .expect("落意图投影");
    let after = measure(store, &sid, 8192, "m1", "").expect("测量");
    assert_eq!(
        before.used_tokens, after.used_tokens,
        "ADR 0018：意图投影不进模型上下文，也不该算进占用"
    );
}

#[test]
fn threshold_is_clamped_into_a_usable_range() {
    let t = tmp_store();
    let store = &t.store;
    // 越界的高阈值不当成「永不触发」：夹紧到 100%，历史真满了照样要压。
    let full_sid = new_session(store);
    seed(store, &full_sid, &[("user", &"字".repeat(9000), None)]);
    let full = measure(store, &full_sid, 8192, "m1", "").expect("测量");
    assert!(
        exceeds(&full, 200),
        "越界阈值应夹紧到 100%（占用 {}%），而不是 200% 永不触发",
        full.percent
    );
    // 0 也不当成「无阈值」：几乎空的会话不该因为阈值写成 0 就每轮都压。
    let tiny_sid = new_session(store);
    seed(store, &tiny_sid, &[("user", "提问", None)]);
    let tiny = measure(store, &tiny_sid, 8192, "m1", "").expect("测量");
    assert!(
        !exceeds(&tiny, 0),
        "阈值 0 应夹紧到 1%，空会话不该被判为越线"
    );
}

/// 绝对下限必须先生效：95% 阈值在 8K 窗口上只留 409 token，一轮工具输出都放不下。
/// 这条钉住「百分比不是唯一裁判」，否则每轮都会被服务端打回超窗。
#[test]
fn absolute_floor_triggers_before_percentage() {
    let t = tmp_store();
    let store = &t.store;
    let sid = new_session(store);
    seed(store, &sid, &[("user", &"字".repeat(5000), None)]);
    let o = measure(store, &sid, 8192, "m1", "").expect("测量");
    assert!(
        o.percent < 95,
        "占用 {}% 还没到 95%，但绝对下限要求先压缩",
        o.percent
    );
    assert!(
        exceeds(&o, 95),
        "触发线应是 8192-4096={}",
        trigger_line(8192, 95)
    );
}

/// 预留不能吃掉超过半个窗口：窗口比下限还小时按一半算，触发线不能是 0 或负数。
#[test]
fn reserve_is_capped_at_half_the_window() {
    assert_eq!(trigger_line(4096, 80), 2048, "窗口 4096 → 预留取一半");
    assert_eq!(trigger_line(1024, 1), 11, "百分比剩余更大时按百分比");
    assert_eq!(trigger_line(262144, 95), 262144 - 262144 * 5 / 100);
    // 阈值越界不影响下限：夹到 100% 后仍然留 MIN_RESERVE
    assert_eq!(trigger_line(8192, 200), 8192 - 4096);
}

/// 压缩把历史整段换成一条摘要后，**旧的 usage 锚点必须消失**。
/// 否则下一轮会拿压缩前的 prompt_tokens 当基线，占用永远显示满格、每轮空压一次。
#[test]
fn compact_drops_the_usage_anchor() {
    let t = tmp_store();
    let store = &t.store;
    let sid = new_session(store);
    let usage = json!({"prompt_tokens": 9000, "completion_tokens": 20, "__model": "m1"});
    seed(
        store,
        &sid,
        &[("user", "问", None), ("assistant", "答", Some(usage))],
    );
    assert_eq!(
        measure(store, &sid, 16384, "m1", "").expect("测量").source,
        "用量回报"
    );

    store.replace_with_summary(&sid, "摘要").expect("压缩");
    let o = measure(store, &sid, 16384, "m1", "").expect("测量");
    assert_eq!(
        o.source, "估算",
        "压缩后不能再复用压缩前的 usage 基线，否则占用是假的"
    );
}

/// 真机冒烟（手动，默认 `#[ignore]`）：`/props` 的字段路径与端口拼接只在真实自述端点上
/// 成立，假 provider 证不了这一段。跑法（端点以实时 `GET /v1/models` 为准）：
///
/// ```text
/// APIARIST_WINDOW_SMOKE_BASE_URL=http://localhost:8000/v1 \
/// APIARIST_WINDOW_SMOKE_MODEL=qwen4-35b-a3b-iq8r \
///   cargo test -p apiarist-core --lib endpoint::context_guard -- --ignored --nocapture
/// ```
///
/// 没设 BASE_URL 就跳过（按通过处理）：门禁环境没有内网，硬失败只会让 CI 变吵。
/// `APIARIST_WINDOW_SMOKE_MODEL` 必传——多模型网关不带 model 探测会 400，正是要验的回归点。
#[tokio::test]
#[ignore = "真机冒烟：需要内网 /props 可达，用法见注释"]
async fn props_probe_reports_real_window() {
    let Some(base_url) = std::env::var("APIARIST_WINDOW_SMOKE_BASE_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
    else {
        println!("跳过：未设置 APIARIST_WINDOW_SMOKE_BASE_URL");
        return;
    };
    let model = std::env::var("APIARIST_WINDOW_SMOKE_MODEL").ok();
    let got = probe_window_tokens(&base_url, model.as_deref(), None).await;
    println!("{base_url}/props?model={model:?} → 窗口 {got:?}，兜底 {FALLBACK_WINDOW}");
    assert!(
        got.is_some(),
        "自述端点带 model 应能探到 n_ctx，否则百分比判定只能靠显式配置或兜底窗口"
    );
}

/// B3 准入诊断：数字与来源都必须出现在文案里（估算不伪装成精确值）。
#[test]
fn admission_note_carries_numbers_and_source() {
    let note = super::admission_note(131072, 262144, 50, "估算");
    assert!(note.contains("131072/262144"), "占用数字要在场：{note}");
    assert!(note.contains("50%"), "百分比要在场：{note}");
    assert!(note.contains("估算"), "来源要如实标注：{note}");
}
/// B3 准入诊断：必须给出可执行的恢复动作，不只报错。
#[test]
fn admission_note_suggests_recovery_action() {
    let note = super::admission_note(1, 2, 0, "用量回报");
    assert!(note.contains("/clear"), "恢复动作建议要在场：{note}");
}
