//! 设置页数值输入框的行为级无头用例：越界夹取、非法回退、等值不提交、档位预设。
//!
//! 步进 / 档位 / 开关都是按钮，场景 JSON 就能点；**键入文本再敲 Enter** 这条路要靠
//! 本文件：`simulate_input` 的插入位置取决于光标落点，拼出来的字符串不可预测。
//! 这里用 `InputState::set_value` 精确置值（等同用户全选后键入），再投递真实的
//! `Enter` action，走的仍是 `settings_numeric.rs` 挂的 `InputEvent::PressEnter`
//! 订阅——验到的是「用户敲回车后到底发生了什么」，而不是绕过订阅直接调内部方法。
//!
//! 三条产品红线（`settings_numeric.rs` 的注释即基准）：非法输入**绝不提交**并回退
//! 当前值；越界**夹取**到边界后才提交；值未变化**不发 RPC**（不污染审计）。

use gpui::{Focusable, TestAppContext};
use gpui_kit::component::input::Enter;
use serde_json::{json, Value};

use crate::ui::tests_harness::{Scene, UiHarness};

/// 被测设置项（键即稳定键，与 `apiarist_core::settings::specs()` 一致）。
const TRASH: &str = "assets.trashWindowDays";
const COLD: &str = "assets.coldArchiveDays";

/// 内核 `settings/get` 的真实形状：`values` + `schema`，其中 `default` 是**字符串**、
/// `min`/`max` 只给 int 项（照 `settings::effective` 抄，不自创字段）。
fn settings_fixture() -> Value {
    json!({
        "values": {
            TRASH: 7, COLD: 30, "assets.coldCapacityGb": 2,
            "auth.persistGrants": false, "assets.sessionManifest": true
        },
        "schema": [
            {"key": TRASH, "kind": "int", "default": "7", "min": 1, "max": 30,
             "open": false, "note": "软删除回收窗口（天）"},
            {"key": COLD, "kind": "int", "default": "30", "min": 7, "max": 90,
             "open": false, "note": "冷归档保留期（天）"},
            {"key": "assets.coldCapacityGb", "kind": "int", "default": "2",
             "min": 1, "max": 10, "open": false, "note": "冷归档容量上限（GB）"},
            {"key": "auth.persistGrants", "kind": "bool", "default": "false",
             "min": null, "max": null, "open": false, "note": "续用授权记忆"},
            {"key": "assets.sessionManifest", "kind": "bool", "default": "true",
             "min": null, "max": null, "open": false, "note": "会话结束生成资产清单"}
        ]
    })
}

/// 建好设置页的场景：`settings/update` 的回包由用例给定（内核会回整份 `values`，
/// 视图用它**整体替换**镜像，回包不忠实就会把镜像清空）。
fn settings_scene(update_values: Value) -> Scene {
    Scene::new()
        .reply("settings/get", settings_fixture())
        .reply("settings/update", update_ok(update_values))
}

/// 打开设置页（Ready 不拉设置，点 rail 才拉——这一条也在场景 05 里锁着）。
fn open_settings<'a>(cx: &'a mut TestAppContext, scene: Scene) -> UiHarness<'a> {
    let mut h = UiHarness::open(cx, scene);
    h.emit_ready();
    h.park();
    h.click("rail-settings");
    h.park();
    h
}

/// 把 `key` 的输入框置为 `text`，聚焦后投递真实 `Enter`（走生产订阅）。
fn set_and_commit(h: &mut UiHarness<'_>, key: &str, text: &str) {
    let view = h.view.clone();
    h.vcx.update(|window, cx| {
        let state = view
            .read(cx)
            .settings
            .inputs
            .get(key)
            .cloned()
            .unwrap_or_else(|| panic!("设置项 {key} 的输入框未建，设置页没渲染数值行？"));
        state.update(cx, |state, cx| {
            state.focus_handle(cx).focus(window, cx);
            state.set_value(text, window, cx);
        });
        window.dispatch_action(
            Box::new(Enter {
                secondary: false,
                shift: false,
            }),
            cx,
        );
    });
    h.park();
}

/// 输入框当前文本（内核回包后的权威值应写回到这里）。
fn input_value(h: &mut UiHarness<'_>, key: &str) -> String {
    let view = h.view.clone();
    h.vcx.update(|_, cx| {
        view.read(cx)
            .settings
            .inputs
            .get(key)
            .cloned()
            .map(|s| s.read(cx).value().to_string())
            .unwrap_or_default()
    })
}

/// 内核 `settings/update` 的回包形状（整份 `values`）。
fn update_ok(values: Value) -> Value {
    json!({"schema": [], "values": values})
}

