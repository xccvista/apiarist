//! industry 测试：工具生成声明。

use super::super::*;
use serde_json::json;

#[test]
fn toolgen_valid_passes() {
    let data = json!({
        "id": "test-pack",
        "name": "测试包",
        "version": "1.0.0",
        "toolgen": [{
            "id": "lint-tool",
            "name": "Lint",
            "command": "lint",
            "args": ["--fix"],
            "timeoutMs": 5000,
            "network": false,
            "produces": "json"
        }]
    });
    let errors = validate(&data);
    assert!(
        errors.iter().all(|e| !e.contains("toolgen")),
        "errors: {errors:?}"
    );
}

#[test]
fn toolgen_missing_command_and_bad_timeout_and_bad_produces() {
    let data = json!({
        "id": "test-pack",
        "name": "测试包",
        "toolgen": [
            {"id": "bad-cmd", "name": "x"},
            {"id": "bad-timeout", "name": "x", "command": "c", "timeoutMs": 500},
            {"id": "bad-produces", "name": "x", "command": "c", "produces": "yaml"}
        ]
    });
    let errors = validate(&data);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("toolgen[0]") && e.contains("command")),
        "errors: {errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|e| e.contains("toolgen[1]") && e.contains("timeoutMs")),
        "errors: {errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|e| e.contains("toolgen[2]") && e.contains("produces")),
        "errors: {errors:?}"
    );
}

#[test]
fn toolgen_tools_fills_defaults() {
    let data = json!({
        "toolgen": [{"id": "t1", "name": "T1", "command": "run"}]
    });
    let tools = toolgen_tools(&data);
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0]["args"], json!([]));
    assert_eq!(tools[0]["timeoutMs"], json!(30000));
    assert_eq!(tools[0]["network"], json!(false));
    assert_eq!(tools[0]["produces"], json!("exit_code"));
    assert!(toolgen_tools(&json!({"toolgen": "nope"})).is_empty());
}
