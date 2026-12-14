//! 结构化输出面（B5，mcode 吸收）：--output-format / --output-schema / 退出码表。
//!
//! 纯函数层负责格式解析、stream-json 信封构造与 JSON Schema 校验；
//! IO 与进程退出由 `commands/rpc.rs` 接线。stdout 只承载结果体，
//! 诊断一律走 stderr（`main.rs` 已装 stderr logger，两通道天然分流）。

use anyhow::{anyhow, Error, Result};
use serde_json::{json, Value};

/// 退出码表（B5）：0 成功（main 正常路径）；1 通用失败（main 的 Err 路径：
/// 内核错误 / IO / 序列化）；2 用法错误（参数 / 格式值 / schema 文件，
/// 见 [`EXIT_USAGE`]）；3 结构化输出校验失败（[`EXIT_STRUCTURED_OUTPUT_INVALID`]）。
pub(crate) const EXIT_USAGE: i32 = 2;
pub(crate) const EXIT_STRUCTURED_OUTPUT_INVALID: i32 = 3;

/// 输出格式。缺省（不带参数）维持既有 pretty 输出；json 为紧凑单行；
/// stream-json 为 NDJSON 信封（schemaVersion + sequence），供 CI 与脚本消费。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OutputFormat {
    Pretty,
    Json,
    StreamJson,
}

impl OutputFormat {
    /// 解析参数值（大小写不敏感、容忍首尾空白）；未知值拒绝并在文案里列合法值。
    pub(crate) fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pretty" => Ok(Self::Pretty),
            "json" => Ok(Self::Json),
            "stream-json" => Ok(Self::StreamJson),
            other => Err(anyhow!(
                "未知 --output-format：{other}（合法值：pretty / json / stream-json）"
            )),
        }
    }

    /// 按格式序列化结果体（单行输出，末尾换行由调用方 println! 补）。
    pub(crate) fn render(&self, result: &Value) -> Result<String> {
        match self {
            Self::Pretty => Ok(serde_json::to_string_pretty(result)?),
            Self::Json => Ok(serde_json::to_string(result)?),
            Self::StreamJson => Ok(serde_json::to_string(&stream_envelope(
                1,
                "result",
                result.clone(),
            ))?),
        }
    }
}

/// stream-json 信封：固定 `schemaVersion` + 从 1 起的 `sequence`，NDJSON 每行一个事件。
pub(crate) fn stream_envelope(sequence: u64, kind: &str, payload: Value) -> Value {
    json!({
        "schemaVersion": 1,
        "sequence": sequence,
        "type": kind,
        "payload": payload,
    })
}

/// 用法类失败：stderr 输出中文原因并按 EXIT_USAGE 退出（不走 main 的通用错误路径）。
pub(crate) fn exit_usage(reason: Error) -> ! {
    eprintln!("{reason}");
    std::process::exit(EXIT_USAGE);
}

/// 读取并编译 --output-schema 文件；文件不可读、不是合法 JSON、
/// 或不是合法 JSON Schema 都属用法错误（由调用方按 EXIT_USAGE 退出）。
pub(crate) fn load_schema(path: &str) -> Result<jsonschema::Validator> {
    let text =
        std::fs::read_to_string(path).map_err(|e| anyhow!("读取 schema 文件 {path} 失败：{e}"))?;
    let schema: Value = serde_json::from_str(&text)
        .map_err(|e| anyhow!("schema 文件 {path} 不是合法 JSON：{e}"))?;
    jsonschema::Validator::new(&schema)
        .map_err(|e| anyhow!("schema 文件 {path} 不是合法 JSON Schema：{e}"))
}

