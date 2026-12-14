//! L0 触发面：什么时候才值得为判定付一次首字延迟。

use super::super::recognize::{is_fresh_context, needs_recognition};
use super::common::setup;

#[test]
fn l0_only_asks_the_model_on_a_fresh_substantive_turn() {
    let text = "把登录接口从 session 改成 JWT，并补上过期刷新";
    assert!(needs_recognition(text, true), "首轮有实质内容 → 判定");
    assert!(!needs_recognition(text, false), "非首轮 → 跳过");
    assert!(!needs_recognition("继续", true), "续作 → 跳过");
    assert!(!needs_recognition("按建议都改了吧", true), "续作词 → 跳过");
    assert!(!needs_recognition("改一下", true), "太短 → 跳过");
    assert!(!needs_recognition("   ", true), "空白 → 跳过");
}

#[test]
fn fresh_context_covers_empty_session_and_compaction() {
    let (store, _dir) = setup();
    let sess = store
        .create_session("s", None, None, None, None, "main")
        .unwrap();
    assert!(is_fresh_context(&store, &sess.id, 0), "空会话算新开始");

    store.add_message(&sess.id, "user", "第一句", None).unwrap();
    assert!(
        !is_fresh_context(&store, &sess.id, 1),
        "只剩一条普通消息 ≠ 新开始"
    );

    // /compact：清空历史 + 写一条 kind=summary，条数回到 1
    store
        .add_message(&sess.id, "assistant", "回复", None)
        .unwrap();
    store
        .replace_with_summary(&sess.id, "前面在改登录接口")
        .unwrap();
    assert!(
        is_fresh_context(&store, &sess.id, 1),
        "压缩后必须重新判定，否则沿用已被压掉的旧意图"
    );

    store.add_message(&sess.id, "user", "接着改", None).unwrap();
    assert!(
        !is_fresh_context(&store, &sess.id, 2),
        "两条以上一定不是新开始"
    );
}
