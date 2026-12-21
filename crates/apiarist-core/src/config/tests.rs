//! config 测试子模块。

use super::{config_candidates, ApiaristConfig, ProviderConfig};

/// 自动压缩的两个配置面：per-provider 的 `context_window` 与全局阈值
/// `compact_threshold_pct`。都不写时退到「探测 /props + 兜底窗口 + 80%」。
#[test]
fn context_window_and_compact_threshold_are_optional_keys() {
    let bare: ApiaristConfig =
        toml::from_str("[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\n")
            .expect("最小配置应可解析");
    assert!(bare.provider[0].context_window.is_none());
    assert!(bare.compact_threshold_pct.is_none());

    let full: ApiaristConfig = toml::from_str(concat!(
        "compact_threshold_pct = 70\n",
        "[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\n",
        "context_window = 262144\n",
    ))
    .expect("带窗口与阈值的配置应可解析");
    assert_eq!(full.compact_threshold_pct, Some(70));
    assert_eq!(full.provider[0].context_window, Some(262144));
}

/// 浏览器扩展桥接是 opt-in：不写 `[browser]` 时保持关闭，
/// 与未引入该配置前行为一致。
#[test]
fn browser_extension_defaults_to_disabled() {
    let bare: ApiaristConfig =
        toml::from_str("[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\n")
            .expect("最小配置应可解析");
    assert!(!bare.browser.extension);

    let on: ApiaristConfig =
        toml::from_str("[browser]\nextension = true\n").expect("浏览器开关应可解析");
    assert!(on.browser.extension);
}

/// `[browser] engine` 是独立 opt-in：缺省空 = 不注入任何引擎预设；
/// 取值 trim + 大小写不敏感；未知取值在入口拒绝（缺口 #9 口径），不静默回退。
#[test]
fn browser_engine_defaults_empty_and_validate_gates_unknown_values() {
    let bare: ApiaristConfig =
        toml::from_str("[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\n")
            .expect("最小配置应可解析");
    assert!(bare.browser.engine.is_empty(), "缺省应为空串");
    assert!(bare.validate().is_ok(), "空 engine 不应触发校验失败");

    // trim + 大小写不敏感（对齐 APIARIST_WEB_SEARCH_PROVIDER 显式指定口径）。
    let loose: ApiaristConfig =
        toml::from_str("[browser]\nengine = \" Obscura \"\n").expect("engine 配置应可解析");
    assert!(loose.validate().is_ok(), "大小写与空白应被容忍");

    let bad: ApiaristConfig = toml::from_str("[browser]\nengine = \"chrome\"\n")
        .expect("engine 配置应可解析（校验在 validate）");
    let msg = bad.validate().unwrap_err().to_string();
    assert!(msg.contains("engine"), "{msg}");
    assert!(msg.contains("obscura"), "错误文案应给出支持值：{msg}");
}

/// 字段级校验（缺口 #9）：必然出错的取值在入口拒绝，不静默回退。
#[test]
fn validate_rejects_field_values_that_cannot_work() {
    let ok: ApiaristConfig = toml::from_str(
            "compact_threshold_pct = 70\n[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\ncontext_window = 262144\n",
        )
        .unwrap();
    assert!(ok.validate().is_ok());

    let empty_name: ApiaristConfig =
        toml::from_str("[[provider]]\nname = \" \"\nbase_url = \"http://x/v1\"\n").unwrap();
    let msg = empty_name.validate().unwrap_err().to_string();
    assert!(msg.contains("name"), "{msg}");

    let empty_url: ApiaristConfig =
        toml::from_str("[[provider]]\nname = \"a\"\nbase_url = \"\"\n").unwrap();
    let msg = empty_url.validate().unwrap_err().to_string();
    assert!(msg.contains("base_url"), "{msg}");

    let tiny_window: ApiaristConfig = toml::from_str(
        "[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\ncontext_window = 16\n",
    )
    .unwrap();
    let msg = tiny_window.validate().unwrap_err().to_string();
    assert!(msg.contains("context_window"), "{msg}");

    let bad_pct: ApiaristConfig = toml::from_str(
        "compact_threshold_pct = 101\n[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\n",
    )
    .unwrap();
    let msg = bad_pct.validate().unwrap_err().to_string();
    assert!(msg.contains("compact_threshold_pct"), "{msg}");
}

