//! 主轮拼装：默认开启的旁路不得污染主轮——关闭态、非首轮、取消态都要逐字节等值；
//! 开启态只多一段与结论无关的机制说明（ADR 0018 D3：结论不进提示词）。

use tokio::sync::mpsc;
use tokio::sync::watch;

use super::super::asset::{intent_enabled, register_intent, INTENT_CAPABILITY_ID};
use super::super::compose_turn_system;
use super::super::mechanism::outcome_path;
use super::super::parse::INTENT_VOCAB;
use super::common::{drain, enabled_system, legacy_system, setup, temp_dir, test_app};

/// 本轮输入：够长、非续作，保证在「开启 + 首轮」下一定会走到判定分支。
const SUBSTANTIVE: &str = "把登录接口改成 JWT，并补上过期刷新";

#[tokio::test]
async fn disabled_switch_keeps_system_prompt_byte_identical() {
    let (store, _dir) = setup();
    let app = test_app(&store);
    let sess = store
        .create_session("s", None, None, None, None, "main")
        .unwrap();
    register_intent(&store).unwrap();
    store
        .set_capability_enabled("plugin", INTENT_CAPABILITY_ID, false)
        .unwrap();

    let (out_tx, mut out_rx) = mpsc::channel(16);
    let (_ct, mut cancel_rx) = watch::channel(false);
    for extra in [None, Some("命令贡献点说明")] {
        let got = compose_turn_system(
            &app,
            &sess,
            SUBSTANTIVE,
            extra.map(str::to_string),
            &out_tx,
            &mut cancel_rx,
        )
        .await;
        assert_eq!(
            got,
            legacy_system(&app, extra),
            "关闭态必须逐字节等于接入前（连机制段都不加）"
        );
    }
    assert!(drain(&mut out_rx).is_empty(), "关闭态不得推任何进度帧");
    assert!(store.list_messages(&sess.id, None).unwrap().is_empty());
}

#[tokio::test]
async fn enabled_mechanism_is_resident_and_carries_no_verdict() {
    let (store, _dir) = setup();
    let app = test_app(&store);
    let work = temp_dir("work");
    let sess = store
        .create_session("s", None, None, work.to_str(), None, "main")
        .unwrap();
    register_intent(&store).unwrap();
    assert!(intent_enabled(&store));

    let (out_tx, mut out_rx) = mpsc::channel(16);
    let (_ct, mut cancel_rx) = watch::channel(false);
    let got = compose_turn_system(&app, &sess, SUBSTANTIVE, None, &out_tx, &mut cancel_rx).await;

    // 机制段：告诉模型结论在哪、什么时候该读。
    assert_eq!(got, enabled_system(&app, None), "开启态只多机制段");
    assert!(
        got.contains(".apiarist/intent.json"),
        "机制段要给出结论落点"
    );
    assert!(got.contains("read_file"), "机制段要给出读取方式");
    // 关键护栏：词表取值一个都不许出现在 system 里——出现即说明结论被塞回提示词。
    for word in INTENT_VOCAB {
        assert!(
            !got.contains(word),
            "system 里出现了词表取值 {word}，判定文本泄漏进提示词了"
        );
    }
    assert!(
        !got.contains("置信"),
        "system 里出现了置信度，判定文本泄漏了"
    );
    // 本用例没有可用端点 → 判定必然失败：既不落盘也不留投影（边界 2：降级不留半成品）。
    assert!(store
        .list_messages(&sess.id, None)
        .unwrap()
        .iter()
        .all(|m| m.kind != "intent"));
    assert!(!outcome_path(&work).exists(), "判定没成功就不该写结论文件");
    drain(&mut out_rx);
    std::fs::remove_dir_all(&work).ok();
}

