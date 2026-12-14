//! settings 测试子模块。

use super::*;

fn setup() -> (crate::testkit::TempDir, Store) {
    let dir = crate::testkit::temp_dir("set-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    (dir, store)
}

#[test]
fn defaults_then_validated_update() {
    let (_dir, store) = setup();
    let v = effective(&store).unwrap();
    assert_eq!(v["values"]["assets.trashWindowDays"], 7);
    assert_eq!(
        v["values"]["auth.persistGrants"], false,
        "跨重启续用默认关闭"
    );
    assert_eq!(
        v["values"]["orch.autoWake"], false,
        "推送唤醒默认关闭（台账 D9 四道闸之一）"
    );
    assert!(
        v["open"].as_array().unwrap().is_empty(),
        "机制已裁定，不再列为 OPEN"
    );

    let v = update(
        &store,
        &json!({ "assets.trashWindowDays": 14, "auth.persistGrants": true }),
        "tester",
        "client",
    )
    .unwrap();
    assert_eq!(v["values"]["assets.trashWindowDays"], 14);
    assert_eq!(v["values"]["auth.persistGrants"], true);

    let err = update(
        &store,
        &json!({ "assets.trashWindowDays": 0 }),
        "t",
        "client",
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("取值"), "越界应报取值范围，实际：{err}");
    let err = update(
        &store,
        &json!({ "assets.coldCapacityGb": 11 }),
        "t",
        "client",
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("取值"), "越界应报取值范围，实际：{err}");
    let err = update(
        &store,
        &json!({ "auth.persistGrants": "yes" }),
        "t",
        "client",
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("必须是布尔值"), "实际错误：{err}");
    let err = update(&store, &json!({ "nope": 1 }), "t", "client")
        .unwrap_err()
        .to_string();
    assert!(err.contains("未知设置项"), "实际错误：{err}");
    // 失败补丁不得部分生效。
    let err = update(
        &store,
        &json!({ "assets.trashWindowDays": 20, "assets.coldCapacityGb": 99 }),
        "t",
        "client",
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("取值"), "实际错误：{err}");
    assert_eq!(
        effective(&store).unwrap()["values"]["assets.trashWindowDays"],
        14
    );
}

/// 多键补丁走单事务落库：整批成功或整批不动（缺口 #5）。
#[test]
fn multi_key_patch_lands_atomically() {
    let (_dir, store) = setup();
    update(
        &store,
        &json!({ "assets.trashWindowDays": 5, "auth.persistGrants": true }),
        "t",
        "client",
    )
    .unwrap();
    assert_eq!(
        store.settings_get("assets.trashWindowDays").unwrap(),
        Some(json!(5))
    );
    assert_eq!(
        store.settings_get("auth.persistGrants").unwrap(),
        Some(json!(true))
    );
    // 失败补丁整体不生效：两个键都保持原值。
    let err = update(
        &store,
        &json!({ "assets.trashWindowDays": 9, "assets.coldCapacityGb": 99 }),
        "t",
        "client",
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("取值"), "实际错误：{err}");
    assert_eq!(
        store.settings_get("assets.trashWindowDays").unwrap(),
        Some(json!(5)),
        "失败补丁不得部分生效"
    );
    assert_eq!(
        store.settings_get("assets.coldCapacityGb").unwrap(),
        None,
        "越界键不得写入"
    );
}