/// `resolved_api_key` 三分支：明文原样返回；缺省/空/纯空白视为无密钥；
/// `env:VAR` 引用解析环境变量（变量名唯一，避免与并行用例互踩）。
#[test]
fn resolved_api_key_covers_plaintext_empty_and_env_reference() {
    let plaintext = ProviderConfig {
        name: "a".into(),
        base_url: "http://x/v1".into(),
        api_key: Some("sk-plain".into()),
        models: vec![],
        default: false,
        tool_profile: None,
        context_window: None,
        vision: None,
        concurrency_group: None,
        exclusive_model: None,
        default_max_concurrency: None,
        model: vec![],
    };
    assert_eq!(plaintext.resolved_api_key().as_deref(), Some("sk-plain"));

    // 缺省 / 空串 / 纯空白 → None（不发送密钥）。
    for raw in [None, Some("".to_string()), Some("   ".to_string())] {
        let p = ProviderConfig {
            name: "a".into(),
            base_url: "http://x/v1".into(),
            api_key: raw,
            models: vec![],
            default: false,
            tool_profile: None,
            context_window: None,
            vision: None,
            concurrency_group: None,
            exclusive_model: None,
            default_max_concurrency: None,
            model: vec![],
        };
        assert_eq!(p.resolved_api_key(), None, "空密钥应解析为 None");
    }

    // env: 引用：变量存在取的值，不存在 / 空串 → None。
    let var = "APIARIST_TEST_RESOLVED_KEY_UNIQUE";
    let env_ref = ProviderConfig {
        name: "a".into(),
        base_url: "http://x/v1".into(),
        api_key: Some(format!("env:{var}")),
        models: vec![],
        default: false,
        tool_profile: None,
        context_window: None,
        vision: None,
        concurrency_group: None,
        exclusive_model: None,
        default_max_concurrency: None,
        model: vec![],
    };
    std::env::remove_var(var);
    assert_eq!(env_ref.resolved_api_key(), None, "变量缺失应解析为 None");
    std::env::set_var(var, "");
    assert_eq!(env_ref.resolved_api_key(), None, "变量空串应解析为 None");
    std::env::set_var(var, "sk-from-env");
    assert_eq!(env_ref.resolved_api_key().as_deref(), Some("sk-from-env"));
    std::env::remove_var(var);
}

/// 便携模式候选（ADR 0023 D5）：只限释放目录内——直下 `apiarist.toml` 优先，
/// 其后 `data/apiarist.toml`；不含任何向上搜索条目，杜绝捡到释放目录之外的配置。
#[test]
fn portable_candidates_stay_inside_the_release_dir() {
    // Arrange: 伪造释放目录
    let root = crate::testkit::temp_dir("portable-config");

    // Act
    let c = super::portable_config_candidates(&root);

    // Assert: 顺序 = 释放目录直下 → data/ 子目录，恰好两条、无向上搜索条目
    assert_eq!(
        c,
        vec![root.join("apiarist.toml"), root.join("data/apiarist.toml")]
    );
}

/// `config_candidates` 结构契约：非空、末位为数据目录 apiarist.toml、无重复路径。
/// （APIARIST_CONFIG / 向上递归分支依赖进程环境，不在单测内制造环境竞争。）
#[test]
fn config_candidates_ends_with_data_dir_and_has_no_duplicates() {
    let c = config_candidates();
    assert!(!c.is_empty(), "候选路径不应为空");
    let last = c.last().unwrap();
    assert_eq!(
        last,
        &crate::paths::data_dir().join("apiarist.toml"),
        "末位候选应是数据目录下的 apiarist.toml"
    );
    let mut sorted = c.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), c.len(), "候选路径不应重复");
}

