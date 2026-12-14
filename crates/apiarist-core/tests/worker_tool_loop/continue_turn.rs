//! 续跑验收（2026-12-08 裁定）：worker 被输出预算截断时，内核替它说一声「继续」
//! 接着往下写，而不是强制终止再重派——重派会让它重读一遍上下文、进度对不上。

use apiarist_core::worker::{ExecCtx, WorkerBackend};

use crate::fakes::{empty_round, text_round, text_round_with_finish};
use crate::fixtures::{scope_row, task_row};
use crate::harness::{run_worker, setup};

/// 截断 → 续跑 → 收尾：两次模型调用，第二次的上下文里带着内核补的那条「继续」，
/// 交付正文是两段的拼接（不加连接符，后半段本就是前半截的续文）。
#[tokio::test]
async fn truncated_output_is_continued_once() {
    let (store, provider, dir) = setup(vec![
        text_round_with_finish("前半截交付正文，写到这里就", "length"),
        text_round("断了。后半截接上。\nCLAIM: 两段拼起来才是完整交付"),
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
        .expect("截断后续跑应正常收尾");
    assert_eq!(out.result.status, "succeeded");

    let reqs = provider.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2, "应为「截断轮 + 续跑轮」两次模型调用");
    // 续跑那轮的用户消息是内核替它说的（A8：携带截断原因与续读指引），
    // 账本上看得出来是谁催的、为什么催。
    let msgs = reqs[1]["messages"].as_array().unwrap();
    assert!(
        msgs.iter().any(|m| m["role"] == "user"
            && m["content"]
                .as_str()
                .unwrap_or("")
                .contains("因单轮输出预算（max_tokens）用尽而被截断")),
        "续跑应带一条携带截断原因的用户消息：{msgs:?}"
    );
    // 半截的 assistant 也要在上下文里，否则模型不知道从哪儿接。
    assert!(
        msgs.iter().any(|m| m["role"] == "assistant"
            && m["content"].as_str().unwrap_or("").contains("写到这里就")),
        "截断轮的半截正文必须留在上下文里：{msgs:?}"
    );
    drop(reqs);

    let text = out.result.artifacts[0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        text.contains("写到这里就断了。后半截接上。"),
        "交付正文应是两段的无缝拼接：{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 截断续跑到上限（MAX_CONTINUES=30 → 首轮 + 30 次续跑 = 31 次模型调用）后
/// 仍截断：交付按无缝拼接放行，不再判失败。
///
/// 2026-12-12 用户裁定把续跑上限自 3 放宽到 30，这条同时验收两件事：
/// ① 上限确实抬到 30（不是 3 就停）；② 到顶后「有交付」仍走放行路径——
/// 半截交付交给语义核对裁定真伪，比整任务判 failed 更诚实。
#[tokio::test]
async fn truncated_output_stops_at_continuation_cap_and_delivers() {
    const CAP: usize = 30;
    let (store, provider, dir) = setup(
        (0..=CAP)
            .map(|i| text_round_with_finish(&format!("第{i}段交付正文。"), "length"))
            .collect(),
    )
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
        .expect("续跑到上限但有交付正文，应放行而非报错");
    assert_eq!(out.result.status, "succeeded");

    // ① 上限确实抬到 30：末轮请求里带着最后一条「继续」，且总调用数 = 首轮 + 30 次续跑。
    let reqs = provider.requests.lock().unwrap();
    assert_eq!(
        reqs.len(),
        CAP + 1,
        "应续跑到上限 {CAP} 次，而不是初版的 3 次"
    );
    let last = reqs[CAP]["messages"].as_array().unwrap();
    assert!(
        last.iter().any(|m| m["role"] == "user"
            && m["content"]
                .as_str()
                .unwrap_or("")
                .contains("因单轮输出预算（max_tokens）用尽而被截断")),
        "末轮上下文应带着内核补的那条「继续」"
    );
    drop(reqs);

    // ② 31 段无缝拼接（不加连接符：后半段本就是前半截的续文）。
    let text = out.result.artifacts[0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(text.contains("第0段"), "首段应在交付里：{text}");
    assert!(
        text.contains("第30段"),
        "末段应在交付里（续跑到上限）：{text}"
    );
    assert_eq!(
        text.matches("段交付正文").count(),
        CAP + 1,
        "拼接段数应等于模型调用数"
    );

    // ③ 每次续跑都往账本落一条内核催的 user 消息——排查「为什么烧了 31 轮」时
    // 这是唯一的线索。判据用 role 而非 kind：`add_message` 落的 kind 是 "text"，
    // 「是谁说的」记在 role 上。（不断言库内总条数：上下文按条数预算从尾部重建，
    // 早期提示会出窗，落库条数与请求里能看到的是两回事。）
    let history = store.list_messages(&session.id, None).unwrap();
    assert_eq!(
        history
            .iter()
            .filter(|m| m.role == "user"
                && m.content
                    .contains("因单轮输出预算（max_tokens）用尽而被截断"))
            .count(),
        CAP,
        "应为每次续跑各落一条提示消息"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 空响应 → 续跑 → 收尾：空响应与截断同属「模型没把想说的说完」，同样续跑；
/// 续跑话术要交代上一轮发生了什么（与截断续跑话术同构，各带各的原因），
/// 模型才有机会换条路而不是原样再空一次。
#[tokio::test]
async fn empty_response_is_continued_with_explanation() {
    let (store, provider, dir) = setup(vec![
        empty_round(),
        text_round("交付完成。\nCLAIM: 空响应后续跑成功"),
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
        .expect("空响应后续跑应正常收尾");
    assert_eq!(out.result.status, "succeeded");

    let reqs = provider.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2, "应为「空响应轮 + 续跑轮」两次模型调用");
    let msgs = reqs[1]["messages"].as_array().unwrap();
    assert!(
        msgs.iter().any(|m| m["role"] == "user"
            && m["content"]
                .as_str()
                .unwrap_or("")
                .contains("上一轮没有返回任何内容")),
        "空响应续跑应带解释性用户消息：{msgs:?}"
    );
    drop(reqs);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 全空响应每一次都被续跑：验的是「空响应不消耗活性判定」这个放大面。
///
/// 脚本给 5 轮全空、上限 30 用不满。第 6 次请求拿到空应答——脚本队列耗尽后假服务端
/// 只回一个裸 200 头，流里既无 `[DONE]` 也无 `finish_reason`，按契约判「流未正常
/// 结束」上抛，所以最终错误不是「空响应、续跑后仍为空」那条文案（那条只在续跑次数
/// 真的用尽、且模型每次都规规矩矩回 `finish_reason: stop` 空轮时才出现）。
///
/// ⚠️ 放大面：`agent::liveness` 的循环判定只看重复的 `tool_calls`，空响应不参与。
/// 所以续跑上限自 3 放宽到 30 之后，一个持续空转的端点单任务最多烧 31 轮输出预算。
#[tokio::test]
async fn every_empty_response_is_continued() {
    const SCRIPTED: usize = 5;
    let (store, provider, dir) = setup(vec![empty_round(); SCRIPTED]).await;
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
        .expect_err("全空响应应判失败");
    let msg = err.to_string();
    assert!(
        msg.contains("上游流未正常结束"),
        "脚本耗尽的错误应指向流未正常结束：{msg}"
    );
    // 5 轮脚本全部走完 + 第 6 次撞上耗尽的脚本：一次都没被提前判死。
    assert_eq!(
        provider.requests.lock().unwrap().len(),
        SCRIPTED + 1,
        "脚本内每一次空响应都应被续跑，不得提前判死"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
