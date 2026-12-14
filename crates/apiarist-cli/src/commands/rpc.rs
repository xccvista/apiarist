//! CLI 命令：rpc。

use anyhow::{anyhow, Result};
use apiarist_core::client::Client;

use crate::output::{
    exit_usage, load_schema, validate_result, OutputFormat, EXIT_STRUCTURED_OUTPUT_INVALID,
};

/// 通用 RPC 调试入口：把方法名与 JSON 参数原样送到内核并按 --output-format
/// 打印响应（缺省 pretty，兼容既有行为）。带 --output-schema 时先编译 schema
/// （连内核前完成，用法错误不浪费调用），响应合不合规按退出码表判定
/// （见 output.rs：0 成功 / 1 通用失败 / 2 用法错误 / 3 校验失败）。
pub(crate) async fn rpc_cmd(
    method: &str,
    params_json: &str,
    output_format: Option<&str>,
    output_schema: Option<&str>,
) -> Result<()> {
    let format = match output_format {
        Some(raw) => OutputFormat::parse(raw).map_err(exit_usage)?,
        None => OutputFormat::Pretty,
    };
    let params: serde_json::Value = serde_json::from_str(params_json)
        .map_err(|e| anyhow!("参数不是合法 JSON: {e}"))
        .map_err(exit_usage)?;
    if !params.is_object() {
        exit_usage(anyhow!("参数必须是 JSON 对象"));
    }
    let validator = match output_schema {
        Some(path) => Some(load_schema(path).map_err(exit_usage)?),
        None => None,
    };
    let mut c = Client::connect().await?;
    let r = c.call(method, params, |_| {}).await?;
    if let Some(v) = &validator {
        if let Err(e) = validate_result(v, &r) {
            // 校验失败：结果体不进 stdout（脚本侧按 NDJSON / JSON 消费时
            // 混入不合规数据比缺数据更糟），诊断走 stderr，退出码 3。
            eprintln!("{e}");
            std::process::exit(EXIT_STRUCTURED_OUTPUT_INVALID);
        }
    }
    println!("{}", format.render(&r)?);
    Ok(())
}
