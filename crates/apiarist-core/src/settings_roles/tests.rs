//! settings_roles 测试子模块。

use super::*;

fn setup() -> (crate::testkit::TempDir, Store) {
    let dir = crate::testkit::temp_dir("roles-test");
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    (dir, store)
}

#[test]
fn builtin_has_four_roles() {
    let v = builtin();
    assert_eq!(v["version"], 1);

    let roles = v["roles"].as_array().unwrap();
    assert_eq!(roles.len(), 4);

    let expected = ["research", "implement", "review", "refactor"];
    for (i, expected_role) in expected.iter().enumerate() {
        assert_eq!(roles[i]["role"].as_str().unwrap(), *expected_role);
        assert_eq!(roles[i]["source"].as_str().unwrap(), "builtin");
        assert_eq!(roles[i]["model"].as_str().unwrap(), "");
        assert!(!roles[i]["prompt"].as_str().unwrap().is_empty());
    }
}

/// 内置四档 prompt 必须把范围钉在任务卡内，不得诱导 worker 跑全量门禁或补测试覆盖。
/// 依据：ADR 0033 D2、docs/design/orch-task-granularity-spec.md。
#[test]
fn builtin_role_prompts_stay_within_task_card_scope() {
    let v = builtin();
    let roles = v["roles"].as_array().unwrap();
    for entry in roles {
        let role = entry["role"].as_str().unwrap();
        let prompt = entry["prompt"].as_str().unwrap();
        assert!(
            prompt.contains("任务卡"),
            "{role} prompt 应把范围钉在任务卡：{prompt}"
        );
        for banned in ["全绿", "测试覆盖", "检查正确性、可读性"] {
            assert!(
                !prompt.contains(banned),
                "{role} prompt 不应包含超范围要求「{banned}」：{prompt}"
            );
        }
    }
    let review = roles
        .iter()
        .find(|r| r["role"] == "review")
        .and_then(|r| r["prompt"].as_str())
        .unwrap();
    assert!(
        review.contains("最多列 3 条问题"),
        "review prompt 应限制问题条数：{review}"
    );
}

#[test]
fn validate_accepts_builtin_and_imported() {
    validate(&builtin()).unwrap();

    let v = json!({
        "version": 1,
        "roles": [{
            "role": "vision",
            "name_zh": "视觉",
            "model": "qwen-vl",
            "prompt": "看图",
            "source": "imported"
        }]
    });
    validate(&v).unwrap();
}

#[test]
fn validate_rejects_bad_shapes() {
    let err = validate(&json!([])).unwrap_err().to_string();
    assert!(err.contains("必须是对象"), "实际错误：{err}");
    let err = validate(&json!({"version": 2, "roles": []}))
        .unwrap_err()
        .to_string();
    assert!(err.contains("version 仅支持 1"), "实际错误：{err}");
    let err = validate(&json!({"version": 1, "roles": {}}))
        .unwrap_err()
        .to_string();
    assert!(err.contains("roles 必须是数组"), "实际错误：{err}");
    let err = validate(&json!({"version": 1, "roles": [{"source": "builtin"}]}))
        .unwrap_err()
        .to_string();
    assert!(err.contains("缺少 role"), "实际错误：{err}");

    let dup = json!({
        "version": 1,
        "roles": [
            {"role": "a", "source": "builtin"},
            {"role": "a", "source": "builtin"}
        ]
    });
    let err = validate(&dup).unwrap_err().to_string();
    assert!(err.contains("重复"), "实际错误：{err}");

    let err = validate(&json!({
        "version": 1,
        "roles": [{"role": "a", "source": "weird"}]
    }))
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("source 仅支持 builtin / imported"),
        "实际错误：{err}"
    );

    let err = validate(&json!({
        "version": 1,
        "roles": [{"role": "a", "model": 1, "source": "builtin"}]
    }))
    .unwrap_err()
    .to_string();
    assert!(err.contains("model 必须是字符串"), "实际错误：{err}");
}

#[test]
fn get_falls_back_then_set_roundtrips() {
    let (_dir, store) = setup();

    assert_eq!(get(&store).unwrap(), builtin());

    let v = json!({
        "version": 1,
        "roles": [{
            "role": "a",
            "name_zh": "甲",
            "model": "m",
            "prompt": "p",
            "source": "imported"
        }]
    });
    set(&store, &v, "tester", "client").unwrap();
    assert_eq!(get(&store).unwrap(), v);

    let err = set(
        &store,
        &json!({"version": 2, "roles": []}),
        "tester",
        "client",
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("version 仅支持 1"), "实际错误：{err}");
    assert_eq!(get(&store).unwrap(), v, "写入失败不得污染已有绑定");
}

/// `find` 按角色键查绑定：命中返回该条，未绑定返回 None（D5 角色路由消费）。
#[test]
fn find_returns_bound_entry_and_none_for_unbound_role() {
    let (_dir, store) = setup();

    // 未配置时回退内置四角色：research 命中、vision 未绑定。
    let research = find(&store, "research");
    assert!(research.is_some(), "内置角色 research 应可查到");
    assert_eq!(research.unwrap()["source"].as_str().unwrap(), "builtin");
    assert!(find(&store, "vision").is_none(), "未绑定角色应返回 None");

    // 覆写为单角色绑定后：a 命中、research 不再存在。
    let v = json!({
        "version": 1,
        "roles": [{"role": "a", "model": "m", "prompt": "p", "source": "imported"}]
    });
    set(&store, &v, "tester", "client").unwrap();
    let a = find(&store, "a").unwrap();
    assert_eq!(a["model"].as_str().unwrap(), "m");
    assert!(
        find(&store, "research").is_none(),
        "覆写后旧内置角色不应残留"
    );
}

/// `set` 落审计：action=orch.roles.set，detail 带 author 与 author_source（缺口 #4 同类）。
#[test]
fn set_records_audit_with_author_source() {
    let (_dir, store) = setup();
    let v = json!({
        "version": 1,
        "roles": [{"role": "a", "model": "m", "prompt": "p", "source": "imported"}]
    });
    set(&store, &v, "tester", "client").unwrap();

    let filter = crate::state::AuditFilter {
        action: Some("orch.roles.set"),
        limit: 10,
        ..Default::default()
    };
    let rows = store.list_audit_events(&filter).unwrap();
    assert_eq!(rows.len(), 1, "应恰好一条角色绑定审计");
    assert_eq!(rows[0].detail["author"].as_str().unwrap(), "tester");
    assert_eq!(rows[0].detail["author_source"].as_str().unwrap(), "client");
}
