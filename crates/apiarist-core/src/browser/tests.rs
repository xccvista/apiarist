//! browser：能力位注册与工具摘要测试。

use super::{asset, manifest};
use crate::state::Store;
use serde_json::json;

use super::tool_summary::{append_obscura_summary, obscura_tool_names};

#[test]
fn manifest_passes_registration_validation() {
    let value = manifest::browser_manifest();
    crate::capability::validate_manifest("plugin", &value).expect("manifest 必须过登记校验");
    assert_eq!(value["slug"], manifest::SLUG);
    // 卡片渲染时不发 RPC：items 必须是纯文案，不能出现会变的数据占位。
    for item in value["views"][0]["items"]
        .as_array()
        .expect("views[0].items 必须是数组")
    {
        assert!(item.is_string(), "items 只能是字符串");
    }
}

#[test]
fn capability_register_is_idempotent_and_keeps_user_toggle() {
    let root = crate::testkit::temp_dir("browser-cap");
    let store = Store::open(&root.join("state.db")).unwrap();

    asset::ensure_browser_capability(&store).unwrap();
    let cap = store.get_capability("plugin", "browser").unwrap().unwrap();
    assert!(cap.enabled, "首次注册应启用");
    assert_eq!(cap.scope, "builtin");
    assert_eq!(cap.source, "builtin");

    // 用户停用后再启动内核：不得被注册逻辑重新打开。
    store
        .set_capability_enabled("plugin", "browser", false)
        .unwrap();
    asset::ensure_browser_capability(&store).unwrap();
    let cap = store.get_capability("plugin", "browser").unwrap().unwrap();
    assert!(!cap.enabled, "已存在时应尊重用户的启停选择");
}

/// obscura 未连接（工具清单为空）时不注入，system 逐字节原样。
#[test]
fn summary_is_skipped_when_obscura_has_no_tools() {
    let base = "基础 system".to_string();
    assert_eq!(append_obscura_summary(base.clone(), &[]), base);
}

/// 从定义快照收集工具名：只取 `obscura__` 前缀并剥掉；
/// 其它 server 的工具、空前缀名、缺 name 的定义都不进来。
#[test]
fn obscura_names_are_filtered_and_prefixed_stripped() {
    let defs = vec![
        json!({"function": {"name": "obscura__browser_navigate"}}),
        json!({"function": {"name": "playwright__browser_click"}}),
        json!({"function": {"name": "obscura__"}}),
        json!({"function": {}}),
    ];
    assert_eq!(
        obscura_tool_names(&defs),
        vec!["browser_navigate".to_string()]
    );
}

/// 在场工具的分组渲染：族行按表序、只列在场成员；无成员的族整行省略；
/// 每个在场工具都出现在摘要里；使用要点与免责口径在内。
#[test]
fn connected_summary_lists_families_in_table_order() {
    let names: Vec<String> = [
        "browser_navigate",
        "browser_snapshot",
        "browser_click",
        "browser_screenshot",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let got = append_obscura_summary("base".into(), &names);
    assert!(got.starts_with("base\n\n"), "摘要段应紧跟基础 system");
    assert!(got.contains("[浏览器引擎 · obscura]"));
    let nav = got.find("- 导航:").expect("导航族应在场");
    let read = got.find("- 读取页面:").expect("读取族应在场");
    let act = got.find("- 交互:").expect("交互族应在场");
    let out = got.find("- 输出:").expect("输出族应在场");
    assert!(nav < read && read < act && act < out, "族行应按表序");
    assert!(!got.contains("- 等待:"), "无成员的族应省略");
    assert!(!got.contains("- 标签页:"), "无成员的族应省略");
    for n in &names {
        assert!(got.contains(n.as_str()), "在场工具 {n} 应列出");
    }
    assert!(got.contains("browser_snapshot 取新引用"), "使用要点应在场");
    assert!(got.contains("外部不可信内容"), "免责口径应在场");
}

/// 分组表外的新工具进「其它」组照常注入（obscura 升级加工具不失真），排序稳定。
#[test]
fn unknown_tools_fall_into_other_group_sorted() {
    let names: Vec<String> = ["browser_zeta", "browser_alpha", "browser_navigate"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let got = append_obscura_summary("base".into(), &names);
    assert!(
        got.contains("- 其它: browser_alpha / browser_zeta"),
        "{got}"
    );
    // 同一输入两次渲染逐字节一致（前缀缓存友好）。
    assert_eq!(got, append_obscura_summary("base".into(), &names));
}