#[tokio::test]
async fn command_contribution_lands_last_and_stable_prefix_stays_byte_identical() {
    // 布局不变量（B2FU2）：命令贡献点是每消息可变段，必须在 system 末位——
    // 带贡献点的版本去掉尾部贡献点后，应与无贡献点版本逐字节相等（前缀缓存可命中）。
    let (store, _dir) = setup();
    let app = test_app(&store);
    let sess = store
        .create_session("s", None, None, None, None, "main")
        .unwrap();
    register_intent(&store).unwrap();

    let (out_tx, mut out_rx) = mpsc::channel(16);
    let (_ct, mut cancel_rx) = watch::channel(false);
    const MARKER: &str = "命令贡献点恒定标记";
    let without =
        compose_turn_system(&app, &sess, SUBSTANTIVE, None, &out_tx, &mut cancel_rx).await;
    let with = compose_turn_system(
        &app,
        &sess,
        SUBSTANTIVE,
        Some(MARKER.to_string()),
        &out_tx,
        &mut cancel_rx,
    )
    .await;

    assert!(with.ends_with(MARKER), "命令贡献点必须在 system 末位");
    let prefix = with
        .strip_suffix(MARKER)
        .and_then(|p| p.strip_suffix("\n\n"))
        .expect("末位贡献点前应保留空行分隔");
    assert_eq!(prefix, without, "贡献点在场与否，稳定前缀必须逐字节一致");
    drain(&mut out_rx);
}

#[tokio::test]
async fn stable_prefix_survives_between_different_command_contributions() {
    // 前缀缓存的直接收益面：两轮贡献点内容不同，稳定前缀仍必须逐字节一致。
    let (store, _dir) = setup();
    let app = test_app(&store);
    let sess = store
        .create_session("s", None, None, None, None, "main")
        .unwrap();
    register_intent(&store).unwrap();

    let (out_tx, mut out_rx) = mpsc::channel(16);
    let (_ct, mut cancel_rx) = watch::channel(false);
    let with_a = compose_turn_system(
        &app,
        &sess,
        SUBSTANTIVE,
        Some("贡献点甲".to_string()),
        &out_tx,
        &mut cancel_rx,
    )
    .await;
    let with_b = compose_turn_system(
        &app,
        &sess,
        SUBSTANTIVE,
        Some("贡献点乙".to_string()),
        &out_tx,
        &mut cancel_rx,
    )
    .await;

    let prefix_a = with_a
        .strip_suffix("贡献点甲")
        .and_then(|p| p.strip_suffix("\n\n"));
    let prefix_b = with_b
        .strip_suffix("贡献点乙")
        .and_then(|p| p.strip_suffix("\n\n"));
    assert_eq!(prefix_a, prefix_b, "不同贡献点之间稳定前缀必须逐字节一致");
    drain(&mut out_rx);
}

#[tokio::test]
async fn non_first_turn_and_cancelled_turn_skip_the_model_call() {
    let (store, _dir) = setup();
    let app = test_app(&store);
    let sess = store
        .create_session("s", None, None, None, None, "main")
        .unwrap();
    register_intent(&store).unwrap();
    assert!(intent_enabled(&store));

    // 会话已有两轮：本轮不该再问模型（无端点，真调用会留下进度帧）。
    store
        .add_message(&sess.id, "user", "先看看登录接口", None)
        .unwrap();
    store
        .add_message(&sess.id, "assistant", "看完了", None)
        .unwrap();
    let sess = store.get_session(&sess.id).unwrap().unwrap();
    let (out_tx, mut out_rx) = mpsc::channel(16);
    let (_ct, mut cancel_rx) = watch::channel(false);
    let got = compose_turn_system(&app, &sess, SUBSTANTIVE, None, &out_tx, &mut cancel_rx).await;
    // 跳过的轮与首轮拿到**同一段** system：机制段与本轮是否判定无关。
    assert_eq!(got, enabled_system(&app, None));
    assert!(drain(&mut out_rx).is_empty(), "非首轮不应发起判定调用");

    // 已置取消：连首轮也不做。
    let fresh = store
        .create_session("s2", None, None, None, None, "main")
        .unwrap();
    let (ct, mut cancel2) = watch::channel(false);
    ct.send(true).unwrap();
    let got = compose_turn_system(
        &app,
        &fresh,
        "把登录接口改成 JWT",
        None,
        &out_tx,
        &mut cancel2,
    )
    .await;
    assert_eq!(got, enabled_system(&app, None));
    assert!(drain(&mut out_rx).is_empty(), "取消态不应发起判定调用");
}