/// 越界键入：超上限夹到 max、低于下限夹到 min，提交的是**夹取值**，输入框同步显示。
#[gpui::test]
fn typed_out_of_range_value_is_clamped_before_submit(cx: &mut TestAppContext) {
    // 内核回的是**存储后的整份 values**，所以两条提交各配一条忠实回包；
    // 若只登记一条固定回包，第二次提交的镜像会被前一次的夹取值盖回去。
    let scene = Scene::new()
        .reply("settings/get", settings_fixture())
        .reply_when(
            "settings/update",
            json!({"values": {COLD: 90}}),
            update_ok(json!({COLD: 90, TRASH: 7})),
        )
        .reply_when(
            "settings/update",
            json!({"values": {COLD: 7}}),
            update_ok(json!({COLD: 7, TRASH: 7})),
        );
    let mut h = open_settings(cx, scene);
    assert_eq!(
        input_value(&mut h, COLD),
        "30",
        "输入框初始应显示内核当前值"
    );
    assert!(
        h.bounds_of("setting-input-assets.coldArchiveDays")
            .is_some(),
        "int 设置项必须给出可键入输入框（只有滑杆/档位填不出精确值）"
    );

    set_and_commit(&mut h, COLD, "120");
    assert!(
        h.fake
            .saw_call_with("settings/update", &json!({"values": {COLD: 90}})),
        "键入 120（上限 90）应提交夹取后的 90，实收 {:?}",
        h.fake.rpc_methods()
    );
    assert_eq!(input_value(&mut h, COLD), "90", "输入框应回写夹取值");
    assert_eq!(
        h.state_snapshot()["status"],
        json!("设置已保存（即时生效，已写审计）"),
        "提交成功后要给出可见反馈"
    );
    h.dump(
        "23-setting-clamp-max",
        &["setting-input-assets.coldArchiveDays"],
    );

    set_and_commit(&mut h, COLD, "-5");
    assert!(
        h.fake
            .saw_call_with("settings/update", &json!({"values": {COLD: 7}})),
        "键入 -5（下限 7）应提交夹取后的 7，实收 {:?}",
        h.fake.rpc_methods()
    );
    assert_eq!(input_value(&mut h, COLD), "7");
}

/// 非法输入：不提交（一条 RPC 都不发）、将将提示是哪个键的哪个值非法、输入框回退当前值。
#[gpui::test]
fn non_integer_input_is_rejected_without_submitting(cx: &mut TestAppContext) {
    let mut h = open_settings(cx, settings_scene(json!({ TRASH: 7 })));

    set_and_commit(&mut h, TRASH, "7天");
    assert_eq!(
        h.state_snapshot()["status"],
        json!("assets.trashWindowDays：「7天」不是整数，已回到当前值 7"),
        "非法输入必须说明键名与原值并回退，而不是静默吃掉"
    );
    assert!(
        !h.fake.saw_call("settings/update"),
        "非法输入绝不能提交内核，实收 {:?}",
        h.fake.rpc_methods()
    );
    assert_eq!(input_value(&mut h, TRASH), "7", "输入框要回写当前值");

    // 清空后回车同样不算「改成 0」
    set_and_commit(&mut h, TRASH, "");
    assert!(
        !h.fake.saw_call("settings/update"),
        "空输入不该被当成 0 提交，实收 {:?}",
        h.fake.rpc_methods()
    );
    assert_eq!(input_value(&mut h, TRASH), "7");
    h.dump(
        "24-setting-bad-input",
        &["setting-input-assets.trashWindowDays"],
    );
}

/// 值没变就不发 RPC：反复回车不能刷审计。
#[gpui::test]
fn unchanged_value_does_not_submit(cx: &mut TestAppContext) {
    let mut h = open_settings(cx, settings_scene(json!({ COLD: 30 })));
    set_and_commit(&mut h, COLD, "30");
    set_and_commit(&mut h, COLD, " 30 ");
    assert!(
        !h.fake.saw_call("settings/update"),
        "等值提交不该产生 RPC（审计里会全是无效改动），实收 {:?}",
        h.fake.rpc_methods()
    );
    assert_eq!(input_value(&mut h, COLD), "30");
}

/// 档位预设按钮：点 `setting-tier-{key}-{档位}` 就把该档位原样提交。
#[gpui::test]
fn tier_preset_button_submits_its_value(cx: &mut TestAppContext) {
    let mut h = open_settings(cx, settings_scene(json!({ COLD: 60 })));
    assert_eq!(
        input_value(&mut h, COLD),
        "30",
        "进设置页时输入框要显示当前值（懒建时必须播种镜像值，否则框里是空占位符）"
    );
    let tier = "setting-tier-assets.coldArchiveDays-60";
    assert!(
        h.bounds_of(tier).is_some(),
        "冷归档保留期应给出 7/30/60/90 档位按钮"
    );
    h.click(tier);
    h.park();
    assert!(
        h.fake
            .saw_call_with("settings/update", &json!({"values": {COLD: 60}})),
        "点档位 60 应提交 60，实收 {:?}",
        h.fake.rpc_methods()
    );
    assert_eq!(input_value(&mut h, COLD), "60");
    h.dump("25-setting-tier", &[tier]);
}
