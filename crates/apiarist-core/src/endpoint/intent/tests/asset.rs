//! 文本资产与能力位：模板只写一次、开关默认开启且不被重启覆盖。

use super::super::asset::{
    ensure_prompt_file_at, intent_enabled, intent_prompt, register_intent, INTENT_CAPABILITY_ID,
};
use super::common::{setup, temp_dir};

#[test]
fn prompt_file_is_written_once_and_user_edits_survive() {
    let dir = temp_dir("asset");
    let path = ensure_prompt_file_at(&dir).unwrap();
    let template = std::fs::read_to_string(&path).unwrap();
    assert!(template.contains("词表"));

    std::fs::write(&path, "自定义判定要求").unwrap();
    ensure_prompt_file_at(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "自定义判定要求");
    // 兜底常量自带词表：文件缺失时模型也不会拿到没有约束的提示词
    assert!(intent_prompt().contains("confidence"));
}

#[test]
fn capability_defaults_to_on_and_respects_the_off_switch() {
    let (store, _dir) = setup();
    assert!(!intent_enabled(&store), "未登记前按关闭处理");

    register_intent(&store).unwrap();
    register_intent(&store).unwrap(); // 幂等：不得因「能力已存在」硬失败
    let row = store
        .get_capability("plugin", INTENT_CAPABILITY_ID)
        .unwrap();
    assert!(row.as_ref().unwrap().enabled, "第一方默认开启");
    assert!(intent_enabled(&store));

    store
        .set_capability_enabled("plugin", INTENT_CAPABILITY_ID, false)
        .unwrap();
    assert!(!intent_enabled(&store));
    // 再次启动不得把用户关掉的开关偷偷打开
    register_intent(&store).unwrap();
    assert!(!intent_enabled(&store));
}