/// 模型目录配置（ADR 0040）：`[[provider.model]]` 画像/并发/退役与 `default_model`、
/// 端点并发组字段都能解析，旧配置（不含新字段）保持兼容。
#[test]
fn parses_model_overrides_concurrency_and_default_model() {
    let cfg: ApiaristConfig = toml::from_str(
        r#"
default_model = "qwen4-35b-a3b-iq8r"

[[provider]]
name = "local-lan"
base_url = "http://10.0.0.58:8000/v1"
concurrency_group = "lan-tuning"
exclusive_model = true
default_max_concurrency = 1

[[provider.model]]
name = "qwen4-35b-a3b-iq8r"
max_concurrency = 2
tags = ["review", "narrow-edit"]
use_cases = ["代码审阅"]
strengths = ["指令遵循好"]
limits = ["长上下文退化"]
recommended_roles = ["review"]

[[provider.model]]
name = "qwen3.8-27b"
retired = true
replaced_by = ["qwen4-35b-a3b-iq8r", "nemochonk-nano"]

[[provider.model]]
name = "nemochonk-ultra"
vision = false
context_window = 262144
"#,
    )
    .expect("TOML 应可解析");
    assert!(cfg.validate().is_ok(), "{:?}", cfg.validate().err());
    assert_eq!(cfg.default_model.as_deref(), Some("qwen4-35b-a3b-iq8r"));
    let p = &cfg.provider[0];
    assert_eq!(p.concurrency_group.as_deref(), Some("lan-tuning"));
    assert_eq!(p.exclusive_model, Some(true));
    assert_eq!(p.default_max_concurrency, Some(1));
    assert_eq!(p.model.len(), 3);
    assert_eq!(p.model[0].max_concurrency, Some(2));
    assert_eq!(p.model[0].tags, vec!["review", "narrow-edit"]);
    assert_eq!(p.model[0].recommended_roles, vec!["review"]);
    assert!(p.model[1].retired);
    assert_eq!(
        p.model[1].replaced_by,
        vec!["qwen4-35b-a3b-iq8r", "nemochonk-nano"]
    );
    assert_eq!(p.model[2].vision, Some(false));
    assert_eq!(p.model[2].context_window, Some(262_144));

    let legacy: ApiaristConfig = toml::from_str(
        "[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\nmodels = [\"m\"]\n",
    )
    .expect("旧配置应兼容");
    assert!(legacy.validate().is_ok());
    assert!(legacy.default_model.is_none());
    assert!(legacy.provider[0].model.is_empty());
    assert!(legacy.provider[0].concurrency_group.is_none());
}

#[test]
fn validate_rejects_invalid_model_override_values() {
    let cases = [
        (
            "[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\ndefault_max_concurrency = 0\n",
            "default_max_concurrency",
        ),
        (
            "[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\n[[provider.model]]\nname = \" \"\n",
            "name",
        ),
        (
            "[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\n[[provider.model]]\nname = \"m\"\nmax_concurrency = 0\n",
            "max_concurrency",
        ),
        (
            "[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\n[[provider.model]]\nname = \"m\"\ncontext_window = 16\n",
            "context_window",
        ),
        (
            "[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\n[[provider.model]]\nname = \"m\"\n[[provider.model]]\nname = \"m\"\n",
            "重复",
        ),
        (
            "default_model = \"  \"\n[[provider]]\nname = \"a\"\nbase_url = \"http://x/v1\"\n",
            "default_model",
        ),
    ];
    for (toml_text, needle) in cases {
        let cfg: ApiaristConfig = toml::from_str(toml_text).expect("TOML 语法合法");
        let msg = cfg.validate().expect_err("非法值应被拒绝").to_string();
        assert!(msg.contains(needle), "错误应提到 {needle}，实际: {msg}");
    }
}