/// 响应按 schema 校验；失败文案带 `STRUCTURED_OUTPUT_INVALID` 前缀，
/// 调用方据此按 EXIT_STRUCTURED_OUTPUT_INVALID 退出，结果体不进 stdout。
pub(crate) fn validate_result(validator: &jsonschema::Validator, result: &Value) -> Result<()> {
    validator
        .validate(result)
        .map_err(|e| anyhow!("STRUCTURED_OUTPUT_INVALID：响应不符合 --output-schema：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 用例夹具：最小合法 schema（要求 id 与 name 两键）。
    fn schema_value() -> Value {
        json!({"type": "object", "required": ["id", "name"]})
    }

    /// 把内容写进临时文件并返回路径；调用方负责清理。
    fn temp_file(tag: &str, content: &str) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("apiarist-b5-{tag}-{}.json", std::process::id()));
        std::fs::write(&path, content).expect("临时文件写入失败");
        path
    }

    #[test]
    fn output_format_parses_the_three_valid_values_case_insensitively() {
        for raw in ["pretty", " JSON ", "Stream-JSON"] {
            let parsed = OutputFormat::parse(raw).expect("合法值应解析成功");
            assert!(matches!(
                parsed,
                OutputFormat::Pretty | OutputFormat::Json | OutputFormat::StreamJson
            ));
        }
        assert_eq!(OutputFormat::parse("pretty").unwrap(), OutputFormat::Pretty);
        assert_eq!(OutputFormat::parse("json").unwrap(), OutputFormat::Json);
        assert_eq!(
            OutputFormat::parse("stream-json").unwrap(),
            OutputFormat::StreamJson
        );
    }

    #[test]
    fn output_format_rejects_unknown_values_and_lists_the_valid_ones() {
        let err = OutputFormat::parse("yaml").unwrap_err().to_string();
        assert!(err.contains("yaml"), "错误文案应回显非法值：{err}");
        assert!(
            err.contains("pretty / json / stream-json"),
            "错误文案应列合法值：{err}"
        );
    }

    #[test]
    fn render_follows_the_selected_format() {
        let result = json!({"id": 1});
        let pretty = OutputFormat::Pretty.render(&result).unwrap();
        assert!(pretty.contains('\n'), "pretty 应为多行缩进输出");
        let compact = OutputFormat::Json.render(&result).unwrap();
        assert!(!compact.contains('\n'), "json 应为单行紧凑输出");
        assert_eq!(compact, r#"{"id":1}"#);
    }

    #[test]
    fn stream_json_render_is_a_single_ndjson_envelope_line() {
        let rendered = OutputFormat::StreamJson.render(&json!({"id": 1})).unwrap();
        assert!(
            !rendered.contains('\n'),
            "stream-json 单次结果应为单行 NDJSON"
        );
        let envelope: Value = serde_json::from_str(&rendered).expect("信封应是合法 JSON");
        assert_eq!(envelope["schemaVersion"], 1);
        assert_eq!(envelope["sequence"], 1);
        assert_eq!(envelope["type"], "result");
        assert_eq!(envelope["payload"]["id"], 1);
    }

    #[test]
    fn stream_envelope_carries_schema_version_sequence_type_and_payload() {
        let envelope = stream_envelope(7, "delta", json!("文本"));
        assert_eq!(envelope["schemaVersion"], 1);
        assert_eq!(envelope["sequence"], 7);
        assert_eq!(envelope["type"], "delta");
        assert_eq!(envelope["payload"], "文本");
    }

    #[test]
    fn load_schema_rejects_missing_invalid_json_and_invalid_schema_files() {
        let missing = load_schema("/nonexistent/apiarist-b5-missing.json");
        assert!(missing.is_err(), "不存在的 schema 文件应报错");

        let bad_json_path = temp_file("badjson", "{not json");
        let err = load_schema(bad_json_path.to_str().unwrap())
            .unwrap_err()
            .to_string();
        assert!(err.contains("不是合法 JSON"), "非 JSON 文件文案：{err}");

        let bad_schema_path = temp_file("badschema", r#"{"type": 42}"#);
        let err = load_schema(bad_schema_path.to_str().unwrap())
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("不是合法 JSON Schema"),
            "非法 schema 文案：{err}"
        );

        std::fs::remove_file(&bad_json_path).ok();
        std::fs::remove_file(&bad_schema_path).ok();
    }

    #[test]
    fn load_schema_accepts_a_valid_schema_file() {
        let path = temp_file(
            "good",
            &serde_json::to_string(&schema_value()).expect("序列化"),
        );
        assert!(
            load_schema(path.to_str().unwrap()).is_ok(),
            "合法 schema 应编译通过"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn validate_result_passes_conforming_responses() {
        let validator = jsonschema::Validator::new(&schema_value()).expect("schema 编译");
        assert!(validate_result(&validator, &json!({"id": 1, "name": "x"})).is_ok());
    }

    #[test]
    fn validate_result_marks_violations_with_the_structured_output_invalid_prefix() {
        let validator = jsonschema::Validator::new(&schema_value()).expect("schema 编译");
        let err = validate_result(&validator, &json!({"id": 1}))
            .unwrap_err()
            .to_string();
        assert!(
            err.starts_with("STRUCTURED_OUTPUT_INVALID"),
            "违规文案须以显式标记开头（退出码 3 的判定锚点）：{err}"
        );
    }
}
