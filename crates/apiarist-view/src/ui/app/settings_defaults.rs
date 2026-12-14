//! 设置的「恢复默认」投影（#121）：把内核 schema 的字符串默认值还原成可提交的补丁。

use serde_json::{Map, Value};

/// 将 settings schema 的字符串默认值转换为 settings/update 可提交的补丁。
/// 仅处理 int/bool；缺失、未知或解析失败的条目会被跳过。
pub(crate) fn settings_default_patch(schema: &[Value]) -> Map<String, Value> {
    let mut patch = Map::new();

    for item in schema {
        let Some(key) = item.get("key").and_then(Value::as_str) else {
            continue;
        };
        let Some(kind) = item.get("kind").and_then(Value::as_str) else {
            continue;
        };
        let Some(raw) = item.get("default").and_then(Value::as_str) else {
            continue;
        };

        match kind {
            "int" => {
                if let Ok(n) = raw.parse::<i64>() {
                    patch.insert(key.to_string(), Value::from(n));
                }
            }
            "bool" => match raw {
                "true" => {
                    patch.insert(key.to_string(), Value::Bool(true));
                }
                "false" => {
                    patch.insert(key.to_string(), Value::Bool(false));
                }
                _ => {}
            },
            _ => {}
        }
    }

    patch
}

#[cfg(test)]
mod tests {
    use super::settings_default_patch;
    use serde_json::json;

    #[test]
    fn parses_int_and_bool_defaults() {
        let schema = vec![
            json!({"key":"a","kind":"int","default":"7"}),
            json!({"key":"b","kind":"bool","default":"false"}),
            json!({"key":"c","kind":"bool","default":"true"}),
        ];

        let patch = settings_default_patch(&schema);

        assert_eq!(patch.len(), 3);
        assert_eq!(patch.get("a"), Some(&json!(7)));
        assert_eq!(patch.get("b"), Some(&json!(false)));
        assert_eq!(patch.get("c"), Some(&json!(true)));
    }

    #[test]
    fn skips_unknown_kind() {
        let schema = vec![
            json!({"key":"x","kind":"text","default":"hi"}),
            json!({"key":"y","kind":"int","default":"3"}),
        ];

        let patch = settings_default_patch(&schema);

        assert_eq!(patch.len(), 1);
        assert_eq!(patch.get("y"), Some(&json!(3)));
    }

    #[test]
    fn skips_unparsable_default() {
        let schema = vec![
            json!({"key":"i","kind":"int","default":"abc"}),
            json!({"key":"b","kind":"bool","default":"maybe"}),
            json!({"key":"ok","kind":"int","default":"-1"}),
        ];

        let patch = settings_default_patch(&schema);

        assert_eq!(patch.len(), 1);
        assert_eq!(patch.get("ok"), Some(&json!(-1)));
    }

    #[test]
    fn skips_missing_key_or_default_and_empty_schema() {
        let empty_schema: Vec<serde_json::Value> = vec![];
        let patch = settings_default_patch(&empty_schema);
        assert!(patch.is_empty());

        let schema = vec![
            json!({"kind":"int","default":"5"}),
            json!({"key":"k","kind":"int"}),
            json!({"key":"j","kind":"bool"}),
        ];

        let patch = settings_default_patch(&schema);
        assert!(patch.is_empty());
    }
}
